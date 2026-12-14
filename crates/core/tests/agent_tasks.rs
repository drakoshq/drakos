//! Agent tasks in the vault: sealed on arrival (even while locked), opened
//! only on approval, never stored or shown with a value.

use std::path::{Path, PathBuf};

use drakos_core::crypto::{KdfParams, SecretKey};
use drakos_core::vault::tasks::{self, Submission, TaskKind, TaskStatus};
use drakos_core::vault::{Actor, Env, ModelError, Store, Vault};

const PW: &str = "correct horse battery staple";
const VALUE: &str = "re_live_VALUE_MUST_NOT_LEAK_7731";
const T0: u64 = 1_800_000_000;
const CLAUDE: &str = r"C:\Users\a\AppData\Local\claude\claude.exe";

struct T {
    _dir: tempfile::TempDir,
    path: PathBuf,
    sk: SecretKey,
    v: Option<Vault>,
}

impl T {
    fn v(&mut self) -> &mut Vault {
        self.v.as_mut().unwrap()
    }
    fn lock(&mut self) -> Store {
        self.v = None;
        Store::open(&self.path).unwrap()
    }
    fn unlock(&mut self) {
        let store = Store::open(&self.path).unwrap();
        self.v = Some(Vault::unlock(store, PW, &self.sk).unwrap());
    }
}

fn vault() -> T {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.drakos");
    let (mut v, sk) = Vault::create(&path, PW, KdfParams::FLOOR).unwrap();
    v.create_project(None, "acme").unwrap();
    v.create_project(Some(&["acme".into()]), "api").unwrap();
    v.add(
        &["acme".into()],
        Env::Development,
        vec![("OLD_KEY".into(), "old-value".to_string().into())],
        Actor::You,
    )
    .unwrap();
    T {
        _dir: dir,
        path,
        sk,
        v: Some(v),
    }
}

fn add(name: &str, site: Option<&str>) -> Submission {
    Submission {
        agent: "Claude Code".into(),
        program: Some(CLAUDE.into()),
        kind: TaskKind::Add,
        project: vec!["acme".into()],
        env: Env::Development,
        names: vec![name.into()],
        site: site.map(Into::into),
        note: String::new(),
    }
}

fn request() -> Submission {
    Submission {
        kind: TaskKind::Request,
        names: vec!["STRIPE_SECRET_KEY".into(), "STRIPE_PUBLISHABLE_KEY".into()],
        site: Some("stripe.com".into()),
        note: "Get me a Stripe test key".into(),
        ..add("X", None)
    }
}

/// The value appears nowhere in the file, whatever state it's in.
fn file_never_holds_the_value(path: &Path) {
    for suffix in ["", "-wal"] {
        let mut p = path.as_os_str().to_os_string();
        p.push(suffix);
        if let Ok(bytes) = std::fs::read(PathBuf::from(p)) {
            assert!(
                !bytes.windows(VALUE.len()).any(|w| w == VALUE.as_bytes()),
                "value in the vault file{suffix}"
            );
        }
    }
}

/// Approve as the card does: with the fingerprint of what it showed.
fn approve(t: &mut T, id: &[u8; 16], always: bool, now: u64) -> Result<(), ModelError> {
    let fp = t.v().task_detail(id, now).ok().and_then(|d| d.fingerprint);
    t.v().decide(id, true, always, fp.as_deref(), now)
}

fn deny(t: &mut T, id: &[u8; 16], now: u64) -> Result<(), ModelError> {
    t.v().decide(id, false, false, None, now)
}

fn json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap()
}

#[test]
fn an_add_waits_sealed_and_approval_saves_it() {
    let mut t = vault();
    let id = t
        .v()
        .submit(&add("RESEND_API_KEY", Some("resend.com")), Some(VALUE), T0)
        .unwrap();
    file_never_holds_the_value(&t.path);

    let list = t.v().task_list(T0 + 5).unwrap();
    assert_eq!(list.counts.needs_you, 1);
    let detail = t.v().task_detail(&id, T0 + 5).unwrap();
    assert_eq!(detail.summary.status, TaskStatus::NeedsYou);
    assert_eq!(detail.summary.title, "RESEND_API_KEY");
    assert_eq!(detail.summary.destination, "acme / development");
    assert_eq!(detail.summary.by, Actor::Claude);
    assert_eq!(detail.names, vec!["RESEND_API_KEY"]);
    assert!(detail.replaces.is_empty());
    assert!(detail.can_always_allow);
    assert!(!json(&list).contains(VALUE) && !json(&detail).contains(VALUE));
    // Not in the vault until approved.
    assert!(
        t.v()
            .value(&["acme".into()], "RESEND_API_KEY", Env::Development)
            .is_err()
    );

    approve(&mut t, &id, false, T0 + 10).unwrap();
    assert_eq!(
        &*t.v()
            .value(&["acme".into()], "RESEND_API_KEY", Env::Development)
            .unwrap(),
        VALUE
    );
    let d = t.v().task_detail(&id, T0 + 20).unwrap();
    assert_eq!(d.summary.status, TaskStatus::Done);
    assert!(!json(&d).contains(VALUE));
    let history = t.v().detail(&["acme".into()], "RESEND_API_KEY").unwrap();
    assert_eq!(history.history[0].by, Actor::Claude);
    assert_eq!(history.history[0].site.as_deref(), Some("resend.com"));
    // Answered once: a second answer finds nothing to answer.
    assert_eq!(deny(&mut t, &id, T0 + 30), Err(ModelError::NotFound));
    // The record survives a lock, and still holds no value.
    t.lock();
    file_never_holds_the_value(&t.path);
    t.unlock();
    assert_eq!(
        t.v().task_detail(&id, T0 + 40).unwrap().summary.status,
        TaskStatus::Done
    );
}

#[test]
fn deny_and_expiry_destroy_the_sealed_value() {
    let mut t = vault();
    let denied = t.v().submit(&add("A_KEY", None), Some(VALUE), T0).unwrap();
    let left = t.v().submit(&add("B_KEY", None), Some(VALUE), T0).unwrap();
    deny(&mut t, &denied, T0 + 1).unwrap();
    assert_eq!(
        t.v().task_detail(&denied, T0 + 1).unwrap().summary.status,
        TaskStatus::Denied
    );
    // Ten minutes without an answer: expired, even before the sweep runs.
    assert_eq!(
        t.v().task_status(&left, T0 + 600),
        Some(TaskStatus::Expired)
    );
    assert!(t.v().sweep(T0 + 600, &tasks::Vouched::default()).unwrap());
    assert_eq!(
        approve(&mut t, &left, false, T0 + 601),
        Err(ModelError::NotFound)
    );
    let store = t.lock();
    assert_eq!(store.inbox_count().unwrap(), 0);
    drop(store);
    t.unlock();
    assert!(
        t.v()
            .value(&["acme".into()], "A_KEY", Env::Development)
            .is_err()
    );
    assert!(
        t.v()
            .value(&["acme".into()], "B_KEY", Env::Development)
            .is_err()
    );
    assert_eq!(t.v().task_list(T0 + 700).unwrap().counts.done, 2);
}

#[test]
fn replacing_a_value_says_so_and_keeps_the_old_one() {
    let mut t = vault();
    let id = t
        .v()
        .submit(&add("OLD_KEY", None), Some(VALUE), T0)
        .unwrap();
    assert_eq!(
        t.v().task_detail(&id, T0).unwrap().replaces,
        vec!["OLD_KEY"]
    );
    approve(&mut t, &id, false, T0 + 1).unwrap();
    let old = t
        .v()
        .history_values(&["acme".into()], "OLD_KEY", Env::Development)
        .unwrap();
    assert_eq!(
        old.iter().map(|v| v.as_str()).collect::<Vec<_>>(),
        vec!["old-value", VALUE]
    );
}

#[test]
fn rules_save_new_names_and_nothing_else() {
    let mut t = vault();
    let first = t
        .v()
        .submit(&add("NEW_ONE", Some("resend.com")), Some(VALUE), T0)
        .unwrap();
    approve(&mut t, &first, true, T0 + 1).unwrap();
    let rules = t.v().rules_view();
    assert_eq!(rules.len(), 1);
    assert_eq!(
        (
            rules[0].site.as_str(),
            rules[0].target.as_str(),
            rules[0].agent.as_str()
        ),
        ("resend.com", "acme / development", "Claude Code")
    );

    // A new name from the same agent, program, site and project: saved at once.
    let auto = t
        .v()
        .submit(&add("NEW_TWO", Some("resend.com")), Some(VALUE), T0 + 2)
        .unwrap();
    assert_eq!(t.v().task_status(&auto, T0 + 2), Some(TaskStatus::Done));
    assert!(
        t.v()
            .value(&["acme".into()], "NEW_TWO", Env::Development)
            .is_ok()
    );

    // A replace always asks.
    let replace = t
        .v()
        .submit(&add("OLD_KEY", Some("resend.com")), Some(VALUE), T0 + 3)
        .unwrap();
    assert_eq!(
        t.v().task_status(&replace, T0 + 3),
        Some(TaskStatus::NeedsYou)
    );
    // So does overriding an inherited name in a subfolder.
    let mut sub = add("OLD_KEY", Some("resend.com"));
    sub.project = vec!["acme".into(), "api".into()];
    let inherited = t.v().submit(&sub, Some(VALUE), T0 + 3).unwrap();
    assert_eq!(
        t.v().task_status(&inherited, T0 + 3),
        Some(TaskStatus::NeedsYou)
    );
    // Another site, another program, or another agent name: asks.
    let other_site = t
        .v()
        .submit(&add("NEW_3", Some("evil.com")), Some(VALUE), T0 + 4)
        .unwrap();
    let mut other_program = add("NEW_4", Some("resend.com"));
    other_program.program = Some(r"C:\Temp\claude.exe".into());
    let other_program = t.v().submit(&other_program, Some(VALUE), T0 + 4).unwrap();
    let mut unknown_program = add("NEW_5", Some("resend.com"));
    unknown_program.program = None;
    let unknown_program = t.v().submit(&unknown_program, Some(VALUE), T0 + 4).unwrap();
    let mut other_name = add("NEW_6", Some("resend.com"));
    other_name.agent = "Codex".into();
    let other_name = t.v().submit(&other_name, Some(VALUE), T0 + 4).unwrap();
    for id in [other_site, other_program, unknown_program, other_name] {
        assert_eq!(t.v().task_status(&id, T0 + 4), Some(TaskStatus::NeedsYou));
    }
    // Without a program the OS vouched for, there's no rule to offer.
    assert!(
        !t.v()
            .task_detail(&unknown_program, T0 + 4)
            .unwrap()
            .can_always_allow
    );

    // Removed: asks again.
    let rule = t.v().rules_view()[0].id.clone();
    t.v().remove_rule(&rule).unwrap();
    let after = t
        .v()
        .submit(&add("NEW_7", Some("resend.com")), Some(VALUE), T0 + 5)
        .unwrap();
    assert_eq!(
        t.v().task_status(&after, T0 + 5),
        Some(TaskStatus::NeedsYou)
    );
}

#[test]
fn requests_wait_for_the_extension_and_can_be_cancelled() {
    let mut t = vault();
    let id = t.v().submit(&request(), None, T0).unwrap();
    let d = t.v().task_detail(&id, T0).unwrap();
    assert_eq!(d.summary.status, TaskStatus::Running);
    assert_eq!(d.kind, TaskKind::Request);
    assert_eq!(d.quote, "Get me a Stripe test key");
    assert_eq!(d.summary.title, "STRIPE_SECRET_KEY, STRIPE_PUBLISHABLE_KEY");
    // Nothing was captured, so there's nothing to approve.
    assert_eq!(
        approve(&mut t, &id, false, T0 + 1),
        Err(ModelError::NothingToApprove)
    );
    deny(&mut t, &id, T0 + 1).unwrap();
    assert_eq!(t.v().task_status(&id, T0 + 1), Some(TaskStatus::Denied));
}

#[test]
fn targets_must_exist() {
    let mut t = vault();
    let mut s = add("K", None);
    s.project = vec!["nope".into()];
    assert_eq!(t.v().submit(&s, Some(VALUE), T0), Err(ModelError::NotFound));
    let names = t
        .v()
        .names_in(&["acme".into(), "api".into()], Env::Development)
        .unwrap();
    assert_eq!(
        names,
        vec![("OLD_KEY".to_string(), true, true)],
        "inherited, set in development"
    );
    let names = t.v().names_in(&["acme".into()], Env::Staging).unwrap();
    assert_eq!(names, vec![("OLD_KEY".to_string(), false, false)]);
    let projects = t.v().project_list();
    assert_eq!(
        projects.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>(),
        vec!["acme", "acme/api"]
    );
    assert_eq!(projects[0].1, Env::ALL.to_vec());
}

#[test]
fn submissions_land_while_locked_and_wait_for_unlock() {
    let mut t = vault();
    let pin = t.v().header().inbox_pk;
    // A rule, so the locked submission is auto-approved on unlock.
    let first = t
        .v()
        .submit(&add("FIRST", Some("resend.com")), Some(VALUE), T0)
        .unwrap();
    approve(&mut t, &first, true, T0).unwrap();

    let store = t.lock();
    let mut vouched = tasks::Vouched::default();
    let (new, d) = tasks::submit_locked(
        &store,
        &pin,
        &add("WHILE_LOCKED", Some("resend.com")),
        Some(VALUE),
        T0 + 1,
    )
    .unwrap();
    vouched.insert(d);
    let (ask, d) = tasks::submit_locked(
        &store,
        &pin,
        &add("OLD_KEY", Some("resend.com")),
        Some(VALUE),
        T0 + 1,
    )
    .unwrap();
    vouched.insert(d);
    let (late, _) =
        tasks::submit_locked(&store, &pin, &add("TOO_LATE", None), Some(VALUE), T0 - 600).unwrap();
    // Sealed by someone else with the public inbox key, matching the rule:
    // the app didn't receive it, so it never rides the rule.
    let (forged, _) = tasks::submit_locked(
        &store,
        &pin,
        &add("FORGED", Some("resend.com")),
        Some(VALUE),
        T0 + 1,
    )
    .unwrap();
    assert_eq!(
        tasks::locked_status(&store, &new, T0 + 2),
        Some(TaskStatus::NeedsYou)
    );
    assert_eq!(
        tasks::locked_status(&store, &late, T0 + 2),
        Some(TaskStatus::Expired)
    );
    assert_eq!(tasks::locked_status(&store, &[0; 16], T0 + 2), None);
    assert_eq!(store.inbox_count().unwrap(), 4);
    drop(store);
    file_never_holds_the_value(&t.path);

    t.unlock();
    t.v().sweep(T0 + 3, &vouched).unwrap();
    assert_eq!(t.v().task_status(&new, T0 + 3), Some(TaskStatus::Done));
    assert_eq!(t.v().task_status(&ask, T0 + 3), Some(TaskStatus::NeedsYou));
    assert_eq!(t.v().task_status(&late, T0 + 3), Some(TaskStatus::Expired));
    assert_eq!(
        t.v().task_status(&forged, T0 + 3),
        Some(TaskStatus::NeedsYou)
    );
}

/// The owner's rules for "always allow": one environment (Production never
/// inherits from Development), one project by identity, and an expiry.
#[test]
fn rules_are_one_environment_one_project_and_expire() {
    let mut t = vault();
    let first = t
        .v()
        .submit(&add("DEV_1", Some("resend.com")), Some(VALUE), T0)
        .unwrap();
    approve(&mut t, &first, true, T0 + 1).unwrap();
    let rule = &t.v().rules_view()[0];
    assert_eq!(rule.target, "acme / development");
    assert_eq!(rule.until, "2027-02-14T08:00:01Z"); // 30 days

    // Another environment of the same project asks.
    let mut prod = add("PROD_1", Some("resend.com"));
    prod.env = Env::Production;
    let prod = t.v().submit(&prod, Some(VALUE), T0 + 2).unwrap();
    assert_eq!(t.v().task_status(&prod, T0 + 2), Some(TaskStatus::NeedsYou));

    // The project renamed and a new one made at its old path: the rule
    // stays with the old project, and the new one asks.
    t.v().rename_project(&["acme".into()], "acme-old").unwrap();
    t.v().create_project(None, "acme").unwrap();
    let other = t
        .v()
        .submit(&add("DEV_2", Some("resend.com")), Some(VALUE), T0 + 3)
        .unwrap();
    assert_eq!(
        t.v().task_status(&other, T0 + 3),
        Some(TaskStatus::NeedsYou)
    );
    assert_eq!(t.v().rules_view()[0].target, "acme-old / development");
    let mut moved = add("DEV_3", Some("resend.com"));
    moved.project = vec!["acme-old".into()];
    let moved = t.v().submit(&moved, Some(VALUE), T0 + 3).unwrap();
    assert_eq!(t.v().task_status(&moved, T0 + 3), Some(TaskStatus::Done));

    // After 30 days it asks again, and the rule is gone.
    let mut late = add("DEV_4", Some("resend.com"));
    late.project = vec!["acme-old".into()];
    let at = T0 + 1 + 30 * 86_400;
    let late = t.v().submit(&late, Some(VALUE), at).unwrap();
    assert_eq!(t.v().task_status(&late, at), Some(TaskStatus::NeedsYou));
    t.v().sweep(at, &tasks::Vouched::default()).unwrap();
    assert!(t.v().rules_view().is_empty());
}

/// An approval card belongs to the project it was shown for: a different
/// project at the same path (renamed, then remade) needs a new card.
#[test]
fn an_approval_doesnt_carry_over_to_a_new_project_at_the_same_path() {
    let mut t = vault();
    let id = t
        .v()
        .submit(&add("NEW_KEY", None), Some(VALUE), T0)
        .unwrap();
    let shown = t.v().task_detail(&id, T0).unwrap().fingerprint;
    t.v().rename_project(&["acme".into()], "acme-old").unwrap();
    t.v().create_project(None, "acme").unwrap();
    assert_eq!(
        t.v().decide(&id, true, false, shown.as_deref(), T0 + 1),
        Err(ModelError::Changed)
    );
    assert!(
        t.v()
            .value(&["acme".into()], "NEW_KEY", Env::Development)
            .is_err()
    );
}

#[test]
fn a_swapped_inbox_key_is_refused_while_locked() {
    let mut t = vault();
    let pin = t.v().header().inbox_pk;
    drop(t.lock());
    // Someone who can write the file puts their own public key in the header.
    let c = rusqlite::Connection::open(&t.path).unwrap();
    c.execute("UPDATE header SET inbox_pk = ?1", [vec![9u8; 32]])
        .unwrap();
    drop(c);
    let store = Store::open(&t.path).unwrap();
    assert!(tasks::submit_locked(&store, &pin, &add("K", None), Some(VALUE), T0).is_err());
    assert_eq!(store.inbox_count().unwrap(), 0);
}

#[test]
fn a_tampered_entry_is_dropped_unopened() {
    let mut t = vault();
    let id = t.v().submit(&add("K", None), Some(VALUE), T0).unwrap();
    drop(t.lock());
    let c = rusqlite::Connection::open(&t.path).unwrap();
    c.execute(
        "UPDATE inbox SET blob = substr(blob, 1, 40) || zeroblob(length(blob) - 40)",
        [],
    )
    .unwrap();
    drop(c);
    t.unlock();
    assert_eq!(t.v().task_status(&id, T0), None);
    t.v().sweep(T0, &tasks::Vouched::default()).unwrap();
    let store = t.lock();
    assert_eq!(store.inbox_count().unwrap(), 0);
}

#[test]
fn agents_are_remembered_by_name_and_program() {
    let mut t = vault();
    t.v().agent_seen("Claude Code", Some(CLAUDE), T0).unwrap();
    t.v()
        .agent_seen("Claude Code", Some(CLAUDE), T0 + 30)
        .unwrap();
    t.v().agent_seen("Codex", None, T0 + 60).unwrap();
    let agents = t.v().agents_view();
    assert_eq!(agents.len(), 2);
    assert_eq!(agents[0].name, "Codex", "most recent first");
    t.lock();
    t.unlock();
    assert_eq!(t.v().agents_view().len(), 2);
}

/// An approval applies exactly what the card showed: the same sealed entry
/// (target, name, value) and the same new-or-replace answer.
#[test]
fn an_approval_binds_to_what_was_shown() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use drakos_core::crypto::{self, Purpose};
    let mut t = vault();
    let id = t.v().submit(&add("BOUND", None), Some(VALUE), T0).unwrap();
    let shown = t.v().task_detail(&id, T0).unwrap().fingerprint.unwrap();
    // No fingerprint, or a wrong one: refused.
    assert_eq!(
        t.v().decide(&id, true, false, None, T0),
        Err(ModelError::Changed)
    );
    assert_eq!(
        t.v().decide(&id, true, false, Some("00"), T0),
        Err(ModelError::Changed)
    );

    // Someone with the file swaps the entry for one with another value and
    // target, sealed to the (public) inbox key under the same id.
    let (vault_id, pk) = (t.v().header().vault_id, t.v().header().inbox_pk);
    let evil = crypto::seal_to(&pk, &vault_id, &id, Purpose::InboxValue, b"evil").unwrap();
    let entry = serde_json::json!({
        "kind": "add", "agent": "Claude Code", "program": CLAUDE,
        "project": ["acme", "api"], "env": "Production", "names": ["BOUND"],
        "site": null, "note": "", "created": T0, "value": STANDARD.encode(evil)
    });
    let blob = crypto::seal_to(
        &pk,
        &vault_id,
        &id,
        Purpose::InboxEntry,
        entry.to_string().as_bytes(),
    )
    .unwrap();
    let store = t.lock();
    let c = rusqlite::Connection::open(&t.path).unwrap();
    c.execute("UPDATE inbox SET blob = ?1", [blob]).unwrap();
    drop((c, store));
    t.unlock();
    assert_eq!(
        t.v().decide(&id, true, false, Some(&shown), T0 + 1),
        Err(ModelError::Changed)
    );
    assert!(
        t.v()
            .value(&["acme".into(), "api".into()], "BOUND", Env::Production)
            .is_err()
    );

    // A name that became a replace after the card was shown: refused too.
    let mut t = vault();
    let id = t.v().submit(&add("LATER", None), Some(VALUE), T0).unwrap();
    let shown = t.v().task_detail(&id, T0).unwrap().fingerprint.unwrap();
    t.v()
        .add(
            &["acme".into()],
            Env::Development,
            vec![("LATER".into(), "mine".to_string().into())],
            Actor::You,
        )
        .unwrap();
    assert_eq!(
        t.v().decide(&id, true, false, Some(&shown), T0 + 1),
        Err(ModelError::Changed)
    );
    let again = t.v().task_detail(&id, T0 + 1).unwrap();
    assert_eq!(again.replaces, vec!["LATER"]);
    t.v()
        .decide(&id, true, false, again.fingerprint.as_deref(), T0 + 1)
        .unwrap();
    // Answered tasks have nothing left to approve.
    assert_eq!(t.v().task_detail(&id, T0 + 2).unwrap().fingerprint, None);
}
