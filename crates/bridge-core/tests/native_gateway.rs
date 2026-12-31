#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
mod windows {
    use bridge_core::{diagnostics::Diagnostics, gateway::Gateway, provenance::VerifiedExecutable};
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    use std::{
        io::{BufRead, Write},
        time::Duration,
    };
    use tokio::sync::watch;

    fn mock_backend() {
        assert!(std::env::vars_os().all(|(name, _)| {
            ["SystemRoot", "LOCALAPPDATA", "TEMP", "TMP"]
                .iter()
                .any(|key| name.eq_ignore_ascii_case(key))
        }));
        let mut stdout = std::io::stdout().lock();
        for line in std::io::stdin().lock().lines() {
            let msg: Value = serde_json::from_str(&line.unwrap()).unwrap();
            if msg["method"] == "tools/call"
                && msg["params"]["name"] == "blocked_fixture"
                && msg["params"]["arguments"] == json!({"value":9})
            {
                return;
            }
            if msg["method"] == "tools/call"
                && msg["params"]["name"] == "blocked_fixture"
                && msg["params"]["arguments"] == json!({"value":8})
            {
                writeln!(stdout,"{}",json!({"jsonrpc":"2.0","id":msg["id"],"error":{"code":-32000,"message":"fixture rejection"}})).unwrap();
                continue;
            }
            let result = match msg["method"].as_str().unwrap() {
                "initialize" => {
                    json!({"serverInfo":{"name":"RobloxStudio"},"protocolVersion":"2024-11-05"})
                }
                "notifications/initialized" => continue,
                "tools/list" => {
                    json!({"tools":[{"name":"list_roblox_studios","inputSchema":{"type":"object"}},{"name":"blocked_fixture","inputSchema":{}},{"name":"screen_capture","inputSchema":{}}]})
                }
                "tools/call"
                    if msg["params"]["name"] == "list_roblox_studios"
                        && msg["params"]["arguments"] == json!({}) =>
                {
                    json!({"content":[{"type":"text","text":"fixture"}]})
                }
                "tools/call"
                    if msg["params"]["name"] == "blocked_fixture"
                        && msg["params"]["arguments"] == json!({"value":7}) =>
                {
                    json!({"content":[{"type":"text","text":"full fixture"}]})
                }
                "tools/call" if msg["params"]["name"] == "screen_capture" => {
                    json!({"content":[{"type":"image","mimeType":"image/png","data":"A".repeat(1024*1024)}]})
                }
                _ => panic!("unexpected method"),
            };
            writeln!(
                stdout,
                "{}",
                json!({"jsonrpc":"2.0","id":msg["id"],"result":result})
            )
            .unwrap();
        }
    }

    fn fixture() -> VerifiedExecutable {
        let path = std::env::current_exe().unwrap();
        let digest = Sha256::digest(std::fs::read(&path).unwrap()).into();
        VerifiedExecutable::verify(&path, digest).unwrap()
    }

    pub fn run() {
        let mode = std::env::args().nth(1);
        if mode.as_deref() == Some("--stalled-stdio") {
            std::thread::sleep(Duration::from_secs(20));
            return;
        }
        if mode.as_deref() == Some("--mock-stdio") {
            return mock_backend();
        }
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        if mode.as_deref() == Some("--cloudflared-check") {
            let cache = std::path::PathBuf::from(std::env::var_os("RMB_CACHE_DIR").unwrap());
            let (_tx, rx) = watch::channel(false);
            let file = runtime
                .block_on(bridge_core::cloudflared::ensure(&cache, rx.clone()))
                .unwrap();
            drop(file);
            let _file = runtime
                .block_on(bridge_core::cloudflared::ensure(&cache, rx))
                .unwrap();
            println!(
                "PASS cloudflared {} download and cache verification",
                bridge_core::cloudflared::VERSION
            );
            return;
        }
        if matches!(
            mode.as_deref(),
            Some("--public-fixture" | "--public-studio" | "--public-soak-fixture")
        ) {
            runtime.block_on(public_check(
                mode.as_deref() == Some("--public-studio"),
                mode.as_deref() == Some("--public-soak-fixture"),
            ));
            return;
        }
        if mode.as_deref() == Some("--soak-fixture") {
            runtime.block_on(soak_fixture());
            return;
        }
        if mode.as_deref() == Some("--studio-full-discovery") {
            runtime.block_on(async {
                let (_tx,rx)=watch::channel(false);
                let mut gateway=Gateway::connect_with_access(bridge_core::credentials::Secret::generate().unwrap(),rx,&mut Diagnostics::default(),true).await.unwrap();
                let count=gateway.discovered_count();
                gateway.stop().await.unwrap();
                println!("PASS live Studio full discovery: {count} tools, only list_roblox_studios invoked");
            });
        } else if mode.as_deref() == Some("--studio-read-only") {
            runtime.block_on(studio_read_only());
        } else {
            runtime.block_on(native_gateway_discovery_and_cleanup());
            runtime.block_on(full_access_fixture());
            runtime.block_on(cancel_stalled_backend());
        }
    }

    async fn soak_fixture() {
        let (_tx, rx) = watch::channel(false);
        let mut gateway = Gateway::start(
            fixture(),
            &["--mock-stdio".into()],
            rx,
            &mut Diagnostics::default(),
        )
        .await
        .unwrap();
        let start = std::time::Instant::now();
        let mut checks = 0;
        while start.elapsed() < Duration::from_secs(300) {
            assert!(gateway.is_running());
            assert!(gateway.verify_studio_presence().await.unwrap());
            checks += 1;
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        gateway.stop().await.unwrap();
        assert!(!gateway.is_running());
        println!(
            "PASS local fixture soak: {checks} authenticated verification cycles, {} seconds, cleanup verified",
            start.elapsed().as_secs()
        );
    }

    async fn full_access_fixture() {
        let (_tx, rx) = watch::channel(false);
        let secret = bridge_core::credentials::Secret::generate().unwrap();
        let key = secret.reveal();
        let mut gateway = Gateway::start_with_access(
            fixture(),
            &["--mock-stdio".into()],
            rx,
            &mut Diagnostics::default(),
            secret,
            true,
        )
        .await
        .unwrap();
        let url = gateway.endpoint().url();
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let request = || {
            client
                .post(&url)
                .bearer_auth(&key)
                .header("accept", "application/json, text/event-stream")
        };
        let response=request().json(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}})).send().await.unwrap();
        assert_eq!(response.status(), 200);
        let session = response.headers()["mcp-session-id"].clone();
        drop(response);
        let call = || {
            request()
                .header("mcp-session-id", session.clone())
                .header("mcp-protocol-version", "2025-11-25")
        };
        assert_eq!(
            call()
                .json(&json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
                .send()
                .await
                .unwrap()
                .status(),
            202
        );
        let result: Value = call()
            .json(&json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(result["result"]["tools"].as_array().unwrap().len(), 3);
        let screenshot:Value=call().json(&json!({"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"screen_capture"}})).send().await.unwrap().json().await.unwrap();
        assert_eq!(
            screenshot["result"]["content"][0]["data"]
                .as_str()
                .unwrap()
                .len(),
            1024 * 1024
        );
        assert!(gateway.verify_studio_presence().await.unwrap());
        println!("PASS synthetic 1 MiB capture and subsequent Studio check");
        let result:Value=call().json(&json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"blocked_fixture","arguments":{"value":7}}})).send().await.unwrap().json().await.unwrap();
        assert_eq!(result["result"]["content"][0]["text"], "full fixture");
        let rejected:Value=call().json(&json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"blocked_fixture","arguments":{"value":8}}})).send().await.unwrap().json().await.unwrap();
        assert_eq!(rejected["error"]["code"], -32000);
        assert!(gateway.verify_studio_presence().await.unwrap());
        println!("PASS backend tool rejection preserves connection");
        let result: Value = call()
            .json(
                &json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"unknown"}}),
            )
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(result["error"]["code"], -32601);
        let _=call().json(&json!({"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"blocked_fixture","arguments":{"value":9}}})).send().await;
        tokio::time::timeout(Duration::from_secs(3), gateway.wait_for_failure())
            .await
            .unwrap();
        assert!(!gateway.is_running());
        println!("PASS backend exit detected by liveness monitor");
        gateway.stop().await.unwrap();
        println!(
            "PASS full access fixture discovery, argument forwarding and unknown tool rejection"
        );
    }

    async fn native_gateway_discovery_and_cleanup() {
        let (_tx, rx) = watch::channel(false);
        let args = ["--mock-stdio"].map(Into::into);
        let token = bridge_core::credentials::Secret::generate().unwrap();
        for _ in 0..2 {
            let mut gateway = Gateway::start_with_secret(
                fixture(),
                &args,
                rx.clone(),
                &mut Diagnostics::default(),
                bridge_core::credentials::Secret::manual(token.reveal().to_owned()).unwrap(),
            )
            .await
            .unwrap();
            assert!(gateway.is_running());
            assert_eq!(gateway.discovered_count(), 3);
            assert!(gateway.verify_studio_presence().await.unwrap());
            let url = gateway.endpoint().url();
            gateway.stop().await.unwrap();
            assert!(!gateway.is_running());
            assert!(
                reqwest::Client::builder()
                    .no_proxy()
                    .timeout(Duration::from_secs(1))
                    .build()
                    .unwrap()
                    .get(url)
                    .send()
                    .await
                    .is_err()
            );
        }
        println!("PASS reconnect, native gateway discovery, environment isolation and cleanup");
    }

    async fn cancel_stalled_backend() {
        use bridge_core::diagnostics::Code;
        let (tx, rx) = watch::channel(false);
        let args = ["--stalled-stdio"].map(Into::into);
        let mut diagnostics = Diagnostics::default();
        let startup = Gateway::start(fixture(), &args, rx, &mut diagnostics);
        let cancel = async {
            tokio::time::sleep(Duration::from_millis(250)).await;
            tx.send(true).unwrap();
        };
        let (result, ()) = tokio::join!(startup, cancel);
        assert_eq!(result.err(), Some(Code::Cancelled));
        println!("PASS cancellation during stdio initialization");
    }

    async fn public_check(studio: bool, soak: bool) {
        let (_tx, rx) = watch::channel(false);
        let mut diagnostics = Diagnostics::default();
        let token = bridge_core::credentials::Secret::generate().unwrap();
        let mut gateway = if studio {
            Gateway::connect(rx.clone(), &mut diagnostics)
                .await
                .unwrap()
        } else {
            Gateway::start_with_secret(
                fixture(),
                &["--mock-stdio".into()],
                rx.clone(),
                &mut diagnostics,
                bridge_core::credentials::Secret::manual(token.reveal()).unwrap(),
            )
            .await
            .unwrap()
        };
        let cache = std::path::PathBuf::from(std::env::var_os("RMB_CACHE_DIR").unwrap());
        let result = gateway.open_public(&cache, rx, &mut diagnostics).await;
        let ready = gateway.public_endpoint().is_some();
        if ready && !studio {
            println!("Gateway startup stages {:?}", diagnostics.export());
            assert!(
                tokio::time::timeout(Duration::from_millis(50), gateway.wait_for_public_client())
                    .await
                    .is_err()
            );
            let endpoint = gateway.public_endpoint().unwrap();
            // The independent client uses the normal OS cache; the gateway may
            // have already connected using a fresh resolver answer.
            let verifier = bridge_core::mcp::Verifier::new().unwrap();
            let deadline = std::time::Instant::now() + Duration::from_secs(120);
            loop {
                match verifier
                    .verify(endpoint, &token, Duration::from_secs(12), &mut diagnostics)
                    .await
                {
                    Ok(_) => break,
                    Err(error)
                        if error.code == bridge_core::diagnostics::Code::Connect
                            && std::time::Instant::now() < deadline =>
                    {
                        tokio::time::sleep(Duration::from_secs(5)).await
                    }
                    Err(error) => panic!("Independent client failed: {:?}", error),
                }
            }
            tokio::time::timeout(Duration::from_secs(2), gateway.wait_for_public_client())
                .await
                .unwrap();
            println!("PASS external authenticated client detected through Quick Tunnel");
        }
        if ready && soak {
            let start = std::time::Instant::now();
            let mut checks = 0;
            while start.elapsed() < Duration::from_secs(16 * 60) {
                gateway.check_public(&mut diagnostics).await.unwrap();
                checks += 1;
                if checks % 4 == 0 {
                    println!(
                        "Public health passed {checks} checks, elapsed {} s",
                        start.elapsed().as_secs()
                    );
                }
                tokio::time::sleep(Duration::from_secs(15)).await;
            }
            println!(
                "PASS public fixture soak: {checks} checks over {} seconds",
                start.elapsed().as_secs()
            );
        }
        let cleanup = gateway.stop().await;
        println!("Stages {:?}", diagnostics.export());
        assert!(gateway.public_endpoint().is_none());
        cleanup.unwrap();
        result.unwrap();
        assert!(ready);
        println!("PASS authenticated public discovery and cleanup");
    }

    async fn studio_read_only() {
        let (_tx, rx) = watch::channel(false);
        let mut diagnostics = Diagnostics::default();
        let session = Gateway::connect(rx, &mut diagnostics).await;
        println!("Stages {:?}", diagnostics.export());
        let mut gateway = session.unwrap();
        println!(
            "Discovered {} backend tools, one permitted",
            gateway.discovered_count()
        );
        let result = gateway.verify_studio_presence().await;
        gateway.stop().await.unwrap();
        assert!(result.unwrap());
        println!("PASS read-only Studio discovery and cleanup");
    }
}

#[cfg(windows)]
fn main() {
    windows::run();
}
