use crate::{
    credentials::Secret,
    diagnostics::{Code, Diagnostics, Stage},
    endpoint::Endpoint,
};
use reqwest::{Client, Response, StatusCode, header::HeaderValue};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use uuid::Uuid;

const LIMIT: usize = 256 * 1024;
pub(crate) const SUPPORTED: &[&str] = &["2024-11-05", "2025-03-26", "2025-06-18"];

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Failure {
    pub stage: Stage,
    pub code: Code,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verification {
    pub tool_count: usize,
    pub protocol: String,
}

pub struct Verifier(Client);

struct Transport<'a> {
    native: bool,
    expected_tools: usize,
    check_studio_presence: bool,
    guard: &'a (dyn Fn() -> Result<(), Code> + Sync),
    #[cfg(windows)]
    job: Option<&'a crate::process::OwnedJob>,
}

impl<'a> Transport<'a> {
    fn direct(guard: &'a (dyn Fn() -> Result<(), Code> + Sync)) -> Self {
        Self {
            native: false,
            expected_tools: 1,
            check_studio_presence: true,
            guard,
            #[cfg(windows)]
            job: None,
        }
    }

    async fn send(&self, request: reqwest::RequestBuilder) -> Result<Response, Code> {
        (self.guard)()?;
        #[cfg(windows)]
        let response = match self.job {
            Some(job) => owned_http::send(job, request).await?,
            None => request.send().await.map_err(classify)?,
        };
        #[cfg(not(windows))]
        let response = request.send().await.map_err(classify)?;
        (self.guard)()?;
        if response.status().is_redirection() {
            return Err(Code::Redirect);
        }
        Ok(response)
    }
}

#[cfg(windows)]
mod owned_http {
    use super::*;
    use crate::process::{OwnedJob, ProcessError};
    use hyper_util::rt::TokioIo;

    // Keep the HTTP driver alive through streaming reads. Dropping a response
    // or cancelling a request also closes its single-use connection.
    #[derive(Clone)]
    struct Driver {
        _task: std::sync::Arc<AbortOnDrop>,
    }
    struct AbortOnDrop(tokio::task::JoinHandle<()>);
    impl Drop for AbortOnDrop {
        fn drop(&mut self) {
            self.0.abort();
        }
    }

    pub(super) async fn send(
        job: &OwnedJob,
        builder: reqwest::RequestBuilder,
    ) -> Result<Response, Code> {
        let request = builder.build().map_err(|_| Code::Malformed)?;
        let url = request.url();
        let port = url.port().ok_or(Code::ListenerConflict)?;
        if Endpoint::local(port).is_none_or(|endpoint| endpoint.url() != url.as_str()) {
            return Err(Code::ListenerConflict);
        }
        let mut request: hyper::Request<reqwest::Body> =
            request.try_into().map_err(|_| Code::Malformed)?;
        *request.uri_mut() = hyper::Uri::from_static("/mcp");
        let headers = request.headers_mut();
        headers.insert(
            "host",
            HeaderValue::from_str(&format!("127.0.0.1:{port}")).map_err(|_| Code::Malformed)?,
        );
        headers.insert("connection", HeaderValue::from_static("close"));
        let stream = job.connect_http(port).await.map_err(|error| match error {
            ProcessError::RootExited => Code::ProcessExited,
            ProcessError::SocketOwnershipTimeout => Code::Timeout,
            ProcessError::SocketConnect => Code::Connect,
            ProcessError::ListenerConflict => Code::ListenerConflict,
            _ => Code::ProcessQuery,
        })?;
        let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
            .await
            .map_err(|_| Code::Network)?;
        let driver = Driver {
            _task: std::sync::Arc::new(AbortOnDrop(tokio::spawn(async move {
                let _ = connection.await;
            }))),
        };
        let mut response = sender
            .send_request(request)
            .await
            .map_err(|_| Code::Network)?;
        response.extensions_mut().insert(driver);
        Ok(response.map(reqwest::Body::wrap).into())
    }
}

impl Verifier {
    #[cfg(windows)]
    pub(crate) async fn check_gateway_health(
        &self,
        endpoint: &Endpoint,
        secret: &Secret,
    ) -> Result<(), Code> {
        let transport = Transport::direct(&|| Ok(()));
        let url = endpoint.url();
        let wrong = Secret::generate().map_err(|_| Code::Network)?;
        for (token, expected) in [
            (None, 401),
            (Some(wrong.expose()), 401),
            (Some(secret.expose()), 405),
        ] {
            let mut request = self.0.get(&url);
            if let Some(token) = token {
                request = request.bearer_auth(token);
            }
            let response = transport.send(request).await?;
            let status = response.status().as_u16();
            if status != expected {
                return Err(if status == 405 || (200..300).contains(&status) {
                    Code::AuthBypass
                } else {
                    Code::Http(status)
                });
            }
            if expected == 401
                && response
                    .headers()
                    .get("www-authenticate")
                    .is_none_or(|value| value != "Bearer realm=\"MuseBridge\"")
            {
                return Err(Code::AuthBypass);
            }
        }
        Ok(())
    }
    pub fn new() -> Result<Self, Code> {
        Self::builder().build().map(Self).map_err(|_| Code::Network)
    }

    fn builder() -> reqwest::ClientBuilder {
        Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .connect_timeout(Duration::from_secs(4))
            .timeout(Duration::from_secs(8))
    }

    #[cfg(windows)]
    pub(crate) fn for_public(
        endpoint: &Endpoint,
        addresses: &[std::net::SocketAddr],
    ) -> Result<Self, Code> {
        let host = endpoint.quick_host().ok_or(Code::TunnelFailed)?;
        if addresses.is_empty() {
            return Err(Code::DnsNotFound);
        }
        Self::builder()
            .resolve_to_addrs(host, addresses)
            .build()
            .map(Self)
            .map_err(|_| Code::Network)
    }

    /// Read-only MCP discovery. All stages share a total deadline; dropping this
    /// future cancels the active request. Never returns raw server data/errors.
    pub async fn verify(
        &self,
        endpoint: &Endpoint,
        secret: &Secret,
        budget: Duration,
        diagnostics: &mut Diagnostics,
    ) -> Result<Verification, Failure> {
        self.verify_inner(
            endpoint,
            secret,
            budget,
            diagnostics,
            Transport::direct(&|| Ok(())),
        )
        .await
    }

    #[cfg(windows)]
    pub(crate) async fn verify_gateway_count(
        &self,
        endpoint: &Endpoint,
        secret: &Secret,
        budget: Duration,
        diagnostics: &mut Diagnostics,
        expected_tools: usize,
        check_studio_presence: bool,
    ) -> Result<Verification, Failure> {
        let mut transport = Transport::direct(&|| Ok(()));
        transport.native = true;
        transport.expected_tools = expected_tools;
        transport.check_studio_presence = check_studio_presence;
        self.verify_inner(endpoint, secret, budget, diagnostics, transport)
            .await
    }

    /// Development-only local verification with ownership snapshots around every
    /// request. Snapshot checks are not a socket-identity proof, so this does
    /// not authorize a live public tunnel.
    pub async fn verify_local_guarded(
        &self,
        endpoint: &Endpoint,
        secret: &Secret,
        budget: Duration,
        diagnostics: &mut Diagnostics,
        guard: &(dyn Fn() -> Result<(), Code> + Sync),
    ) -> Result<Verification, Failure> {
        if !matches!(endpoint, Endpoint::Local(_)) {
            return Err(Failure {
                stage: Stage::ListenerOwnership,
                code: Code::ListenerConflict,
            });
        }
        self.verify_inner(
            endpoint,
            secret,
            budget,
            diagnostics,
            Transport::direct(guard),
        )
        .await
    }

    #[cfg(windows)]
    pub(crate) async fn verify_owned(
        &self,
        endpoint: &Endpoint,
        secret: &Secret,
        budget: Duration,
        diagnostics: &mut Diagnostics,
        guard: &(dyn Fn() -> Result<(), Code> + Sync),
        job: &crate::process::OwnedJob,
    ) -> Result<Verification, Failure> {
        self.verify_inner(
            endpoint,
            secret,
            budget,
            diagnostics,
            Transport {
                native: false,
                expected_tools: 1,
                check_studio_presence: true,
                guard,
                job: Some(job),
            },
        )
        .await
    }

    async fn verify_inner(
        &self,
        endpoint: &Endpoint,
        secret: &Secret,
        budget: Duration,
        diagnostics: &mut Diagnostics,
        transport: Transport<'_>,
    ) -> Result<Verification, Failure> {
        let deadline = tokio::time::Instant::now() + budget.min(Duration::from_secs(45));
        let url = endpoint.url();
        let id = Uuid::new_v4().to_string();
        let init = json!({
            "jsonrpc":"2.0","id":id,"method":"initialize",
            "params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"Roblox Muse Bridge","version":env!("CARGO_PKG_VERSION")}}
        });

        let wrong = Secret::generate().map_err(|_| Failure {
            stage: Stage::WrongAuth,
            code: Code::Network,
        })?;
        for (stage, token) in [
            (Stage::MissingAuth, None),
            (Stage::WrongAuth, Some(wrong.expose())),
        ] {
            timed(diagnostics, stage, deadline, async {
                let response = self
                    .post(&url, token, &init, None, None, &transport)
                    .await?;
                match response.status().as_u16() {
                    401 if transport.native
                        && response
                            .headers()
                            .get("www-authenticate")
                            .is_some_and(|value| value == "Bearer realm=\"MuseBridge\"") =>
                    {
                        Ok(())
                    }
                    401 | 403 if !transport.native => Ok(()),
                    200..=299 => Err(Code::AuthBypass),
                    s => Err(Code::Http(s)),
                }
            })
            .await?;
        }
        let (protocol, session) = timed(diagnostics, Stage::Initialize, deadline, async {
            let response = self
                .post(&url, Some(secret.expose()), &init, None, None, &transport)
                .await?;
            let session = response.headers().get("mcp-session-id").cloned();
            if transport.native && session.is_none() {
                return Err(Code::Malformed);
            }
            if session.as_ref().is_some_and(|v| {
                v.is_empty()
                    || v.len() > 1024
                    || !v.as_bytes().iter().all(|b| (0x21..=0x7e).contains(b))
            }) {
                return Err(Code::Malformed);
            }
            let value = rpc_response(response, &id).await?;
            if value.pointer("/serverInfo/name").and_then(Value::as_str) != Some("RobloxStudio") {
                return Err(Code::IdentityMismatch);
            }
            let protocol = value
                .get("protocolVersion")
                .and_then(Value::as_str)
                .ok_or(Code::UnsupportedProtocol)?;
            if !SUPPORTED.contains(&protocol) {
                return Err(Code::UnsupportedProtocol);
            }
            Ok((protocol.to_owned(), session))
        })
        .await?;

        // In the stateful case attempt session cleanup even on discovery failure.
        let result = async {
            let notification = json!({"jsonrpc":"2.0","method":"notifications/initialized"});
            timed(diagnostics, Stage::Initialized, deadline, async {
                let response = self
                    .post(
                        &url,
                        Some(secret.expose()),
                        &notification,
                        Some(&protocol),
                        session.as_ref(),
                        &transport,
                    )
                    .await?;
                if response.status() == StatusCode::ACCEPTED {
                    Ok(())
                } else {
                    Err(Code::Http(response.status().as_u16()))
                }
            })
            .await?;
            let id = Uuid::new_v4().to_string();
            let body = json!({"jsonrpc":"2.0","id":id,"method":"tools/list","params":{}});
            let tool_count = timed(diagnostics, Stage::ToolsList, deadline, async {
                let response = self
                    .post(
                        &url,
                        Some(secret.expose()),
                        &body,
                        Some(&protocol),
                        session.as_ref(),
                        &transport,
                    )
                    .await?;
                let value = rpc_response(response, &id).await?;
                let tools = value
                    .get("tools")
                    .and_then(Value::as_array)
                    .ok_or(Code::InvalidDiscovery)?;
                if !tools.iter().all(|t| {
                    t.get("name")
                        .and_then(Value::as_str)
                        .is_some_and(|n| !n.is_empty())
                        && t.get("inputSchema").is_some_and(Value::is_object)
                }) || !tools
                    .iter()
                    .any(|t| t.get("name").and_then(Value::as_str) == Some("list_roblox_studios"))
                {
                    return Err(Code::InvalidDiscovery);
                }
                Ok(tools.len())
            })
            .await?;
            if transport.native {
                if tool_count!=transport.expected_tools{return Err(Failure{stage:Stage::ToolsList,code:Code::InvalidDiscovery});}
                if transport.check_studio_presence { timed(diagnostics,Stage::StudioPresence,deadline,async{
                    let id=Uuid::new_v4().to_string();
                    let body=json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"list_roblox_studios","arguments":{}}});
                    let response=self.post(&url,Some(secret.expose()),&body,Some(&protocol),session.as_ref(),&transport).await?;
                    let value=rpc_response(response,&id).await?;
                    if value["isError"]==true || value["content"].as_array().is_none_or(|content|content.is_empty()){return Err(Code::InvalidDiscovery);}
                    Ok(())
                }).await?; }
            }
            Ok(Verification {
                tool_count,
                protocol: protocol.clone(),
            })
        }
        .await;

        if let Some(session) = session {
            // DELETE closes only the temporary transport session, never calls a Roblox tool.
            let closed = timed(diagnostics, Stage::SessionClose, deadline, async {
                let request = self
                    .0
                    .delete(&url)
                    .bearer_auth(secret.expose())
                    .header("MCP-Protocol-Version", &protocol)
                    .header("Mcp-Session-Id", session);
                let response = transport.send(request).await?;
                if transport.native && response.status() != StatusCode::NO_CONTENT {
                    return Err(Code::Http(response.status().as_u16()));
                }
                if response.status().is_success()
                    || response.status() == StatusCode::METHOD_NOT_ALLOWED
                {
                    Ok(())
                } else {
                    Err(Code::Http(response.status().as_u16()))
                }
            })
            .await;
            if transport.native && result.is_ok() {
                closed?;
            }
        }
        if result.is_ok() {
            (transport.guard)().map_err(|code| Failure {
                stage: Stage::ListenerOwnership,
                code,
            })?;
        }
        result
    }

    async fn post(
        &self,
        url: &str,
        token: Option<&str>,
        body: &Value,
        protocol: Option<&str>,
        session: Option<&HeaderValue>,
        transport: &Transport<'_>,
    ) -> Result<Response, Code> {
        let mut request = self
            .0
            .post(url)
            .header("Accept", "application/json, text/event-stream")
            .json(body);
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        if let Some(protocol) = protocol {
            request = request.header("MCP-Protocol-Version", protocol);
        }
        if let Some(session) = session {
            request = request.header("Mcp-Session-Id", session);
        }
        transport.send(request).await
    }
}

fn classify(error: reqwest::Error) -> Code {
    if error.is_timeout() {
        Code::Timeout
    } else if error.is_connect() {
        Code::Connect
    } else {
        Code::Network
    }
}

async fn timed<T>(
    diagnostics: &mut Diagnostics,
    stage: Stage,
    deadline: tokio::time::Instant,
    work: impl Future<Output = Result<T, Code>>,
) -> Result<T, Failure> {
    let start = Instant::now();
    let result = tokio::time::timeout_at(deadline, work)
        .await
        .unwrap_or(Err(Code::Timeout));
    diagnostics.since(
        stage,
        result.as_ref().err().copied().unwrap_or(Code::Ok),
        start,
    );
    result.map_err(|code| Failure { stage, code })
}

pub(crate) fn result_for(value: Value, id: &str) -> Result<Value, Code> {
    if value.get("jsonrpc").and_then(Value::as_str) != Some("2.0")
        || value.get("id").and_then(Value::as_str) != Some(id)
        || value.get("error").is_some()
    {
        return Err(Code::InvalidRpc);
    }
    value
        .get("result")
        .filter(|value| value.is_object())
        .cloned()
        .ok_or(Code::InvalidRpc)
}

async fn rpc_response(mut response: Response, id: &str) -> Result<Value, Code> {
    if response.status() != StatusCode::OK {
        return Err(Code::Http(response.status().as_u16()));
    }
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.split(';').next())
        .map(str::trim)
        .ok_or(Code::InvalidContentType)?;
    let sse = match content_type {
        "application/json" => false,
        "text/event-stream" => true,
        _ => return Err(Code::InvalidContentType),
    };
    let mut body = Vec::new();
    let mut stream = SseDecoder::default();
    let mut total = 0usize;
    while let Some(chunk) = response.chunk().await.map_err(classify)? {
        total = total.checked_add(chunk.len()).ok_or(Code::Oversized)?;
        if total > LIMIT {
            return Err(Code::Oversized);
        }
        if sse {
            if let Some(value) = stream.feed(&chunk, id)? {
                return Ok(value);
            }
        } else {
            body.extend_from_slice(&chunk);
        }
    }
    if sse {
        Err(Code::Malformed)
    } else {
        result_for(
            serde_json::from_slice(&body).map_err(|_| Code::Malformed)?,
            id,
        )
    }
}

#[derive(Default)]
struct SseDecoder {
    line: Vec<u8>,
    data: Vec<u8>,
}
impl SseDecoder {
    fn feed(&mut self, bytes: &[u8], id: &str) -> Result<Option<Value>, Code> {
        for &byte in bytes {
            if byte != b'\n' {
                self.line.push(byte);
                if self.line.len() > LIMIT {
                    return Err(Code::Oversized);
                }
                continue;
            }
            let line = self.line.strip_suffix(b"\r").unwrap_or(&self.line);
            if line.is_empty() && !self.data.is_empty() {
                let value: Value =
                    serde_json::from_slice(&self.data).map_err(|_| Code::Malformed)?;
                self.data.clear();
                if value.get("id").and_then(Value::as_str) == Some(id) {
                    return result_for(value, id).map(Some);
                }
            } else if let Some(data) = line.strip_prefix(b"data:") {
                if !self.data.is_empty() {
                    self.data.push(b'\n');
                }
                self.data
                    .extend_from_slice(data.strip_prefix(b" ").unwrap_or(data));
            }
            self.line.clear();
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rpc_identity_and_correlation() {
        let value = json!({"jsonrpc":"2.0","id":"x","result":{"ok":true}});
        assert!(result_for(value.clone(), "x").is_ok());
        assert_eq!(result_for(value, "other"), Err(Code::InvalidRpc));
        assert_eq!(
            result_for(
                json!({"jsonrpc":"2.0","id":"x","error":{},"result":{}}),
                "x"
            ),
            Err(Code::InvalidRpc)
        );
    }
    #[test]
    fn sse_split_crlf_multiple_events() {
        let mut parser = SseDecoder::default();
        let body = "data: {\"jsonrpc\":\"2.0\",\"id\":\"ignore\",\"result\":{}}\r\n\r\ndata: {\"jsonrpc\":\"2.0\",\"id\":\"x\",\r\ndata: \"result\":{\"ok\":true}}\r\n\r\n";
        let mut matched = None;
        for b in body.as_bytes() {
            if let Some(value) = parser.feed(&[*b], "x").unwrap() {
                matched = Some(value);
            }
        }
        assert_eq!(matched, Some(json!({"ok":true})));
    }
}
