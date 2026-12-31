use super::*;
use crate::{
    cloudflared,
    diagnostics::Stage,
    endpoint::{LineFramer, TunnelAnnouncement, TunnelEvent},
};
use std::net::{Ipv4Addr, SocketAddr};
use std::{io::Read, path::Path, time::Instant};

pub(super) struct Tunnel {
    job: OwnedJob,
    reader: JoinHandle<()>,
    events: watch::Receiver<Option<Result<Endpoint, Code>>>,
    pub(super) endpoint: Option<Endpoint>,
}

fn observe(mut pipe: std::io::PipeReader, events: watch::Sender<Option<Result<Endpoint, Code>>>) {
    let mut announcement = TunnelAnnouncement::default();
    let mut framing = LineFramer::default();
    let mut chunk = [0; 4096];
    while let Ok(n) = pipe.read(&mut chunk) {
        if n == 0 {
            break;
        }
        framing.push(&chunk[..n], |line| {
            let event = announcement.observe(line);
            if event == Some(TunnelEvent::ConflictingCandidate) {
                events.send_replace(Some(Err(Code::TunnelFailed)));
            } else if let Some(endpoint) = announcement.registered_endpoint() {
                events.send_if_modified(|current| {
                    if current.is_some() {
                        return false;
                    }
                    *current = Some(Ok(endpoint));
                    true
                });
            }
        });
    }
}

impl Tunnel {
    pub(super) async fn launch(
        cache: &Path,
        host: &str,
        cancel: watch::Receiver<bool>,
        diagnostics: &mut Diagnostics,
    ) -> Result<Self, Code> {
        let started = Instant::now();
        let binary = cloudflared::ensure(cache, cancel)
            .await
            .map_err(|error| match error {
                cloudflared::InstallError::Cancelled => Code::Cancelled,
                cloudflared::InstallError::Timeout => Code::Timeout,
                _ => Code::DependencyFailed,
            });
        diagnostics.since(
            Stage::Dependency,
            binary.as_ref().err().copied().unwrap_or(Code::Ok),
            started,
        );
        let origin = format!("http://{host}");
        let args = [
            "tunnel",
            "--no-autoupdate",
            "--metrics",
            "127.0.0.1:0",
            "--loglevel",
            "info",
            "--http-host-header",
            host,
            "--url",
            &origin,
        ]
        .map(OsString::from);
        let start = Instant::now();
        let launch = OwnedJob::spawn_tunnel(binary?, &args).map_err(|error| match error {
            crate::process::ProcessError::Launch(_) => Code::ProcessQuery,
            crate::process::ProcessError::AttributeList(_) => Code::ListenerConflict,
            _ => Code::TunnelFailed,
        });
        diagnostics.since(
            Stage::ProcessStart,
            launch.as_ref().err().copied().unwrap_or(Code::Ok),
            start,
        );
        let (job, pipe) = launch?;
        let (tx, events) = watch::channel(None);
        let reader = tokio::task::spawn_blocking(move || observe(pipe, tx));
        Ok(Self {
            job,
            reader,
            events,
            endpoint: None,
        })
    }

    pub(super) async fn register(&mut self) -> Result<Endpoint, Code> {
        tokio::time::timeout(Duration::from_secs(40), async {
            loop {
                if let Some(result) = self.events.borrow_and_update().clone() {
                    return result;
                }
                self.events
                    .changed()
                    .await
                    .map_err(|_| Code::TunnelFailed)?;
            }
        })
        .await
        .map_err(|_| Code::Timeout)?
    }

    pub(super) fn running(&self) -> bool {
        self.job.root_running() == Ok(true)
            && !self.reader.is_finished()
            && self.events.borrow().as_ref().is_none_or(Result::is_ok)
    }

    pub(super) async fn lost(&self) {
        let mut events = self.events.clone();
        if !self.running() {
            return;
        }
        while events.changed().await.is_ok() {
            if !self.running() {
                return;
            }
        }
    }

    pub(super) async fn stop(&mut self) -> Result<(), Code> {
        self.endpoint = None;
        self.job
            .request_termination()
            .map_err(|_| Code::CleanupFailed)?;
        tokio::time::timeout(Duration::from_secs(5), async {
            while !self
                .job
                .cleanup_confirmed()
                .map_err(|_| Code::CleanupFailed)?
                || !self.reader.is_finished()
            {
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            Ok(())
        })
        .await
        .map_err(|_| Code::CleanupFailed)?
    }
}

async fn stage<T>(
    diagnostics: &mut Diagnostics,
    stage: Stage,
    work: impl Future<Output = Result<T, Code>>,
) -> Result<T, Code> {
    let start = Instant::now();
    let result = tokio::time::timeout(Duration::from_secs(5), work)
        .await
        .unwrap_or(Err(Code::Timeout));
    diagnostics.since(
        stage,
        result.as_ref().err().copied().unwrap_or(Code::Ok),
        start,
    );
    result
}

// Independent transport checks never send credentials. The HTTP verifier
// performs its own certificate and host checks on the actual MCP requests.
fn fresh_windows_dns(host: &str) -> Result<Vec<SocketAddr>, Code> {
    use windows_sys::Win32::NetworkManagement::Dns::{
        DNS_QUERY_BYPASS_CACHE, DNS_RECORDA, DNS_RECORDW, DNS_TYPE_A, DnsFree, DnsFreeRecordList,
        DnsQuery_W,
    };
    let name: Vec<u16> = host.encode_utf16().chain(Some(0)).collect();
    let mut records: *mut DNS_RECORDA = std::ptr::null_mut();
    // Use Windows' configured resolver with its normal network policy, bypassing
    // only the local resolver cache. The hostname was validated by Endpoint.
    let status = unsafe {
        DnsQuery_W(
            name.as_ptr(),
            DNS_TYPE_A,
            DNS_QUERY_BYPASS_CACHE,
            std::ptr::null_mut(),
            &mut records,
            std::ptr::null_mut(),
        )
    };
    let mut addresses = Vec::new();
    if status == 0 {
        let mut current = records.cast::<DNS_RECORDW>();
        for _ in 0..128 {
            if current.is_null() {
                break;
            }
            // DnsQuery_W returns a Unicode record list; only read the A variant
            // for an answer record explicitly tagged DNS_TYPE_A.
            unsafe {
                let record = &*current;
                if record.wType == DNS_TYPE_A && record.Flags.DW & 3 == 1 {
                    let ip = Ipv4Addr::from(record.Data.A.IpAddress.to_ne_bytes());
                    if !ip.is_unspecified() && !ip.is_loopback() {
                        addresses.push(SocketAddr::from((ip, 443)));
                    }
                }
                current = record.pNext;
            }
        }
    }
    if !records.is_null() {
        unsafe { DnsFree(records.cast(), DnsFreeRecordList) };
    }
    if addresses.is_empty() {
        Err(Code::DnsNotFound)
    } else {
        Ok(addresses)
    }
}

async fn cloudflare_dns(host: &str) -> Result<Vec<SocketAddr>, Code> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(4))
        .build()
        .map_err(|_| Code::Network)?;
    let mut response = client
        .get("https://cloudflare-dns.com/dns-query")
        .query(&[("name", host), ("type", "A")])
        .header("accept", "application/dns-json")
        .send()
        .await
        .map_err(|_| Code::Network)?;
    if !response.status().is_success() {
        return Err(Code::DnsTemporary);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| Code::Network)? {
        if bytes.len() + chunk.len() > 65536 {
            return Err(Code::Oversized);
        }
        bytes.extend_from_slice(&chunk);
    }
    let data: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| Code::Malformed)?;
    if data["Status"] != 0 {
        return Err(Code::DnsNotFound);
    }
    let addresses: Vec<SocketAddr> = data["Answer"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|record| {
            record["type"] == 1
                && record["name"]
                    .as_str()
                    .is_some_and(|name| name.trim_end_matches('.') == host)
        })
        .filter_map(|record| record["data"].as_str()?.parse::<Ipv4Addr>().ok())
        .filter(|ip| {
            !ip.is_unspecified()
                && !ip.is_loopback()
                && !ip.is_private()
                && !ip.is_link_local()
                && !ip.is_multicast()
        })
        .map(|ip| SocketAddr::from((ip, 443)))
        .take(16)
        .collect();
    if addresses.is_empty() {
        Err(Code::DnsNotFound)
    } else {
        Ok(addresses)
    }
}

pub(super) async fn resolve_public(
    endpoint: &Endpoint,
    diagnostics: &mut Diagnostics,
) -> Result<Vec<SocketAddr>, Code> {
    let host = endpoint.quick_host().ok_or(Code::TunnelFailed)?;
    let resolution = stage(diagnostics, Stage::Dns, async {
        let addresses = tokio::net::lookup_host((host, 443))
            .await
            .map_err(|error| match error.raw_os_error() {
                Some(11001) => Code::DnsNotFound,
                Some(11002) => Code::DnsTemporary,
                _ => Code::Connect,
            })?
            .collect::<Vec<_>>();
        if addresses.is_empty() {
            return Err(Code::Connect);
        }
        Ok(addresses)
    })
    .await;
    if matches!(resolution, Err(Code::DnsNotFound | Code::DnsTemporary)) {
        let owned = host.to_owned();
        let fresh = stage(diagnostics, Stage::Dns, async {
            tokio::task::spawn_blocking(move || fresh_windows_dns(&owned))
                .await
                .map_err(|_| Code::Network)?
        })
        .await;
        if fresh.is_ok() {
            return fresh;
        }
        return stage(diagnostics, Stage::DnsIndependent, cloudflare_dns(host)).await;
    }
    resolution
}

pub(super) fn retryable(code: Code) -> bool {
    matches!(
        code,
        Code::DnsNotFound
            | Code::DnsTemporary
            | Code::Timeout
            | Code::Connect
            | Code::Network
            | Code::Http(429 | 502 | 503 | 504 | 530)
    )
}

#[test]
fn never_retry_auth_or_identity_failures() {
    for code in [
        Code::AuthBypass,
        Code::Redirect,
        Code::Http(401),
        Code::IdentityMismatch,
        Code::InvalidRpc,
    ] {
        assert!(!retryable(code));
    }
    assert!(retryable(Code::Http(503)));
    assert!(retryable(Code::DnsNotFound));
}
