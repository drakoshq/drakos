//! The Drakos desktop app. It owns the IPC server; the UI talks to it only
//! through allow-listed Tauri commands.

mod ipc_handler;
mod prefs;
mod window;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use drakos_platform::ipc::{Endpoint, ServeError, serve};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use prefs::{Prefs, PrefsView, ShortcutError, ShortcutId};
use window::StartState;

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

struct PrefsState {
    path: PathBuf,
    prefs: Mutex<Prefs>,
    errors: Mutex<BTreeMap<ShortcutId, ShortcutError>>,
}

impl PrefsState {
    fn view(&self) -> PrefsView {
        PrefsView {
            prefs: self.prefs.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            shortcut_errors: self
                .errors
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
        }
    }
}

/// `$DRAKOS_PREFS_DIR/prefs.json` (tests) or the OS app-config folder.
fn prefs_path(app: &AppHandle) -> tauri::Result<PathBuf> {
    let dir = match std::env::var_os("DRAKOS_PREFS_DIR") {
        Some(d) => PathBuf::from(d),
        None => app.path().app_config_dir()?,
    };
    Ok(dir.join("prefs.json"))
}

/// Apply preferences to the OS side of the app; returns shortcut problems.
fn apply(app: &AppHandle, prefs: &Prefs) -> BTreeMap<ShortcutId, ShortcutError> {
    window::apply_theme(app, prefs);
    BTreeMap::new()
}

#[tauri::command]
fn prefs_get(state: State<'_, PrefsState>) -> PrefsView {
    state.view()
}

#[tauri::command]
fn prefs_set(
    app: AppHandle,
    state: State<'_, PrefsState>,
    prefs: Prefs,
) -> Result<PrefsView, String> {
    if !prefs::validate(&prefs) {
        return Err("invalid prefs".into());
    }
    prefs::save(&state.path, &prefs).map_err(|_| "couldn't save".to_string())?;
    let errors = apply(&app, &prefs);
    *state.prefs.lock().unwrap_or_else(|e| e.into_inner()) = prefs;
    *state.errors.lock().unwrap_or_else(|e| e.into_inner()) = errors;
    Ok(state.view())
}

#[tauri::command]
fn ui_ready(app: AppHandle) {
    window::reveal(&app);
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::summon(app);
        }))
        .invoke_handler(tauri::generate_handler![
            app_info, prefs_get, prefs_set, ui_ready
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            app.manage(StartState {
                hidden: std::env::args().any(|a| a == "--hidden"),
                shown: AtomicBool::new(false),
            });
            let path = prefs_path(&handle)?;
            let prefs = prefs::load(&path);
            window::prepare(&handle, &prefs);
            let errors = apply(&handle, &prefs);
            app.manage(PrefsState {
                path,
                prefs: Mutex::new(prefs),
                errors: Mutex::new(errors),
            });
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
