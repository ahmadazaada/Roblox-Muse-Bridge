#![cfg(feature = "network")]
use bridge_core::{
    credentials::Secret,
    diagnostics::{Code, Diagnostics, Stage},
    endpoint::Endpoint,
    mcp::Verifier,
};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
use zeroize::Zeroizing;

const TOKEN: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
#[derive(Clone, Copy)]
enum Mode {
    Valid,
    Bypass,
    Redirect,
    Stall,
    BadId,
    Huge,
    WrongIdentity,
}

async fn fixture(
    mode: Mode,
) -> (
    Endpoint,
    tokio::task::JoinHandle<()>,
    Arc<Mutex<Vec<String>>>,
) {
    let socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = Endpoint::local(socket.local_addr().unwrap().port()).unwrap();
    let methods = Arc::new(Mutex::new(Vec::new()));
    let observed = methods.clone();
    let job = tokio::spawn(async move {
        loop {
            let (mut conn, _) = socket.accept().await.unwrap();
            let observed = observed.clone();
            tokio::spawn(async move {
                let mut bytes = Vec::new();
                let (header_len, content_len) = loop {
                    let mut chunk = [0; 4096];
                    let n = conn.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 || bytes.len() > 16_384 {
                        return;
                    }
                    bytes.extend_from_slice(&chunk[..n]);
                    if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&bytes[..end]).to_ascii_lowercase();
                        let len = headers
                            .lines()
                            .find_map(|line| {
                                line.strip_prefix("content-length:")
                                    .and_then(|v| v.trim().parse::<usize>().ok())
                            })
                            .unwrap_or(0);
                        break (end + 4, len);
                    }
                };
                while bytes.len() < header_len + content_len {
                    let mut chunk = [0; 4096];
                    let n = conn.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    bytes.extend_from_slice(&chunk[..n]);
                }
                let headers = String::from_utf8_lossy(&bytes[..header_len]).to_ascii_lowercase();
                let authed = headers
                    .lines()
                    .any(|l| l == format!("authorization: bearer {TOKEN}"));
                let body: Value =
                    serde_json::from_slice(&bytes[header_len..header_len + content_len])
                        .unwrap_or(Value::Null);
                let method = body
                    .get("method")
                    .and_then(Value::as_str)
                    .unwrap_or("delete");
                let (status, extra, data) = if matches!(mode, Mode::Stall) {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    return;
                } else if !authed {
                    match mode {
                        Mode::Bypass => ("200 OK", "", String::new()),
                        Mode::Redirect => (
                            "302 Found",
                            "Location: https://example.invalid/\r\n",
                            String::new(),
                        ),
                        _ => ("401 Unauthorized", "", String::new()),
                    }
                } else {
                    observed.lock().unwrap().push(method.to_owned());
                    match method {
                        "initialize" => {
                            let id = if matches!(mode, Mode::BadId) {
                                json!("bad")
                            } else {
                                body["id"].clone()
                            };
                            let name = if matches!(mode, Mode::WrongIdentity) {
                                "Other"
                            } else {
                                "RobloxStudio"
                            };
                            let rpc = json!({"jsonrpc":"2.0","id":id,"result":{"serverInfo":{"name":name},"protocolVersion":"2025-03-26"}});
                            let content = if matches!(mode, Mode::Huge) {
                                " ".repeat(270_000)
                            } else {
                                rpc.to_string()
                            };
                            (
                                "200 OK",
                                "Content-Type: application/json\r\nMcp-Session-Id: fixture-session\r\n",
                                content,
                            )
                        }
                        "notifications/initialized" | "tools/list" | "delete"
                            if !headers.contains("mcp-session-id: fixture-session")
                                || !headers.contains("mcp-protocol-version: 2025-03-26") =>
                        {
                            ("400 Bad Request", "", String::new())
                        }
                        "notifications/initialized" => ("202 Accepted", "", String::new()),
                        "tools/list" => {
                            let rpc = json!({"jsonrpc":"2.0","id":body["id"],"result":{"tools":[{"name":"list_roblox_studios","inputSchema":{"type":"object"}}]}});
                            (
                                "200 OK",
                                "Content-Type: text/event-stream\r\n",
                                format!("data: {rpc}\r\n\r\n"),
                            )
                        }
                        "delete" => ("204 No Content", "", String::new()),
                        _ => ("400 Bad Request", "", String::new()),
                    }
                };
                let response = format!(
                    "HTTP/1.1 {status}\r\n{extra}Connection: close\r\nContent-Length: {}\r\n\r\n{data}",
                    data.len()
                );
                let _ = conn.write_all(response.as_bytes()).await;
            });
        }
    });
    (endpoint, job, methods)
}

async fn run(
    mode: Mode,
    budget: Duration,
) -> (
    Result<bridge_core::mcp::Verification, bridge_core::mcp::Failure>,
    Vec<bridge_core::diagnostics::Event>,
    Vec<String>,
) {
    let (endpoint, job, observed) = fixture(mode).await;
    let mut diagnostics = Diagnostics::default();
    let secret = Secret::from_hex(Zeroizing::new(TOKEN.into())).unwrap();
    let result = Verifier::new()
        .unwrap()
        .verify(&endpoint, &secret, budget, &mut diagnostics)
        .await;
    job.abort();
    let methods = observed.lock().unwrap().clone();
    (result, diagnostics.export(), methods)
}

#[tokio::test]
async fn auth_session_and_read_only_discovery() {
    let (result, events, methods) = run(Mode::Valid, Duration::from_secs(5)).await;
    assert_eq!(result.unwrap().tool_count, 1);
    assert_eq!(
        methods,
        [
            "initialize",
            "notifications/initialized",
            "tools/list",
            "delete"
        ]
    );
    assert!(events.iter().all(|e| e.code == Code::Ok));
}
#[tokio::test]
async fn rejects_bypass_redirect_and_stalls() {
    for (mode, code) in [
        (Mode::Bypass, Code::AuthBypass),
        (Mode::Redirect, Code::Redirect),
        (Mode::Stall, Code::Timeout),
    ] {
        let (result, events, methods) = run(mode, Duration::from_millis(250)).await;
        let failure = result.unwrap_err();
        assert_eq!((failure.stage, failure.code), (Stage::MissingAuth, code));
        assert!(methods.is_empty());
        assert_eq!(events.len(), 1);
    }
}
#[tokio::test]
async fn rejects_bad_rpc_oversize_wrong_identity() {
    for (mode, code) in [
        (Mode::BadId, Code::InvalidRpc),
        (Mode::Huge, Code::Oversized),
        (Mode::WrongIdentity, Code::IdentityMismatch),
    ] {
        let (result, _, methods) = run(mode, Duration::from_secs(5)).await;
        assert_eq!(result.unwrap_err().code, code);
        assert_eq!(methods, ["initialize"]);
    }
}

#[tokio::test]
async fn ownership_loss_prevents_valid_bearer_request() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let (endpoint, job, observed) = fixture(Mode::Valid).await;
    let checked = AtomicUsize::new(0);
    let guard = || {
        // Two snapshots for each negative auth request. Fail before valid initialize.
        if checked.fetch_add(1, Ordering::SeqCst) >= 4 {
            Err(Code::ListenerConflict)
        } else {
            Ok(())
        }
    };
    let mut d = Diagnostics::default();
    let token = Secret::from_hex(Zeroizing::new(TOKEN.into())).unwrap();
    let error = Verifier::new()
        .unwrap()
        .verify_local_guarded(&endpoint, &token, Duration::from_secs(3), &mut d, &guard)
        .await
        .unwrap_err();
    assert_eq!(error.stage, Stage::Initialize);
    assert_eq!(error.code, Code::ListenerConflict);
    assert!(observed.lock().unwrap().is_empty());
    job.abort();
}

#[tokio::test]
async fn local_supervisor_succeeds_without_publishing_endpoint() {
    use bridge_core::{
        listener::Ownership,
        state::Phase,
        supervisor::{LocalOwner, LocalSupervisor},
    };
    use tokio::sync::watch;
    struct FixtureOwner {
        stopped: bool,
    }
    impl LocalOwner for FixtureOwner {
        fn listener(&self, _: u16) -> Result<Ownership, Code> {
            Ok(Ownership::ExactRoot)
        }
        fn begin_stop(&mut self) -> Result<(), Code> {
            self.stopped = true;
            Ok(())
        }
        fn stopped(&self) -> Result<bool, Code> {
            Ok(self.stopped)
        }
    }
    let (endpoint, job, observed) = fixture(Mode::Valid).await;
    let Endpoint::Local(port) = endpoint else {
        panic!("local fixture only")
    };
    let mut sup = LocalSupervisor::new();
    let g = sup.attach(FixtureOwner { stopped: false }).ok().unwrap();
    let (_tx, rx) = watch::channel(false);
    let mut d = Diagnostics::default();
    let token = Secret::from_hex(Zeroizing::new(TOKEN.into())).unwrap();
    let result = sup
        .verify_fixture(g, port.get(), &token, Duration::from_secs(3), rx, &mut d)
        .await
        .unwrap();
    assert_eq!(result.tool_count, 1);
    assert_eq!(sup.snapshot().phase, Phase::LocalVerified);
    assert!(sup.snapshot().endpoint.is_none());
    assert_eq!(observed.lock().unwrap().len(), 4);
    sup.stop(Duration::from_millis(50), &mut d).await.unwrap();
    assert_eq!(sup.snapshot().phase, Phase::Idle);
    job.abort();
}

#[tokio::test]
async fn guarded_verifier_refuses_public_endpoint_without_network() {
    let endpoint = Endpoint::quick("fixture-only.trycloudflare.com").unwrap();
    let mut d = Diagnostics::default();
    let token = Secret::generate().unwrap();
    let error = Verifier::new()
        .unwrap()
        .verify_local_guarded(&endpoint, &token, Duration::from_secs(1), &mut d, &|| {
            panic!("guard not called")
        })
        .await
        .unwrap_err();
    assert_eq!(error.stage, Stage::ListenerOwnership);
    assert_eq!(error.code, Code::ListenerConflict);
    assert!(d.export().is_empty());
}

#[tokio::test]
async fn supervisor_timeout_preserves_http_stage() {
    use bridge_core::{
        listener::Ownership,
        supervisor::{LocalOwner, LocalSupervisor},
    };
    struct FixtureOwner(bool);
    impl LocalOwner for FixtureOwner {
        fn listener(&self, _: u16) -> Result<Ownership, Code> {
            Ok(Ownership::ExactRoot)
        }
        fn begin_stop(&mut self) -> Result<(), Code> {
            self.0 = true;
            Ok(())
        }
        fn stopped(&self) -> Result<bool, Code> {
            Ok(self.0)
        }
    }
    let (endpoint, job, _) = fixture(Mode::Stall).await;
    let Endpoint::Local(port) = endpoint else {
        panic!("local fixture only")
    };
    let mut sup = LocalSupervisor::new();
    let g = sup.attach(FixtureOwner(false)).ok().unwrap();
    let (_tx, rx) = tokio::sync::watch::channel(false);
    let token = Secret::generate().unwrap();
    let mut d = Diagnostics::default();
    let error = sup
        .verify_fixture(
            g,
            port.get(),
            &token,
            Duration::from_millis(250),
            rx,
            &mut d,
        )
        .await
        .unwrap_err();
    assert_eq!(error.primary.stage, Stage::MissingAuth);
    assert_eq!(error.primary.code, Code::Timeout);
    assert_eq!(error.cleanup, None);
    job.abort();
}
