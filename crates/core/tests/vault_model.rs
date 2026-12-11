//! Projects, secrets, history and inheritance on top of the vault file, and the
//! `.env` rules the Add dialog previews.

use std::path::PathBuf;

use drakos_core::crypto::KdfParams;
use drakos_core::vault::{Actor, Env, ModelError, Store, Vault};
use zeroize::Zeroizing;

const PW: &str = "correct horse battery staple";

fn p(path: &str) -> Vec<String> {
    path.split('/').map(String::from).collect()
}

fn z(s: &str) -> Zeroizing<String> {
    Zeroizing::new(s.to_string())
}

fn entries(pairs: &[(&str, &str)]) -> Vec<(String, Zeroizing<String>)> {
    pairs.iter().map(|(n, v)| (n.to_string(), z(v))).collect()
}

struct T {
    _dir: tempfile::TempDir,
    path: PathBuf,
}

fn new_vault() -> (T, Vault, drakos_core::crypto::SecretKey) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.drakos");
    let (v, sk) = Vault::create(&path, PW, KdfParams::FLOOR).unwrap();
    (T { _dir: dir, path }, v, sk)
}

fn reopen(t: &T, sk: &drakos_core::crypto::SecretKey) -> Vault {
    Vault::unlock(Store::open(&t.path).unwrap(), PW, sk).unwrap()
}

fn names(rows: &[drakos_core::vault::SecretRow]) -> Vec<&str> {
    rows.iter().map(|r| r.name.as_str()).collect()
}

#[test]
fn new_vault_has_no_projects_and_default_settings() {
    let (_t, v, _) = new_vault();
    assert!(v.tree().is_empty());
    assert_eq!(v.name(), "My vault");
    let s = v.settings();
    assert_eq!(
        (
            s.auto_lock_minutes,
            s.lock_on_sleep,
            s.clipboard_clear_seconds
        ),
        (5, true, 30)
    );
    assert_eq!(s.default_agent, "Claude Code");
    assert!(!s.run_commands);
    assert!(!s.password_changed_at.is_empty());
    assert!(v.search_index().is_empty());
}

#[test]
fn create_nested_project_and_inherit() {
    let (_t, mut v, _) = new_vault();
    v.create_project(None, "acme").unwrap();
    v.create_project(Some(&p("acme")), "api").unwrap();
    v.add(
        &p("acme"),
        Env::Production,
        entries(&[
            ("SENTRY_DSN", "https://parent"),
            ("NEXT_PUBLIC_URL", "https://acme.test"),
        ]),
        Actor::You,
    )
    .unwrap();
    v.add(
        &p("acme/api"),
        Env::Development,
        entries(&[("DATABASE_URL", "postgres://dev")]),
        Actor::Claude,
    )
    .unwrap();

    let view = v.view(&p("acme/api")).unwrap();
    assert_eq!(view.path, p("acme/api"));
    assert_eq!(names(&view.own), ["DATABASE_URL"]);
    assert_eq!(view.inherited.from.as_deref(), Some("acme"));
    assert_eq!(
        names(&view.inherited.secrets),
        ["NEXT_PUBLIC_URL", "SENTRY_DSN"]
    );
    assert_eq!(
        &*v.value(&p("acme/api"), "SENTRY_DSN", Env::Production)
            .unwrap(),
        "https://parent"
    );

    // Defining it locally hides the parent's.
    v.add(
        &p("acme/api"),
        Env::Production,
        entries(&[("SENTRY_DSN", "https://own")]),
        Actor::You,
    )
    .unwrap();
    let view = v.view(&p("acme/api")).unwrap();
    assert_eq!(names(&view.own), ["DATABASE_URL", "SENTRY_DSN"]);
    assert_eq!(names(&view.inherited.secrets), ["NEXT_PUBLIC_URL"]);
    assert_eq!(
        &*v.value(&p("acme/api"), "SENTRY_DSN", Env::Production)
            .unwrap(),
        "https://own"
    );

    // A top-level project inherits nothing.
    let top = v.view(&p("acme")).unwrap();
    assert_eq!(top.inherited.from, None);
    assert!(top.inherited.secrets.is_empty());

    // Counts include subfolders, as the sidebar shows them.
    let tree = v.tree();
    assert_eq!(tree.len(), 1);
    assert_eq!((tree[0].name.as_str(), tree[0].count), ("acme", 4));
    assert_eq!(
        (tree[0].children[0].name.as_str(), tree[0].children[0].count),
        ("api", 2)
    );
}

#[test]
fn json_matches_the_ui_types() {
    let (_t, mut v, _) = new_vault();
    v.create_project(None, "acme").unwrap();
    v.add(
        &p("acme"),
        Env::Staging,
        entries(&[("API_TOKEN", "x")]),
        Actor::Extension,
    )
    .unwrap();
    let view = serde_json::to_value(v.view(&p("acme")).unwrap()).unwrap();
    let row = &view["own"][0];
    assert_eq!(row["name"], "API_TOKEN");
    assert_eq!(
        row["set"],
        serde_json::json!({"Development": false, "Staging": true, "Production": false})
    );
    assert_eq!(row["by"], "Extension");
    assert!(row["updatedAt"].as_str().unwrap().ends_with('Z'));
    assert_eq!(
        view["inherited"],
        serde_json::json!({"from": null, "secrets": []})
    );
    assert_eq!(
        view["missing"],
        serde_json::json!({"Development": 1, "Staging": 0, "Production": 1})
    );

    let detail = serde_json::to_value(v.detail(&p("acme"), "API_TOKEN").unwrap()).unwrap();
    assert_eq!(detail["lastUsedAt"], serde_json::Value::Null);
    assert_eq!(detail["history"][0]["kind"], "added");
    assert_eq!(detail["history"][0]["envs"], serde_json::json!(["Staging"]));
    assert!(detail["history"][0].get("site").is_none());

    let tree = serde_json::to_value(v.tree()).unwrap();
    assert_eq!(
        tree,
        serde_json::json!([{"name": "acme", "count": 1, "children": []}])
    );
    let search = serde_json::to_value(v.search_index()).unwrap();
    assert_eq!(search[0]["path"], serde_json::json!(["acme"]));

    let settings = serde_json::to_value(v.settings()).unwrap();
    assert_eq!(settings["autoLockMinutes"], 5);
}

#[test]
fn missing_counts_per_env() {
    let (_t, mut v, _) = new_vault();
    v.create_project(None, "acme").unwrap();
    v.create_project(Some(&p("acme")), "api").unwrap();
    v.add(
        &p("acme"),
        Env::Production,
        entries(&[("A", "1")]),
        Actor::You,
    )
    .unwrap();
    v.add(
        &p("acme/api"),
        Env::Development,
        entries(&[("B", "1")]),
        Actor::You,
    )
    .unwrap();
    v.add(
        &p("acme/api"),
        Env::Production,
        entries(&[("B", "2")]),
        Actor::You,
    )
    .unwrap();
    let view = v.view(&p("acme/api")).unwrap();
    // A: Prod only (inherited). B: Dev + Prod.
    assert_eq!(
        (
            view.missing.development,
            view.missing.staging,
            view.missing.production
        ),
        (1, 2, 0)
    );
}

#[test]
fn add_twice_keeps_history() {
    let (_t, mut v, _) = new_vault();
    v.create_project(None, "acme").unwrap();
    v.add(
        &p("acme"),
        Env::Production,
        entries(&[("STRIPE_KEY", "first")]),
        Actor::You,
    )
    .unwrap();
    v.add(
        &p("acme"),
        Env::Production,
        entries(&[("STRIPE_KEY", "second")]),
        Actor::Claude,
    )
    .unwrap();
    assert_eq!(
        &*v.value(&p("acme"), "STRIPE_KEY", Env::Production).unwrap(),
        "second"
    );
    let d = v.detail(&p("acme"), "STRIPE_KEY").unwrap();
    let kinds: Vec<_> = d
        .history
        .iter()
        .map(|h| (format!("{:?}", h.kind), h.by))
        .collect();
    assert_eq!(
        kinds,
        [
            ("Rotated".to_string(), Actor::Claude),
            ("Added".to_string(), Actor::You)
        ]
    );
    assert_eq!(
        v.history_values(&p("acme"), "STRIPE_KEY", Env::Production)
            .unwrap()
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>(),
        ["first", "second"]
    );
    let row = &v.view(&p("acme")).unwrap().own[0];
    assert_eq!(row.by, Actor::Claude);
}

#[test]
fn restore_appends() {
    let (_t, mut v, _) = new_vault();
    v.create_project(None, "acme").unwrap();
    v.add(
        &p("acme"),
        Env::Development,
        entries(&[("TOKEN", "one")]),
        Actor::You,
    )
    .unwrap();
    v.set_value(&p("acme"), "TOKEN", Env::Development, z("two"), Actor::You)
        .unwrap();
    v.restore(&p("acme"), "TOKEN", Env::Development, 0).unwrap();
    assert_eq!(
        &*v.value(&p("acme"), "TOKEN", Env::Development).unwrap(),
        "one"
    );
    let all = v
        .history_values(&p("acme"), "TOKEN", Env::Development)
        .unwrap();
    assert_eq!(
        all.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
        ["one", "two", "one"]
    );
    assert_eq!(
        v.restore(&p("acme"), "TOKEN", Env::Development, 9)
            .unwrap_err(),
        ModelError::NotFound
    );
}

#[test]
fn delete_project_with_children_refused() {
    let (_t, mut v, _) = new_vault();
    v.create_project(None, "acme").unwrap();
    v.create_project(Some(&p("acme")), "api").unwrap();
    v.add(
        &p("acme/api"),
        Env::Development,
        entries(&[("X", "1")]),
        Actor::You,
    )
    .unwrap();
    assert_eq!(
        v.delete_project(&p("acme")).unwrap_err(),
        ModelError::HasSubfolders
    );
    v.delete_project(&p("acme/api")).unwrap();
    assert!(
        v.search_index().is_empty(),
        "a deleted project's secrets go with it"
    );
    v.delete_project(&p("acme")).unwrap();
    assert!(v.tree().is_empty());
    assert_eq!(v.view(&p("acme")).unwrap_err(), ModelError::NotFound);
}

#[test]
fn sibling_names_unique_case_insensitive() {
    let (_t, mut v, _) = new_vault();
    v.create_project(None, "acme").unwrap();
    assert_eq!(
        v.create_project(None, "ACME").unwrap_err(),
        ModelError::NameTaken
    );
    v.create_project(Some(&p("acme")), "acme").unwrap(); // different parent: fine
    v.create_project(None, "harbor").unwrap();
    assert_eq!(
        v.rename_project(&p("harbor"), "Acme").unwrap_err(),
        ModelError::NameTaken
    );
    v.rename_project(&p("harbor"), "Harbor").unwrap(); // its own name in another case
    assert_eq!(
        v.tree().iter().map(|n| n.name.as_str()).collect::<Vec<_>>(),
        ["acme", "Harbor"]
    );
    for bad in ["", "a/b", &"x".repeat(65)] {
        assert_eq!(
            v.create_project(None, bad).unwrap_err(),
            ModelError::BadProjectName,
            "{bad:?}"
        );
    }
    assert_eq!(
        v.create_project(Some(&p("acme/acme")), "deep").unwrap_err(),
        ModelError::TooDeep
    );
}

#[test]
fn rename_vault_persists_after_reopen() {
    let (t, mut v, sk) = new_vault();
    v.rename("Work").unwrap();
    assert_eq!(v.rename("  ").unwrap_err(), ModelError::NameNeeded);
    let mut s = v.settings().clone();
    s.auto_lock_minutes = 15;
    s.clipboard_clear_seconds = 90;
    v.update_settings(s).unwrap();
    drop(v);
    let v = reopen(&t, &sk);
    assert_eq!(v.name(), "Work");
    assert_eq!(
        (
            v.settings().auto_lock_minutes,
            v.settings().clipboard_clear_seconds
        ),
        (15, 90)
    );
}

#[test]
fn values_survive_reopen() {
    let (t, mut v, sk) = new_vault();
    v.create_project(None, "acme").unwrap();
    v.create_project(Some(&p("acme")), "api").unwrap();
    v.add(
        &p("acme/api"),
        Env::Staging,
        entries(&[("MULTI", "line one\nline two"), ("UNICODE", "café ✓")]),
        Actor::Codex,
    )
    .unwrap();
    v.add(
        &p("acme/api"),
        Env::Staging,
        entries(&[("MULTI", "replaced")]),
        Actor::You,
    )
    .unwrap();
    drop(v);
    let v = reopen(&t, &sk);
    assert_eq!(
        &*v.value(&p("acme/api"), "UNICODE", Env::Staging).unwrap(),
        "café ✓"
    );
    assert_eq!(
        &*v.value(&p("acme/api"), "MULTI", Env::Staging).unwrap(),
        "replaced"
    );
    assert_eq!(
        v.history_values(&p("acme/api"), "MULTI", Env::Staging)
            .unwrap()[0]
            .as_str(),
        "line one\nline two"
    );
    assert_eq!(
        v.value(&p("acme/api"), "MULTI", Env::Production)
            .unwrap_err(),
        ModelError::NotFound
    );
    let own = v.view(&p("acme/api")).unwrap().own;
    assert_eq!(names(&own), ["MULTI", "UNICODE"]);
    assert_eq!((own[0].by, own[1].by), (Actor::You, Actor::Codex));
}

#[test]
fn delete_secret() {
    let (t, mut v, sk) = new_vault();
    v.create_project(None, "acme").unwrap();
    v.add(
        &p("acme"),
        Env::Staging,
        entries(&[("A", "1"), ("B", "2")]),
        Actor::You,
    )
    .unwrap();
    v.delete_secret(&p("acme"), "A").unwrap();
    assert_eq!(
        v.delete_secret(&p("acme"), "A").unwrap_err(),
        ModelError::NotFound
    );
    drop(v);
    let v = reopen(&t, &sk);
    assert_eq!(names(&v.view(&p("acme")).unwrap().own), ["B"]);
}

/// (line, name, status) entries and (line, message) errors.
type Preview = (Vec<(usize, String, String)>, Vec<(usize, String)>);

// ---- .env -----------------------------------------------------------------

fn preview(v: &Vault, path: &str, text: &str) -> Preview {
    let pv = v.preview_env(&p(path), Env::Development, text);
    let json = serde_json::to_value(&pv).unwrap();
    assert!(json.get("entries").is_some() && json.get("errors").is_some());
    (
        pv.entries
            .iter()
            .map(|e| (e.line, e.name.clone(), format!("{:?}", e.status)))
            .collect(),
        pv.errors
            .iter()
            .map(|e| (e.line, e.message.clone()))
            .collect(),
    )
}

#[test]
fn env_preview_matches_fake() {
    let (_t, mut v, _) = new_vault();
    v.create_project(None, "acme").unwrap();
    v.add(
        &p("acme"),
        Env::Development,
        entries(&[("DATABASE_URL", "x")]),
        Actor::You,
    )
    .unwrap();
    let text = "# comment\n\nexport DATABASE_URL=postgres://new\nNEW_KEY=abc\nlower=1\nEMPTY=\nNOEQUALS\nNEW_KEY=again\r\n";
    let (entries, errors) = preview(&v, "acme", text);
    assert_eq!(
        entries,
        [
            (3, "DATABASE_URL".into(), "Replaces".into()),
            (4, "NEW_KEY".into(), "New".into())
        ]
    );
    assert_eq!(
        errors,
        [
            (5, "Line 5: use A–Z, 0–9 and _".into()),
            (6, "Line 6 has no value".into()),
            (7, "Line 7 has no value".into()),
            (8, "Line 8 repeats NEW_KEY".into()),
        ]
    );
    let json = serde_json::to_value(v.preview_env(&p("acme"), Env::Development, "A=1")).unwrap();
    assert_eq!(json["entries"][0]["status"], "new");
}

#[test]
fn env_quotes_and_comments() {
    use drakos_core::vault::dotenv;
    let parsed = dotenv::parse(
        "A=\"two words\"\nB='single # not a comment'\nC=plain # dropped\nD=keep#hash\nE=\"line\\nbreak \\\"q\\\"\" # c\nF=\"unclosed\nG=  spaced  \nH=''\n",
    );
    let got: Vec<_> = parsed
        .entries
        .iter()
        .map(|e| (e.name.as_str(), e.value.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            ("A", "two words"),
            ("B", "single # not a comment"),
            ("C", "plain"),
            ("D", "keep#hash"),
            ("E", "line\nbreak \"q\""),
            ("G", "spaced"),
        ]
    );
    let errs: Vec<_> = parsed
        .errors
        .iter()
        .map(|e| (e.line, e.message.as_str()))
        .collect();
    assert_eq!(
        errs,
        [
            (6, "Line 6: missing closing quote"),
            (8, "Line 8 has no value")
        ]
    );
}

#[test]
fn env_rejects_what_it_would_otherwise_mangle() {
    use drakos_core::vault::dotenv;
    let parsed = dotenv::parse(
        "A=\"ok\"junk\nB='ok'junk\nC=\"ok\"  # fine\nD='ok' # fine\nE=\"a\\qb\"\nF= # disabled\nG=#literal\nH=\"a\\\\b\"\n",
    );
    let got: Vec<_> = parsed
        .entries
        .iter()
        .map(|e| (e.name.as_str(), e.value.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            ("C", "ok"),
            ("D", "ok"),
            ("E", "a\\qb"),
            ("G", "#literal"),
            ("H", "a\\b")
        ]
    );
    let errs: Vec<_> = parsed
        .errors
        .iter()
        .map(|e| (e.line, e.message.as_str()))
        .collect();
    assert_eq!(
        errs,
        [
            (1, "Line 1: text after the closing quote"),
            (2, "Line 2: text after the closing quote"),
            (6, "Line 6 has no value"),
        ]
    );
}

#[test]
fn env_preview_replaces_only_in_the_chosen_env() {
    let (_t, mut v, _) = new_vault();
    v.create_project(None, "acme").unwrap();
    v.add(
        &p("acme"),
        Env::Development,
        entries(&[("TOKEN", "x")]),
        Actor::You,
    )
    .unwrap();
    let status = |env| {
        serde_json::to_value(v.preview_env(&p("acme"), env, "TOKEN=y")).unwrap()["entries"][0]
            ["status"]
            .clone()
    };
    assert_eq!(status(Env::Development), "replaces");
    assert_eq!(status(Env::Production), "new");
}

#[test]
fn separate_edits_stay_separate_in_history() {
    let (_t, mut v, _) = new_vault();
    v.create_project(None, "acme").unwrap();
    // Two writes in the same second, by the same actor, in two environments.
    for env in [Env::Development, Env::Production] {
        v.add(&p("acme"), env, entries(&[("TOKEN", "x")]), Actor::You)
            .unwrap();
    }
    let detail = serde_json::to_value(v.detail(&p("acme"), "TOKEN").unwrap()).unwrap();
    let history = detail["history"].as_array().unwrap();
    assert_eq!(history.len(), 2);
    for h in history {
        assert_eq!(h["envs"].as_array().unwrap().len(), 1);
        assert_eq!(h["versions"].as_array().unwrap().len(), 1);
    }
}

#[test]
fn env_limits() {
    let (_t, mut v, _) = new_vault();
    v.create_project(None, "acme").unwrap();
    let many: String = (0..1001).map(|i| format!("K{i}=v\n")).collect();
    let (entries, errors) = preview(&v, "acme", &many);
    assert!(entries.is_empty());
    assert_eq!(errors, [(1001, "Paste up to 1,000 lines".into())]);

    let exactly: String = (0..1000).map(|i| format!("K{i}=v\n")).collect();
    assert_eq!(preview(&v, "acme", &exactly).0.len(), 1000);

    let long = format!("BIG={}\nSMALL=1", "x".repeat(64 * 1024 + 1));
    let (entries, errors) = preview(&v, "acme", &long);
    assert_eq!(entries, [(2, "SMALL".into(), "New".into())]);
    assert_eq!(errors, [(1, "Line 1: value too long".into())]);

    let started = std::time::Instant::now();
    let huge = format!("HUGE={}", "y".repeat(10 * 1024 * 1024));
    assert_eq!(preview(&v, "acme", &huge).1.len(), 1);
    assert!(
        started.elapsed().as_secs() < 2,
        "a 10 MB paste took {:?}",
        started.elapsed()
    );

    let err = v
        .add(
            &p("acme"),
            Env::Development,
            entries_owned("BIG", &"x".repeat(64 * 1024 + 1)),
            Actor::You,
        )
        .unwrap_err();
    assert_eq!(err, ModelError::ValueTooLong);
    assert_eq!(err.to_string(), "Value too long");
    assert_eq!(
        v.add(
            &p("acme"),
            Env::Development,
            entries_owned("E", ""),
            Actor::You
        )
        .unwrap_err(),
        ModelError::NoValue
    );
}

fn entries_owned(n: &str, v: &str) -> Vec<(String, Zeroizing<String>)> {
    vec![(n.to_string(), z(v))]
}

#[test]
fn names_validated() {
    let (_t, mut v, _) = new_vault();
    v.create_project(None, "acme").unwrap();
    for bad in [
        "lower",
        "1STARTS_WITH_DIGIT",
        "HAS-DASH",
        "",
        "SPACE NAME",
        &format!("A{}", "B".repeat(128)),
    ] {
        assert_eq!(
            v.add(
                &p("acme"),
                Env::Development,
                entries_owned(bad, "v"),
                Actor::You
            )
            .unwrap_err(),
            ModelError::BadSecretName,
            "{bad:?}"
        );
    }
    v.add(
        &p("acme"),
        Env::Development,
        entries_owned(&format!("A{}", "B".repeat(127)), "v"),
        Actor::You,
    )
    .unwrap();
    // A failed batch writes nothing.
    assert!(
        v.add(
            &p("acme"),
            Env::Development,
            entries(&[("GOOD", "1"), ("bad", "2")]),
            Actor::You
        )
        .is_err()
    );
    assert_eq!(v.view(&p("acme")).unwrap().own.len(), 1);
    // Repeats within one batch are refused too.
    assert_eq!(
        v.add(
            &p("acme"),
            Env::Development,
            entries(&[("SAME", "1"), ("SAME", "2")]),
            Actor::You
        )
        .unwrap_err(),
        ModelError::Repeated
    );
    assert_eq!(
        v.add(
            &p("nope"),
            Env::Development,
            entries(&[("A", "1")]),
            Actor::You
        )
        .unwrap_err(),
        ModelError::NotFound
    );
}

#[test]
fn error_messages_never_contain_values() {
    let (_t, mut v, _) = new_vault();
    v.create_project(None, "acme").unwrap();
    let canary = "sk_live_canary_value_9";
    let errs = [
        v.add(
            &p("acme"),
            Env::Development,
            entries(&[("bad", canary)]),
            Actor::You,
        )
        .unwrap_err(),
        v.add(
            &p("acme"),
            Env::Development,
            entries(&[("X", &format!("{canary}{}", "x".repeat(70_000)))]),
            Actor::You,
        )
        .unwrap_err(),
    ];
    for e in errs {
        assert!(!e.to_string().contains(canary) && !format!("{e:?}").contains(canary));
    }
}

#[test]
#[cfg_attr(debug_assertions, ignore = "timing: run with --release -- --ignored")]
fn ten_thousand_secrets_view_under_100ms() {
    let (_t, mut v, _) = new_vault();
    v.create_project(None, "acme").unwrap();
    v.create_project(Some(&p("acme")), "api").unwrap();
    let batch: Vec<_> = (0..5000).map(|i| (format!("PARENT_{i}"), z("v"))).collect();
    v.add(&p("acme"), Env::Production, batch, Actor::You)
        .unwrap();
    let batch: Vec<_> = (0..5000).map(|i| (format!("CHILD_{i}"), z("v"))).collect();
    v.add(&p("acme/api"), Env::Production, batch, Actor::You)
        .unwrap();
    let started = std::time::Instant::now();
    let view = v.view(&p("acme/api")).unwrap();
    let tree = v.tree();
    let elapsed = started.elapsed();
    assert_eq!(
        (view.own.len(), view.inherited.secrets.len(), tree[0].count),
        (5000, 5000, 10_000)
    );
    assert!(elapsed.as_millis() < 100, "view took {elapsed:?}");
}

#[test]
fn add_env_uses_the_parsed_values() {
    let (_t, mut v, _) = new_vault();
    v.create_project(None, "acme").unwrap();
    let n = v
        .add_env(
            &p("acme"),
            Env::Staging,
            "A=\"quoted value\"\nexport B=plain # note\n",
            Actor::You,
        )
        .unwrap();
    assert_eq!(n, 2);
    assert_eq!(
        &*v.value(&p("acme"), "A", Env::Staging).unwrap(),
        "quoted value"
    );
    assert_eq!(&*v.value(&p("acme"), "B", Env::Staging).unwrap(), "plain");
    // Any line with an error: nothing is added.
    assert_eq!(
        v.add_env(&p("acme"), Env::Staging, "C=1\nbad line", Actor::You)
            .unwrap_err(),
        ModelError::EnvErrors
    );
    assert_eq!(
        v.value(&p("acme"), "C", Env::Staging).unwrap_err(),
        ModelError::NotFound
    );
    assert_eq!(
        v.add_env(&p("acme"), Env::Staging, "# only a comment", Actor::You)
            .unwrap_err(),
        ModelError::NoValue
    );
}

#[test]
fn history_rows_point_at_versions() {
    let (_t, mut v, _) = new_vault();
    v.create_project(None, "acme").unwrap();
    v.add(
        &p("acme"),
        Env::Production,
        entries(&[("K", "one")]),
        Actor::You,
    )
    .unwrap();
    v.add(
        &p("acme"),
        Env::Production,
        entries(&[("K", "two")]),
        Actor::Claude,
    )
    .unwrap();
    let d = v.detail(&p("acme"), "K").unwrap();
    let refs: Vec<Vec<(Env, usize, bool)>> = d
        .history
        .iter()
        .map(|h| {
            h.versions
                .iter()
                .map(|r| (r.env, r.index, r.current))
                .collect()
        })
        .collect();
    assert_eq!(
        refs,
        [
            vec![(Env::Production, 1, true)],
            vec![(Env::Production, 0, false)]
        ]
    );
    let json = serde_json::to_value(&d).unwrap();
    assert_eq!(
        json["history"][1]["versions"],
        serde_json::json!([{"env": "Production", "index": 0, "current": false}])
    );
}
