fn main() {
    #[cfg(windows)]
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "connect",
            "disconnect",
            "copy_token",
            "authentication",
            "connection_status",
        ]),
    ))
    .expect("Tauri permissions/build configuration invalid");
}
