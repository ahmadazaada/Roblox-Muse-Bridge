use super::*;
pub(super) mod capture;
mod clipboard;
mod tunnel;
use crate::diagnostics::Stage;
use crate::{
    diagnostics::Diagnostics,
    endpoint::Endpoint,
    mcp::Verifier,
    process::OwnedJob,
    provenance::{VerifiedExecutable, parse_digest},
};
use std::time::Instant;
use std::{ffi::OsString, io::BufReader, path::PathBuf};
use tokio::{sync::watch, task::JoinHandle};

// Pin the Authenticode-verified StudioMCP build tested on Windows. Updates
// require a new identity review before the executable may be launched.
const STUDIO_DIGEST: &str = "d96be2a6a43bc24e6d779f8f227e9e718c5ef70363189c7ef9e91410068fe1ba";

fn studio_executable() -> Result<VerifiedExecutable, Code> {
    let root = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(Code::ProcessQuery)?)
        .join("Roblox")
        .join("Versions");
    let digest = parse_digest(STUDIO_DIGEST).map_err(|_| Code::ProcessQuery)?;
    let dirs = std::fs::read_dir(root).map_err(|_| Code::ProcessQuery)?;
    let mut verified = None;
    for entry in dirs.take(128) {
        let file = entry
            .map_err(|_| Code::ProcessQuery)?
            .path()
            .join("StudioMCP.exe");
        if let Ok(exe) = VerifiedExecutable::verify(&file, digest) {
            if verified.is_some() {
                return Err(Code::ProcessQuery);
            }
            verified = Some(exe);
        }
    }
    verified.ok_or(Code::ProcessQuery)
}

/// Explicit desktop action only. The new Studio window belongs to the user.
pub fn open_studio_window() -> Result<(), Code> {
    let mcp = studio_executable()?;
    let path = mcp.path().with_file_name("RobloxStudioBeta.exe");
    let digest = parse_digest("a3eb6e3d9e2db8c3136f3abb32df383667e0e24c433f9ec2839e24c1ab56e0e9")
        .map_err(|_| Code::ProcessQuery)?;
    let studio = VerifiedExecutable::verify(&path, digest).map_err(|_| Code::ProcessQuery)?;
    let mut command = std::process::Command::new(studio.path());
    command
        .env_clear()
        .current_dir(path.parent().ok_or(Code::ProcessQuery)?);
    for key in [
        "SystemRoot",
        "LOCALAPPDATA",
        "APPDATA",
        "USERPROFILE",
        "TEMP",
        "TMP",
    ] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    command.spawn().map_err(|_| Code::ProcessQuery)?;
    Ok(())
}

pub struct Gateway {
    clipboard: Mutex<Option<clipboard::Lease>>,
    tunnel: Option<tunnel::Tunnel>,
    job: OwnedJob,
    worker: JoinHandle<()>,
    server: Option<JoinHandle<()>>,
    endpoint: Endpoint,
    service: Option<Arc<Service>>,
}

impl Gateway {
    pub async fn connect(
        cancel: watch::Receiver<bool>,
        diagnostics: &mut Diagnostics,
    ) -> Result<Self, Code> {
        Self::connect_with_secret(
            Secret::generate().map_err(|_| Code::Network)?,
            cancel,
            diagnostics,
        )
        .await
    }
    pub async fn connect_with_secret(
        secret: Secret,
        cancel: watch::Receiver<bool>,
        diagnostics: &mut Diagnostics,
    ) -> Result<Self, Code> {
        Self::connect_with_access(secret, cancel, diagnostics, false).await
    }

    pub async fn connect_with_access(
        secret: Secret,
        cancel: watch::Receiver<bool>,
        diagnostics: &mut Diagnostics,
        full_access: bool,
    ) -> Result<Self, Code> {
        Self::connect_with_capture(secret, cancel, diagnostics, full_access, false).await
    }

    pub async fn connect_with_capture(
        secret: Secret,
        mut cancel: watch::Receiver<bool>,
        diagnostics: &mut Diagnostics,
        full_access: bool,
        auto_restore: bool,
    ) -> Result<Self, Code> {
        let executable = tokio::select! {
            biased;
            _=cancel.changed()=>return Err(Code::Cancelled),
            result=tokio::time::timeout(Duration::from_secs(5),tokio::task::spawn_blocking(studio_executable))=>
                result.map_err(|_|Code::Timeout)?.map_err(|_|Code::ProcessQuery)??,
        };
        Self::start_inner(
            executable,
            &[],
            cancel,
            diagnostics,
            secret,
            full_access,
            auto_restore,
        )
        .await
    }

    // Explicit proof is required even for synthetic backends. No user-provided
    // paths or arguments are accepted by the desktop command.
    pub async fn start(
        executable: VerifiedExecutable,
        args: &[OsString],
        cancel: watch::Receiver<bool>,
        diagnostics: &mut Diagnostics,
    ) -> Result<Self, Code> {
        Self::start_with_secret(
            executable,
            args,
            cancel,
            diagnostics,
            Secret::generate().map_err(|_| Code::Network)?,
        )
        .await
    }
    pub async fn start_with_secret(
        executable: VerifiedExecutable,
        args: &[OsString],
        cancel: watch::Receiver<bool>,
        diagnostics: &mut Diagnostics,
        secret: Secret,
    ) -> Result<Self, Code> {
        Self::start_with_access(executable, args, cancel, diagnostics, secret, false).await
    }

    pub async fn start_with_access(
        executable: VerifiedExecutable,
        args: &[OsString],
        cancel: watch::Receiver<bool>,
        diagnostics: &mut Diagnostics,
        secret: Secret,
        full_access: bool,
    ) -> Result<Self, Code> {
        Self::start_inner(
            executable,
            args,
            cancel,
            diagnostics,
            secret,
            full_access,
            false,
        )
        .await
    }

    async fn start_inner(
        executable: VerifiedExecutable,
        args: &[OsString],
        mut cancel: watch::Receiver<bool>,
        diagnostics: &mut Diagnostics,
        secret: Secret,
        full_access: bool,
        auto_restore: bool,
    ) -> Result<Self, Code> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|_| Code::ListenerConflict)?;
        let address = listener.local_addr().map_err(|_| Code::ListenerConflict)?;
        let endpoint = Endpoint::local(address.port()).ok_or(Code::ListenerConflict)?;

        if *cancel.borrow() {
            return Err(Code::Cancelled);
        }
        let capture = (auto_restore && full_access).then(|| capture::Policy {
            studio: executable.path().with_file_name("RobloxStudioBeta.exe"),
            cancel: cancel.clone(),
        });
        let (job, input, output) =
            OwnedJob::spawn_stdio(executable, args).map_err(|_| Code::ProcessQuery)?;
        let (ready, discovered) = oneshot::channel();
        let (calls, requests) = mpsc::channel(1);
        let worker = tokio::task::spawn_blocking(move || {
            backend(input, BufReader::new(output), ready, requests, capture)
        });
        let mut gateway = Self {
            clipboard: Mutex::default(),
            tunnel: None,
            job,
            worker,
            server: None,
            endpoint,
            service: None,
        };
        let setup = async {
            let discovery = discovered.await.map_err(|_| Code::ProcessExited)??;
            let service = Arc::new(Service {
                host: address.to_string(),
                secret,
                discovery,
                calls,
                call_slot: Arc::new(Semaphore::new(1)),
                full_access,
                public_ready: AtomicBool::new(false),
                public_client: watch::channel(None).0,
                public_http_status: watch::channel(None).0,
                sessions: Mutex::default(),
            });
            gateway.server = Some(tokio::spawn(serve(listener, service.clone())));
            gateway.service = Some(service.clone());
            let verifier = Verifier::new()?;
            verifier
                .verify_gateway_count(
                    &gateway.endpoint,
                    &service.secret,
                    Duration::from_secs(8),
                    diagnostics,
                    service.allowed_count(),
                    true,
                )
                .await
                .map_err(|e| e.code)?;
            if !gateway.is_running() {
                return Err(Code::ProcessExited);
            }
            Ok(())
        };
        let result = tokio::select! {
            biased;
            _=cancel.changed()=>Err(Code::Cancelled),
            result=tokio::time::timeout(Duration::from_secs(15),setup)=>result.unwrap_or(Err(Code::Timeout)),
        };
        if let Err(code) = result {
            gateway.stop().await?;
            return Err(code);
        }
        Ok(gateway)
    }

    pub async fn verify_studio_presence(&self) -> Result<bool, Code> {
        let service = self.service.as_ref().ok_or(Code::ProcessExited)?;
        Verifier::new()?
            .verify_gateway_count(
                &self.endpoint,
                &service.secret,
                REQUEST_TIMEOUT,
                &mut Diagnostics::default(),
                service.allowed_count(),
                true,
            )
            .await
            .map_err(|e| e.code)?;
        Ok(true)
    }

    pub fn public_endpoint(&self) -> Option<&Endpoint> {
        self.tunnel
            .as_ref()
            .filter(|t| t.running() && self.is_running())?
            .endpoint
            .as_ref()
    }

    pub async fn open_public(
        &mut self,
        cache: &std::path::Path,
        cancel: watch::Receiver<bool>,
        diagnostics: &mut Diagnostics,
    ) -> Result<(), Code> {
        self.open_public_with_progress(cache, cancel, diagnostics, |_| {})
            .await
    }

    pub async fn open_public_with_progress(
        &mut self,
        cache: &std::path::Path,
        mut cancel: watch::Receiver<bool>,
        diagnostics: &mut Diagnostics,
        progress: impl Fn(Stage) + Send + Sync,
    ) -> Result<(), Code> {
        if self.tunnel.is_some() || !self.is_running() {
            return Err(Code::ListenerConflict);
        }
        let service = self.service.as_ref().ok_or(Code::ProcessExited)?.clone();
        progress(Stage::Dependency);
        let mut tunnel =
            tunnel::Tunnel::launch(cache, &service.host, cancel.clone(), diagnostics).await?;
        let result = tokio::select! {
            biased;
            _=cancel.changed()=>Err(Code::Cancelled),
            result=async{
                let start=Instant::now();
                progress(Stage::Registration);
                let registered=tunnel.register().await;
                diagnostics.since(Stage::Registration,registered.as_ref().err().copied().unwrap_or(Code::Ok),start);
                let endpoint=registered?;
                progress(Stage::PublicVerification);
                let start=Instant::now();
                let check=tokio::time::timeout(Duration::from_secs(105),async{
                    let backoff=[1,1,2,3,5,7,9,12,15,20,20];
                    for attempt in 0..=backoff.len(){
                        if !tunnel.running() || !self.is_running(){return Err(Code::TunnelLost);}
                        let result=async{
                            let addresses=tunnel::resolve_public(&endpoint,diagnostics).await?;
                            let verifier=Verifier::for_public(&endpoint,&addresses)?;
                            verifier.verify_gateway_count(&endpoint,&service.secret,Duration::from_secs(12),diagnostics,service.allowed_count(),true).await.map_err(|failure|failure.code)?;
                            Ok(())
                        }.await;
                        match result{
                            Ok(())=>return Ok(()),
                            Err(code) if attempt<backoff.len() && tunnel::retryable(code)=>{
                                let delay=Duration::from_secs(backoff[attempt]);
                                progress(Stage::Retry);
                                diagnostics.record(Stage::Retry,code,delay);
                                tokio::time::sleep(delay).await;
                            },
                            Err(code)=>return Err(code),
                        }
                    }
                    Err(Code::PublicUnavailable)
                }).await.unwrap_or(Err(Code::Timeout));
                diagnostics.since(Stage::PublicVerification,check.as_ref().err().copied().unwrap_or(Code::Ok),start);
                check?;
                if !tunnel.running() || !self.is_running(){return Err(Code::TunnelLost);}
                Ok(endpoint)
            }=>result,
        };
        match result {
            Ok(endpoint) => {
                tunnel.endpoint = Some(endpoint);
                self.tunnel = Some(tunnel);
                service.public_ready.store(true, Ordering::Release);
                Ok(())
            }
            Err(error) => {
                let start = Instant::now();
                let stopped = tunnel.stop().await;
                diagnostics.since(Stage::Cleanup, stopped.err().unwrap_or(Code::Ok), start);
                stopped?;
                Err(error)
            }
        }
    }

    pub fn discovered_count(&self) -> usize {
        self.service
            .as_ref()
            .map_or(0, |s| s.discovery.discovered_count)
    }

    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    pub fn is_running(&self) -> bool {
        self.job.root_running() == Ok(true)
            && !self.worker.is_finished()
            && self.server.as_ref().is_some_and(|s| !s.is_finished())
    }

    pub fn copy_token(&self, window: isize) -> Result<(), Code> {
        let service = self
            .service
            .as_ref()
            .filter(|_| {
                self.is_running() && (self.tunnel.is_none() || self.public_endpoint().is_some())
            })
            .ok_or(Code::ProcessExited)?;
        *self.clipboard.lock().map_err(|_| Code::Clipboard)? =
            Some(clipboard::copy(window, service.secret.expose())?);
        Ok(())
    }

    pub fn copy_endpoint(&self, window: isize) -> Result<(), Code> {
        let endpoint = if self.tunnel.is_some() {
            self.public_endpoint()
        } else {
            self.is_running().then_some(&self.endpoint)
        }
        .ok_or(Code::ProcessExited)?;
        *self.clipboard.lock().map_err(|_| Code::Clipboard)? =
            Some(clipboard::copy(window, &endpoint.url())?);
        Ok(())
    }

    pub async fn check_public(&self, diagnostics: &mut Diagnostics) -> Result<(), Code> {
        let endpoint = self.public_endpoint().ok_or(Code::TunnelLost)?;
        let service = self.service.as_ref().ok_or(Code::ProcessExited)?;
        let started = Instant::now();
        let result = tokio::time::timeout(Duration::from_secs(12), async {
            let addresses = tunnel::resolve_public(endpoint, diagnostics).await?;
            Verifier::for_public(endpoint, &addresses)?
                .check_gateway_health(endpoint, &service.secret)
                .await
        })
        .await
        .unwrap_or(Err(Code::Timeout));
        diagnostics.since(
            Stage::PublicVerification,
            result.as_ref().err().copied().unwrap_or(Code::Ok),
            started,
        );
        result
    }

    pub fn public_http_status(&self) -> watch::Receiver<Option<u16>> {
        self.service
            .as_ref()
            .expect("gateway connected")
            .public_http_status
            .subscribe()
    }

    pub fn client_activity(&self) -> watch::Receiver<Option<Instant>> {
        self.service
            .as_ref()
            .expect("gateway connected")
            .public_client
            .subscribe()
    }

    pub async fn wait_for_public_client(&self) {
        if let Some(service) = &self.service {
            let mut seen = service.public_client.subscribe();
            while seen.borrow_and_update().is_none() {
                if seen.changed().await.is_err() {
                    return;
                }
            }
        }
    }

    pub async fn wait_for_failure(&self) {
        let liveness = async {
            let mut interval = tokio::time::interval(Duration::from_secs(1));
            loop {
                interval.tick().await;
                if !self.is_running() || self.tunnel.as_ref().is_some_and(|t| !t.running()) {
                    return;
                }
            }
        };
        // Keep a separate process handle for the wait. It does not keep the
        // job alive when the controller drops its last job handle.
        let Ok(root) = self.job.root_handle() else {
            return;
        };
        let exited = tokio::task::spawn_blocking(move || {
            use std::os::windows::io::AsRawHandle;
            use windows_sys::Win32::System::Threading::{INFINITE, WaitForSingleObject};
            // SAFETY: the cloned process handle remains owned until the wait ends.
            unsafe { WaitForSingleObject(root.as_raw_handle(), INFINITE) };
        });
        tokio::select! {
            _=liveness=>{},
            _=async {if let Some(tunnel)=&self.tunnel {tunnel.lost().await;}} ,if self.tunnel.is_some()=>{},
            _=exited=>{},
            _=async {
                if let Some(service)=&self.service{service.calls.closed().await;}
            }=>{},
        }
    }

    pub async fn stop(&mut self) -> Result<(), Code> {
        if let Ok(lease) = self.clipboard.get_mut() {
            lease.take();
        }
        let tunnel_result = if let Some(tunnel) = self.tunnel.as_mut() {
            tunnel.stop().await
        } else {
            Ok(())
        };
        self.service.take();
        if let Some(server) = self.server.take() {
            server.abort();
            let _ = server.await;
        }
        self.job
            .request_termination()
            .map_err(|_| Code::CleanupFailed)?;
        tokio::time::timeout(Duration::from_secs(5), async {
            while !self
                .job
                .cleanup_confirmed()
                .map_err(|_| Code::CleanupFailed)?
                || !self.worker.is_finished()
            {
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            Ok(())
        })
        .await
        .map_err(|_| Code::CleanupFailed)??;
        tunnel_result?;
        self.tunnel.take();
        Ok(())
    }
}

impl Drop for Gateway {
    fn drop(&mut self) {
        if let Some(server) = &self.server {
            server.abort();
        }
    }
}
