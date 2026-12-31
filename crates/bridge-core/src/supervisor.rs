//! Bounded LOCAL-only state supervisor. No public launcher and no renderer
//! command. This milestone verifies disposable local development sessions.
use crate::{
    credentials::Secret,
    diagnostics::{Code, Diagnostics, Stage},
    endpoint::Endpoint,
    listener::Ownership,
    mcp::{Failure, Verification, Verifier},
    state::{Machine, Snapshot, Transition},
};
use std::time::{Duration, Instant};
use tokio::{
    sync::watch,
    time::{Instant as Deadline, sleep},
};

pub trait LocalOwner: Sync {
    #[cfg(windows)]
    fn owned_job(&self) -> Option<&crate::process::OwnedJob> {
        None
    }
    fn listener(&self, port: u16) -> Result<Ownership, Code>;
    /// Request termination only on an owned job. Return quickly.
    fn begin_stop(&mut self) -> Result<(), Code>;
    /// Confirm entire job and root are gone (not just a process ID).
    fn stopped(&self) -> Result<bool, Code>;
}

#[cfg(windows)]
impl LocalOwner for crate::process::OwnedJob {
    fn owned_job(&self) -> Option<&crate::process::OwnedJob> {
        Some(self)
    }
    fn listener(&self, port: u16) -> Result<Ownership, Code> {
        crate::process::OwnedJob::listener(self, port).map_err(|e| match e {
            crate::process::ProcessError::RootExited => Code::ProcessExited,
            _ => Code::ProcessQuery,
        })
    }
    fn begin_stop(&mut self) -> Result<(), Code> {
        self.request_termination().map_err(|_| Code::CleanupFailed)
    }
    fn stopped(&self) -> Result<bool, Code> {
        self.cleanup_confirmed().map_err(|_| Code::CleanupFailed)
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct LocalFailure {
    pub primary: Failure,
    pub cleanup: Option<Code>,
}
#[derive(Default)]
pub struct LocalSupervisor<J> {
    machine: Machine,
    owner: Option<J>,
}
impl<J: LocalOwner> LocalSupervisor<J> {
    pub fn new() -> Self {
        Self {
            machine: Machine::default(),
            owner: None,
        }
    }
    pub fn snapshot(&self) -> Snapshot {
        self.machine.snapshot()
    }

    /// Only a previously created owned child may attach. Returns the second
    /// owner to the caller on conflict; it must not replace an existing job.
    pub fn attach(&mut self, owner: J) -> Result<u64, J> {
        if self.owner.is_some() {
            return Err(owner);
        }
        let Some(generation) = self.machine.connect() else {
            return Err(owner);
        };
        self.owner = Some(owner);
        assert!(self.machine.apply(generation, Transition::PreflightPassed));
        Ok(generation)
    }

    pub async fn verify_fixture(
        &mut self,
        generation: u64,
        port: u16,
        secret: &Secret,
        budget: Duration,
        mut cancel: watch::Receiver<bool>,
        d: &mut Diagnostics,
    ) -> Result<Verification, LocalFailure> {
        let state = self.machine.snapshot();
        // Stale callbacks cannot stop or advance a newer owner.
        if state.generation != generation
            || state.phase != crate::state::Phase::LocalStarting
            || self.owner.is_none()
        {
            return Err(LocalFailure {
                primary: Failure {
                    stage: Stage::ListenerOwnership,
                    code: Code::Cancelled,
                },
                cleanup: None,
            });
        }
        let started = Instant::now();
        let deadline = Deadline::now() + budget.min(Duration::from_secs(45));
        let result = {
            let owner = self.owner.as_ref().unwrap();
            let request = async {
                let endpoint = Endpoint::local(port).ok_or(Failure {
                    stage: Stage::ListenerOwnership,
                    code: Code::ListenerConflict,
                })?;
                tokio::time::timeout_at(deadline, async {
                    loop {
                        match owner.listener(port).map_err(|code| Failure {
                            stage: Stage::ListenerOwnership,
                            code,
                        })? {
                            Ownership::ExactRoot => break,
                            Ownership::Conflict => {
                                return Err(Failure {
                                    stage: Stage::ListenerOwnership,
                                    code: Code::ListenerConflict,
                                });
                            }
                            Ownership::Absent => sleep(Duration::from_millis(100)).await,
                        }
                    }
                    Ok::<(), Failure>(())
                })
                .await
                .unwrap_or(Err(Failure {
                    stage: Stage::ListenerOwnership,
                    code: Code::Timeout,
                }))?;
                d.since(Stage::ListenerOwnership, Code::Ok, started);
                let guard = || match owner.listener(port)? {
                    Ownership::ExactRoot => Ok(()),
                    Ownership::Absent => Err(Code::ListenerAbsent),
                    Ownership::Conflict => Err(Code::ListenerConflict),
                };
                let verifier = Verifier::new().map_err(|code| Failure {
                    stage: Stage::Initialize,
                    code,
                })?;
                let remaining = deadline.saturating_duration_since(Deadline::now());
                #[cfg(windows)]
                if let Some(job) = owner.owned_job() {
                    return verifier
                        .verify_owned(&endpoint, secret, remaining, d, &guard, job)
                        .await;
                }
                verifier
                    .verify_local_guarded(&endpoint, secret, remaining, d, &guard)
                    .await
            };
            tokio::select! {
                biased;
                _=cancelled(&mut cancel)=>Err(Failure{stage:Stage::ListenerOwnership,code:Code::Cancelled}),
                result=request=>result,
            }
        };
        match result {
            Ok(v) => {
                assert!(self.machine.apply(generation, Transition::LocalVerified));
                Ok(v)
            }
            Err(primary) => {
                d.since(primary.stage, primary.code, started);
                if primary.code == Code::Cancelled {
                    self.machine.stop();
                } else {
                    self.machine.apply(generation, Transition::Fail);
                }
                let cleanup = self
                    .cleanup(generation, Duration::from_secs(5), d)
                    .await
                    .err();
                Err(LocalFailure { primary, cleanup })
            }
        }
    }

    /// Cancel is cooperative via watch; do not detach/drop the supervisor task
    /// while it owns a process. Stop requests await bounded accounting cleanup.
    pub async fn stop(&mut self, budget: Duration, d: &mut Diagnostics) -> Result<(), Code> {
        let Some(generation) = self.machine.stop() else {
            return Ok(());
        };
        self.cleanup(generation, budget, d).await
    }

    async fn cleanup(
        &mut self,
        generation: u64,
        budget: Duration,
        d: &mut Diagnostics,
    ) -> Result<(), Code> {
        let start = Instant::now();
        let result = async {
            let Some(owner) = self.owner.as_mut() else {
                return Err(Code::CleanupFailed);
            };
            owner.begin_stop()?;
            let deadline = Deadline::now() + budget.min(Duration::from_secs(10));
            loop {
                if owner.stopped()? {
                    break;
                }
                let remaining = deadline.saturating_duration_since(Deadline::now());
                if remaining.is_zero() {
                    return Err(Code::Timeout);
                }
                sleep(remaining.min(Duration::from_millis(25))).await;
            }
            if !self.machine.apply(generation, Transition::CleanupConfirmed) {
                return Err(Code::CleanupFailed);
            }
            self.owner.take();
            Ok(())
        }
        .await;
        d.since(
            Stage::Cleanup,
            result.as_ref().err().copied().unwrap_or(Code::Ok),
            start,
        );
        result
    }
}

async fn cancelled(rx: &mut watch::Receiver<bool>) {
    loop {
        if *rx.borrow_and_update() {
            return;
        }
        // Sender dropped: fail closed, not an infinite uncancelled task.
        if rx.changed().await.is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Phase;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    struct Fake {
        owner: Ownership,
        stopped: Arc<AtomicBool>,
        cleanup: Arc<AtomicBool>,
    }
    impl LocalOwner for Fake {
        fn listener(&self, _: u16) -> Result<Ownership, Code> {
            Ok(self.owner)
        }
        fn begin_stop(&mut self) -> Result<(), Code> {
            self.stopped.store(true, Ordering::SeqCst);
            Ok(())
        }
        fn stopped(&self) -> Result<bool, Code> {
            Ok(self.cleanup.load(Ordering::SeqCst))
        }
    }
    fn setup(
        owner: Ownership,
        cleanup: bool,
    ) -> (LocalSupervisor<Fake>, Arc<AtomicBool>, Arc<AtomicBool>, u64) {
        let stopped = Arc::new(AtomicBool::new(false));
        let cleanup = Arc::new(AtomicBool::new(cleanup));
        let job = Fake {
            owner,
            stopped: stopped.clone(),
            cleanup: cleanup.clone(),
        };
        let mut sup = LocalSupervisor::new();
        let g = sup.attach(job).ok().unwrap();
        (sup, stopped, cleanup, g)
    }
    #[tokio::test]
    async fn conflict_fails_closed_and_confirms_cleanup() {
        let (mut sup, stopped, _, g) = setup(Ownership::Conflict, true);
        let (_tx, rx) = watch::channel(false);
        let mut d = Diagnostics::default();
        let error = sup
            .verify_fixture(
                g,
                8000,
                &Secret::generate().unwrap(),
                Duration::from_secs(1),
                rx,
                &mut d,
            )
            .await
            .unwrap_err();
        assert_eq!(error.primary.code, Code::ListenerConflict);
        assert_eq!(error.cleanup, None);
        assert!(stopped.load(Ordering::SeqCst));
        assert_eq!(sup.snapshot().phase, Phase::Error);
        assert!(sup.snapshot().endpoint.is_none());
    }
    #[tokio::test]
    async fn cancellation_during_wait_stops_and_rejects_stale_generation() {
        let (mut sup, stopped, _, g) = setup(Ownership::Absent, true);
        let (tx, rx) = watch::channel(false);
        let cancel = tokio::spawn(async move {
            sleep(Duration::from_millis(25)).await;
            tx.send(true).unwrap();
        });
        let mut d = Diagnostics::default();
        let error = sup
            .verify_fixture(
                g,
                8000,
                &Secret::generate().unwrap(),
                Duration::from_secs(2),
                rx,
                &mut d,
            )
            .await
            .unwrap_err();
        cancel.await.unwrap();
        assert_eq!(error.primary.code, Code::Cancelled);
        assert_eq!(sup.snapshot().phase, Phase::Idle);
        assert!(stopped.load(Ordering::SeqCst));
        let new = Fake {
            owner: Ownership::Absent,
            stopped: Arc::new(AtomicBool::new(false)),
            cleanup: Arc::new(AtomicBool::new(true)),
        };
        assert_ne!(sup.attach(new).ok().unwrap(), g);
        let (_tx, rx) = watch::channel(false);
        let error = sup
            .verify_fixture(
                g,
                8000,
                &Secret::generate().unwrap(),
                Duration::from_millis(1),
                rx,
                &mut d,
            )
            .await
            .unwrap_err();
        assert_eq!(error.primary.code, Code::Cancelled);
        assert_eq!(sup.snapshot().phase, Phase::LocalStarting);
        sup.stop(Duration::from_millis(50), &mut d).await.unwrap();
    }
    #[tokio::test]
    async fn timeout_retains_owner_blocks_attach_until_cleanup_verified() {
        let (mut sup, stopped, cleanup, _) = setup(Ownership::Absent, false);
        let mut d = Diagnostics::default();
        assert_eq!(
            sup.stop(Duration::from_millis(5), &mut d).await,
            Err(Code::Timeout)
        );
        assert!(stopped.load(Ordering::SeqCst));
        let other = Fake {
            owner: Ownership::Absent,
            stopped: Arc::new(AtomicBool::new(false)),
            cleanup: Arc::new(AtomicBool::new(true)),
        };
        let other = sup.attach(other).err().unwrap();
        assert_eq!(sup.snapshot().phase, Phase::Stopping);
        cleanup.store(true, Ordering::SeqCst);
        sup.stop(Duration::from_millis(25), &mut d).await.unwrap();
        assert!(sup.attach(other).is_ok());
        sup.stop(Duration::from_millis(25), &mut d).await.unwrap();
    }
}
