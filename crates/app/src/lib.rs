//! The Drakos desktop app. It owns the IPC server; the UI talks to it only
//! through allow-listed Tauri commands.

mod agents;
mod ipc_handler;
mod kit;
mod logins;
mod prefs;
mod system;
mod vault;
mod window;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use drakos_platform::ipc::{Endpoint, ServeError, serve};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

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

/// `$DRAKOS_PREFS_DIR/prefs.json` (debug builds, for tests) or the OS
/// app-config folder.
fn prefs_path(app: &AppHandle) -> tauri::Result<PathBuf> {
    let dir = match std::env::var_os("DRAKOS_PREFS_DIR").filter(|_| cfg!(debug_assertions)) {
        Some(d) => PathBuf::from(d),
        None => app.path().app_config_dir()?,
    };
    Ok(dir.join("prefs.json"))
}

/// `$DRAKOS_DATA_DIR` (debug builds, for tests) or the OS app-data folder.
fn data_dir(app: &AppHandle) -> tauri::Result<PathBuf> {
    match std::env::var_os("DRAKOS_DATA_DIR").filter(|_| cfg!(debug_assertions)) {
        Some(d) => Ok(PathBuf::from(d)),
        None => app.path().app_data_dir(),
    }
}

/// Debug builds may skip Argon2id tuning (`DRAKOS_KDF_FLOOR=1`) so tests create
/// vaults quickly. Release builds always tune.
fn test_kdf() -> Option<drakos_core::crypto::KdfParams> {
    (cfg!(debug_assertions) && std::env::var_os("DRAKOS_KDF_FLOOR").is_some())
        .then_some(drakos_core::crypto::KdfParams::FLOOR)
}

/// The OS keychain. Debug builds may use another service name
/// (`DRAKOS_KEYCHAIN_SERVICE`) so test runs never touch real entries.
fn keychain() -> drakos_platform::keychain::OsKeyStore {
    use drakos_platform::keychain::OsKeyStore;
    match std::env::var("DRAKOS_KEYCHAIN_SERVICE") {
        Ok(s) if cfg!(debug_assertions) && !s.is_empty() => OsKeyStore::with_service(&s),
        _ => OsKeyStore::default(),
    }
}

/// Apply preferences to the OS side of the app; returns shortcut problems.
/// `Err` only when Keep running is on and the tray icon couldn't be made: the
/// app would then quit on close, so that setting isn't really on.
fn apply(
    app: &AppHandle,
    prefs: &Prefs,
) -> Result<BTreeMap<ShortcutId, ShortcutError>, BTreeMap<ShortcutId, ShortcutError>> {
    window::apply_theme(app, prefs);
    let tray = system::set_tray(app, prefs.keep_running);
    if let Err(e) = &tray {
        eprintln!("Drakos tray: {e}");
    }
    let errors = system::apply_globals(app, prefs);
    match tray {
        Err(_) if prefs.keep_running => Err(errors),
        _ => Ok(errors),
    }
}

/// Put the running app back as `old` (tray, shortcuts, theme, sign-in item).
/// The message says if the sign-in item couldn't be put back.
fn restore(app: &AppHandle, state: &PrefsState, old: &Prefs, new: &Prefs, why: &str) -> String {
    let restored = apply(app, old).unwrap_or_else(|e| e);
    *state.errors.lock().unwrap_or_else(|e| e.into_inner()) = restored;
    if old.start_at_login != new.start_at_login
        && system::sync_autostart(app, old.start_at_login).is_err()
    {
        // The OS kept the new setting: remember what's really set, so the
        // switch shows it and the next save stores it.
        state
            .prefs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .start_at_login = new.start_at_login;
        let now = if new.start_at_login { "on" } else { "off" };
        return format!("{why}. Start at sign-in is still {now}");
    }
    why.to_string()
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
    // The OS sign-in item first: if the OS refuses, nothing changes and the
    // switch keeps showing what's really set, so the user can try again.
    if old.start_at_login != prefs.start_at_login {
        system::sync_autostart(&app, prefs.start_at_login)
            .map_err(|_| "Couldn't change start at sign-in".to_string())?;
    }
    let Ok(mut errors) = apply(&app, &prefs) else {
        return Err(restore(
            &app,
            &state,
            &old,
            &prefs,
            "Couldn't add the tray icon",
        ));
    };
    // A changed global shortcut that another app holds: keep the old one working.
    let (prefs, reverted) = system::revert_taken(&old, prefs, &errors);
    if !reverted.is_empty() {
        errors = apply(&app, &prefs).unwrap_or_else(|e| e);
        for id in reverted {
            errors.insert(id, ShortcutError::Taken);
        }
    }
    if prefs::save(&state.path, &prefs).is_err() {
        // Not saved: put the running app back as it was, so it matches
        // what's stored.
        return Err(restore(&app, &state, &old, &prefs, "Couldn't save"));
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
    // Never over the live vault (or its sidecar files), on any system; and
    // saved by rename, so not through a hard link to it either.
    let vault = app
        .state::<vault::SessionState>()
        .get()
        .path()
        .to_path_buf();
    if vault::is_vault_file(&vault, &path) {
        return Err("couldn't save".into());
    }
    drakos_platform::private_file::write(&path, text.as_bytes()).map_err(|_| "couldn't save")?;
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
                let app = w.app_handle();
                let state = app.state::<PrefsState>();
                let keep = state
                    .prefs
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .keep_running;
                // Hide to the tray only when there is a tray to come back from.
                if keep && system::has_tray(app) {
                    api.prevent_close();
                    let _ = w.hide();
                } else if vault::close_would_lose_key(app) {
                    // Closing quits: not while the only copy of a new key is in memory.
                    api.prevent_close();
                    let _ = app.emit("kit-required", ());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            prefs_get,
            prefs_set,
            ui_ready,
            theme_export,
            vault::vault_state,
            vault::vault_create,
            vault::vault_unlock,
            vault::vault_lock,
            vault::vault_touch,
            vault::kit_saved,
            vault::kit_key,
            vault::profile,
            vault::set_profile,
            vault::password_strength,
            vault::workspace,
            vault::rename_vault,
            vault::vault_info,
            vault::show_vault_file,
            vault::create_project,
            vault::rename_project,
            vault::delete_project,
            vault::secrets,
            vault::secret_detail,
            vault::reveal,
            vault::copy_secret,
            vault::copy_secret_key,
            vault::preview_env,
            vault::add_secrets,
            vault::add_env,
            vault::set_secret,
            vault::delete_secret,
            vault::restore_version,
            logins::search_index,
            logins::logins,
            logins::login_detail,
            logins::login_reveal,
            logins::login_otp,
            logins::copy_login,
            logins::create_login,
            logins::update_login,
            logins::delete_login,
            logins::set_login_favorite,
            logins::restore_login_password,
            logins::open_login_url,
            logins::generate_password,
            logins::create_login_folder,
            logins::rename_login_folder,
            logins::delete_login_folder,
            vault::settings,
            vault::update_setting,
            vault::save_emergency_kit,
            vault::export_backup,
            vault::tasks,
            vault::task,
            vault::decide_task,
            vault::agents,
            vault::remove_rule
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            let path = prefs_path(&handle)?;
            let (prefs, first_run) = prefs::load_or_init(&path);
            app.manage(system::GlobalMap::default());
            let mut prefs = prefs;
            if system::should_enable_autostart(first_run, cfg!(debug_assertions))
                && prefs.start_at_login
                && let Err(e) = system::sync_autostart(&handle, true)
            {
                // Show it as off (what the OS has), so turning it on retries.
                eprintln!("Drakos start at sign-in: {e}");
                prefs.start_at_login = false;
                let _ = prefs::save(&path, &prefs);
            }
            let errors = apply(&handle, &prefs).unwrap_or_else(|e| e);
            app.manage(StartState {
                // Started at sign-in: stay in the tray, but only if the tray
                // came up; otherwise there'd be no way back to the window.
                hidden: prefs.keep_running
                    && system::has_tray(&handle)
                    && std::env::args().any(|a| a == "--hidden"),
                shown: AtomicBool::new(false),
            });
            window::prepare(&handle, &prefs);
            app.manage(PrefsState {
                path,
                prefs: Mutex::new(prefs),
                errors: Mutex::new(errors),
            });
            let session = Arc::new(Mutex::new(vault::VaultSession::new(
                &data_dir(&handle)?,
                Arc::new(keychain()),
                test_kdf(),
            )));
            app.manage(vault::SessionState(Arc::clone(&session)));
            app.manage(vault::ClipState(
                drakos_platform::clipboard::Clipboard::new(),
            ));
            vault::start_ticker(handle.clone());
            // Lock as the machine suspends, where the OS says so (the ticker's
            // clock check covers the rest).
            let on_sleep = handle.clone();
            drakos_platform::sleep::on_suspend(move || {
                let app = on_sleep.clone();
                // Off the system's notification thread: the session may be busy.
                std::thread::spawn(move || vault::on_suspend(&app));
            });
            let endpoint = Endpoint::for_current_user()?;
            let ready = Arc::new(std::sync::atomic::AtomicBool::new(true));
            app.manage(vault::McpState(Arc::clone(&ready)));
            // A task arrived or changed: the window refreshes Activity.
            let notify = handle.clone();
            let desk = Arc::new(agents::AgentDesk::new(move || {
                let _ = notify.emit("tasks-changed", ());
            }));
            tauri::async_runtime::spawn(async move {
                let ipc = ipc_handler::AppIpc { session, desk };
                let result = serve(endpoint, Arc::new(ipc)).await;
                ready.store(false, std::sync::atomic::Ordering::Relaxed);
                match result {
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
    // A copied secret must not outlive the app on the clipboard.
    if let tauri::RunEvent::Exit = event {
        app.state::<vault::ClipState>().0.clear_now_if_ours();
    }
    #[cfg(target_os = "macos")]
    if let tauri::RunEvent::Reopen { .. } = event {
        window::summon(app);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (app, event);
}
