#![cfg(windows)]

use bridge_core::{
    credentials::Secret,
    diagnostics::Diagnostics,
    gateway::{Gateway, open_studio_window},
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::sync::watch;

#[tokio::test]
#[ignore = "Opens a user-owned Studio start page. Run only with explicit approval."]
async fn windows() {
    let (_tx, rx) = watch::channel(false);
    let secret = Secret::generate().unwrap();
    let key = secret.reveal();
    let mut gateway = Gateway::connect_with_secret(secret, rx, &mut Diagnostics::default())
        .await
        .unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let url = gateway.endpoint().url();
    let request = || {
        client
            .post(&url)
            .bearer_auth(&key)
            .header("accept", "application/json, text/event-stream")
    };
    let r=request().json(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}})).send().await.unwrap();
    let session = r.headers()["mcp-session-id"].clone();
    let call = || request().header("mcp-session-id", session.clone());
    assert_eq!(
        call()
            .json(&json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
            .send()
            .await
            .unwrap()
            .status(),
        202
    );
    let mut detected = false;
    for step in 0..=5 {
        let result:Value=call().json(&json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"list_roblox_studios","arguments":{}}})).send().await.unwrap().json().await.unwrap();
        let data = result["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or_default();
        let parsed = serde_json::from_str::<Value>(data).unwrap_or_default();
        let count = parsed["studios"]
            .as_array()
            .or_else(|| parsed.as_array())
            .map(Vec::len);
        println!("step {step} studio count {count:?}");
        if step == 0 {
            assert_eq!(count, Some(1));
            open_studio_window().unwrap();
        } else if count == Some(2) {
            detected = true;
            break;
        }
        tokio::time::sleep(Duration::from_secs(4)).await;
    }
    gateway.stop().await.unwrap();
    assert!(detected);
}
