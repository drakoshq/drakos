//! What an agent may send. Every check fails with a fixed sentence that never
//! quotes the input.

use drakos_core::agent::{self, InputError};
use drakos_core::vault::{Actor, Env};

#[test]
fn names() {
    assert_eq!(
        agent::name("STRIPE_SECRET_KEY").unwrap(),
        "STRIPE_SECRET_KEY"
    );
    assert_eq!(agent::name(" A1 ").unwrap(), "A1");
    for bad in [
        "",
        "stripe",
        "1KEY",
        "_KEY",
        "KEY-1",
        "KEY 1",
        "KÉY",
        &"A".repeat(129),
    ] {
        assert_eq!(agent::name(bad), Err(InputError::BadName), "{bad}");
    }
}

#[test]
fn environments() {
    assert_eq!(agent::env("development"), Ok(Env::Development));
    assert_eq!(agent::env("Staging"), Ok(Env::Staging));
    assert_eq!(agent::env(" PRODUCTION "), Ok(Env::Production));
    for bad in ["", "dev", "prod", "test"] {
        assert_eq!(agent::env(bad), Err(InputError::BadEnv), "{bad}");
    }
}

#[test]
fn projects() {
    assert_eq!(agent::project("acme").unwrap(), vec!["acme"]);
    assert_eq!(agent::project(" acme / api ").unwrap(), vec!["acme", "api"]);
    for bad in ["", "/", "acme/", "/api", "a/b/c", &"x".repeat(65)] {
        assert_eq!(agent::project(bad), Err(InputError::BadProject), "{bad}");
    }
}

#[test]
fn values() {
    assert!(agent::value("x").is_ok());
    assert!(agent::value(&"x".repeat(agent::MAX_VALUE)).is_ok());
    for bad in [
        String::new(),
        "x".repeat(agent::MAX_VALUE + 1),
        "a\0b".into(),
        // Control characters: JSON writes each as six bytes, so a full-size
        // value of them wouldn't fit in one IPC frame.
        "\u{1}".repeat(agent::MAX_VALUE),
        "a\u{7f}b".into(),
    ] {
        assert_eq!(agent::value(&bad), Err(InputError::BadValue));
    }
    // Tabs and line breaks are fine (PEM keys, JSON blobs).
    assert!(agent::value("-----BEGIN KEY-----\r\nabc\n\tdef").is_ok());
    // The worst value allowed still fits in a frame.
    let worst = "\"".repeat(agent::MAX_VALUE);
    assert!(agent::value(&worst).is_ok());
    // At most doubled by JSON, leaving room for the other fields.
    assert!(serde_json::to_vec(&worst).unwrap().len() < drakos_core::ipc::MAX_FRAME - 16 * 1024);
}

#[test]
fn sites() {
    assert_eq!(agent::site("stripe.com").unwrap(), "stripe.com");
    assert_eq!(
        agent::site("Dashboard.Stripe.com").unwrap(),
        "dashboard.stripe.com"
    );
    assert_eq!(
        agent::site("https://dashboard.stripe.com/apikeys?x=1").unwrap(),
        "dashboard.stripe.com"
    );
    assert_eq!(agent::site("http://localhost:3000/").unwrap(), "localhost");
    for bad in [
        "",
        "https://",
        "stripe com",
        "-a.com",
        "a..com",
        "a.com:x",
        "ünï.com",
        &format!("{}.com", "a".repeat(64)),
    ] {
        assert_eq!(agent::site(bad), Err(InputError::BadSite), "{bad}");
    }
}

#[test]
fn notes_lose_control_characters() {
    assert_eq!(
        agent::note(" Get me a key.\n\tThanks \u{1b}[31m").unwrap(),
        "Get me a key. Thanks [31m"
    );
    assert_eq!(agent::note("").unwrap(), "");
    assert_eq!(
        agent::note(&"é".repeat(agent::MAX_NOTE))
            .unwrap()
            .chars()
            .count(),
        agent::MAX_NOTE
    );
    assert_eq!(
        agent::note(&"é".repeat(agent::MAX_NOTE + 1)),
        Err(InputError::BadNote)
    );
}

#[test]
fn request_names() {
    let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(agent::names(&v(&["A", "B"])).unwrap(), v(&["A", "B"]));
    assert_eq!(agent::names(&v(&[])), Err(InputError::BadNames));
    assert_eq!(agent::names(&v(&["A", "A"])), Err(InputError::BadNames));
    assert_eq!(agent::names(&v(&["A", "b"])), Err(InputError::BadName));
    let eleven: Vec<String> = (0..11).map(|i| format!("K{i}")).collect();
    assert_eq!(agent::names(&eleven), Err(InputError::BadNames));
}

#[test]
fn commands_and_task_ids() {
    assert!(agent::command("npm test").is_ok());
    assert_eq!(agent::command(""), Err(InputError::BadCommand));
    assert_eq!(
        agent::command(&"x".repeat(4097)),
        Err(InputError::BadCommand)
    );
    let id = "00112233445566778899aabbccddeeff";
    assert_eq!(agent::task_id(id).unwrap()[1], 0x11);
    assert_eq!(agent::task_hex(&agent::task_id(id).unwrap()), id);
    for bad in [
        "",
        "0011",
        &id.to_uppercase()[..31],
        &format!("{id}0"),
        "zz112233445566778899aabbccddeeff",
    ] {
        assert_eq!(agent::task_id(bad), Err(InputError::BadTask), "{bad}");
    }
}

#[test]
fn agent_names_are_shown_cleaned() {
    assert_eq!(agent::display_name("claude-code"), "Claude Code");
    assert_eq!(agent::display_name("codex-mcp-client"), "Codex");
    assert_eq!(agent::display_name("Codex"), "Codex");
    assert_eq!(agent::display_name("  cursor\u{0}\n "), "cursor");
    assert_eq!(agent::display_name(""), "Unknown agent");
    assert_eq!(agent::display_name(&"x".repeat(80)).chars().count(), 40);
    assert_eq!(agent::actor("Claude Code"), Actor::Claude);
    assert_eq!(agent::actor("Codex"), Actor::Codex);
    assert_eq!(agent::actor("cursor"), Actor::Agent);
}

#[test]
fn errors_are_fixed_sentences() {
    let secret = "sk_live_DO_NOT_ECHO";
    let errs = [
        agent::name(secret).unwrap_err(),
        agent::env(secret).unwrap_err(),
        agent::project(&format!("{secret}/a/b")).unwrap_err(),
        agent::site(&format!("{secret} x")).unwrap_err(),
        agent::task_id(secret).unwrap_err(),
    ];
    for e in errs {
        let shown = format!("{e} {e:?}");
        assert!(!shown.contains("DO_NOT_ECHO"), "{shown}");
    }
}
