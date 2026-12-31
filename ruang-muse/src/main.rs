#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod browser;
mod discussion;
mod engine;
mod hq;
mod mcp;
mod network;
#[cfg(feature = "smoke")]
mod smoke;
mod store;
mod studio;
mod telegram;

use engine::{Engine, Shared};
use serde::Deserialize;
use std::sync::{Arc, Mutex};
use store::Result;
use tauri::{AppHandle, Manager};

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Action {
    Trends,
    HideProfiles,
    CloseProfile {
        slot: u8,
    },
    SetProxy {
        slot: u8,
        address: String,
    },
    Network,
    Status,
    Open {
        slot: u8,
    },
    Check {
        slot: u8,
    },
    Save {
        plan: discussion::Plan,
    },
    Run {
        plan: discussion::Plan,
    },
    Stop,
    Connect {
        bot: telegram::Bot,
    },
    Disconnect,
    Rename {
        slot: u8,
        name: String,
    },
    AddPreset {
        text: String,
    },
    DropPreset {
        index: usize,
    },
    Usage {
        slot: u8,
        value: Option<u8>,
    },
    Probe {
        slot: u8,
    },
    SaveSpace {
        url: String,
    },
    OpenSpace {
        index: usize,
        slot: u8,
    },
    RemoveSpace {
        index: usize,
    },
    Backup,
    Restore,
    Room {
        name: String,
    },
    EditRoom {
        room: String,
        name: Option<String>,
    },
    Deputy {
        slot: Option<u8>,
    },
    AddItem {
        item: hq::NewItem,
    },
    ChangeItem {
        id: uuid::Uuid,
        status: String,
    },
    DeleteItem {
        id: uuid::Uuid,
    },
    Vote {
        id: uuid::Uuid,
        slot: u8,
        choice: usize,
    },
    StartHub {
        write: bool,
        send: bool,
    },
    StopHub,
    ShowKey,
    RotateKey,
    ClearActivity,
    Decide {
        id: uuid::Uuid,
        accept: bool,
    },
}

#[tauri::command]
async fn panel(
    app: AppHandle,
    window: tauri::Webview,
    request: Action,
) -> Result<serde_json::Value> {
    if window.label() != "main" {
        return Err("Panel tidak tersedia.");
    }
    let state = app.state::<Shared>().inner().clone();
    match request {
        Action::Trends => return Ok(serde_json::json!({"topics":studio::trends().await?})),
        Action::HideProfiles => browser::hide(&app)?,
        Action::Network => return Ok(serde_json::json!({"interfaces":network::interfaces()?})),
        Action::CloseProfile { slot } if (1..=5).contains(&slot) => {
            if state.lock().unwrap().cancel.is_some() {
                return Err("Hentikan pekerjaan dahulu.");
            }
            if let Some(w) = browser::window(&app, slot) {
                w.close().map_err(|_| "Profil belum bisa ditutup.")?;
            }
            engine::close_slot(&app, slot);
        }
        Action::SetProxy { slot, address } if (1..=5).contains(&slot) => {
            if browser::window(&app, slot).is_some() {
                return Err("Tutup profil akun sebelum mengganti proxy.");
            }
            let value = network::proxy(address.trim())?;
            state
                .lock()
                .unwrap()
                .update(|data| data.proxies[usize::from(slot - 1)] = value)?;
        }
        Action::Room { name } => state.lock().unwrap().board(|b| b.create_room(&name))?,
        Action::EditRoom { room, name } => {
            let mut e = state.lock().unwrap();
            if e.cancel.is_some() || e.data.plan.daily || e.hub.as_ref().is_some_and(|h| h.busy()) {
                return Err("Selesaikan diskusi dan jeda jadwal sebelum mengubah ruang.");
            }
            let mut board = e.data.board.clone();
            board.edit_room(&room, name.as_deref())?;
            e.update(|d| {
                d.board = board;
                if d.plan.hq_room.as_deref() == Some(&room) {
                    d.plan.hq_room = name.map(|s| s.trim().to_string());
                }
            })?;
        }
        Action::Deputy { slot } if slot.is_none_or(|s| (1..=5).contains(&s)) => {
            state.lock().unwrap().board(|b| {
                b.deputy = slot;
                Ok(())
            })?
        }
        Action::AddItem { item } => state.lock().unwrap().board(|b| b.add(item).map(|_| ()))?,
        Action::ChangeItem { id, status } => {
            state.lock().unwrap().board(|b| b.change(id, &status))?
        }
        Action::Vote { id, slot, choice } => {
            state.lock().unwrap().board(|b| b.vote(id, slot, choice))?
        }
        Action::DeleteItem { id } => state.lock().unwrap().board(|b| {
            b.items.retain(|i| i.id != id);
            Ok(())
        })?,
        Action::StartHub { write, send } => {
            mcp::start(app.clone(), state.clone(), write, send).await?
        }
        Action::StopHub => mcp::stop(&state).await?,
        Action::RotateKey => mcp::rotate(&state)?,
        Action::ClearActivity => state
            .lock()
            .unwrap()
            .hub
            .as_mut()
            .ok_or("MCP belum aktif.")?
            .activity
            .clear(),
        Action::ShowKey => return mcp::show(&state),
        Action::Decide { id, accept } => mcp::decide(&state, id, accept)?,
        Action::Usage { slot, value }
            if (1..=5).contains(&slot) && value.is_none_or(|v| v <= 100) =>
        {
            state.lock().unwrap().set_usage(slot, value, "Manual")?;
        }
        Action::Probe { slot } if (1..=5).contains(&slot) => {
            let value = browser::usage(&app, slot).await?;
            state
                .lock()
                .unwrap()
                .set_usage(slot, Some(value), "Panel Muse")?;
        }
        Action::SaveSpace { url } => {
            let url = tauri::Url::parse(&url).map_err(|_| "Tautan tidak valid.")?;
            if url.scheme() != "https"
                || !matches!(url.host_str(), Some("muse.ai" | "www.muse.ai"))
                || url.port().is_some()
                || !url.username().is_empty()
                || url.password().is_some()
                || url.query().is_some()
                || url.fragment().is_some()
                || url.path() == "/"
                || url.as_str().len() > 500
            {
                return Err("Gunakan tautan HTTPS Muse tanpa parameter, fragmen atau kredensial.");
            }
            let mut e = state.lock().unwrap();
            if e.data.spaces.len() >= 50 {
                return Err("Maksimal 50 tautan.");
            }
            if !e.data.spaces.iter().any(|s| s == url.as_str()) {
                e.update(|d| d.spaces.push(url.to_string()))?;
            }
        }
        Action::RemoveSpace { index } => {
            let mut e = state.lock().unwrap();
            if index >= e.data.spaces.len() {
                return Err("Tautan tidak ditemukan.");
            }
            e.update(|d| {
                d.spaces.remove(index);
            })?;
        }
        Action::OpenSpace { index, slot } if (1..=5).contains(&slot) => {
            let mut e = state.lock().unwrap();
            if e.cancel.is_some() || e.data.plan.daily {
                return Err("Jeda jadwal dan hentikan pekerjaan dahulu.");
            }
            let url = e
                .data
                .spaces
                .get(index)
                .ok_or("Tautan tidak ditemukan.")?
                .clone();
            e.connected.retain(|&id| id != slot);
            drop(e);
            browser::open_space(&app, slot, &url)?;
        }
        Action::Backup => state.lock().unwrap().backup()?,
        Action::Restore => state.lock().unwrap().restore()?,
        Action::Rename { slot, name } if (1..=5).contains(&slot) && name.chars().count() <= 30 => {
            state
                .lock()
                .unwrap()
                .update(|d| d.names[usize::from(slot - 1)] = name.trim().to_owned())?;
        }
        Action::AddPreset { text } if !text.trim().is_empty() && text.chars().count() <= 1200 => {
            let mut e = state.lock().unwrap();
            if e.data.presets.len() >= 30 {
                return Err("Hapus satu preset sebelum menambah preset baru.");
            }
            let text = text.trim().to_owned();
            if !e.data.presets.contains(&text) {
                e.update(|d| d.presets.push(text))?;
            }
        }
        Action::DropPreset { index } => {
            let mut e = state.lock().unwrap();
            if index >= e.data.presets.len() {
                return Err("Preset tidak ditemukan.");
            }
            e.update(|d| {
                d.presets.remove(index);
            })?;
        }
        Action::Open { slot } if (1..=5).contains(&slot) => browser::open(&app, slot)?,
        Action::Check { slot } if (1..=5).contains(&slot) => {
            browser::ready(&app, slot).await?;
            let mut e = state.lock().unwrap();
            if !e.connected.contains(&slot) {
                e.connected.push(slot);
            }
        }
        Action::Save { plan } => state.lock().unwrap().save_plan(plan)?,
        Action::Run { plan } => {
            engine::start(&app, &state, &mut state.lock().unwrap(), plan, None)?
        }
        Action::Stop => engine::stop(&mut state.lock().unwrap())?,
        Action::Connect { bot } => telegram::connect(app.clone(), state.clone(), bot)?,
        Action::Disconnect => {
            let mut e = state.lock().unwrap();
            if let Some(tx) = e.bot_stop.take() {
                let _ = tx.send(true);
            }
            e.bot_status.clear();
            e.update(|d| d.bot = None)?;
        }
        Action::Status => (),
        _ => return Err("Nomor akun tidak tersedia."),
    }
    let snapshot = state.lock().unwrap().snapshot(&app);
    Ok(snapshot)
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            #[cfg(not(feature = "smoke"))]
            let root = app.path().app_local_data_dir()?;
            #[cfg(feature = "smoke")]
            let root = if std::env::args().any(|arg| arg == "--test-account") {
                app.path().app_local_data_dir()?
            } else {
                std::env::temp_dir().join(format!("ruang-muse-smoke-{}", uuid::Uuid::new_v4()))
            };
            std::fs::create_dir_all(&root)?;
            let lock = std::fs::File::options()
                .write(true)
                .create(true)
                .truncate(false)
                .open(root.join("instance.lock"))?;
            lock.try_lock()?;
            app.manage(lock);
            let engine = Engine::load(root.join("state.dat"))?;
            #[cfg(not(feature = "smoke"))]
            let bot = engine.data.bot.clone();
            let state = Arc::new(Mutex::new(engine));
            app.manage(state.clone());
            let builder =
                tauri::WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?;
            #[cfg(feature = "smoke")]
            let builder = builder
                .visible(std::env::args().any(|arg| arg == "--test-account"))
                .data_directory(root.join("test-profile"));
            builder
                .additional_browser_args("")
                .on_navigation(|url| {
                    matches!(url.scheme(), "http" | "https")
                        && url.host_str() == Some("tauri.localhost")
                        && url.port().is_none()
                })
                .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
                .build()?;
            if !cfg!(feature = "smoke") || !std::env::args().any(|arg| arg == "--test-account") {
                engine::schedule(app.handle().clone(), state.clone());
            }
            #[cfg(feature = "smoke")]
            smoke::launch(app.handle().clone());
            #[cfg(not(feature = "smoke"))]
            if let Some(bot) = bot {
                telegram::connect(app.handle().clone(), state, bot)?;
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if matches!(
                event,
                tauri::WindowEvent::Resized(_) | tauri::WindowEvent::ScaleFactorChanged { .. }
            ) {
                browser::resize(window.app_handle());
            }
            if let tauri::WindowEvent::Destroyed = event {
                if window.label() == "main" {
                    let app = window.app_handle().clone();
                    let state = app.state::<Shared>().inner().clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = mcp::stop(&state).await;
                        app.exit(0);
                    });
                } else if let Some(slot) = window
                    .label()
                    .strip_prefix("muse-")
                    .and_then(|s| s.parse().ok())
                {
                    engine::close_slot(window.app_handle(), slot);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![panel])
        .run(tauri::generate_context!())
        .expect("Ruang Muse gagal dibuka");
}
