use std::io;
use std::path::Path;
use std::process::Command;

use drakos_cli::path::{Action, render, run, unsupported};

const DIR: &str = r"C:\Users\me\AppData\Local\Drakos\bin";

#[test]
fn status_exits_0_on_the_path_and_1_off_it() {
    assert_eq!(render(Action::Status, DIR, Ok(true)).1, 0);
    assert_eq!(
        render(Action::Status, DIR, Ok(false)),
        (format!(r"{DIR} isn't on your user PATH."), 1)
    );
}

#[test]
fn add_and_remove_succeed_whether_or_not_anything_changed() {
    for action in [Action::Add, Action::Remove] {
        assert_eq!(render(action, DIR, Ok(true)).1, 0);
        assert_eq!(render(action, DIR, Ok(false)).1, 0);
    }
    let (line, _) = render(Action::Add, DIR, Ok(true));
    assert!(line.contains("restart"), "{line}");
}

#[test]
fn errors_exit_2() {
    for action in [Action::Add, Action::Remove, Action::Status] {
        let err = io::Error::from(io::ErrorKind::PermissionDenied);
        assert_eq!(render(action, DIR, Err(err)).1, 2);
    }
}

#[test]
fn refuses_a_relative_folder() {
    for action in [Action::Add, Action::Remove, Action::Status] {
        assert_eq!(run(action, Path::new(r"tools\bin")).1, 2);
    }
}

#[test]
fn unsupported_systems_get_one_sentence() {
    let line = unsupported("/opt/drakos/bin");
    assert_eq!(line.lines().count(), 1);
    assert!(line.contains("/opt/drakos/bin"));
}

/// Read-only: asks about a folder that can't be on anyone's PATH.
#[test]
fn the_command_reports_status() {
    let dir = std::env::temp_dir().join("drakos-path-test-not-on-path");
    let out = Command::new(env!("CARGO_BIN_EXE_drakos"))
        .args(["path", "status", "--dir"])
        .arg(&dir)
        .output()
        .unwrap();
    let code = out.status.code();
    if cfg!(windows) {
        assert_eq!(code, Some(1), "{}", String::from_utf8_lossy(&out.stdout));
    } else {
        assert_eq!(code, Some(2));
    }
}
