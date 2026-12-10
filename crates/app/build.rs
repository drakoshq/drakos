fn main() {
    // App commands are an explicit allow-list; capabilities grant them per window.
    let attrs =
        tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(&[
            "app_info",
            "prefs_get",
            "prefs_set",
            "ui_ready",
            "theme_export",
            "vault_state",
            "vault_create",
            "vault_unlock",
            "vault_lock",
            "vault_touch",
            "password_strength",
            "workspace",
            "rename_vault",
            "vault_info",
            "show_vault_file",
            "create_project",
            "rename_project",
            "delete_project",
            "secrets",
            "secret_detail",
            "reveal",
            "copy_secret",
            "preview_env",
            "add_secrets",
            "set_secret",
            "delete_secret",
            "restore_version",
            "search_index",
            "settings",
            "update_setting",
            "save_emergency_kit",
            "export_backup",
        ]));
    tauri_build::try_build(attrs).expect("tauri build script");
}
