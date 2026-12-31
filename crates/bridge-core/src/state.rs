use crate::endpoint::Endpoint;
use serde::Serialize;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Idle,
    Preflight,
    LocalStarting,
    LocalVerified,
    TunnelStarting,
    TunnelRegistered,
    PublicVerifying,
    Connected,
    Degraded,
    Stopping,
    Error,
}

#[derive(Clone, Serialize)]
pub struct Snapshot {
    pub generation: u64,
    pub phase: Phase,
    pub local_verified: bool,
    pub registered: bool,
    pub endpoint: Option<String>,
    pub tool_count: Option<usize>,
    pub changed: bool,
}

pub struct Machine {
    generation: u64,
    phase: Phase,
    local_verified: bool,
    registered: bool,
    candidate: Option<Endpoint>,
    current: Option<Endpoint>,
    last: Option<Endpoint>,
    tool_count: Option<usize>,
    changed: bool,
    cleanup_pending: bool,
}

impl Default for Machine {
    fn default() -> Self {
        Self {
            generation: 0,
            phase: Phase::Idle,
            local_verified: false,
            registered: false,
            candidate: None,
            current: None,
            last: None,
            tool_count: None,
            changed: false,
            cleanup_pending: false,
        }
    }
}

/// These transitions require a same-generation supervisor. No endpoint becomes
/// visible until local/auth verification, registration, then public verification.
pub enum Transition {
    PreflightPassed,
    LocalVerified,
    TunnelStarted,
    Registered(Endpoint),
    VerifyPublic,
    PublicVerified {
        endpoint: Endpoint,
        tool_count: usize,
    },
    PublicDegraded,
    TunnelLost,
    Fail,
    CleanupConfirmed,
}

impl Machine {
    pub fn connect(&mut self) -> Option<u64> {
        if !matches!(self.phase, Phase::Idle | Phase::Error) || self.cleanup_pending {
            return None;
        }
        self.generation = self.generation.checked_add(1)?;
        self.phase = Phase::Preflight;
        self.cleanup_pending = true;
        self.clear_active();
        Some(self.generation)
    }

    pub fn stop(&mut self) -> Option<u64> {
        if !self.cleanup_pending {
            return None;
        }
        self.phase = Phase::Stopping;
        self.clear_active();
        Some(self.generation)
    }

    fn clear_public(&mut self) {
        self.current = None;
        self.tool_count = None;
    }
    fn clear_active(&mut self) {
        self.clear_public();
        self.local_verified = false;
        self.registered = false;
        self.candidate = None;
    }

    pub fn apply(&mut self, generation: u64, event: Transition) -> bool {
        use Phase::*;
        use Transition as T;
        if generation != self.generation || !self.cleanup_pending {
            return false;
        }
        let next = match (self.phase, event) {
            (Preflight, T::PreflightPassed) => LocalStarting,
            (LocalStarting, T::LocalVerified) => {
                self.local_verified = true;
                LocalVerified
            }
            (LocalVerified, T::TunnelStarted) => TunnelStarting,
            (TunnelStarting, T::Registered(endpoint))
                if matches!(&endpoint, Endpoint::Quick(_)) =>
            {
                self.registered = true;
                self.candidate = Some(endpoint);
                TunnelRegistered
            }
            (TunnelRegistered | Degraded, T::VerifyPublic)
                if self.registered && self.local_verified =>
            {
                PublicVerifying
            }
            (
                PublicVerifying,
                T::PublicVerified {
                    endpoint,
                    tool_count,
                },
            ) if self.candidate.as_ref() == Some(&endpoint) && tool_count > 0 => {
                self.changed |= self.last.as_ref().is_some_and(|old| old != &endpoint);
                self.last = Some(endpoint.clone());
                self.current = Some(endpoint);
                self.tool_count = Some(tool_count);
                Connected
            }
            (Connected | PublicVerifying, T::PublicDegraded) => {
                self.clear_public();
                Degraded
            }
            (
                Connected | PublicVerifying | Degraded | TunnelRegistered | TunnelStarting,
                T::TunnelLost,
            ) => {
                self.clear_public();
                self.registered = false;
                self.candidate = None;
                LocalVerified
            }
            (Stopping, T::CleanupConfirmed) => {
                self.cleanup_pending = false;
                self.clear_active();
                Idle
            }
            (Error, T::CleanupConfirmed) => {
                self.cleanup_pending = false;
                self.clear_active();
                Error
            }
            (phase, T::Fail) if !matches!(phase, Idle | Stopping | Error) => {
                self.clear_active();
                Error
            }
            _ => return false,
        };
        self.phase = next;
        true
    }

    pub fn acknowledge_change(&mut self) {
        self.changed = false;
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            generation: self.generation,
            phase: self.phase,
            local_verified: self.local_verified,
            registered: self.registered,
            endpoint: if self.phase == Phase::Connected {
                self.current.as_ref().map(Endpoint::url)
            } else {
                None
            },
            tool_count: self.tool_count,
            changed: self.changed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ready(m: &mut Machine, g: u64, e: Endpoint) {
        for event in [
            Transition::PreflightPassed,
            Transition::LocalVerified,
            Transition::TunnelStarted,
            Transition::Registered(e),
            Transition::VerifyPublic,
        ] {
            assert!(m.apply(g, event));
        }
    }
    #[test]
    fn guarded_generation_cleanup_and_reconnect() {
        let mut m = Machine::default();
        let g = m.connect().unwrap();
        let e = Endpoint::quick("mock-a.trycloudflare.com").unwrap();
        assert!(m.connect().is_none());
        assert!(!m.apply(
            g,
            Transition::PublicVerified {
                endpoint: e.clone(),
                tool_count: 1
            }
        ));
        ready(&mut m, g, e.clone());
        assert!(m.snapshot().endpoint.is_none());
        assert!(m.apply(
            g,
            Transition::PublicVerified {
                endpoint: e.clone(),
                tool_count: 1
            }
        ));
        assert!(m.snapshot().endpoint.is_some());
        assert!(m.apply(g, Transition::PublicDegraded));
        assert!(m.snapshot().endpoint.is_none());
        assert!(m.apply(g, Transition::VerifyPublic));
        assert!(m.apply(
            g,
            Transition::PublicVerified {
                endpoint: e.clone(),
                tool_count: 1
            }
        ));
        assert!(!m.snapshot().changed);
        assert!(m.apply(g, Transition::TunnelLost));
        let e2 = Endpoint::quick("mock-b.trycloudflare.com").unwrap();
        assert!(m.apply(g, Transition::TunnelStarted));
        assert!(m.apply(g, Transition::Registered(e2.clone())));
        assert!(m.apply(g, Transition::VerifyPublic));
        assert!(!m.apply(
            g,
            Transition::PublicVerified {
                endpoint: e,
                tool_count: 1
            }
        ));
        assert!(m.apply(
            g,
            Transition::PublicVerified {
                endpoint: e2,
                tool_count: 1
            }
        ));
        assert!(m.snapshot().changed);
        m.stop();
        assert!(m.snapshot().endpoint.is_none());
        assert!(m.connect().is_none());
        assert!(m.apply(g, Transition::CleanupConfirmed));
        let newer = m.connect().unwrap();
        assert!(newer > g);
        assert!(!m.apply(g, Transition::Fail));
    }
    #[test]
    fn stop_in_each_startup_phase_rejects_late_success() {
        for steps in 0..=5 {
            let mut m = Machine::default();
            let g = m.connect().unwrap();
            let e = Endpoint::quick("fixture.trycloudflare.com").unwrap();
            for event in [
                Transition::PreflightPassed,
                Transition::LocalVerified,
                Transition::TunnelStarted,
                Transition::Registered(e.clone()),
                Transition::VerifyPublic,
            ]
            .into_iter()
            .take(steps)
            {
                assert!(m.apply(g, event));
            }
            assert_eq!(m.stop(), Some(g));
            assert!(!m.apply(
                g,
                Transition::PublicVerified {
                    endpoint: e.clone(),
                    tool_count: 1
                }
            ));
            assert!(m.apply(g, Transition::CleanupConfirmed));
        }
    }
}
