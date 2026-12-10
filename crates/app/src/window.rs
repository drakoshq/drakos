//! The main window starts hidden. It is coloured from the saved preferences and
//! shown once the UI has painted, so the wrong theme never flashes.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tauri::window::Color;
use tauri::{AppHandle, Manager, Theme};

use crate::prefs::{Prefs, SchemePref};

/// Show the window anyway if the UI hasn't reported in by then.
const FALLBACK: Duration = Duration::from_secs(3);

pub struct StartState {
    /// Started by the OS at sign-in: stay in the tray.
    pub hidden: bool,
    pub shown: AtomicBool,
}

/// Point the native title bar, menus and scrollbars at the chosen scheme.
pub fn apply_theme(app: &AppHandle, prefs: &Prefs) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_theme(match prefs.scheme {
            SchemePref::System => None,
            SchemePref::Light => Some(Theme::Light),
            SchemePref::Dark => Some(Theme::Dark),
        });
    }
}

pub fn prepare(app: &AppHandle, prefs: &Prefs) {
    apply_theme(app, prefs);
    if let Some(w) = app.get_webview_window("main") {
        let light = match prefs.scheme {
            SchemePref::Light => true,
            SchemePref::Dark => false,
            SchemePref::System => matches!(w.theme(), Ok(Theme::Light)),
        };
        let bg = if light {
            Color(255, 255, 255, 255)
        } else {
            Color(10, 10, 10, 255)
        };
        let _ = w.set_background_color(Some(bg));
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(FALLBACK);
        reveal(&handle);
    });
}

/// Show and focus the main window once, unless Drakos started hidden.
pub fn reveal(app: &AppHandle) {
    let start = app.state::<StartState>();
    if start.hidden || start.shown.swap(true, Ordering::SeqCst) {
        return;
    }
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Bring the window forward from the tray, a second launch or a shortcut.
pub fn summon(app: &AppHandle) {
    app.state::<StartState>()
        .shown
        .store(true, Ordering::SeqCst);
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}
