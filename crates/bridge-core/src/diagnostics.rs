use serde::Serialize;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Preflight,
    ListenerOwnership,
    ProcessStart,
    Dependency,
    Registration,
    PublicVerification,
    Retry,
    Dns,
    DnsIndependent,
    Tcp,
    Tls,
    MissingAuth,
    WrongAuth,
    Initialize,
    Initialized,
    ToolsList,
    StudioPresence,
    SessionClose,
    Cleanup,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Code {
    Ok,
    Cancelled,
    Timeout,
    Connect,
    DnsNotFound,
    DnsTemporary,
    Network,
    Http(u16),
    Redirect,
    AuthBypass,
    InvalidContentType,
    Oversized,
    Malformed,
    InvalidRpc,
    ToolError,
    IdentityMismatch,
    UnsupportedProtocol,
    InvalidDiscovery,
    ListenerConflict,
    ListenerAbsent,
    ProcessExited,
    ProcessQuery,
    CleanupFailed,
    Clipboard,
    DependencyFailed,
    TunnelFailed,
    TunnelLost,
    PublicUnavailable,
}

#[derive(Debug, Clone, Serialize)]
pub struct Event {
    pub stage: Stage,
    pub code: Code,
    pub elapsed_ms: u64,
}

#[derive(Debug, Default)]
pub struct Diagnostics {
    events: VecDeque<Event>,
}

impl Diagnostics {
    pub fn record(&mut self, stage: Stage, code: Code, elapsed: Duration) {
        if self.events.len() == 150 {
            self.events.pop_front();
        }
        self.events.push_back(Event {
            stage,
            code,
            elapsed_ms: elapsed.as_millis().min(u64::MAX as u128) as u64,
        });
    }
    pub fn since(&mut self, stage: Stage, code: Code, start: Instant) {
        self.record(stage, code, start.elapsed());
    }
    pub fn export(&self) -> Vec<Event> {
        self.events.iter().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn records_only_structured_bounded_events() {
        let mut d = Diagnostics::default();
        for _ in 0..170 {
            d.record(
                Stage::Initialize,
                Code::Http(502),
                Duration::from_millis(23),
            );
        }
        assert_eq!(d.export().len(), 150);
        let json = serde_json::to_string(&d.export()).unwrap();
        assert!(!json.contains("http://"));
        assert!(!json.contains("Bearer"));
    }
}
