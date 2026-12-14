//! The OS side of preferences: global shortcuts, the tray, start at sign-in
//! and what closing the window does.

use std::collections::BTreeMap;
use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};

use crate::prefs::{Prefs, ShortcutError, ShortcutId};
use crate::window;

/// Global shortcuts and their defaults (must match ui/src/app/shortcuts.ts).
pub const GLOBALS: [(ShortcutId, &str); 2] = [
    (ShortcutId::OpenDrakos, "Mod+Shift+Space"),
    (ShortcutId::GlobalSearch, "Mod+Shift+K"),
];

const TRAY: &str = "main";

/// Linux Wayland sessions don't let apps grab keys globally.
pub fn session_is_wayland(env: impl Fn(&str) -> Option<String>) -> bool {
    env("XDG_SESSION_TYPE").is_some_and(|v| v.eq_ignore_ascii_case("wayland"))
}

/// Turn Drakos on at sign-in only on a release build's first run, so
/// development builds never add themselves to the user's startup items.
pub fn should_enable_autostart(first_run: bool, debug: bool) -> bool {
    first_run && !debug
}

/// `Mod+Shift+K` → `CommandOrControl+Shift+K`.
pub fn accelerator(combo: &str) -> String {
    combo
        .split('+')
        .map(|p| if p == "Mod" { "CommandOrControl" } else { p })
        .collect::<Vec<_>>()
        .join("+")
}

/// The enabled global shortcuts, as (id, accelerator).
pub fn wanted(prefs: &Prefs) -> Vec<(ShortcutId, String)> {
    GLOBALS
        .iter()
        .filter_map(|(id, default)| match prefs.shortcuts.get(id) {
            Some(None) => None,
            Some(Some(c)) => Some((*id, accelerator(c))),
            None => Some((*id, accelerator(default))),
        })
        .collect()
}

/// Register each wanted shortcut with `register`; report the ones that failed.
pub fn register_all(
    wanted: &[(ShortcutId, String)],
    wayland: bool,
    mut register: impl FnMut(&str) -> bool,
) -> BTreeMap<ShortcutId, ShortcutError> {
    let mut errors = BTreeMap::new();
    for (id, acc) in wanted {
        if wayland {
            errors.insert(*id, ShortcutError::Wayland);
        } else if !register(acc) {
            errors.insert(*id, ShortcutError::Taken);
        }
    }
    errors
}

/// A changed global shortcut the OS refused goes back to its previous combo,
/// so the working one keeps working. The other changed globals go back with
/// it: the old set worked together, and half of a swap could leave two
/// shortcuts on one combo. Returns the fixed prefs and what was put back.
pub fn revert_taken(
    old: &Prefs,
    mut new: Prefs,
    errors: &BTreeMap<ShortcutId, ShortcutError>,
) -> (Prefs, Vec<ShortcutId>) {
    let changed: Vec<ShortcutId> = GLOBALS
        .iter()
        .map(|(id, _)| *id)
        .filter(|id| old.shortcuts.get(id) != new.shortcuts.get(id))
        .collect();
    let refused = changed
        .iter()
        .any(|id| errors.get(id) == Some(&ShortcutError::Taken));
    if !refused {
        return (new, Vec::new());
    }
    for id in &changed {
        match old.shortcuts.get(id) {
            Some(c) => new.shortcuts.insert(*id, c.clone()),
            None => new.shortcuts.remove(id),
        };
    }
    (new, changed)
}

/// Which registered shortcut does what.
#[derive(Default)]
pub struct GlobalMap(Mutex<Vec<(Shortcut, ShortcutId)>>);

/// Replace the registered global shortcuts with the ones in `prefs`.
pub fn apply_globals(app: &AppHandle, prefs: &Prefs) -> BTreeMap<ShortcutId, ShortcutError> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let wayland = cfg!(target_os = "linux") && session_is_wayland(|k| std::env::var(k).ok());
    let want = wanted(prefs);
    let errors = register_all(&want, wayland, |acc| {
        acc.parse::<Shortcut>()
            .is_ok_and(|s| gs.register(s).is_ok())
    });
    let live = want
        .iter()
        .filter(|(id, _)| !errors.contains_key(id))
        .filter_map(|(id, acc)| acc.parse::<Shortcut>().ok().map(|s| (s, *id)))
        .collect();
    *app.state::<GlobalMap>()
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = live;
    errors
}

/// Handler for the global shortcut plugin.
pub fn on_global(app: &AppHandle, shortcut: &Shortcut, event: ShortcutEvent) {
    if event.state() != ShortcutState::Pressed {
        return;
    }
    let id = {
        let map = app.state::<GlobalMap>();
        let map = map.0.lock().unwrap_or_else(|e| e.into_inner());
        map.iter().find(|(s, _)| s == shortcut).map(|(_, id)| *id)
    };
    match id {
        Some(ShortcutId::OpenDrakos) => window::summon(app),
        Some(ShortcutId::GlobalSearch) => {
            window::summon(app);
            let _ = app.emit("open-search", ());
        }
        _ => {}
    }
}

/// Show or remove the tray icon (Open Drakos, Lock, Quit).
pub fn set_tray(app: &AppHandle, on: bool) -> tauri::Result<()> {
    if !on {
        let _ = app.remove_tray_by_id(TRAY);
        return Ok(());
    }
    if app.tray_by_id(TRAY).is_some() {
        return Ok(());
    }
    let open = MenuItem::with_id(app, "open", "Open Drakos", true, None::<&str>)?;
    let lock = MenuItem::with_id(app, "lock", "Lock", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &lock, &sep, &quit])?;
    let mut tray = TrayIconBuilder::with_id(TRAY)
        .tooltip("Drakos")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "open" => window::summon(app),
            "lock" => {
                // Off the menu's (main) thread: an unlock in progress holds the session.
                let app = app.clone();
                std::thread::spawn(move || crate::vault::lock_and_notify(&app));
            }
            // Not while the only copy of a new Secret Key is in memory.
            "quit" => crate::vault::quit_or_keep_key(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = e
            {
                window::summon(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

/// The tray icon is up (it can fail to start, e.g. without a system tray).
pub fn has_tray(app: &AppHandle) -> bool {
    app.tray_by_id(TRAY).is_some()
}

/// Make the OS sign-in item match `want`. Errors if the OS refuses.
pub fn sync_autostart(app: &AppHandle, want: bool) -> Result<(), String> {
    use tauri_plugin_autostart::ManagerExt;
    let m = app.autolaunch();
    let on = m.is_enabled().map_err(|e| e.to_string())?;
    match (want, on) {
        (true, false) => m.enable().map_err(|e| e.to_string()),
        (false, true) => m.disable().map_err(|e| e.to_string()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wayland_reports_without_registering() {
        let env = |k: &str| (k == "XDG_SESSION_TYPE").then(|| "wayland".to_string());
        assert!(session_is_wayland(env));
        assert!(!session_is_wayland(
            |k: &str| (k == "XDG_SESSION_TYPE").then(|| "x11".to_string())
        ));
        assert!(!session_is_wayland(|_: &str| None));

        let want = wanted(&Prefs::default());
        let mut calls = 0;
        let errors = register_all(&want, true, |_| {
            calls += 1;
            true
        });
        assert_eq!(calls, 0);
        assert_eq!(
            errors.get(&ShortcutId::OpenDrakos),
            Some(&ShortcutError::Wayland)
        );
        assert_eq!(
            errors.get(&ShortcutId::GlobalSearch),
            Some(&ShortcutError::Wayland)
        );
    }

    #[test]
    fn taken_global_shortcut_reports_error() {
        let want = wanted(&Prefs::default());
        let errors = register_all(&want, false, |acc| acc != "CommandOrControl+Shift+K");
        assert_eq!(
            errors.get(&ShortcutId::GlobalSearch),
            Some(&ShortcutError::Taken)
        );
        assert!(!errors.contains_key(&ShortcutId::OpenDrakos));
    }

    #[test]
    fn defaults_overrides_and_off() {
        assert_eq!(
            wanted(&Prefs::default()),
            vec![
                (
                    ShortcutId::OpenDrakos,
                    "CommandOrControl+Shift+Space".to_string()
                ),
                (
                    ShortcutId::GlobalSearch,
                    "CommandOrControl+Shift+K".to_string()
                ),
            ]
        );
        let mut p = Prefs::default();
        p.shortcuts.insert(ShortcutId::OpenDrakos, None);
        p.shortcuts
            .insert(ShortcutId::GlobalSearch, Some("Alt+F5".into()));
        assert_eq!(
            wanted(&p),
            vec![(ShortcutId::GlobalSearch, "Alt+F5".to_string())]
        );
    }

    #[test]
    fn a_taken_new_global_keeps_the_old_one() {
        let old = Prefs::default();
        let mut new = Prefs::default();
        new.shortcuts
            .insert(ShortcutId::GlobalSearch, Some("Mod+Shift+J".into()));
        new.contrast = 120;
        let errors = BTreeMap::from([(ShortcutId::GlobalSearch, ShortcutError::Taken)]);
        let (fixed, reverted) = revert_taken(&old, new, &errors);
        assert!(!fixed.shortcuts.contains_key(&ShortcutId::GlobalSearch));
        assert_eq!(fixed.contrast, 120, "other changes stay");
        assert_eq!(reverted, vec![ShortcutId::GlobalSearch]);
    }

    /// Reset all, where one default is taken by another app: the swap that
    /// worked comes back whole, never Search and Open Drakos on one combo.
    #[test]
    fn a_refused_reset_puts_every_changed_global_back() {
        let mut old = Prefs::default();
        old.shortcuts
            .insert(ShortcutId::GlobalSearch, Some("Mod+Shift+J".into()));
        old.shortcuts
            .insert(ShortcutId::OpenDrakos, Some("Mod+Shift+K".into()));
        let errors = BTreeMap::from([(ShortcutId::OpenDrakos, ShortcutError::Taken)]);
        let (fixed, reverted) = revert_taken(&old, Prefs::default(), &errors);
        assert_eq!(fixed.shortcuts, old.shortcuts);
        assert_eq!(reverted.len(), 2);
        let combos: Vec<String> = wanted(&fixed).into_iter().map(|(_, c)| c).collect();
        assert_ne!(combos[0], combos[1]);
    }

    #[test]
    fn an_unchanged_taken_global_is_left_alone() {
        let old = Prefs::default();
        let errors = BTreeMap::from([(ShortcutId::OpenDrakos, ShortcutError::Taken)]);
        let (fixed, reverted) = revert_taken(&old, Prefs::default(), &errors);
        assert_eq!(fixed, Prefs::default());
        assert!(reverted.is_empty());
    }

    #[test]
    fn accelerator_maps_mod() {
        assert_eq!(accelerator("Mod+Comma"), "CommandOrControl+Comma");
        assert_eq!(accelerator("Alt+Shift+Space"), "Alt+Shift+Space");
    }

    #[test]
    fn release_first_run_enables_autostart_debug_does_not() {
        assert!(should_enable_autostart(true, false));
        assert!(!should_enable_autostart(true, true));
        assert!(!should_enable_autostart(false, false));
    }
}
