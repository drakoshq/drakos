//! `drakos path add|remove|status`: put the folder holding `drakos` on the
//! user PATH, so terminals and agents can run it by name. Windows only; on
//! other systems it says how to do it yourself.

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Add,
    Remove,
    Status,
}

/// The folder that holds the running `drakos`, as Windows writes paths (no
/// `\\?\` prefix).
pub fn own_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.to_path_buf();
    Some(match dir.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(rest) if !rest.starts_with(r"UNC\") => PathBuf::from(rest),
        _ => dir,
    })
}

/// The line to print and the exit code. `status`: 0 on the PATH, 1 not.
/// Errors: 2.
pub fn run(action: Action, dir: &Path) -> (String, i32) {
    // A relative entry would make PATH depend on the current folder.
    if !dir.is_absolute() {
        return ("The folder must be a full path.".to_string(), 2);
    }
    let Some(dir) = dir.to_str() else {
        return ("Couldn't read the folder's name.".to_string(), 2);
    };
    // A ; would split it into two PATH entries.
    if !drakos_platform::user_path::is_valid_entry(dir) {
        return ("The folder's name can't contain ; or \".".to_string(), 2);
    }
    platform(action, dir)
}

#[cfg(windows)]
fn platform(action: Action, dir: &str) -> (String, i32) {
    use drakos_platform::user_path;
    let result = match action {
        Action::Add => user_path::add(dir),
        Action::Remove => user_path::remove(dir),
        Action::Status => user_path::is_on_path(dir),
    };
    render(action, dir, result)
}

#[cfg(not(windows))]
fn platform(_: Action, dir: &str) -> (String, i32) {
    (unsupported(dir), 2)
}

/// What to say on systems where `drakos path` doesn't change anything.
pub fn unsupported(dir: &str) -> String {
    format!("Add {dir} to PATH in your shell profile, for example: export PATH=\"{dir}:$PATH\"")
}

/// The line and exit code for an outcome: `Ok(true)` means added, removed
/// or on the PATH.
pub fn render(action: Action, dir: &str, result: std::io::Result<bool>) -> (String, i32) {
    match (action, result) {
        (Action::Add, Ok(true)) => (
            format!(
                "Added {dir} to your user PATH. Terminals that are already open won't see it until you restart them."
            ),
            0,
        ),
        (Action::Add, Ok(false)) => (format!("{dir} is already on your user PATH."), 0),
        (Action::Remove, Ok(true)) => (format!("Removed {dir} from your user PATH."), 0),
        (Action::Remove, Ok(false)) => (format!("{dir} isn't on your user PATH."), 0),
        (Action::Status, Ok(true)) => (format!("{dir} is on your user PATH."), 0),
        (Action::Status, Ok(false)) => (format!("{dir} isn't on your user PATH."), 1),
        (Action::Status, Err(e)) => (format!("Couldn't read your user PATH: {e}"), 2),
        (_, Err(e)) => (format!("Couldn't change your user PATH: {e}"), 2),
    }
}
