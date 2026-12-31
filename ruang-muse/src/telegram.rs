use crate::{
    engine::{self, Shared},
    store::Result,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;
use tauri::AppHandle;
use tokio::sync::watch;

#[derive(Clone, Serialize, Deserialize)]
pub struct Bot {
    pub token: String,
    pub owner: i64,
}

impl Bot {
    fn valid(&self) -> bool {
        self.owner > 0
            && self.token.len() < 128
            && self.token.split_once(':').is_some_and(|(id, key)| {
                !id.is_empty()
                    && id.bytes().all(|c| c.is_ascii_digit())
                    && key.len() >= 20
                    && key
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
            })
    }
    fn command<'a>(&self, update: &'a Value) -> Option<&'a str> {
        let msg = &update["message"];
        if msg["chat"]["type"] != "private"
            || msg["chat"]["id"].as_i64() != Some(self.owner)
            || msg["from"]["id"].as_i64() != Some(self.owner)
            || msg["from"]["is_bot"] != false
        {
            return None;
        }
        let sent = msg["date"].as_i64()?;
        if !(0..=90).contains(&chrono::Utc::now().timestamp().saturating_sub(sent)) {
            return None;
        }
        msg["text"].as_str()
    }
}

async fn call(client: &reqwest::Client, bot: &Bot, method: &str, body: Value) -> Result<Value> {
    const FAIL: &str = "Telegram tidak terhubung. Periksa token, jaringan, dan bot lain.";
    let response = client
        .post(format!(
            "https://api.telegram.org/bot{}/{method}",
            bot.token
        ))
        .json(&body)
        .send()
        .await
        .map_err(|_| FAIL)?;
    if !response.status().is_success() {
        return Err(FAIL);
    }
    let value: Value = response.json().await.map_err(|_| FAIL)?;
    if value["ok"] != true {
        return Err(FAIL);
    }
    Ok(value["result"].clone())
}

fn handle(app: &AppHandle, state: &Shared, text: &str) -> String {
    let mut e = state.lock().unwrap();
    let mut plan = e.data.plan.clone();
    let answer = match text.trim() {
        "/status" | "/start" => {
            let status = e
                .data
                .history
                .first()
                .map(|r| r.outcome.as_str())
                .unwrap_or("Belum ada diskusi");
            return format!(
                "{} • {} • {}\nJadwal {} WIB ({})\n/jalan [topik] /hasil /stop /jadwal HH:MM",
                status,
                if plan.live { "Muse" } else { "Simulasi" },
                plan.slots.len(),
                plan.time,
                if plan.daily { "aktif" } else { "jeda" }
            );
        }
        "/hasil" => {
            return e
                .data
                .history
                .first()
                .and_then(|r| r.replies.last())
                .map(|r| format!("{} • Akun {}\n{}", r.stage, r.slot, r.text))
                .unwrap_or_default();
        }
        "/stop" => engine::stop(&mut e).map(|_| "Diskusi dihentikan dan jadwal dijeda."),
        "/jalan" => engine::start(app, state, &mut e, plan, None).map(|_| "Diskusi dimulai."),
        s if s.starts_with("/jalan ") => {
            plan.topic = s[7..].trim().to_owned();
            engine::start(app, state, &mut e, plan, None).map(|_| "Diskusi dimulai.")
        }
        s if s.starts_with("/jadwal ") => {
            plan.time = s[8..].trim().to_owned();
            plan.daily = true;
            e.save_plan(plan)
                .map(|_| "Jadwal harian disimpan dalam WIB.")
        }
        _ => return "Gunakan /status untuk melihat perintah.".into(),
    };
    answer.unwrap_or_else(|err| err).into()
}

pub fn connect(app: AppHandle, state: Shared, bot: Bot) -> Result<()> {
    if !bot.valid() {
        return Err("Periksa token dan ID pengguna Telegram.");
    }
    let mut e = state.lock().unwrap();
    if e.bot_stop.is_some() {
        return Err("Putuskan bot lama terlebih dahulu.");
    }
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|_| "Gagal membuat koneksi Telegram.")?;
    e.update(|d| d.bot = Some(bot.clone()))?;
    let (tx, mut rx) = watch::channel(false);
    e.bot_stop = Some(tx);
    e.bot_status = "Menghubungkan…".into();
    drop(e);
    tauri::async_runtime::spawn(async move {
        let mut offset = -1;
        loop {
            let poll = call(
                &client,
                &bot,
                "getUpdates",
                json!({"offset":offset,"timeout":if offset<0{0}else{15},"allowed_updates":["message"]}),
            );
            let result = tokio::select! {biased; _=rx.changed()=>break,r=poll=>r};
            if *rx.borrow() {
                break;
            }
            let Ok(items) = result else {
                state.lock().unwrap().bot_status = "Koneksi gagal. Mencoba lagi…".into();
                tokio::select! {_=rx.changed()=>break,_=tokio::time::sleep(Duration::from_secs(10))=>{}}
                continue;
            };
            state.lock().unwrap().bot_status = "Bot aktif".into();
            let first = offset < 0;
            if first {
                offset = 0;
            }
            for item in items.as_array().into_iter().flatten() {
                if *rx.borrow() {
                    return;
                }
                let Some(id) = item["update_id"].as_i64() else {
                    continue;
                };
                offset = id.saturating_add(1);
                if first {
                    continue;
                }
                if let Some(text) = bot.command(item) {
                    let reply = handle(&app, &state, text);
                    let body = json!({"chat_id":bot.owner,"text":if reply.is_empty(){"Belum ada hasil."}else{&reply}});
                    tokio::select! {_=rx.changed()=>return,_=call(&client,&bot,"sendMessage",body)=>{}}
                }
            }
        }
    });
    Ok(())
}

#[test]
fn only_fresh_private_owner_messages() {
    let bot = Bot {
        owner: 42,
        token: String::new(),
    };
    let mut update = json!({"message":{"date":chrono::Utc::now().timestamp(),"from":{"id":42,"is_bot":false},"chat":{"type":"private","id":42},"text":"/status"}});
    assert_eq!(bot.command(&update), Some("/status"));
    update["message"]["from"]["id"] = json!(43);
    assert!(bot.command(&update).is_none());
    update["message"]["from"]["id"] = json!(42);
    update["message"]["chat"]["type"] = json!("group");
    assert!(bot.command(&update).is_none());
    update["message"]["chat"]["type"] = json!("private");
    update["message"]["date"] = json!(1);
    assert!(bot.command(&update).is_none());
}
