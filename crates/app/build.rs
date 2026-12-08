fn main() {
    // App commands are an explicit allow-list; capabilities grant them per window.
    let attrs = tauri_build::Attributes::new()
        .app_manifest(tauri_build::AppManifest::new().commands(&["app_info"]));
    tauri_build::try_build(attrs).expect("tauri build script");
}
