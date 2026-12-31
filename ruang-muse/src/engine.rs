use crate::{
    browser,
    discussion::{Plan, Reply, Run},
    store::{self, Result},
};
use chrono::{FixedOffset, Utc};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tauri::{AppHandle, Manager};
use tokio::sync::watch;

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Data {
    #[serde(default)]
    pub proxies: [String; 5],
    #[serde(default)]
    pub board: crate::hq::Board,
    #[serde(default)]
    pub usage: [Option<u8>; 5],
    #[serde(default)]
    pub updated: [String; 5],
    #[serde(default)]
    pub spaces: Vec<String>,
    #[serde(default)]
    pub presets: Vec<String>,
    #[serde(default)]
    pub names: [String; 5],
    pub plan: Plan,
    pub history: Vec<Run>,
    last_day: String,
    pub bot: Option<crate::telegram::Bot>,
}

pub struct Engine {
    pub hub: Option<crate::mcp::Hub>,
    pub data: Data,
    path: PathBuf,
    pub connected: Vec<u8>,
    pub cancel: Option<watch::Sender<bool>>,
    pub bot_stop: Option<watch::Sender<bool>>,
    pub bot_status: String,
    pub error: String,
}

pub type Shared = Arc<Mutex<Engine>>;

pub fn clock() -> chrono::DateTime<FixedOffset> {
    Utc::now().with_timezone(&FixedOffset::east_opt(7 * 3600).unwrap())
}

impl Engine {
    pub fn load(path: PathBuf) -> Result<Self> {
        let mut data: Data = store::load(&path)?;
        if let Some(run) = data.history.first_mut().filter(|r| r.outcome == "Berjalan") {
            run.outcome = "Terputus. Periksa chat sebelum mengirim lagi.".into();
            data.plan.daily = false;
            store::save(&path, &data)?;
        }
        Ok(Self {
            hub: None,
            data,
            path,
            connected: vec![],
            cancel: None,
            bot_stop: None,
            bot_status: String::new(),
            error: String::new(),
        })
    }

    pub fn update(&mut self, change: impl FnOnce(&mut Data)) -> Result<()> {
        let mut next = self.data.clone();
        change(&mut next);
        store::save(&self.path, &next)?;
        self.data = next;
        Ok(())
    }

    pub fn set_usage(&mut self, slot: u8, value: Option<u8>, source: &str) -> Result<()> {
        let i = usize::from(slot - 1);
        self.update(|d| {
            d.usage[i] = value;
            d.updated[i] = if value.is_some() {
                format!("{} · {}", source, clock().format("%d/%m %H:%M WIB"))
            } else {
                String::new()
            };
        })
    }

    pub fn board<T>(&mut self, f: impl FnOnce(&mut crate::hq::Board) -> Result<T>) -> Result<T> {
        let mut board = self.data.board.clone();
        let result = f(&mut board)?;
        self.update(|d| d.board = board)?;
        Ok(result)
    }

    pub fn backup(&self) -> Result<()> {
        let mut copy = self.data.clone();
        copy.proxies = Default::default();
        copy.bot = None;
        copy.plan.daily = false;
        copy.plan.live = false;
        copy.history.clear();
        copy.board.items.retain(|i| i.kind != crate::hq::Kind::Chat);
        copy.last_day.clear();
        store::save(&self.path.with_file_name("backup.dat"), &copy)
    }

    pub fn restore(&mut self) -> Result<()> {
        if self.cancel.is_some() || self.data.plan.daily {
            return Err("Jeda jadwal dan hentikan pekerjaan dahulu.");
        }
        let path = self.path.with_file_name("backup.dat");
        if !path.is_file() {
            return Err("Belum ada cadangan.");
        }
        let backup: Data = store::load(&path)?;
        self.update(|d| {
            d.presets = backup.presets;
            d.names = backup.names;
            d.spaces = backup.spaces;
            d.board = backup.board;
            d.plan = backup.plan;
            d.plan.live = false;
            d.plan.daily = false;
        })
    }

    pub fn snapshot(&self, app: &AppHandle) -> serde_json::Value {
        let connected: Vec<_> = self
            .connected
            .iter()
            .filter(|&&s| browser::window(app, s).is_some())
            .collect();
        let opened: Vec<_> = (1..=5)
            .filter(|&s| browser::window(app, s).is_some())
            .collect();
        serde_json::json!({"plan":self.data.plan,"history":self.data.history,"running":self.cancel.is_some(),
            "board":self.data.board,"hub":self.hub.as_ref().map(|hub|hub.info()),"proxies":self.data.proxies,
            "names":self.data.names,"presets":self.data.presets,"usage":self.data.usage,"updated":self.data.updated,"spaces":self.data.spaces,
            "backup":self.path.with_file_name("backup.dat").is_file(),
            "connected":connected,"opened":opened,"bot":self.data.bot.is_some(),"botStatus":self.bot_status,
            "time":clock().format("%H:%M:%S").to_string(),"error":self.error})
    }

    pub fn save_plan(&mut self, plan: Plan) -> Result<()> {
        if self.cancel.is_some() {
            return Err("Hentikan diskusi sebelum mengubah rencana.");
        }
        plan.validate()?;
        if plan.live && !plan.slots.iter().all(|s| self.connected.contains(s)) {
            return Err("Periksa setiap akun yang dipilih sebelum memakai Muse.");
        }
        self.update(|d| d.plan = plan)
    }
}

fn due(data: &Data, day: &str, time: &str) -> bool {
    data.plan.daily && data.plan.time == time && data.last_day.as_str() < day
}

pub fn schedule(app: AppHandle, shared: Shared) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let now = clock();
            let day = now.format("%Y-%m-%d").to_string();
            let minute = now.format("%H:%M").to_string();
            let mut engine = shared.lock().unwrap();
            if !due(&engine.data, &day, &minute) {
                continue;
            }
            let plan = engine.data.plan.clone();
            if let Err(error) = start(&app, &shared, &mut engine, plan, Some(day)) {
                engine.error = error.into();
                engine.data.plan.daily = false;
                let _ = store::save(&engine.path, &engine.data);
            }
        }
    });
}

pub fn start(
    app: &AppHandle,
    shared: &Shared,
    engine: &mut Engine,
    mut plan: Plan,
    day: Option<String>,
) -> Result<()> {
    if engine.cancel.is_some() {
        return Err("Diskusi masih berlangsung.");
    }
    plan.validate()?;
    plan.eligible(&engine.data.usage)?;
    if let Some(room) = &plan.hq_room {
        if !engine.data.board.rooms.contains(room) {
            return Err("Ruang HQ tidak tersedia.");
        }
        if engine.data.board.items.len() + plan.count() > 250 {
            return Err("Papan HQ penuh. Kosongkan sebagian entri.");
        }
    }
    if plan.live
        && !plan
            .slots
            .iter()
            .all(|&s| engine.connected.contains(&s) && browser::window(app, s).is_some())
    {
        return Err("Akun belum siap. Periksa jendela Muse dan aktifkan ulang jadwal.");
    }
    let run = Run {
        id: uuid::Uuid::new_v4(),
        workflow: plan.workflow,
        started: clock().format("%d/%m/%Y %H:%M:%S").to_string(),
        topic: plan.topic.clone(),
        live: plan.live,
        outcome: "Berjalan".into(),
        replies: vec![],
    };
    engine.update(|d| {
        if let Some(day) = day {
            d.last_day = day;
        }
        d.history.insert(0, run);
        d.history.truncate(12);
    })?;
    engine.error.clear();
    let (tx, rx) = watch::channel(false);
    engine.cancel = Some(tx);
    let app = app.clone();
    let shared = shared.clone();
    tauri::async_runtime::spawn(async move {
        let result = execute(&app, &shared, &plan, rx).await;
        let mut e = shared.lock().unwrap();
        let outcome = result.err().unwrap_or("Selesai");
        if let Err(error) = e.update(|d| {
            d.history[0].outcome = outcome.into();
            if result.is_err() {
                d.plan.daily = false;
            }
        }) {
            e.error = error.into();
            e.data.plan.daily = false;
            e.data.history[0].outcome = "Gagal menyimpan hasil".into();
        }
        e.cancel = None;
    });
    Ok(())
}

async fn execute(
    app: &AppHandle,
    shared: &Shared,
    plan: &Plan,
    mut stop: watch::Receiver<bool>,
) -> Result<()> {
    let mut replies = vec![];
    for _ in 0..plan.count() {
        if !replies.is_empty() && plan.delay > 0 {
            tokio::select! {
                biased;
                _=stop.changed()=>return Err("Dihentikan"),
                _=tokio::time::sleep(Duration::from_secs(plan.delay.into()))=>{}
            }
        }
        if *stop.borrow() {
            return Err("Dihentikan");
        }
        let (slot, stage, prompt) = plan.turn(&replies);
        let task = async {
            if plan.live {
                browser::ask(app, slot, &prompt).await
            } else {
                tokio::time::sleep(Duration::from_millis(450)).await;
                Ok(format!("Simulasi akun {slot} • {stage}\n{prompt}")
                    .chars()
                    .take(850)
                    .collect())
            }
        };
        let result = tokio::select! {
            biased;
            _=stop.changed()=>Err("Dihentikan"),
            r=tokio::time::timeout(Duration::from_secs(150),task)=>r.map_err(|_|"Waktu tunggu habis. Periksa chat sebelum mengirim lagi.").and_then(|answer| answer),
        };
        if plan.live {
            browser::hide(app)?;
        }
        let answer = result?;
        let reply = Reply {
            slot,
            stage: stage.into(),
            text: answer,
        };
        let mut e = shared.lock().unwrap();
        e.update(|d| d.history[0].replies.push(reply.clone()))?;
        if let Some(room) = &plan.hq_room {
            let label = if plan.live { "Muse" } else { "Simulasi" };
            e.board(|b| {
                b.add(crate::hq::NewItem {
                    kind: crate::hq::Kind::Chat,
                    room: room.clone(),
                    title: reply.text.chars().take(2000).collect(),
                    owner: format!("{label} · Akun {slot}"),
                    text: String::new(),
                    priority: String::new(),
                    status: String::new(),
                    options: vec![],
                })
            })?;
        }
        replies.push(reply);
    }
    Ok(())
}

pub fn stop(engine: &mut Engine) -> Result<()> {
    if let Some(tx) = &engine.cancel {
        let _ = tx.send(true);
    }
    engine.update(|d| d.plan.daily = false)
}

pub fn close_slot(app: &AppHandle, slot: u8) {
    let state = app.state::<Shared>();
    let mut e = state.lock().unwrap();
    e.connected.retain(|&id| id != slot);
    if e.data.plan.live && e.data.plan.slots.contains(&slot) && e.data.plan.daily {
        let _ = e.update(|d| d.plan.daily = false);
    }
}

#[test]
fn backup_excludes_bot_and_disables_automation() {
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    std::fs::create_dir(&dir).unwrap();
    let mut e = Engine::load(dir.join("state.dat")).unwrap();
    e.data.bot = Some(crate::telegram::Bot {
        token: "fixture".into(),
        owner: 1,
    });
    e.data.plan.live = true;
    e.data.plan.daily = true;
    e.data.names[0] = "Test".into();
    e.backup().unwrap();
    let backup: Data = store::load(&dir.join("backup.dat")).unwrap();
    assert!(backup.bot.is_none() && !backup.plan.live && !backup.plan.daily);
    e.data.plan.daily = false;
    e.data.names[0].clear();
    e.restore().unwrap();
    assert_eq!(e.data.names[0], "Test");
    assert!(e.data.bot.is_some());
    std::fs::remove_file(dir.join("state.dat")).unwrap();
    std::fs::remove_file(dir.join("backup.dat")).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn scheduled_once_per_day_and_no_catchup() {
    let mut data = Data::default();
    data.plan.daily = true;
    assert!(due(&data, "2026-12-28", "08:00"));
    data.last_day = "2026-12-28".into();
    assert!(!due(&data, "2026-12-28", "08:00"));
    assert!(!due(&data, "2026-12-29", "08:01"));
    assert!(due(&data, "2026-12-29", "08:00"));
}
