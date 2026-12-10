//! The Drakos desktop app. It owns the IPC server; the UI talks to it only
//! through allow-listed Tauri commands.

mod ipc_handler;
mod prefs;
mod system;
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
    if let Err(e) = system::set_tray(app, prefs.keep_running) {
        eprintln!("Drakos tray: {e}");
    }
    system::apply_globals(app, prefs)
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
    let old = state
        .prefs
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let mut errors = apply(&app, &prefs);
    // A changed global shortcut that another app holds: keep the old one working.
    let (prefs, reverted) = system::revert_taken(&old, prefs, &errors);
    if !reverted.is_empty() {
        errors = apply(&app, &prefs);
        for id in reverted {
            errors.insert(id, ShortcutError::Taken);
        }
    }
    prefs::save(&state.path, &prefs).map_err(|_| "couldn't save".to_string())?;
    if old.start_at_login != prefs.start_at_login {
        system::sync_autostart(&app, prefs.start_at_login);
    }
    *state.prefs.lock().unwrap_or_else(|e| e.into_inner()) = prefs;
    *state.errors.lock().unwrap_or_else(|e| e.into_inner()) = errors;
    Ok(state.view())
}

/// Save one custom theme to a file the user picks. Returns "saved" or "cancelled".
#[tauri::command]
async fn theme_export(app: AppHandle, id: String) -> Result<String, String> {
    use tauri_plugin_dialog::DialogExt;
    let theme = {
        let state = app.state::<PrefsState>();
        let prefs = state.prefs.lock().unwrap_or_else(|e| e.into_inner());
        let bare = id.strip_prefix("custom:").unwrap_or(&id);
        prefs.custom_themes.iter().find(|t| t.id == bare).cloned()
    };
    let theme = theme.ok_or("no such theme")?;
    let text = prefs::theme_file_text(&theme);
    let dialog = app
        .dialog()
        .file()
        .add_filter("Drakos theme", &["json"])
        .set_file_name(format!("{}.json", theme.name));
    let picked = tauri::async_runtime::spawn_blocking(move || dialog.blocking_save_file())
        .await
        .map_err(|_| "dialog failed")?;
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok("cancelled".into());
    };
    std::fs::write(path, text).map_err(|_| "couldn't save")?;
    Ok("saved".into())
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
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(system::on_global)
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--hidden"]),
        ))
        .on_window_event(|w, e| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                let state = w.app_handle().state::<PrefsState>();
                let keep = state
                    .prefs
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .keep_running;
                if keep {
                    api.prevent_close();
                    let _ = w.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            prefs_get,
            prefs_set,
            ui_ready,
            theme_export
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            let path = prefs_path(&handle)?;
            let (prefs, first_run) = prefs::load_or_init(&path);
            app.manage(StartState {
                // Started at sign-in: stay in the tray (only if there is one).
                hidden: prefs.keep_running && std::env::args().any(|a| a == "--hidden"),
                shown: AtomicBool::new(false),
            });
            app.manage(system::GlobalMap::default());
            if system::should_enable_autostart(first_run, cfg!(debug_assertions))
                && prefs.start_at_login
            {
                system::sync_autostart(&handle, true);
            }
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
        .build(tauri::generate_context!())
        .expect("Drakos failed to start")
        .run(on_run_event);
}

/// macOS: clicking the Dock icon (or relaunching) while the window is hidden
/// in the menu bar sends Reopen to the running app rather than a second launch.
fn on_run_event(app: &AppHandle, event: tauri::RunEvent) {
    #[cfg(target_os = "macos")]
    if let tauri::RunEvent::Reopen { .. } = event {
        window::summon(app);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (app, event);
}
