//! Explicit operator diagnostic, not a bridge launch. Reads a single bounded JSON
//! document from stdin; no credentials in argv or output. Never executes tools.
use bridge_core::{
    credentials::Secret, diagnostics::Diagnostics, endpoint::Endpoint, mcp::Verifier,
};
use serde::Deserialize;
use serde_json::json;
use std::{
    io::{self, Read},
    time::Duration,
};
use zeroize::Zeroizing;

#[derive(Deserialize)]
struct Input {
    endpoint: String,
    token: String,
}

fn endpoint(value: &str) -> Option<Endpoint> {
    if let Some(host) = value
        .strip_prefix("https://")
        .and_then(|s| s.strip_suffix("/mcp"))
    {
        return Endpoint::quick(host);
    }
    let port = value
        .strip_prefix("http://127.0.0.1:")?
        .strip_suffix("/mcp")?
        .parse()
        .ok()?;
    Endpoint::local(port)
}

#[tokio::main]
async fn main() {
    let mut buffer = Zeroizing::new(String::new());
    if io::stdin().take(8193).read_to_string(&mut buffer).is_err() || buffer.len() > 8192 {
        eprintln!("Invalid diagnostic input.");
        std::process::exit(2);
    }
    let Ok(input) = serde_json::from_str::<Input>(&buffer) else {
        eprintln!("Invalid diagnostic input.");
        std::process::exit(2);
    };
    drop(buffer);
    let (Some(endpoint), Ok(token)) = (
        endpoint(&input.endpoint),
        Secret::from_hex(Zeroizing::new(input.token)),
    ) else {
        eprintln!("Invalid diagnostic endpoint or token format.");
        std::process::exit(2);
    };
    let Ok(verifier) = Verifier::new() else {
        eprintln!("Probe initialization failed.");
        std::process::exit(2);
    };
    let mut d = Diagnostics::default();
    let result = verifier
        .verify(&endpoint, &token, Duration::from_secs(35), &mut d)
        .await;
    let report = json!({"verified":result.is_ok(),"discovered_first_page":result.as_ref().ok().map(|r| r.tool_count),"events":d.export()});
    println!("{report}");
    if result.is_err() {
        std::process::exit(1);
    }
}
