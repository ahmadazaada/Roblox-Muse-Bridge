use crate::{
    discussion::{Plan, Workflow},
    engine::{self, Shared},
    hq::{Kind, NewItem},
    store::Result,
};
use http_body_util::{BodyExt, Full, Limited};
use hyper::{
    Request, Response,
    body::{Bytes, Incoming},
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::TokioIo;
use serde_json::{Value, json};
use std::{convert::Infallible, net::Ipv4Addr, time::Duration};
use subtle::ConstantTimeEq;
use tauri::AppHandle;
use tokio::{
    net::TcpListener,
    sync::{oneshot, watch},
    task::JoinSet,
};
use uuid::Uuid;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Engine;
    use std::sync::{Arc, Mutex};

    #[test]
    fn authenticated_local_hub() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let dir=std::env::temp_dir().join(Uuid::new_v4().to_string());
            std::fs::create_dir(&dir).unwrap();
            let state=Arc::new(Mutex::new(Engine::load(dir.join("state.dat")).unwrap()));
            serve(None,state.clone(),true,false).await.unwrap();
            let (url,key)={
                let guard=state.lock().unwrap();
                let hub=guard.hub.as_ref().unwrap();
                (format!("http://127.0.0.1:{}/mcp",hub.port),hub.token.clone())
            };
            let client=reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(4)).build().unwrap();
            let message=|method:&str,params:Value|json!({"jsonrpc":"2.0","id":1,"method":method,"params":params});
            let init=message("initialize",json!({"protocolVersion":PROTOCOL}));
            for token in ["","incorrect"]{
                let req=client.post(&url).json(&init);
                let req=if token.is_empty(){req}else{req.bearer_auth(token)};
                assert_eq!(req.send().await.unwrap().status(),401);
            }
            assert_eq!(client.post(&url).bearer_auth(&key).header("Origin","https://example.org").json(&init).send().await.unwrap().status(),403);
            let rpc=|body:Value| {
                let req=client.post(&url).bearer_auth(&key).json(&body);
                async move {req.send().await.unwrap().json::<Value>().await.unwrap()}
            };
            assert_eq!(rpc(init).await["result"]["protocolVersion"],PROTOCOL);
            let listed=rpc(message("tools/list",json!({}))).await;
            assert_eq!(listed["result"]["tools"].as_array().unwrap().len(),12);
            for (name,args) in [
                ("list_accounts",json!({})),("hq_post_chat",json!({"text":"Uji"})),
                ("hq_read_chat",json!({})),("hq_add_task",json!({"title":"Uji"})),
                ("hq_list_tasks",json!({})),("stock_add",json!({"title":"Uji"})),
                ("stock_list",json!({})),("skills_list",json!({}))
            ] {
                let result=rpc(message("tools/call",json!({"name":name,"arguments":args}))).await;
                assert_eq!(result["result"]["isError"],false,"{name}");
            }
            let denied=rpc(message("tools/call",json!({"name":"ask_account","arguments":{"account":"1","prompt":"Uji"}}))).await;
            assert_eq!(denied["result"]["isError"],true);
            let id=state.lock().unwrap().data.board.items.iter().find(|i|i.kind==Kind::Task).unwrap().id;
            let update=message("tools/call",json!({"name":"hq_update_task","arguments":{"taskId":id,"status":"done"}}));
            assert_eq!(rpc(update.clone()).await["result"]["isError"],false);
            state.lock().unwrap().hub.as_mut().unwrap().write=false;
            assert_eq!(rpc(update).await["result"]["isError"],true);
            rotate(&state).unwrap();
            assert_eq!(client.post(&url).bearer_auth(&key).json(&message("ping",json!({}))).send().await.unwrap().status(),401);
            let replacement=show(&state).unwrap();
            assert_eq!(client.post(&url).bearer_auth(replacement["token"].as_str().unwrap()).json(&message("ping",json!({}))).send().await.unwrap().status(),200);
            stop(&state).await.unwrap();
            assert!(client.post(&url).send().await.is_err());
            std::fs::remove_file(dir.join("state.dat")).unwrap();
            std::fs::remove_dir(dir).unwrap();
        });
    }
}

type Reply = Response<Full<Bytes>>;
const PROTOCOL: &str = "2025-11-25";
const ERR: &str = "MCP Hub tidak tersedia.";

struct Approval {
    id: Uuid,
    slots: Vec<u8>,
    topic: String,
    next: String,
    decision: oneshot::Sender<bool>,
}
pub struct Hub {
    pub activity: Vec<String>,
    port: u16,
    token: String,
    write: bool,
    send: bool,
    stop: watch::Sender<bool>,
    finished: oneshot::Receiver<()>,
    pending: Option<Approval>,
    running: bool,
}

impl Hub {
    pub fn busy(&self) -> bool {
        self.running || self.pending.is_some()
    }
    pub fn info(&self) -> Value {
        json!({"endpoint":format!("http://127.0.0.1:{}/mcp",self.port),"write": self.write,"send":self.send,
             "pending":self.pending.as_ref().map(|p|json!({"id":p.id,"slots":p.slots,"topic":p.topic,"next":p.next})),
             "running":self.running,"activity":self.activity})
    }
}

pub fn rotate(state: &Shared) -> Result<()> {
    let mut e = state.lock().unwrap();
    let hub = e.hub.as_mut().ok_or(ERR)?;
    if hub.busy() {
        return Err("Tunggu permintaan MCP selesai.");
    }
    hub.token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    Ok(())
}
pub fn show(state: &Shared) -> Result<Value> {
    let e = state.lock().unwrap();
    Ok(json!({"token":e.hub.as_ref().ok_or(ERR)?.token}))
}
pub fn decide(state: &Shared, id: Uuid, accept: bool) -> Result<()> {
    let mut e = state.lock().unwrap();
    let hub = e.hub.as_mut().ok_or(ERR)?;
    if hub.pending.as_ref().is_none_or(|p| p.id != id) {
        return Err("Permintaan sudah berakhir.");
    }
    let p = hub.pending.take().unwrap();
    p.decision
        .send(accept)
        .map_err(|_| "Permintaan sudah berakhir.")
}

pub async fn start(app: AppHandle, state: Shared, write: bool, send: bool) -> Result<()> {
    serve(Some(app), state, write, send).await
}

async fn serve(app: Option<AppHandle>, state: Shared, write: bool, send: bool) -> Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .map_err(|_| ERR)?;
    let port = listener.local_addr().map_err(|_| ERR)?.port();
    let token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let (stop, mut quit) = watch::channel(false);
    let (tx, finished) = oneshot::channel();
    {
        let mut e = state.lock().unwrap();
        if e.hub.is_some() {
            return Err("MCP Hub sudah aktif.");
        }
        e.hub = Some(Hub {
            activity: vec![],
            port,
            token,
            write,
            send,
            stop,
            finished,
            pending: None,
            running: false,
        });
    }
    tauri::async_runtime::spawn(async move {
        let mut connections = JoinSet::new();
        loop {
            tokio::select! {
                biased;
                _=quit.changed()=>break,
                _=connections.join_next(),if !connections.is_empty()=>{},
                accepted=listener.accept(),if connections.len()<8=>{
                    let Ok((socket,addr))=accepted else {break};
                    if !addr.ip().is_loopback(){continue;}
                    let state=state.clone();
                    let app=app.clone();
                    connections.spawn(async move{
                        let service=service_fn(move |request|{
                            let state=state.clone();
                            let app=app.clone();
                            async move {Ok::<_,Infallible>(http(request,app,state,port).await)}
                        });
                        let conn=http1::Builder::new().keep_alive(false).max_buf_size(16384)
                            .serve_connection(TokioIo::new(socket),service);
                        let _=tokio::time::timeout(Duration::from_secs(400),conn).await;
                    });
                }
            }
        }
        drop(listener);
        connections.shutdown().await;
        let _ = tx.send(());
    });
    Ok(())
}

pub async fn stop(state: &Shared) -> Result<()> {
    let hub = {
        let mut e = state.lock().unwrap();
        let Some(hub) = e.hub.take() else {
            return Ok(());
        };
        if hub.running {
            if let Some(s) = &e.cancel {
                let _ = s.send(true);
            }
        }
        hub
    };
    let _ = hub.stop.send(true);
    tokio::time::timeout(Duration::from_secs(5), hub.finished)
        .await
        .map_err(|_| "MCP Hub belum berhenti.")?
        .map_err(|_| ERR)
}

fn response(code: u16, value: Value) -> Reply {
    let body = if code == 202 {
        Bytes::new()
    } else {
        Bytes::from(value.to_string())
    };
    let mut r = Response::builder()
        .status(code)
        .header("Cache-Control", "no-store")
        .header("Content-Type", "application/json");
    if code == 401 {
        r = r.header("WWW-Authenticate", "Bearer");
    }
    if code == 405 {
        r = r.header("Allow", "POST");
    }
    r.body(Full::new(body)).unwrap()
}

async fn http(req: Request<Incoming>, app: Option<AppHandle>, state: Shared, port: u16) -> Reply {
    let h = req.headers();
    if h.contains_key("origin")
        || h.get("host").and_then(|v| v.to_str().ok()) != Some(&format!("127.0.0.1:{port}"))
    {
        return response(403, json!({"error":"Forbidden"}));
    }
    if req.uri().path() != "/mcp" || req.uri().query().is_some() {
        return response(404, json!({}));
    }
    let auth = h
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .unwrap_or_default();
    let valid = state.lock().unwrap().hub.as_ref().is_some_and(|hub| {
        hub.port == port && bool::from(hub.token.as_bytes().ct_eq(auth.as_bytes()))
    });
    if !valid {
        return response(401, json!({"error":"Unauthorized"}));
    }
    if req.method() != hyper::Method::POST {
        return response(405, json!({}));
    }
    if !h
        .get("content-type")
        .and_then(|s| s.to_str().ok())
        .is_some_and(|s| s.split(';').next() == Some("application/json"))
    {
        return response(415, json!({}));
    }
    let body = tokio::time::timeout(
        Duration::from_secs(10),
        Limited::new(req.into_body(), 32768).collect(),
    )
    .await;
    let Ok(Ok(bytes)) = body else {
        return response(400, json!({"error":"Invalid body"}));
    };
    let Ok(msg) = serde_json::from_slice::<Value>(&bytes.to_bytes()) else {
        return response(400, error(Value::Null, -32700, "Parse error"));
    };
    if msg["jsonrpc"] != "2.0" || !msg["method"].is_string() {
        return response(400, error(Value::Null, -32600, "Invalid request"));
    }
    let id = msg["id"].clone();
    let method = msg["method"].as_str().unwrap();
    if id.is_null()
        && matches!(
            method,
            "notifications/initialized" | "notifications/cancelled"
        )
    {
        return response(202, Value::Null);
    }
    if !id.is_string() && !id.is_i64() {
        return response(400, error(Value::Null, -32600, "Invalid ID"));
    }
    let params = &msg["params"];
    let result = match method {
        "initialize" => {
            let version = match params["protocolVersion"].as_str() {
                Some("2024-11-05") => "2024-11-05",
                Some("2025-03-26") => "2025-03-26",
                Some("2025-06-18") => "2025-06-18",
                _ => PROTOCOL,
            };
            json!({"protocolVersion":version,"capabilities":{"tools":{"listChanged":false}},"serverInfo":{"name":"ruang-muse","version":env!("CARGO_PKG_VERSION")}})
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools":definitions()}),
        "tools/call" => {
            let r = call(
                &state,
                app.as_ref(),
                port,
                &params["name"],
                &params["arguments"],
            )
            .await;
            if let Some(hub) = state
                .lock()
                .unwrap()
                .hub
                .as_mut()
                .filter(|h| h.port == port)
            {
                let name = params["name"].as_str().unwrap_or_default();
                let label = if definitions().iter().any(|d| d["name"] == name) {
                    name
                } else {
                    "Tool tidak dikenal"
                };
                hub.activity.insert(
                    0,
                    format!(
                        "{} · {} · {}",
                        engine::clock().format("%H:%M:%S"),
                        label,
                        if r.is_ok() { "Berhasil" } else { "Gagal" }
                    ),
                );
                hub.activity.truncate(30);
            }
            let (message, failed) = match r {
                Ok(value) => (value.to_string(), false),
                Err(reason) => (reason.to_string(), true),
            };
            json!({"content":[{"type":"text","text":message}],"isError":failed})
        }
        _ => return response(200, error(id, -32601, "Method not found")),
    };
    response(200, json!({"jsonrpc":"2.0","id":id,"result":result}))
}
fn error(id: Value, code: i32, text: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":text}})
}

fn definitions() -> Vec<Value> {
    let mut tools = Vec::new();
    for (name, description, required, optional) in [
        (
            "list_accounts",
            "Daftar slot dan kesiapan Muse",
            "",
            "platform",
        ),
        (
            "ask_account",
            "Tanya satu akun dengan persetujuan di panel",
            "account prompt",
            "room recordToHq",
        ),
        (
            "relay_between_accounts",
            "Estafet dua akun dengan persetujuan di panel",
            "fromAccount toAccount sourcePrompt targetInstruction",
            "",
        ),
        (
            "hq_read_chat",
            "Pesan terbaru di ruang HQ",
            "",
            "roomId limit",
        ),
        (
            "hq_post_chat",
            "Kirim pesan ke HQ",
            "text",
            "roomId senderName",
        ),
        ("hq_list_rooms", "Daftar ruang HQ", "", ""),
        (
            "hq_update_task",
            "Ubah status tugas HQ",
            "taskId status",
            "",
        ),
        ("hq_list_tasks", "Daftar tugas HQ", "", "roomId"),
        (
            "hq_add_task",
            "Tambahkan tugas",
            "title",
            "assignee priority roomId notes",
        ),
        ("stock_list", "Stok konten", "", "status"),
        (
            "stock_add",
            "Tambah draf atau bahan tinjauan",
            "title",
            "division accountName status notes",
        ),
        (
            "skills_list",
            "Daftar skill atau baca satu skill",
            "",
            "skillName",
        ),
    ] {
        let required: Vec<_> = required.split_whitespace().collect();
        let mut properties = json!({});
        for field in required.iter().copied().chain(optional.split_whitespace()) {
            properties[field] = match field {
                "limit" => json!({"type":"integer","minimum":1,"maximum":30}),
                "recordToHq" => json!({"type":"boolean"}),
                _ => json!({"type":"string","maxLength":4000}),
            };
        }
        tools.push(json!({"name":name,"description":description,"inputSchema":{"type":"object","properties":properties,"required":required,"additionalProperties":false}}));
    }
    tools
}

fn text<'a>(args: &'a Value, key: &str) -> &'a str {
    args[key].as_str().unwrap_or_default()
}
fn account(names: &[String; 5], value: &str) -> Result<u8> {
    let value = value.trim();
    if let Ok(slot) = value.parse::<u8>() {
        if (1..=5).contains(&slot) {
            return Ok(slot);
        }
    }
    let matches: Vec<_> = names
        .iter()
        .enumerate()
        .filter(|(i, n)| {
            !value.is_empty()
                && (n.eq_ignore_ascii_case(value)
                    || value.eq_ignore_ascii_case(&format!("Akun {}", i + 1)))
        })
        .collect();
    if matches.len() != 1 {
        return Err("Gunakan nomor slot 1–5 atau nama akun yang unik.");
    }
    Ok(matches[0].0 as u8 + 1)
}

async fn call(
    state: &Shared,
    app: Option<&AppHandle>,
    port: u16,
    name: &Value,
    args: &Value,
) -> Result<Value> {
    let name = name.as_str().ok_or("Nama tool diperlukan.")?;
    let def = definitions()
        .into_iter()
        .find(|t| t["name"] == name)
        .ok_or("Tool tidak tersedia.")?;
    let schema = &def["inputSchema"];
    let empty = json!({});
    let args = if args.is_null() { &empty } else { args };
    let fields = args.as_object().ok_or("Parameter tidak valid.")?;
    if schema["required"]
        .as_array()
        .unwrap()
        .iter()
        .any(|key| !fields.contains_key(key.as_str().unwrap()))
    {
        return Err("Parameter wajib belum diisi.");
    }
    for (key, value) in fields {
        let kind = schema["properties"][key]["type"].as_str();
        let valid = match kind {
            Some("string") => value.as_str().is_some_and(|s| s.chars().count() <= 4000),
            Some("integer") => value.as_u64().is_some_and(|n| (1..=30).contains(&n)),
            Some("boolean") => value.is_boolean(),
            _ => false,
        };
        if !valid {
            return Err("Parameter tidak valid.");
        }
    }
    if matches!(name, "ask_account" | "relay_between_accounts") {
        return ask(state, app.ok_or(ERR)?, port, name, args).await;
    }
    let mut e = state.lock().unwrap();
    let hub = e.hub.as_ref().filter(|h| h.port == port).ok_or(ERR)?;
    let board = &e.data.board;
    let room = if text(args, "roomId").is_empty() {
        "general"
    } else {
        text(args, "roomId")
    };
    let result = match name {
        "list_accounts" => {
            if !matches!(text(args, "platform"), "" | "all" | "muse") {
                return Ok(json!([]));
            }
            json!((1..=5).map(|slot|json!({"slot":slot,"name":e.data.names[slot-1],"ready":e.connected.contains(&(slot as u8)),"usedPct":e.data.usage[slot-1]})).collect::<Vec<_>>())
        }
        "hq_read_chat" => {
            let limit = args["limit"].as_u64().unwrap_or(12) as usize;
            json!(
                board
                    .items
                    .iter()
                    .filter(|i| i.kind == Kind::Chat && i.room == room)
                    .take(limit)
                    .collect::<Vec<_>>()
            )
        }
        "hq_list_rooms" => json!(board.rooms),
        "hq_update_task" => {
            if !hub.write {
                return Err("Izin menulis belum aktif.");
            }
            let id = Uuid::parse_str(text(args, "taskId")).map_err(|_| "ID tugas tidak valid.")?;
            if !board
                .items
                .iter()
                .any(|i| i.id == id && i.kind == Kind::Task)
            {
                return Err("Tugas tidak ditemukan.");
            }
            let status = text(args, "status");
            e.board(|b| b.change(id, status))?;
            json!({"taskId":id,"status":status})
        }
        "hq_list_tasks" => json!(
            board
                .items
                .iter()
                .filter(
                    |i| i.kind == Kind::Task && (text(args, "roomId").is_empty() || i.room == room)
                )
                .collect::<Vec<_>>()
        ),
        "stock_list" => json!(
            board
                .items
                .iter()
                .filter(|i| i.kind == Kind::Stock
                    && (matches!(text(args, "status"), "" | "all")
                        || i.status == text(args, "status")))
                .collect::<Vec<_>>()
        ),
        "skills_list" => {
            let skill = text(args, "skillName");
            if skill.is_empty() {
                json!(
                    board
                        .items
                        .iter()
                        .filter(|i| i.kind == Kind::Skill)
                        .map(|i| &i.title)
                        .collect::<Vec<_>>()
                )
            } else {
                json!(
                    board
                        .items
                        .iter()
                        .find(|i| i.kind == Kind::Skill && i.title == skill)
                        .ok_or("Skill tidak ditemukan.")?
                )
            }
        }
        "hq_post_chat" | "stock_add" | "hq_add_task" => {
            if !hub.write {
                return Err("Izin menulis belum aktif.");
            }
            let (kind, title, owner) = match name {
                "hq_post_chat" => (Kind::Chat, text(args, "text"), text(args, "senderName")),
                "hq_add_task" => (Kind::Task, text(args, "title"), text(args, "assignee")),
                _ => (Kind::Stock, text(args, "title"), text(args, "accountName")),
            };
            if kind == Kind::Stock && !matches!(text(args, "status"), "" | "draft" | "review") {
                return Err("Stok baru hanya boleh berupa draf atau tinjauan.");
            }
            let notes = if kind == Kind::Stock && !text(args, "division").is_empty() {
                format!("{}\n{}", text(args, "division"), text(args, "notes"))
            } else {
                text(args, "notes").into()
            };
            let item = NewItem {
                kind,
                room: room.into(),
                title: title.into(),
                owner: owner.into(),
                text: notes,
                status: text(args, "status").into(),
                priority: text(args, "priority").into(),
                options: vec![],
            };
            json!(e.board(|b| b.add(item))?)
        }
        _ => return Err("Tool tidak tersedia."),
    };
    Ok(result)
}

async fn ask(
    state: &Shared,
    app: &AppHandle,
    port: u16,
    name: &str,
    args: &Value,
) -> Result<Value> {
    let (plan, rx, id) = {
        let mut e = state.lock().unwrap();
        let hub = e
            .hub
            .as_ref()
            .filter(|h| h.port == port && h.send)
            .ok_or("Izin kirim ke Muse belum aktif.")?;
        if e.cancel.is_some() || hub.pending.is_some() || hub.running {
            return Err("Ada pekerjaan atau persetujuan lain yang aktif.");
        }
        let mut plan = Plan {
            live: true,
            ..Plan::default()
        };
        if name == "ask_account" {
            if args["recordToHq"].as_bool().unwrap_or(true) {
                let room = text(args, "room");
                plan.hq_room = Some(if room.is_empty() {
                    "general".into()
                } else {
                    room.into()
                });
            }
            plan.slots = vec![account(&e.data.names, text(args, "account"))?];
            plan.topic = text(args, "prompt").into();
            plan.workflow = Workflow::Broadcast;
        } else {
            plan.slots = vec![
                account(&e.data.names, text(args, "fromAccount"))?,
                account(&e.data.names, text(args, "toAccount"))?,
            ];
            plan.topic = text(args, "sourcePrompt").into();
            plan.target_instruction = text(args, "targetInstruction").into();
            if plan.target_instruction.trim().is_empty() {
                return Err("Isi instruksi untuk akun kedua.");
            }
            plan.workflow = Workflow::Relay;
        }
        plan.validate()?;
        if !plan.slots.iter().all(|s| e.connected.contains(s)) {
            return Err("Periksa slot akun terlebih dahulu.");
        }
        let id = Uuid::new_v4();
        let (decision, rx) = oneshot::channel();
        e.hub.as_mut().unwrap().pending = Some(Approval {
            id,
            slots: plan.slots.clone(),
            topic: plan.topic.clone(),
            next: plan.target_instruction.clone(),
            decision,
        });
        (plan, rx, id)
    };
    let approved = matches!(
        tokio::time::timeout(Duration::from_secs(60), rx).await,
        Ok(Ok(true))
    );
    let started = {
        let mut e = state.lock().unwrap();
        let hub = e.hub.as_mut().filter(|h| h.port == port).ok_or(ERR)?;
        if hub.pending.as_ref().is_some_and(|p| p.id == id) {
            hub.pending = None;
        }
        if !approved {
            return Err("Pengiriman ditolak atau waktu persetujuan habis.");
        }
        engine::start(app, state, &mut e, plan, None)?;
        e.hub.as_mut().unwrap().running = true;
        e.data.history[0].id
    };
    loop {
        tokio::time::sleep(Duration::from_millis(350)).await;
        let mut e = state.lock().unwrap();
        if e.hub.as_ref().is_none_or(|h| h.port != port) {
            return Err(ERR);
        }
        let Some(run) = e.data.history.iter().find(|r| r.id == started) else {
            return Err("Riwayat tidak tersedia.");
        };
        if run.outcome == "Berjalan" {
            continue;
        }
        let value = json!(run.replies);
        let success = run.outcome == "Selesai";
        e.hub.as_mut().unwrap().running = false;
        return if success {
            Ok(value)
        } else {
            Err("Pekerjaan berhenti. Periksa riwayat.")
        };
    }
}
