// No console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// Variables that open the web view to a debugger or swap its browser, data
/// folder or channel. Release builds remove them before anything reads them;
/// debug builds keep them, because the e2e suite drives the app through them.
const DEBUG_VARS: [&str; 7] = [
    "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
    "WEBVIEW2_BROWSER_EXECUTABLE_FOLDER",
    "WEBVIEW2_USER_DATA_FOLDER",
    "WEBVIEW2_RELEASE_CHANNEL_PREFERENCE",
    "WEBVIEW2_PIPE_FOR_SCRIPT_DEBUGGER",
    "WEBKIT_INSPECTOR_SERVER",
    "WEBKIT_INSPECTOR_HTTP_SERVER",
];

/// An argument that asks for a remote debugging port.
fn is_debug_arg(arg: &std::ffi::OsStr) -> bool {
    arg.to_string_lossy().contains("--remote-debugging")
}

#[allow(unsafe_code)]
fn remove_debug_vars() {
    for name in DEBUG_VARS {
        // SAFETY: this runs first in `main`, before the app starts any thread,
        // so nothing else can be reading or writing the environment.
        unsafe { std::env::remove_var(name) };
    }
}

fn main() {
    if cfg!(not(debug_assertions)) {
        remove_debug_vars();
        if std::env::args_os().skip(1).any(|a| is_debug_arg(&a)) {
            eprintln!("Drakos doesn't accept remote debugging arguments.");
            std::process::exit(2);
        }
    }
    drakos_app::run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn lists_every_debugging_variable() {
        for name in [
            "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
            "WEBVIEW2_BROWSER_EXECUTABLE_FOLDER",
            "WEBVIEW2_USER_DATA_FOLDER",
            "WEBVIEW2_RELEASE_CHANNEL_PREFERENCE",
            "WEBVIEW2_PIPE_FOR_SCRIPT_DEBUGGER",
            "WEBKIT_INSPECTOR_SERVER",
            "WEBKIT_INSPECTOR_HTTP_SERVER",
        ] {
            assert!(DEBUG_VARS.contains(&name), "{name}");
        }
    }

    #[test]
    #[allow(unsafe_code)]
    fn removes_the_debugging_variables() {
        for name in DEBUG_VARS {
            // SAFETY: no other test reads or writes these variables.
            unsafe { std::env::set_var(name, "x") };
        }
        remove_debug_vars();
        for name in DEBUG_VARS {
            assert!(std::env::var_os(name).is_none(), "{name}");
        }
    }

    #[test]
    fn refuses_remote_debugging_arguments() {
        for arg in [
            "--remote-debugging-port=9222",
            "--remote-debugging-pipe",
            "--remote-debugging-address=0.0.0.0",
            "x--remote-debugging",
        ] {
            assert!(is_debug_arg(OsStr::new(arg)), "{arg}");
        }
        for arg in ["--hidden", "--autostart", "remote-debugging", "--debug"] {
            assert!(!is_debug_arg(OsStr::new(arg)), "{arg}");
        }
    }
}
