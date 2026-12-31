use crate::store::Result;
use std::time::Duration;
use tauri::{
    AppHandle, LogicalPosition, LogicalSize, Manager, Webview, WebviewUrl, webview::WebviewBuilder,
};
use webview2_com::{CoTaskMemPWSTR, ExecuteScriptCompletedHandler};

fn label(slot: u8) -> String {
    format!("muse-{slot}")
}
pub fn window(app: &AppHandle, slot: u8) -> Option<Webview> {
    app.get_webview(&label(slot))
}

const HEADER: f64 = 136.;

fn bounds(app: &AppHandle) -> Result<LogicalSize<f64>> {
    let parent = app
        .get_window("main")
        .ok_or("Panel utama tidak tersedia.")?;
    let scale = parent
        .scale_factor()
        .map_err(|_| "Skala jendela tidak tersedia.")?;
    let size = parent
        .inner_size()
        .map_err(|_| "Ukuran jendela tidak tersedia.")?
        .to_logical::<f64>(scale);
    Ok(LogicalSize::new(
        size.width.max(1.),
        (size.height - HEADER).max(1.),
    ))
}

pub fn resize(app: &AppHandle) {
    if let Ok(size) = bounds(app) {
        for slot in 1..=5 {
            if let Some(view) = window(app, slot) {
                let _ = view.set_size(size);
            }
        }
    }
}

pub fn hide(app: &AppHandle) -> Result<()> {
    for slot in 1..=5 {
        if let Some(view) = window(app, slot) {
            view.hide().map_err(|_| "Gagal menyembunyikan profil.")?;
        }
    }
    Ok(())
}

pub fn open(app: &AppHandle, slot: u8) -> Result<()> {
    hide(app)?;
    if let Some(w) = window(app, slot) {
        w.set_size(bounds(app)?)
            .and_then(|_| w.show())
            .and_then(|_| w.set_focus())
            .map_err(|_| "Jendela akun tidak tersedia.")?;
        return Ok(());
    }
    #[cfg(not(feature = "smoke"))]
    let dir = app
        .path()
        .app_local_data_dir()
        .map_err(|_| "Folder profil tidak tersedia.")?
        .join(label(slot));
    #[cfg(feature = "smoke")]
    let dir = if std::env::args().any(|arg| arg == "--test-account") {
        let path = app
            .path()
            .app_local_data_dir()
            .map_err(|_| "Profil tidak tersedia.")?
            .join(label(slot));
        if !path.is_dir() {
            return Err("Profil akun belum pernah dibuka.");
        }
        path
    } else {
        std::env::temp_dir().join(format!("ruang-test-{}", uuid::Uuid::new_v4()))
    };
    std::fs::create_dir_all(&dir).map_err(|_| "Folder akun tidak dapat dibuat.")?;
    let url = WebviewUrl::External("https://muse.ai/".parse().unwrap());
    let parent = app
        .get_window("main")
        .ok_or("Panel utama tidak tersedia.")?;
    let proxy = app
        .state::<crate::engine::Shared>()
        .lock()
        .unwrap()
        .data
        .proxies[usize::from(slot - 1)]
    .clone();
    let mut builder = WebviewBuilder::new(label(slot), url)
        .data_directory(dir)
        .devtools(false)
        .on_navigation(|url| {
            #[cfg(feature = "smoke")]
            eprintln!(
                "navigation: {} / {}",
                url.scheme(),
                url.host_str().unwrap_or("none")
            );
            url.scheme() == "https"
                && url.port().is_none()
                && url.username().is_empty()
                && url.password().is_none()
                && matches!(
                    url.host_str(),
                    Some(
                        "muse.ai"
                            | "www.muse.ai"
                            | "auth.muse.ai"
                            | "auth.meta.com"
                            | "accountscenter.meta.com"
                            | "www.meta.com"
                            | "www.facebook.com"
                            | "www.instagram.com"
                    )
                )
        })
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny);
    // Override the WebView2 library defaults to keep Windows security features enabled.
    let args = if proxy.is_empty() {
        String::new()
    } else {
        format!("--proxy-server={}", crate::network::proxy(&proxy)?)
    };
    builder = builder.additional_browser_args(&args);
    let view = parent
        .add_child(builder, LogicalPosition::new(0., HEADER), bounds(app)?)
        .map_err(|_| "WebView2 gagal dibuka. Periksa profil akun.")?;
    if view.url().is_ok_and(|url| url.as_str() == "about:blank") {
        view.navigate("https://muse.ai/".parse().unwrap())
            .map_err(|_| "Halaman Muse gagal dibuka.")?;
    }
    Ok(())
}

async fn script(w: &Webview, op: &str, prompt: &str) -> Result<String> {
    const ERROR: &str = "Halaman Muse tidak dapat diperiksa. Buka ulang akun.";
    let args = serde_json::to_string(&(op, prompt)).map_err(|_| ERROR)?;
    let js = format!("({})(...{})", include_str!("page.js"), args);
    evaluate(w, js).await
}

pub async fn evaluate(w: &Webview, js: String) -> Result<String> {
    const ERROR: &str = "Halaman tidak dapat diperiksa.";
    let (tx, rx) = tokio::sync::oneshot::channel();
    w.with_webview(move |view| {
        // WebView2 dispatches the callback on its UI thread. Do not block that thread.
        unsafe {
            let Ok(core) = view.controller().CoreWebView2() else {
                return;
            };
            let code = CoTaskMemPWSTR::from(js.as_str());
            let handler = ExecuteScriptCompletedHandler::create(Box::new(move |status, raw| {
                let _ = tx.send(
                    status
                        .ok()
                        .and_then(|_| serde_json::from_str::<String>(&raw).ok()),
                );
                Ok(())
            }));
            let _ = core.ExecuteScript(*code.as_ref().as_pcwstr(), &handler);
        }
    })
    .map_err(|_| ERROR)?;
    tokio::time::timeout(Duration::from_secs(8), rx)
        .await
        .map_err(|_| ERROR)?
        .map_err(|_| ERROR)?
        .ok_or(ERROR)
}

pub async fn ready(app: &AppHandle, slot: u8) -> Result<()> {
    let w = window(app, slot).ok_or("Buka akun dan login terlebih dahulu.")?;
    if w.url().is_ok_and(|url| url.as_str() == "about:blank") {
        w.navigate("https://muse.ai/".parse().unwrap())
            .map_err(|_| "Halaman Muse gagal dibuka.")?;
        return Err("Halaman dimuat ulang. Tunggu sampai chat terlihat, lalu periksa lagi.");
    }
    if script(&w, "check", "").await? != "ready" {
        return Err("Buka chat Muse yang kosong dan pastikan kolom pesan terlihat.");
    }
    Ok(())
}

pub async fn usage(app: &AppHandle, slot: u8) -> Result<u8> {
    let w = window(app, slot).ok_or("Buka akun dan panel penggunaan Muse dahulu.")?;
    let value = script(&w, "usage", "").await?;
    value
        .parse::<u8>()
        .ok()
        .filter(|&v| v <= 100)
        .ok_or("Kuota tidak terlihat. Buka panel Usage di Muse atau masukkan persentase manual.")
}

pub fn open_space(app: &AppHandle, slot: u8, url: &str) -> Result<()> {
    let w = window(app, slot).ok_or("Buka akun terlebih dahulu.")?;
    let url = url.parse().map_err(|_| "Tautan tidak valid.")?;
    w.navigate(url).map_err(|_| "Tautan tidak bisa dibuka.")?;
    open(app, slot)
}

pub async fn ask(app: &AppHandle, slot: u8, prompt: &str) -> Result<String> {
    let w = window(app, slot).ok_or("Jendela akun ditutup.")?;
    open(app, slot)?;
    let w = &w;
    if script(w, "fill", prompt).await? != "filled" {
        return Err("Kolom chat tidak kosong atau berubah. Periksa akun.");
    }
    // The web app may enable its send control after the input event has rendered.
    tokio::time::sleep(Duration::from_millis(450)).await;
    if script(w, "send", prompt).await? != "sent" {
        return Err(
            "Kolom chat berubah atau tombol kirim tidak terdeteksi. Periksa akun sebelum mencoba lagi.",
        );
    }
    let mut previous = String::new();
    let mut stable = 0;
    let mut visible = false;
    let sent_at = std::time::Instant::now();
    loop {
        tokio::time::sleep(Duration::from_secs(2)).await;
        if !visible {
            visible = script(w, "delivery", prompt).await? == "visible";
            if !visible && sent_at.elapsed() > Duration::from_secs(25) {
                return Err("Pesan belum terlihat di chat. Periksa akun sebelum mengirim ulang.");
            }
        }
        let answer = script(w, "read", prompt).await?;
        if let Some(reply) = answer.strip_prefix("reply:") {
            if reply.is_empty() || reply.chars().count() > 3500 {
                return Err("Jawaban kosong atau terlalu panjang. Periksa chat.");
            }
            if previous == reply {
                stable += 1;
            } else {
                previous = reply.to_owned();
                stable = 0;
            }
            if stable >= 2 {
                return Ok(previous);
            }
            continue;
        }
        if answer != "waiting" {
            return Err("Halaman chat berubah. Periksa akun.");
        }
        previous.clear();
        stable = 0;
    }
}
