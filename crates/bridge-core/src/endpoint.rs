use std::fmt;

/// An endpoint whose host, port and path were constructed locally, never from a redirect.
#[derive(Clone, PartialEq, Eq)]
pub enum Endpoint {
    Local(std::num::NonZeroU16),
    Quick(QuickHost),
}

#[derive(Clone, PartialEq, Eq)]
pub struct QuickHost(String);

impl QuickHost {
    pub fn parse(host: &str) -> Option<Self> {
        let label = host.strip_suffix(".trycloudflare.com")?;
        let bytes = label.as_bytes();
        if bytes.is_empty()
            || bytes.len() > 63
            || !bytes[0].is_ascii_alphanumeric()
            || !bytes[bytes.len() - 1].is_ascii_alphanumeric()
            || !bytes
                .iter()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
        {
            return None;
        }
        Some(Self(host.into()))
    }
}

impl Endpoint {
    pub fn local(port: u16) -> Option<Self> {
        Some(Self::Local(port.try_into().ok()?))
    }
    pub fn quick(host: &str) -> Option<Self> {
        Some(Self::Quick(QuickHost::parse(host)?))
    }
    #[cfg(all(windows, feature = "network"))]
    pub(crate) fn quick_host(&self) -> Option<&str> {
        match self {
            Self::Quick(host) => Some(&host.0),
            Self::Local(_) => None,
        }
    }
    pub fn url(&self) -> String {
        match self {
            Self::Local(port) => format!("http://127.0.0.1:{port}/mcp"),
            Self::Quick(host) => format!("https://{}/mcp", host.0),
        }
    }
}

// Do not include a live host in diagnostics/debug output.
impl fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Local(_) => f.write_str("Endpoint::Local"),
            Self::Quick(_) => f.write_str("Endpoint::Quick([redacted])"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TunnelEvent {
    Candidate,
    Registered,
    ConflictingCandidate,
}

#[derive(Default)]
pub struct TunnelAnnouncement {
    candidate: Option<QuickHost>,
    registered: bool,
    conflict: bool,
    in_banner: bool,
}

impl TunnelAnnouncement {
    /// Only accept the boxed Cloudflare Quick Tunnel announcement after its
    /// creation message. Registration is a separate allowlisted event.
    pub fn observe(&mut self, line: &str) -> Option<TunnelEvent> {
        let (_, message) = line.split_once(" INF ")?;
        if message.starts_with("Registered tunnel connection ") {
            self.registered = true;
            return Some(TunnelEvent::Registered);
        }
        if message.starts_with("|  Your quick Tunnel has been created!") {
            self.in_banner = true;
            return None;
        }
        if !self.in_banner {
            return None;
        }
        if message.starts_with('+') {
            self.in_banner = false;
            return None;
        }
        let boxed = message.strip_prefix('|')?.strip_suffix('|')?.trim();
        let host = boxed.strip_prefix("https://")?;
        let candidate = QuickHost::parse(host)?;
        if let Some(old) = &self.candidate {
            if old != &candidate {
                self.conflict = true;
                return Some(TunnelEvent::ConflictingCandidate);
            }
            return None;
        }
        self.candidate = Some(candidate);
        Some(TunnelEvent::Candidate)
    }

    pub fn registered_endpoint(&self) -> Option<Endpoint> {
        if !self.registered || self.conflict {
            return None;
        }
        self.candidate.clone().map(Endpoint::Quick)
    }
}

/// Bounded byte-oriented line framer, safe for split UTF-8 and CRLF; rejects
/// oversized lines rather than parsing a truncated string.
#[derive(Default)]
pub struct LineFramer {
    pending: Vec<u8>,
    dropping: bool,
}

impl LineFramer {
    pub fn push(&mut self, bytes: &[u8], mut on_line: impl FnMut(&str)) {
        for byte in bytes {
            if *byte == b'\n' {
                if !self.dropping
                    && let Ok(line) = std::str::from_utf8(&self.pending)
                {
                    on_line(line.trim_end_matches('\r'));
                }
                self.pending.clear();
                self.dropping = false;
            } else if !self.dropping {
                if self.pending.len() == 8192 {
                    self.pending.clear();
                    self.dropping = true;
                } else {
                    self.pending.push(*byte);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const BANNER: &str =
        "2026-01-01T00:00:00Z INF |  Your quick Tunnel has been created! Visit it at: |";
    const REGISTER: &str = "2026-01-01T00:00:00Z INF Registered tunnel connection connIndex=0";
    const HOST: &str = "2026-01-01T00:00:00Z INF | https://fixture-one.trycloudflare.com |";

    #[test]
    fn strict_host() {
        for bad in [
            "-a.trycloudflare.com",
            "a-.trycloudflare.com",
            "A.trycloudflare.com",
            "a.b.trycloudflare.com",
            "a.trycloudflare.com.evil.test",
            "a.trycloudflare.com@evil.test",
            "a.trycloudflare.com:443",
            "a.trycloudflare.com/",
        ] {
            assert!(Endpoint::quick(bad).is_none(), "{bad}");
        }
        assert!(Endpoint::quick("a01-b.trycloudflare.com").is_some());
        assert!(Endpoint::local(0).is_none());
    }

    #[test]
    fn authoritative_candidate_registered_and_conflict() {
        let mut a = TunnelAnnouncement::default();
        assert_eq!(a.observe(HOST), None);
        assert_eq!(a.observe(REGISTER), Some(TunnelEvent::Registered));
        assert!(a.registered_endpoint().is_none());
        a.observe(BANNER);
        assert_eq!(a.observe(HOST), Some(TunnelEvent::Candidate));
        assert!(a.registered_endpoint().is_some());
        assert_eq!(
            a.observe("2026-01-01T00:00:00Z INF | https://fixture-two.trycloudflare.com |"),
            Some(TunnelEvent::ConflictingCandidate)
        );
        assert!(a.registered_endpoint().is_none());
    }

    #[test]
    fn frames_split_and_overflow() {
        let mut lines = Vec::new();
        let mut framer = LineFramer::default();
        framer.push(b"hel", |l| lines.push(l.to_owned()));
        framer.push(b"lo\r\n", |l| lines.push(l.to_owned()));
        framer.push(&vec![b'x'; 9000], |l| lines.push(l.to_owned()));
        framer.push(b"\nregistered\n", |l| lines.push(l.to_owned()));
        assert_eq!(lines, ["hello", "registered"]);
    }
}
