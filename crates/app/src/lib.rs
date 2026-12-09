//! The Drakos desktop app. It owns the IPC server; the UI talks to it only
//! through allow-listed Tauri commands.

mod ipc_handler;

use std::sync::Arc;

use drakos_platform::ipc::{Endpoint, ServeError, serve};
use serde::Serialize;
use tauri::Manager;

#[derive(Serialize)]
struct AppInfo {
    version: &'static str,
    platform: &'static str,
}

#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo {
        version: drakos_core::VERSION,
        platform: std::env::consts::OS,
    }
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .invoke_handler(tauri::generate_handler![app_info])
        .setup(|_app| {
            let endpoint = Endpoint::for_current_user()?;
            tauri::async_runtime::spawn(async move {
                match serve(endpoint, Arc::new(ipc_handler::AppIpc)).await {
                    Ok(()) => {}
                    Err(ServeError::Insecure) => {
                        eprintln!("Drakos can't start: its folder has unsafe permissions.");
                        std::process::exit(1);
                    }
                    Err(e) => eprintln!("Drakos IPC stopped: {e}"),
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Drakos failed to start");
}
