#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod session;

#[cfg(windows)]
fn main() {
    use std::os::windows::io::{FromRawHandle, OwnedHandle};
    use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    // Hold the named object through Tauri shutdown, including gateway cleanup.
    let name: Vec<u16> = "Global\\RobloxMuseBridge.Authentication.v1"
        .encode_utf16()
        .chain(Some(0))
        .collect();
    // SAFETY: name is NUL terminated. A successful call returns an owned handle.
    let raw = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    let status = unsafe { GetLastError() };
    if raw.is_null() || status == ERROR_ALREADY_EXISTS {
        std::process::exit(1);
    }
    let _instance = unsafe { OwnedHandle::from_raw_handle(raw) };
    tauri::Builder::default()
        .manage(session::Session::default())
        .on_window_event(session::close)
        .setup(|app| {
            let config = &app.config().app.windows[0];
            tauri::WebviewWindowBuilder::from_config(app, config)?
                .on_navigation(|url| {
                    // Only Tauri's internal app asset origin; never external web pages.
                    matches!(url.scheme(), "http" | "https")
                        && url.host_str() == Some("tauri.localhost")
                        && url.port().is_none()
                        && url.username().is_empty()
                        && url.password().is_none()
                })
                .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
                .build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            session::open_studio_window,
            session::connect,
            session::disconnect,
            session::copy_token,
            session::authentication,
            session::connection_status
        ])
        .run(tauri::generate_context!())
        .expect("Tauri shell initialization failed");
}

#[cfg(not(windows))]
fn main() {
    eprintln!(
        "This checkpoint's desktop shell targets Windows x64. Run cargo test -p bridge-core for portable tests."
    );
}
