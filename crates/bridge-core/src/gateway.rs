#![cfg_attr(not(windows), allow(dead_code))]
//! Authenticated MCP bridge with a connection-scoped tool permission boundary.
use crate::{
    credentials::Secret,
    diagnostics::Code,
    mcp::{SUPPORTED, result_for},
};
use http_body_util::{BodyExt, Full, Limited};
use hyper::{
    Request, Response, StatusCode,
    body::{Bytes, Incoming},
    service::service_fn,
};
use hyper_util::rt::TokioIo;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    convert::Infallible,
    io::{BufRead, Read, Write},
    sync::Arc,
    sync::Mutex,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
    time::Instant,
};
use subtle::ConstantTimeEq;
use tokio::{
    net::TcpListener,
    sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot, watch},
    task::JoinSet,
};
const LIMIT: usize = 256 * 1024;
const CAPTURE_LIMIT: usize = 16 * 1024 * 1024;
const TOOL: &str = "list_roblox_studios";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);
const INITIALIZE_TIMEOUT: Duration = Duration::from_secs(60);
const SESSION_RECLAIM_IDLE: Duration = Duration::from_secs(300);
const MAX_SESSIONS: usize = 128;
type Reply = oneshot::Sender<Result<Value, Code>>;
type Call = (Value, Reply, OwnedSemaphorePermit);
type HttpReply = Response<Full<Bytes>>;

struct Discovery {
    tool: Value,
    tools: Vec<Value>,
    discovered_count: usize,
}

fn exchange(
    input: &mut impl Write,
    output: &mut impl BufRead,
    id: &str,
    method: &str,
    params: Value,
) -> Result<Value, Code> {
    let msg = json!({"jsonrpc":"2.0","method":method,"params":params,"id":id});
    let limit = if method == "tools/call" && msg["params"]["name"] == "screen_capture" {
        CAPTURE_LIMIT
    } else {
        LIMIT
    };
    writeln!(input, "{msg}").map_err(|_| Code::Network)?;
    input.flush().map_err(|_| Code::Network)?;
    for _ in 0..8 {
        let mut line = Vec::new();
        let n = (&mut *output)
            .take((limit + 1) as u64)
            .read_until(b'\n', &mut line)
            .map_err(|_| Code::Network)?;
        if n > limit {
            // Only resume after consuming the complete oversized frame.
            if method == "tools/call" && !line.ends_with(b"\n") {
                let mut tail = (&mut *output).take(CAPTURE_LIMIT as u64);

                loop {
                    let available = tail.fill_buf().map_err(|_| Code::Network)?;
                    if available.is_empty() {
                        return Err(Code::Malformed);
                    }
                    let end = available.iter().position(|byte| *byte == b'\n');
                    let count = end.map_or(available.len(), |i| i + 1);
                    tail.consume(count);
                    if end.is_some() {
                        break;
                    }
                }
            }
            return Err(Code::Oversized);
        }
        if !line.ends_with(b"\n") {
            return Err(Code::Malformed);
        }
        let value: Value = serde_json::from_slice(&line).map_err(|_| Code::Malformed)?;
        if value.get("id").is_none()
            && value["method"]
                .as_str()
                .is_some_and(|m| m.starts_with("notifications/"))
        {
            continue;
        }
        if method == "tools/call"
            && value["jsonrpc"] == "2.0"
            && value["id"] == id
            && value.get("result").is_none()
            && value["error"]["code"].is_i64()
            && value["error"]["message"].is_string()
        {
            if let Some(text) = tool_error(
                &msg["params"]["name"],
                value["error"]["message"].as_str().unwrap_or_default(),
            ) {
                return Ok(json!({"isError":true,"content":[{"type":"text","text":text}]}));
            }
            return Err(Code::ToolError);
        }
        return result_for(value, id);
    }
    Err(Code::InvalidRpc)
}

fn discover(input: &mut impl Write, output: &mut impl BufRead) -> Result<Discovery, Code> {
    let result = exchange(
        input,
        output,
        "init",
        "initialize",
        json!({
            "protocolVersion":"2024-11-05","capabilities":{},
            "clientInfo":{"name":"Roblox Muse Bridge","version":env!("CARGO_PKG_VERSION")}
        }),
    )?;
    if result["serverInfo"]["name"] != "RobloxStudio" {
        return Err(Code::IdentityMismatch);
    }
    result["protocolVersion"]
        .as_str()
        .filter(|p| SUPPORTED.contains(p))
        .ok_or(Code::UnsupportedProtocol)?;
    writeln!(
        input,
        r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#
    )
    .map_err(|_| Code::Network)?;
    let list = exchange(input, output, "tools", "tools/list", json!({}))?;
    let tools = list["tools"].as_array().ok_or(Code::InvalidDiscovery)?;
    if list.get("nextCursor").is_some() || tools.len() > 256 {
        return Err(Code::InvalidDiscovery);
    }
    let mut names = std::collections::HashSet::new();
    if !tools.iter().all(|tool| {
        tool["name"]
            .as_str()
            .is_some_and(|name| !name.is_empty() && names.insert(name))
            && tool["inputSchema"].is_object()
    }) {
        return Err(Code::InvalidDiscovery);
    }
    let mut matches = tools.iter().filter(|t| t["name"] == TOOL);
    let tool = matches
        .next()
        .filter(|t| t["inputSchema"].is_object())
        .ok_or(Code::InvalidDiscovery)?;
    if matches.next().is_some() {
        return Err(Code::InvalidDiscovery);
    }
    Ok(Discovery {
        tool: tool.clone(),
        tools: tools.clone(),
        discovered_count: tools.len(),
    })
}

const PLACE_GUIDANCE: &str = "Use a separate Studio start page. Open a new Studio window from Muse Bridge, call list_roblox_studios and select its new studio_id explicitly. Do not close the existing place.";

fn tool_error(name: &Value, message: &str) -> Option<&'static str> {
    match name.as_str()? {
        "open_place" | "list_place" if message.contains("close_place") => Some(PLACE_GUIDANCE),
        "generate_material" => Some(
            "Studio rejected material generation. Completion is unknown. Inspect the material before retrying.",
        ),
        _ => None,
    }
}

fn backend(
    mut input: impl Write,
    mut output: impl BufRead,
    ready: oneshot::Sender<Result<Discovery, Code>>,
    mut calls: mpsc::Receiver<Call>,
    #[cfg(windows)] capture: Option<windows::capture::Policy>,
) {
    let discovery = discover(&mut input, &mut output);
    let failed = discovery.is_err();
    if ready.send(discovery).is_err() || failed {
        return;
    }
    while let Some((params, reply, _permit)) = calls.blocking_recv() {
        if reply.is_closed() {
            continue;
        }
        let id = uuid::Uuid::new_v4().to_string();
        #[cfg(windows)]
        let restored = if params["name"] == "screen_capture" {
            match capture
                .as_ref()
                .map(|policy| policy.prepare(&reply))
                .transpose()
            {
                Ok(window) => window.flatten(),
                Err(error) => {
                    let _ = reply.send(Err(error));
                    continue;
                }
            }
        } else {
            None
        };
        let result = exchange(&mut input, &mut output, &id, "tools/call", params);
        #[cfg(windows)]
        drop(restored);
        let failed = !matches!(result, Ok(_) | Err(Code::Oversized | Code::ToolError));
        let _ = reply.send(result);
        if failed {
            break;
        }
    }
}

struct Service {
    host: String,
    secret: Secret,
    discovery: Discovery,
    calls: mpsc::Sender<Call>,
    call_slot: Arc<Semaphore>,
    full_access: bool,
    public_ready: AtomicBool,
    public_client: watch::Sender<Option<Instant>>,
    public_http_status: watch::Sender<Option<u16>>,
    sessions: Mutex<HashMap<uuid::Uuid, Session>>,
}

struct Session {
    protocol: String,
    initialized: bool,
    last: Instant,
}

fn response(status: StatusCode, body: Bytes) -> HttpReply {
    let mut response = Response::new(Full::new(body));
    *response.status_mut() = status;
    response.headers_mut().insert(
        "cache-control",
        hyper::header::HeaderValue::from_static("no-store"),
    );
    response
}

fn empty(status: StatusCode) -> HttpReply {
    response(status, Bytes::new())
}

fn json_response(value: Value) -> HttpReply {
    let mut response = response(StatusCode::OK, Bytes::from(value.to_string()));
    response.headers_mut().insert(
        "content-type",
        hyper::header::HeaderValue::from_static("application/json"),
    );
    response
}

impl Service {
    fn observe_client(&self, headers: &hyper::HeaderMap) {
        if self.public_ready.load(Ordering::Acquire) && headers.contains_key("cf-ray") {
            self.public_client.send_replace(Some(Instant::now()));
        }
    }

    fn allowed_count(&self) -> usize {
        if self.full_access {
            self.discovery.tools.len()
        } else {
            1
        }
    }

    fn allowed_call(&self, params: &Value) -> bool {
        let Some(name) = params["name"].as_str() else {
            return false;
        };
        let arguments = params.get("arguments");
        if arguments.is_some_and(|value| !value.is_object()) {
            return false;
        }
        if self.full_access {
            self.discovery.tools.iter().any(|tool| tool["name"] == name)
        } else {
            name == TOOL
                && arguments
                    .is_none_or(|value| value.as_object().is_some_and(|object| object.is_empty()))
        }
    }
    fn session(&self, headers: &hyper::HeaderMap, method: &str) -> Result<(), StatusCode> {
        let id = headers
            .get("mcp-session-id")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| uuid::Uuid::parse_str(v).ok())
            .ok_or(StatusCode::BAD_REQUEST)?;
        if headers.get_all("mcp-session-id").iter().count() != 1 {
            return Err(StatusCode::BAD_REQUEST);
        }
        let mut sessions = self
            .sessions
            .lock()
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        sessions.retain(|_, session| {
            session.initialized || session.last.elapsed() < INITIALIZE_TIMEOUT
        });
        let current = sessions.get_mut(&id).ok_or(StatusCode::NOT_FOUND)?;
        if headers
            .get("mcp-protocol-version")
            .is_some_and(|v| v != current.protocol.as_str())
        {
            return Err(StatusCode::BAD_REQUEST);
        }
        match method {
            "DELETE" => {
                sessions.remove(&id);
            }
            "notifications/initialized" => {
                current.initialized = true;
                current.last = Instant::now();
            }
            _ if !current.initialized => return Err(StatusCode::BAD_REQUEST),
            _ => current.last = Instant::now(),
        }
        Ok(())
    }

    fn initialize(&self, id: &Value, protocol: &str) -> HttpReply {
        let Ok(mut sessions) = self.sessions.lock() else {
            return empty(StatusCode::SERVICE_UNAVAILABLE);
        };
        sessions.retain(|_, session| {
            session.initialized || session.last.elapsed() < INITIALIZE_TIMEOUT
        });
        if sessions.len() >= MAX_SESSIONS {
            // Preserve established idle clients unless a new client needs capacity.
            let oldest = sessions
                .iter()
                .filter(|(_, session)| session.last.elapsed() >= SESSION_RECLAIM_IDLE)
                .min_by_key(|(_, session)| session.last)
                .map(|(id, _)| *id);
            if let Some(id) = oldest {
                sessions.remove(&id);
            } else {
                return empty(StatusCode::SERVICE_UNAVAILABLE);
            }
        }
        let session = uuid::Uuid::new_v4();
        sessions.insert(
            session,
            Session {
                protocol: protocol.to_owned(),
                initialized: false,
                last: Instant::now(),
            },
        );
        let mut response = json_response(json!({"jsonrpc":"2.0","id":id,"result":{
            "protocolVersion":protocol,"capabilities":{"tools":{}},
            "serverInfo":{"name":"RobloxStudio","version":env!("CARGO_PKG_VERSION")}
        }}));
        response
            .headers_mut()
            .insert("mcp-session-id", session.to_string().parse().unwrap());
        response
    }

    async fn handle(&self, request: Request<Incoming>) -> HttpReply {
        let headers = request.headers();
        if headers.contains_key("origin")
            || headers.get_all("host").iter().count() != 1
            || headers.get("host").is_none_or(|h| h != self.host.as_str())
        {
            return empty(StatusCode::FORBIDDEN);
        }
        if request.uri().path_and_query().map(|p| p.as_str()) != Some("/mcp") {
            return empty(StatusCode::NOT_FOUND);
        }
        let token = headers
            .get("authorization")
            .and_then(|v| v.as_bytes().strip_prefix(b"Bearer "));
        if headers.get_all("authorization").iter().count() != 1
            || !token.is_some_and(|t| bool::from(t.ct_eq(self.secret.expose().as_bytes())))
        {
            let mut reply = empty(StatusCode::UNAUTHORIZED);
            reply.headers_mut().insert(
                "www-authenticate",
                hyper::header::HeaderValue::from_static("Bearer realm=\"MuseBridge\""),
            );
            return reply;
        }
        if headers.get_all("mcp-protocol-version").iter().count() > 1 {
            return empty(StatusCode::BAD_REQUEST);
        }
        if request.method() == hyper::Method::DELETE {
            return empty(
                self.session(headers, "DELETE")
                    .err()
                    .unwrap_or(StatusCode::NO_CONTENT),
            );
        }
        if request.method() != hyper::Method::POST {
            return empty(StatusCode::METHOD_NOT_ALLOWED);
        }
        if headers
            .get("content-type")
            .is_none_or(|v| v != "application/json")
            || headers
                .get("accept")
                .and_then(|v| v.to_str().ok())
                .is_none_or(|v| {
                    !["application/json", "text/event-stream"]
                        .iter()
                        .all(|mime| v.split(',').any(|part| part.trim() == *mime))
                })
        {
            return empty(StatusCode::BAD_REQUEST);
        }
        let (parts, body) = request.into_parts();
        let Ok(body) = Limited::new(body, LIMIT).collect().await else {
            return empty(StatusCode::PAYLOAD_TOO_LARGE);
        };
        let Ok(msg) = serde_json::from_slice::<Value>(&body.to_bytes()) else {
            return empty(StatusCode::BAD_REQUEST);
        };
        if msg["jsonrpc"] != "2.0" || msg.get("error").is_some() || msg.get("result").is_some() {
            return empty(StatusCode::BAD_REQUEST);
        }
        let method = msg["method"].as_str();
        let id = &msg["id"];
        if method == Some("initialize") {
            let requested = msg["params"]["protocolVersion"]
                .as_str()
                .unwrap_or_default();
            if parts.headers.contains_key("mcp-session-id")
                || (!id.is_string() && !id.is_i64())
                || !(SUPPORTED.contains(&requested) || requested == "2025-11-25")
                || parts
                    .headers
                    .get("mcp-protocol-version")
                    .is_some_and(|v| v != requested)
            {
                return empty(StatusCode::BAD_REQUEST);
            }
            // The HTTP gateway owns its protocol independently of the Studio stdio backend.
            return self.initialize(id, requested);
        }
        if let Err(status) = self.session(&parts.headers, method.unwrap_or_default()) {
            return empty(status);
        }
        if method == Some("notifications/initialized") && msg.get("id").is_none() {
            self.observe_client(&parts.headers);
            return empty(StatusCode::ACCEPTED);
        }
        if !id.is_string() && !id.is_i64() {
            return empty(StatusCode::BAD_REQUEST);
        }
        let result = match method {
            Some("ping") => json!({}),
            Some("tools/list") if msg["params"].get("cursor").is_none() => {
                if self.full_access {
                    json!({"tools":self.discovery.tools})
                } else {
                    json!({"tools":[self.discovery.tool]})
                }
            }
            Some("tools/call") if self.allowed_call(&msg["params"]) => {
                // Never queue another tool behind an executing request. The worker
                // retains the permit until the backend completes, even if HTTP closes.
                let Ok(permit) = self.call_slot.clone().try_acquire_owned() else {
                    return empty(StatusCode::SERVICE_UNAVAILABLE);
                };
                let (tx, rx) = oneshot::channel();
                let params = json!({"name":msg["params"]["name"],"arguments":msg["params"].get("arguments").cloned().unwrap_or_else(|| json!({}))});
                if self.calls.try_send((params, tx, permit)).is_err() {
                    return empty(StatusCode::SERVICE_UNAVAILABLE);
                }
                match rx.await {
                    Ok(Ok(mut value)) => {
                        if value["isError"] == true {
                            if let Some(content) = value["content"].as_array_mut() {
                                if let Some(text) = content
                                    .iter()
                                    .filter_map(|item| item["text"].as_str())
                                    .find_map(|message| tool_error(&msg["params"]["name"], message))
                                {
                                    *content = vec![json!({"type":"text","text":text})];
                                }
                            }
                        }
                        value
                    }
                    Ok(Err(Code::Oversized)) => return empty(StatusCode::PAYLOAD_TOO_LARGE),
                    Ok(Err(Code::ToolError)) => {
                        return json_response(
                            json!({"jsonrpc":"2.0","id":id,"error":{"code":-32000,"message":"Studio rejected the tool request"}}),
                        );
                    }
                    _ => return empty(StatusCode::BAD_GATEWAY),
                }
            }
            _ => {
                return json_response(
                    json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Method unavailable"}}),
                );
            }
        };
        if result["isError"] != true {
            self.observe_client(&parts.headers);
        }
        json_response(json!({"jsonrpc":"2.0","id":id,"result":result}))
    }
}

async fn serve(listener: TcpListener, service: Arc<Service>) {
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            _=connections.join_next(),if !connections.is_empty()=>{},
            accepted=listener.accept(),if connections.len()<16=>{
                let Ok((socket,_))=accepted else{break};
                let service=service.clone();
                connections.spawn(async move{
                    let handler=service_fn(move |request|{
                        let service=service.clone();
                        async move {
                            let observed = service.public_ready.load(Ordering::Acquire)
                                && request.method() == hyper::Method::POST
                                && request.uri().path() == "/mcp"
                                && request.headers().contains_key("cf-ray")
                                && request.headers().contains_key("cf-connecting-ip");
                            let response = service.handle(request).await;
                            if observed {
                                service.public_http_status.send_replace(Some(response.status().as_u16()));
                            }
                            Ok::<_,Infallible>(response)
                        }
                    });
                    let conn=hyper::server::conn::http1::Builder::new().keep_alive(false).timer(hyper_util::rt::TokioTimer::new()).header_read_timeout(Duration::from_secs(10)).max_buf_size(16384).serve_connection(TokioIo::new(socket),handler);
                    let _=tokio::time::timeout(REQUEST_TIMEOUT,conn).await;
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::Verifier;
    use crate::{diagnostics::Diagnostics, endpoint::Endpoint};

    #[test]
    fn place_conflicts_recommend_a_new_target_without_exposing_details() {
        for name in ["open_place", "list_place"] {
            assert_eq!(
                tool_error(&json!(name), "Call close_place first."),
                Some(PLACE_GUIDANCE)
            );
        }
        assert_eq!(tool_error(&json!("open_place"), "other error"), None);
        assert!(
            tool_error(&json!("generate_material"), "internal")
                .unwrap()
                .contains("unknown")
        );
    }

    #[tokio::test]
    async fn session_limits_expiry_and_busy_tool_admission() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (calls, mut receiver) = mpsc::channel(1);
        let tool = json!({"name":TOOL,"inputSchema":{"type":"object"}});
        let service = Arc::new(Service {
            host: address.to_string(),
            secret: Secret::generate().unwrap(),
            discovery: Discovery {
                tool: tool.clone(),
                tools: vec![tool],
                discovered_count: 1,
            },
            calls,
            call_slot: Arc::new(Semaphore::new(1)),
            full_access: true,
            public_ready: AtomicBool::new(false),
            public_client: watch::channel(None).0,
            public_http_status: watch::channel(None).0,
            sessions: Mutex::default(),
        });
        let server = tokio::spawn(serve(listener, service.clone()));
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(45))
            .build()
            .unwrap();
        let endpoint = Endpoint::local(address.port()).unwrap().url();
        let request = || {
            client
                .post(&endpoint)
                .bearer_auth(service.secret.expose())
                .header("Accept", "application/json, text/event-stream")
        };
        let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}});
        let mut first = None;
        for _ in 0..MAX_SESSIONS {
            let response = request().json(&init).send().await.unwrap();
            assert_eq!(response.status(), 200);
            if first.is_none() {
                first = Some(response.headers()["mcp-session-id"].clone());
            }
        }
        assert_eq!(request().json(&init).send().await.unwrap().status(), 503);
        #[cfg(windows)]
        Verifier::new()
            .unwrap()
            .check_gateway_health(&Endpoint::local(address.port()).unwrap(), &service.secret)
            .await
            .unwrap();
        let first = first.unwrap();
        let call = || {
            request()
                .header("mcp-session-id", first.clone())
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
        let body = json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":TOOL}});
        let held = call().json(&body).send();
        let exercise = async {
            let (_, reply, permit) = receiver.recv().await.unwrap();
            assert_eq!(call().json(&body).send().await.unwrap().status(), 503);
            assert!(receiver.try_recv().is_err());
            // A long-running tool must survive the previous 30-second HTTP limit.
            tokio::time::sleep(Duration::from_secs(31)).await;
            reply.send(Ok(json!({"content":[]}))).unwrap();
            drop(permit);
        };
        let (response, ()) = tokio::join!(held, exercise);
        assert_eq!(response.unwrap().status(), 200);
        let list = json!({"jsonrpc":"2.0","id":3,"method":"tools/list"});
        assert_eq!(
            call()
                .header("cf-ray", "fixture")
                .header("cf-connecting-ip", "192.0.2.1")
                .json(&list)
                .send()
                .await
                .unwrap()
                .status(),
            200
        );
        assert!(service.public_client.borrow().is_none());
        service.public_ready.store(true, Ordering::Release);
        assert_eq!(
            call()
                .header("cf-ray", "fixture")
                .json(&json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
                .send()
                .await
                .unwrap()
                .status(),
            202
        );
        assert!(service.public_client.borrow().is_some());
        service.public_client.send_replace(None);
        assert_eq!(call().json(&list).send().await.unwrap().status(), 200);
        assert!(service.public_client.borrow().is_none());
        assert_eq!(
            call()
                .header("cf-ray", "fixture")
                .header("cf-connecting-ip", "192.0.2.1")
                .json(&list)
                .send()
                .await
                .unwrap()
                .status(),
            200
        );
        assert!(service.public_client.borrow().is_some());
        assert_eq!(*service.public_http_status.borrow(), Some(200));
        // Established sessions survive idle periods; abandoned handshakes expire.
        for session in service.sessions.lock().unwrap().values_mut() {
            session.last = Instant::now() - Duration::from_secs(1801);
        }
        assert_eq!(call().json(&list).send().await.unwrap().status(), 200);
        assert_eq!(request().json(&init).send().await.unwrap().status(), 200);
        assert_eq!(service.sessions.lock().unwrap().len(), 2);
        assert!(receiver.try_recv().is_err());
        server.abort();
    }

    #[tokio::test]
    async fn restricted_http_rejects_cross_origin_and_unapproved_calls() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let endpoint = Endpoint::local(address.port()).unwrap();
        let (calls, mut receiver) = mpsc::channel(1);
        let service = Arc::new(Service {
            host: address.to_string(),
            secret: Secret::generate().unwrap(),
            discovery: Discovery {
                tool: json!({"name":TOOL,"inputSchema":{"type":"object"}}),
                tools: vec![],
                discovered_count: 1,
            },
            calls,
            call_slot: Arc::new(Semaphore::new(1)),
            full_access: false,
            public_ready: AtomicBool::new(false),
            public_client: watch::channel(None).0,
            public_http_status: watch::channel(None).0,
            sessions: Mutex::default(),
        });
        let server = tokio::spawn(serve(listener, service.clone()));
        let mut diagnostics = Diagnostics::default();
        let verification = Verifier::new()
            .unwrap()
            .verify(
                &endpoint,
                &service.secret,
                Duration::from_secs(3),
                &mut diagnostics,
            )
            .await
            .unwrap();
        assert_eq!(verification.tool_count, 1);
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(2))
            .build()
            .unwrap();
        let request = || {
            client
                .post(endpoint.url())
                .bearer_auth(service.secret.expose())
                .header("Accept", "application/json, text/event-stream")
        };
        let message = json!({"jsonrpc":"2.0","id":"test","method":"tools/call","params":{"name":"blocked_fixture","arguments":{}}});
        for (key, value) in [
            ("Origin", "https://example.invalid"),
            ("Host", "example.invalid"),
        ] {
            let response = request()
                .header(key, value)
                .json(&message)
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
        }
        assert!(service.sessions.lock().unwrap().is_empty());
        let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"fixture","version":"1"}}});
        let reply = request()
            .header("mcp-protocol-version", "2025-11-25")
            .json(&init)
            .send()
            .await
            .unwrap();
        let session = reply.headers()["mcp-session-id"].clone();
        assert_eq!(
            reply.json::<Value>().await.unwrap()["result"]["protocolVersion"],
            "2025-11-25"
        );
        assert_eq!(
            request()
                .header("mcp-session-id", session.clone())
                .header("mcp-protocol-version", "2025-06-18")
                .json(&message)
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::BAD_REQUEST
        );
        let call = || {
            request()
                .header("mcp-session-id", session.clone())
                .json(&message)
        };
        assert_eq!(
            call().send().await.unwrap().status(),
            StatusCode::BAD_REQUEST
        );
        let initialized = json!({"jsonrpc":"2.0","method":"notifications/initialized"});
        assert_eq!(
            request()
                .header("mcp-session-id", session.clone())
                .header("mcp-protocol-version", "2025-11-25")
                .json(&initialized)
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::ACCEPTED
        );
        let result: Value = call().send().await.unwrap().json().await.unwrap();
        assert_eq!(result["error"]["code"], -32601);
        let deleted = client
            .delete(endpoint.url())
            .bearer_auth(service.secret.expose())
            .header("mcp-session-id", session.clone())
            .send()
            .await
            .unwrap();
        assert_eq!(deleted.status(), StatusCode::NO_CONTENT);
        assert_eq!(call().send().await.unwrap().status(), StatusCode::NOT_FOUND);
        let response = request()
            .header("content-type", "application/json")
            .body(vec![b' '; LIMIT + 1])
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
        assert!(receiver.try_recv().is_err());
        server.abort();
    }

    #[tokio::test]
    async fn rotated_credential_rejects_previous_bearer() {
        let old = Secret::generate().unwrap();
        let replacement = Secret::generate().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (calls, _receiver) = mpsc::channel(1);
        let service = Arc::new(Service {
            host: address.to_string(),
            secret: replacement,
            calls,
            call_slot: Arc::new(Semaphore::new(1)),
            full_access: false,
            public_ready: AtomicBool::new(false),
            public_client: watch::channel(None).0,
            public_http_status: watch::channel(None).0,
            sessions: Mutex::default(),
            discovery: Discovery {
                tool: json!({"name":TOOL,"inputSchema":{}}),
                tools: vec![],
                discovered_count: 1,
            },
        });
        let server = tokio::spawn(serve(listener, service.clone()));
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(2))
            .build()
            .unwrap();
        let url = Endpoint::local(address.port()).unwrap().url();
        let init = service.initialize(&json!(1), "2025-11-25");
        let session = init.headers()["mcp-session-id"].clone();
        let notify = |token: &Secret| {
            client
                .post(&url)
                .bearer_auth(token.expose())
                .header("accept", "application/json, text/event-stream")
                .header("mcp-session-id", session.clone())
                .header("mcp-protocol-version", "2025-11-25")
                .json(&json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
        };
        assert_eq!(
            notify(&service.secret).send().await.unwrap().status(),
            StatusCode::ACCEPTED
        );
        assert_eq!(
            notify(&old).send().await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        for (secret, status) in [(&old, 401), (&service.secret, 405)] {
            let reply = client
                .get(&url)
                .bearer_auth(secret.expose())
                .send()
                .await
                .unwrap();
            assert_eq!(reply.status().as_u16(), status);
        }
        server.abort();
    }

    #[test]
    fn stdio_rejects_oversized_and_unmatched_responses() {
        let mut request = Vec::new();
        let mut wrong =
            std::io::Cursor::new(b"{\"jsonrpc\":\"2.0\",\"id\":\"other\",\"result\":{}}\n");
        assert_eq!(
            discover(&mut request, &mut wrong).err(),
            Some(Code::InvalidRpc)
        );
        let mut huge = std::io::Cursor::new(vec![b'x'; LIMIT + 1]);
        assert_eq!(
            discover(&mut request, &mut huge).err(),
            Some(Code::Oversized)
        );
    }
}

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{Gateway, open_studio_window};
