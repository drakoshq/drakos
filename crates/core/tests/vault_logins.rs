//! Logins and their folders on top of the vault file: validation, password
//! history, one-time codes, favourites, folders, and what may leave the vault.

use std::path::PathBuf;

use drakos_core::crypto::{KdfParams, SecretKey};
use drakos_core::vault::{
    Actor, LoginInput, LoginUrl, MatchRule, ModelError, Store, TotpChange, Vault,
};
use zeroize::Zeroizing;

const PW: &str = "correct horse battery staple";
/// RFC 6238's SHA1 seed, "12345678901234567890", in base32.
const SEED: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

struct T {
    _dir: tempfile::TempDir,
    path: PathBuf,
    sk: SecretKey,
}

fn new_vault() -> (T, Vault) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.drakos");
    let (v, sk) = Vault::create(&path, PW, KdfParams::FLOOR).unwrap();
    (
        T {
            _dir: dir,
            path,
            sk,
        },
        v,
    )
}

fn reopen(t: &T) -> Vault {
    Vault::unlock(Store::open(&t.path).unwrap(), PW, &t.sk).unwrap()
}

/// Length-based stand-in for zxcvbn: 4 at 16+, 3 at 12+, else 1. A password
/// that contains one of the user inputs scores 0.
fn score(pw: &str, inputs: &[&str]) -> u8 {
    if inputs
        .iter()
        .any(|i| !i.is_empty() && pw.to_lowercase().contains(&i.to_lowercase()))
    {
        return 0;
    }
    match pw.len() {
        16.. => 4,
        12.. => 3,
        _ => 1,
    }
}

fn url(u: &str) -> LoginUrl {
    LoginUrl {
        url: u.into(),
        rule: MatchRule::Domain,
    }
}

fn input(title: &str, user: &str, pw: Option<&str>) -> LoginInput {
    LoginInput {
        title: title.into(),
        urls: vec![url("github.com")],
        username: user.into(),
        password: pw.map(|p| Zeroizing::new(p.to_string())),
        totp: TotpChange::Keep,
        notes: String::new(),
        folder: None,
    }
}

#[test]
fn create_list_and_detail() {
    let (_t, mut v) = new_vault();
    let mut i = input("GitHub", "devuser", Some("a-long-strong-password-1"));
    i.notes = "Recovery codes in Emergency Kit".into();
    i.totp = TotpChange::Set(Zeroizing::new(SEED.into()));
    let id = v.create_login(i, Actor::You, &score).unwrap();
    assert_eq!(id.len(), 32);
    v.create_login(input("discord", "dev", Some("short")), Actor::You, &score)
        .unwrap();

    let view = v.logins_view();
    let titles: Vec<&str> = view.logins.iter().map(|l| l.title.as_str()).collect();
    assert_eq!(titles, ["discord", "GitHub"], "sorted ignoring case");
    let gh = &view.logins[1];
    assert_eq!(
        (
            gh.id.as_str(),
            gh.username.as_str(),
            gh.host.as_str(),
            gh.tile.as_str()
        ),
        (id.as_str(), "devuser", "github.com", "G")
    );
    assert!(!gh.weak && view.logins[0].weak);
    assert_eq!(
        (view.counts.all, view.counts.favorites, view.counts.weak),
        (2, 0, 1)
    );

    let d = v.login_detail(&id, 59).unwrap();
    assert_eq!(d.urls[0].url, "https://github.com");
    assert!(d.has_password);
    let otp = d.otp.unwrap();
    assert_eq!(
        (otp.code.as_str(), otp.period, otp.seconds_left),
        ("287082", 30, 1)
    );
    assert_eq!(d.notes, "Recovery codes in Emergency Kit");
    assert_eq!(d.history.len(), 1);
    assert!(d.history[0].current);
    assert_eq!(&*v.login_password(&id).unwrap(), "a-long-strong-password-1");
    assert_eq!(&*v.login_username(&id).unwrap(), "devuser");
    assert_eq!(v.login_otp(&id, 59).unwrap().code, "287082");
}

#[test]
fn survives_lock_and_unlock() {
    let (t, mut v) = new_vault();
    v.create_login_folder("Work").unwrap();
    let mut i = input("GitHub", "devuser", Some("a-long-strong-password-1"));
    i.folder = Some("Work".into());
    i.totp = TotpChange::Set(Zeroizing::new(SEED.into()));
    let id = v.create_login(i, Actor::You, &score).unwrap();
    v.set_login_favorite(&id, true).unwrap();
    drop(v);
    let v = reopen(&t);
    let d = v.login_detail(&id, 59).unwrap();
    assert_eq!(d.summary.folder.as_deref(), Some("Work"));
    assert!(d.summary.favorite);
    assert_eq!(d.otp.unwrap().code, "287082");
    assert_eq!(&*v.login_password(&id).unwrap(), "a-long-strong-password-1");
    let view = v.logins_view();
    assert_eq!(view.folders.len(), 1);
    assert_eq!(
        (view.folders[0].name.as_str(), view.folders[0].count),
        ("Work", 1)
    );
}

#[test]
fn json_matches_the_ui_types() {
    let (_t, mut v) = new_vault();
    v.create_login_folder("Work").unwrap();
    let mut i = input("GitHub", "devuser", Some("a-long-strong-password-1"));
    i.folder = Some("Work".into());
    i.totp = TotpChange::Set(Zeroizing::new(SEED.into()));
    let id = v.create_login(i, Actor::You, &score).unwrap();

    let view = serde_json::to_value(v.logins_view()).unwrap();
    assert_eq!(
        view["logins"][0],
        serde_json::json!({
            "id": id, "title": "GitHub", "username": "devuser", "host": "github.com",
            "tile": "G", "favorite": false, "weak": false, "folder": "Work"
        })
    );
    assert_eq!(
        view["counts"],
        serde_json::json!({"all": 1, "favorites": 0, "weak": 0})
    );
    assert_eq!(
        view["folders"],
        serde_json::json!([{"name": "Work", "count": 1}])
    );

    let d = serde_json::to_value(v.login_detail(&id, 59).unwrap()).unwrap();
    assert_eq!(d["id"], id.as_str());
    assert_eq!(d["title"], "GitHub");
    assert_eq!(
        d["urls"],
        serde_json::json!([{"url": "https://github.com", "rule": "domain"}])
    );
    assert_eq!(d["hasPassword"], true);
    assert_eq!(
        d["otp"],
        serde_json::json!({"code": "287082", "period": 30, "secondsLeft": 1})
    );
    assert_eq!(d["notes"], "");
    assert!(d["updatedAt"].as_str().unwrap().ends_with('Z'));
    assert_eq!(d["history"][0]["by"], "You");
    assert_eq!(d["history"][0]["index"], 0);
    assert_eq!(d["history"][0]["current"], true);
    assert!(d["history"][0]["at"].as_str().unwrap().ends_with('Z'));

    let search = serde_json::to_value(v.login_search_index()).unwrap();
    assert_eq!(
        search,
        serde_json::json!([{"id": id, "title": "GitHub", "host": "github.com", "username": "devuser"}])
    );
}

#[test]
fn no_password_or_seed_in_views_or_errors() {
    let (_t, mut v) = new_vault();
    let canary = "pw-canary-7f3a9e1b";
    let mut i = input("GitHub", "devuser", Some(canary));
    i.totp = TotpChange::Set(Zeroizing::new(SEED.into()));
    i.notes = "nothing".into();
    let id = v.create_login(i, Actor::You, &score).unwrap();
    let outputs = [
        serde_json::to_string(&v.logins_view()).unwrap(),
        serde_json::to_string(&v.login_detail(&id, 59).unwrap()).unwrap(),
        serde_json::to_string(&v.login_search_index()).unwrap(),
        format!("{v:?}"),
    ];
    for out in outputs {
        assert!(!out.contains(canary), "password leaked: {out}");
        assert!(!out.contains(SEED) && !out.contains("12345678901234567890"));
    }
    // Errors from bad input never echo it.
    let mut bad = input("x", "u", Some(canary));
    bad.urls = vec![url(&format!("javascript:{canary}"))];
    let mut bad_totp = input("x", "u", Some(canary));
    bad_totp.totp = TotpChange::Set(Zeroizing::new(format!("{canary}!")));
    let long = "x".repeat(70_000);
    let errs = [
        v.create_login(bad, Actor::You, &score).unwrap_err(),
        v.create_login(bad_totp, Actor::You, &score).unwrap_err(),
        v.create_login(
            input("x", "u", Some(&format!("{canary}{long}"))),
            Actor::You,
            &score,
        )
        .unwrap_err(),
    ];
    for e in errs {
        assert!(!e.to_string().contains(canary) && !format!("{e:?}").contains(canary));
    }
}

#[test]
fn urls_are_checked_and_normalised() {
    let (_t, mut v) = new_vault();
    let ok = [
        ("github.com", "https://github.com", "github.com"),
        ("GitHub.com/login", "https://github.com/login", "github.com"),
        (
            "http://localhost:3000/x?y=1#z",
            "http://localhost:3000/x?y=1#z",
            "localhost",
        ),
        (
            "HTTPS://Accounts.Google.com.",
            "https://accounts.google.com",
            "accounts.google.com",
        ),
        ("https://10.0.0.1:8443", "https://10.0.0.1:8443", "10.0.0.1"),
    ];
    for (raw, want, host) in ok {
        let mut i = input("t", "", None);
        i.urls = vec![url(raw)];
        let id = v.create_login(i, Actor::You, &score).unwrap();
        let d = v.login_detail(&id, 0).unwrap();
        assert_eq!(
            (d.urls[0].url.as_str(), d.summary.host.as_str()),
            (want, host),
            "{raw}"
        );
    }
    let bad = [
        "javascript:alert(1)",
        "ftp://example.com",
        "https://github.com@evil.com",
        "https://user:pass@example.com",
        "https://exa mple.com",
        "https://bücher.de",
        "https://[::1]/",
        "https://-bad-.com",
        "https://example.com:99999",
        "https://",
        "https://a..b",
        "file:///etc/passwd",
    ];
    for raw in bad {
        let mut i = input("t", "", None);
        i.urls = vec![url(raw)];
        assert_eq!(
            v.create_login(i, Actor::You, &score).unwrap_err(),
            ModelError::BadUrl,
            "{raw}"
        );
    }
    let mut many = input("t", "", None);
    many.urls = (0..17).map(|n| url(&format!("s{n}.example.com"))).collect();
    assert_eq!(
        v.create_login(many, Actor::You, &score).unwrap_err(),
        ModelError::TooManyUrls
    );
    // Blank rows are ignored, and the rule is kept.
    let mut i = input("t", "", None);
    i.urls = vec![
        url("  "),
        LoginUrl {
            url: "app.example.com".into(),
            rule: MatchRule::Host,
        },
    ];
    let id = v.create_login(i, Actor::You, &score).unwrap();
    let d = v.login_detail(&id, 0).unwrap();
    assert_eq!(d.urls.len(), 1);
    assert_eq!(d.urls[0].rule, MatchRule::Host);
}

#[test]
fn titles_and_field_limits() {
    let (_t, mut v) = new_vault();
    // No title: the first website's host stands in.
    let id = v
        .create_login(input("  ", "u", None), Actor::You, &score)
        .unwrap();
    assert_eq!(v.login_detail(&id, 0).unwrap().summary.title, "github.com");
    let mut none = input(" ", "u", None);
    none.urls.clear();
    assert_eq!(
        v.create_login(none, Actor::You, &score).unwrap_err(),
        ModelError::BadTitle
    );
    assert_eq!(
        v.create_login(input(&"t".repeat(65), "u", None), Actor::You, &score)
            .unwrap_err(),
        ModelError::BadTitle
    );
    assert_eq!(
        v.create_login(input("t", &"u".repeat(257), None), Actor::You, &score)
            .unwrap_err(),
        ModelError::UsernameTooLong
    );
    let mut notes = input("t", "u", None);
    notes.notes = "n".repeat(10_001);
    assert_eq!(
        v.create_login(notes, Actor::You, &score).unwrap_err(),
        ModelError::NotesTooLong
    );
    let mut folder = input("t", "u", None);
    folder.folder = Some("Nope".into());
    assert_eq!(
        v.create_login(folder, Actor::You, &score).unwrap_err(),
        ModelError::NotFound
    );
    // A login may have no password; an empty one counts as none.
    let id = v
        .create_login(input("SSO", "u", Some("")), Actor::You, &score)
        .unwrap();
    let d = v.login_detail(&id, 0).unwrap();
    assert!(!d.has_password && !d.summary.weak && d.history.is_empty());
    assert_eq!(v.login_password(&id).unwrap_err(), ModelError::NotFound);
}

#[test]
fn edits_keep_password_history() {
    let (t, mut v) = new_vault();
    let id = v
        .create_login(
            input("GitHub", "dev", Some("first-password-long")),
            Actor::You,
            &score,
        )
        .unwrap();
    // No password in the edit: the current one stays.
    v.update_login(&id, input("GitHub", "dev2", None), Actor::You, &score)
        .unwrap();
    assert_eq!(&*v.login_password(&id).unwrap(), "first-password-long");
    assert_eq!(v.login_detail(&id, 0).unwrap().history.len(), 1);
    v.update_login(
        &id,
        input("GitHub", "dev2", Some("second-password-long")),
        Actor::You,
        &score,
    )
    .unwrap();
    // The same password again isn't a new version.
    v.update_login(
        &id,
        input("GitHub", "dev2", Some("second-password-long")),
        Actor::You,
        &score,
    )
    .unwrap();
    let d = v.login_detail(&id, 0).unwrap();
    assert_eq!(d.summary.username, "dev2");
    let idx: Vec<(usize, bool)> = d.history.iter().map(|h| (h.index, h.current)).collect();
    assert_eq!(idx, [(1, true), (0, false)], "newest first");
    v.restore_login_password(&id, 0, &score).unwrap();
    assert_eq!(&*v.login_password(&id).unwrap(), "first-password-long");
    assert_eq!(
        v.login_detail(&id, 0).unwrap().history.len(),
        3,
        "restore appends"
    );
    assert_eq!(
        v.restore_login_password(&id, 9, &score).unwrap_err(),
        ModelError::NotFound
    );
    drop(v);
    let v = reopen(&t);
    assert_eq!(v.login_detail(&id, 0).unwrap().history.len(), 3);
}

#[test]
fn weak_is_rescored_when_the_inputs_change() {
    let (_t, mut v) = new_vault();
    let id = v
        .create_login(
            input("Acme", "alex", Some("orbitvelvetlantern")),
            Actor::You,
            &score,
        )
        .unwrap();
    assert!(!v.logins_view().logins[0].weak);
    // Now the username is inside the password: weak, without a new password.
    v.update_login(&id, input("Acme", "velvet", None), Actor::You, &score)
        .unwrap();
    assert!(v.logins_view().logins[0].weak);
    assert_eq!(v.logins_view().counts.weak, 1);
}

#[test]
fn one_time_code_keep_remove_replace() {
    let (_t, mut v) = new_vault();
    let mut i = input("GitHub", "dev", None);
    i.totp = TotpChange::Set(Zeroizing::new(
        "otpauth://totp/GitHub:dev?secret=JBSWY3DPEHPK3PXP&digits=8&period=60".into(),
    ));
    let id = v.create_login(i, Actor::You, &score).unwrap();
    let otp = v.login_otp(&id, 0).unwrap();
    assert_eq!((otp.code.len(), otp.period), (8, 60));
    v.update_login(&id, input("GitHub", "dev", None), Actor::You, &score)
        .unwrap();
    assert!(v.login_detail(&id, 0).unwrap().otp.is_some(), "kept");
    let mut remove = input("GitHub", "dev", None);
    remove.totp = TotpChange::Remove;
    v.update_login(&id, remove, Actor::You, &score).unwrap();
    assert!(v.login_detail(&id, 0).unwrap().otp.is_none());
    assert_eq!(v.login_otp(&id, 0).unwrap_err(), ModelError::NotFound);
    let mut bad = input("GitHub", "dev", None);
    bad.totp = TotpChange::Set(Zeroizing::new("nope".into()));
    assert_eq!(
        v.update_login(&id, bad, Actor::You, &score)
            .unwrap_err()
            .to_string(),
        "Use the setup key or an otpauth:// link"
    );
}

#[test]
fn favourites_and_delete() {
    let (_t, mut v) = new_vault();
    let a = v
        .create_login(input("A", "u", None), Actor::You, &score)
        .unwrap();
    let b = v
        .create_login(input("B", "u", None), Actor::You, &score)
        .unwrap();
    v.set_login_favorite(&b, true).unwrap();
    assert_eq!(v.logins_view().counts.favorites, 1);
    assert_eq!(v.logins_view().logins[0].title, "B", "favourites first");
    v.delete_login(&a).unwrap();
    assert_eq!(v.login_detail(&a, 0).unwrap_err(), ModelError::NotFound);
    assert_eq!(v.delete_login(&a).unwrap_err(), ModelError::NotFound);
    assert_eq!(v.logins_view().counts.all, 1);
    assert_eq!(
        v.login_detail("not-hex", 0).unwrap_err(),
        ModelError::NotFound
    );
}

#[test]
fn folders() {
    let (t, mut v) = new_vault();
    v.create_login_folder("Work").unwrap();
    v.create_login_folder(" Personal ").unwrap();
    assert_eq!(
        v.create_login_folder("work").unwrap_err(),
        ModelError::NameTaken
    );
    for bad in ["", "a/b", &"x".repeat(65)] {
        assert_eq!(
            v.create_login_folder(bad).unwrap_err(),
            ModelError::BadProjectName
        );
    }
    let mut i = input("GitHub", "u", None);
    i.folder = Some("Work".into());
    let id = v.create_login(i, Actor::You, &score).unwrap();
    v.rename_login_folder("Work", "Job").unwrap();
    assert_eq!(
        v.login_detail(&id, 0).unwrap().summary.folder.as_deref(),
        Some("Job")
    );
    assert_eq!(
        v.rename_login_folder("Job", "personal").unwrap_err(),
        ModelError::NameTaken
    );
    v.rename_login_folder("Job", "JOB").unwrap();
    let names: Vec<String> = v
        .logins_view()
        .folders
        .into_iter()
        .map(|f| f.name)
        .collect();
    assert_eq!(names, ["JOB", "Personal"]);
    // Deleting a folder keeps its logins.
    v.delete_login_folder("JOB").unwrap();
    assert_eq!(v.login_detail(&id, 0).unwrap().summary.folder, None);
    assert_eq!(
        v.delete_login_folder("JOB").unwrap_err(),
        ModelError::NotFound
    );
    drop(v);
    let v = reopen(&t);
    assert_eq!(v.logins_view().folders.len(), 1);
    assert_eq!(v.logins_view().counts.all, 1);
}

#[test]
fn opening_a_website_reads_it_from_the_vault() {
    let (_t, mut v) = new_vault();
    let mut i = input("GitHub", "u", None);
    i.urls = vec![url("github.com"), url("gist.github.com/x")];
    let id = v.create_login(i, Actor::You, &score).unwrap();
    assert_eq!(v.login_url(&id, 1).unwrap(), "https://gist.github.com/x");
    assert_eq!(v.login_url(&id, 2).unwrap_err(), ModelError::NotFound);
}

#[test]
fn search_has_no_passwords_or_notes() {
    let (_t, mut v) = new_vault();
    let mut i = input("GitHub", "devuser", Some("hunter2-but-longer"));
    i.notes = "secret notes".into();
    v.create_login(i, Actor::You, &score).unwrap();
    let s = serde_json::to_string(&v.login_search_index()).unwrap();
    assert!(!s.contains("hunter2") && !s.contains("secret notes"));
}
