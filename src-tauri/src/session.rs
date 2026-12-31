use bridge_core::credentials::{CredentialStore, OsCredentialStore, Secret};
use bridge_core::{
    diagnostics::{Code, Diagnostics},
    gateway::Gateway,
};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::{path::PathBuf, time::Duration};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tokio::sync::{Mutex, mpsc, oneshot, watch};

#[derive(Default)]
pub struct Session {
    active: Mutex<Option<Active>>,
    closing: AtomicBool,
    blocked: AtomicBool,
}

type CopyRequest = (isize, bool, oneshot::Sender<Result<(), Code>>);

struct Active {
    cancel: watch::Sender<bool>,
    copy: mpsc::Sender<CopyRequest>,
    task: tauri::async_runtime::JoinHandle<Result<(), Code>>,
    status: watch::Receiver<ConnectionStatus>,
}

#[derive(Clone, Copy, Serialize)]
pub struct ConnectionStatus {
    running: bool,
    healthy: bool,
    #[serde(skip)]
    last_client: Option<std::time::Instant>,
    client_seen: bool,
    public_http_status: Option<u16>,
    reason: Option<Code>,
}

#[derive(Serialize)]
pub struct Connection {
    endpoint: String,
    discovered: usize,
}

async fn run(
    app: AppHandle,
    public: bool,
    full_access: bool,
    auto_restore: bool,
    secret: Secret,
    mut cancel: watch::Receiver<bool>,
    mut copies: mpsc::Receiver<CopyRequest>,
    ready: oneshot::Sender<Result<Connection, Code>>,
    status: watch::Sender<ConnectionStatus>,
) -> Result<(), Code> {
    let mut diagnostics = Diagnostics::default();
    let mut gateway = match Gateway::connect_with_capture(
        secret,
        cancel.clone(),
        &mut diagnostics,
        full_access,
        auto_restore,
    )
    .await
    {
        Ok(gateway) => gateway,
        Err(code) => {
            let _ = ready.send(Err(code));
            return if code == Code::CleanupFailed {
                Err(code)
            } else {
                Ok(())
            };
        }
    };
    let endpoint = if public {
        let result = async {
            let cache = if let Some(folder) = std::env::var_os("RMB_CACHE_DIR") {
                PathBuf::from(folder)
            } else {
                app.path()
                    .app_cache_dir()
                    .map_err(|_| Code::DependencyFailed)?
            };
            std::fs::create_dir_all(&cache).map_err(|_| Code::DependencyFailed)?;
            gateway
                .open_public_with_progress(&cache, cancel.clone(), &mut diagnostics, |stage| {
                    let _ = app.emit("gateway-progress", stage);
                })
                .await?;
            gateway
                .public_endpoint()
                .map(|endpoint| endpoint.url())
                .ok_or(Code::TunnelLost)
        }
        .await;
        match result {
            Ok(endpoint) => endpoint,
            Err(code) => {
                let cleanup = gateway.stop().await;
                let _ = ready.send(Err(cleanup.err().unwrap_or(code)));
                return cleanup;
            }
        }
    } else {
        gateway.endpoint().url()
    };
    let info = Connection {
        endpoint,
        discovered: gateway.discovered_count(),
    };
    status.send_replace(ConnectionStatus {
        running: true,
        healthy: true,
        last_client: None,
        client_seen: false,
        public_http_status: None,
        reason: None,
    });
    let stopped = if ready.send(Ok(info)).is_ok() {
        let failure = gateway.wait_for_failure();
        let mut client = gateway.client_activity();
        status.send_modify(|s| s.last_client = *client.borrow_and_update());
        let mut public_http = gateway.public_http_status();

        tokio::pin!(failure);
        let mut health = tokio::time::interval(Duration::from_secs(20));
        health.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        health.tick().await;
        let mut transient_failures = 0;
        loop {
            tokio::select! {
                biased;
                _=cancel.changed()=>break None,
                _=&mut failure=>break Some(if public && gateway.is_running(){Code::TunnelLost}else{Code::ProcessExited}),
                _=client.changed(), if public=>{ status.send_modify(|s|s.last_client=*client.borrow_and_update()); },
                _=public_http.changed(), if public=>{
                    let code = *public_http.borrow_and_update();
                    status.send_modify(|s| s.public_http_status = code);
                },
                _=health.tick(), if public=>{
                    let checked=tokio::select!{ biased; _=cancel.changed()=>break None, _=&mut failure=>break Some(Code::TunnelLost), result=gateway.check_public(&mut diagnostics)=>result };
                    match checked {
                        Ok(()) => { transient_failures=0; status.send_modify(|s| { s.healthy=true; s.reason=None; }); let _=app.emit("gateway-health",true); }
                        Err(code) => {
                            if !matches!(code, Code::Timeout | Code::Connect | Code::Network | Code::DnsNotFound | Code::DnsTemporary | Code::Http(429 | 502 | 503 | 504 | 530)) { break Some(code); }
                            transient_failures+=1;
                            status.send_modify(|s| { s.healthy=false; s.reason=Some(code); });
                            let _=app.emit("gateway-health",false);
                            if transient_failures>=9 { break Some(code); }
                        }
                    }
                },
                command=copies.recv()=>{
                    let Some((window,token,reply))=command else{break None};
                    let _=reply.send(if token{gateway.copy_token(window)}else{gateway.copy_endpoint(window)});
                }
            }
        }
    } else {
        None
    };
    status.send_modify(|s| {
        s.running = false;
        s.healthy = false;
        s.reason = stopped;
    });
    let result = gateway.stop().await;
    if result.is_err() {
        status.send_modify(|s| s.reason = Some(Code::CleanupFailed));
    }
    if let Some(reason) = stopped {
        let _ = app.emit(
            "gateway-lost",
            if result.is_ok() {
                reason
            } else {
                Code::CleanupFailed
            },
        );
    }
    result
}

#[tauri::command]
pub async fn open_studio_window() -> Result<(), Code> {
    tokio::time::timeout(
        Duration::from_secs(10),
        tokio::task::spawn_blocking(bridge_core::gateway::open_studio_window),
    )
    .await
    .map_err(|_| Code::Timeout)?
    .map_err(|_| Code::ProcessQuery)?
}

#[tauri::command]
pub async fn connect(
    app: AppHandle,
    session: State<'_, Session>,
    public: bool,
    persistent: bool,
    full_access: bool,
    auto_restore: bool,
) -> Result<Connection, Code> {
    let (ready, rx) = oneshot::channel();
    {
        let mut active = session.active.lock().await;
        if session.blocked.load(Ordering::Acquire) {
            return Err(Code::CleanupFailed);
        }
        if session.closing.load(Ordering::Acquire) {
            return Err(Code::Cancelled);
        }
        if let Some(existing) = active.as_ref() {
            if !existing.task.inner().is_finished() {
                return Err(Code::ListenerConflict);
            }
            let finished = active.take().unwrap();
            finish(&session, finished).await?;
        }
        let secret = if persistent {
            OsCredentialStore
                .load()
                .map_err(|_| Code::ProcessQuery)?
                .ok_or(Code::ProcessQuery)?
        } else {
            Secret::generate().map_err(|_| Code::Network)?
        };
        let (cancel, stop) = watch::channel(false);
        let (copy, copies) = mpsc::channel(1);
        let (status_tx, status) = watch::channel(ConnectionStatus {
            running: false,
            healthy: false,
            last_client: None,
            client_seen: false,
            public_http_status: None,
            reason: None,
        });
        let task = tauri::async_runtime::spawn(run(
            app,
            public,
            full_access,
            auto_restore,
            secret,
            stop,
            copies,
            ready,
            status_tx,
        ));
        *active = Some(Active {
            cancel,
            copy,
            task,
            status,
        });
    }
    rx.await.map_err(|_| Code::ProcessExited)?
}

#[tauri::command]
pub async fn connection_status(session: State<'_, Session>) -> Result<ConnectionStatus, Code> {
    let active = session.active.lock().await;
    let current = active.as_ref().ok_or(Code::ProcessExited)?;
    let mut status = *current.status.borrow();
    if current.task.inner().is_finished() {
        status.running = false;
        status.healthy = false;
        if status.reason.is_none() {
            status.reason = Some(Code::ProcessExited);
        }
    }
    status.client_seen = status
        .last_client
        .is_some_and(|last| last.elapsed() < Duration::from_secs(120));
    Ok(status)
}

#[tauri::command]
pub async fn copy_token(
    window: WebviewWindow,
    session: State<'_, Session>,
    token: bool,
) -> Result<(), Code> {
    let hwnd = window.hwnd().map_err(|_| Code::Clipboard)?.0 as isize;
    let (reply, rx) = oneshot::channel();
    let active = session.active.lock().await;
    let current = active.as_ref().ok_or(Code::ProcessExited)?;
    current
        .copy
        .try_send((hwnd, token, reply))
        .map_err(|_| Code::Clipboard)?;
    drop(active);
    rx.await.map_err(|_| Code::Clipboard)?
}

async fn finish(session: &Session, current: Active) -> Result<(), Code> {
    let result = current.task.await.unwrap_or(Err(Code::CleanupFailed));
    if result.is_err() {
        session.blocked.store(true, Ordering::Release);
    }
    result
}

#[tauri::command]
pub async fn disconnect(session: State<'_, Session>) -> Result<(), Code> {
    let mut active = session.active.lock().await;
    if let Some(current) = active.take() {
        let _ = current.cancel.send(true);
        finish(&session, current).await?;
    }
    Ok(())
}

#[tauri::command]
pub async fn authentication(
    session: State<'_, Session>,
    operation: String,
    value: Option<String>,
    confirmed: bool,
) -> Result<Option<String>, &'static str> {
    let mut active = session.active.lock().await;
    if active
        .as_ref()
        .is_some_and(|a| a.task.inner().is_finished())
    {
        finish(&session, active.take().unwrap())
            .await
            .map_err(|_| "cleanup")?;
    }
    if active.is_some() || session.blocked.load(Ordering::Acquire) {
        return Err("busy");
    }
    let store = OsCredentialStore;
    let old = store.load().map_err(|_| "store")?;
    match operation.as_str() {
        "status" => return Ok(old.map(|_| "saved".into())),
        "show" => return Ok(old.map(|s| s.reveal())),
        "delete" if confirmed && old.is_some() => {
            store.delete().map_err(|_| "store")?;
            return Ok(None);
        }
        _ => {}
    }
    if old.is_some() && !confirmed {
        return Err("confirmation");
    }
    let secret = match operation.as_str() {
        "generate" if old.is_none() => Secret::generate().map_err(|_| "store")?,
        "rotate" if old.is_some() => Secret::generate().map_err(|_| "store")?,
        "edit" => Secret::manual(value.ok_or("invalid")?).map_err(|_| "invalid")?,
        _ => return Err("invalid"),
    };
    if old.is_some_and(|s| s.reveal() == secret.reveal()) {
        return Err("invalid");
    }
    store.save(&secret).map_err(|_| "store")?;
    Ok(Some("saved".into()))
}

pub fn close(window: &tauri::Window, event: &tauri::WindowEvent) {
    let tauri::WindowEvent::CloseRequested { api, .. } = event else {
        return;
    };
    let app = window.app_handle().clone();
    let state = app.state::<Session>();
    api.prevent_close();
    if state.closing.swap(true, Ordering::AcqRel) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let state = app.state::<Session>();
        if disconnect(state).await.is_ok() {
            app.exit(0);
        } else {
            app.state::<Session>()
                .closing
                .store(false, Ordering::Release);
            let _ = app.emit("gateway-lost", Code::CleanupFailed);
        }
    });
}
