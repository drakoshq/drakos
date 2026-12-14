//! The agent desk against a real vault session: locked and unlocked, limits,
//! retries, `run`, and the whole path through `drakos mcp`.

use super::*;
use drakos_core::crypto::KdfParams;
use drakos_core::ipc::VaultState;
use drakos_platform::keychain::{KeyStore, MemoryKeyStore};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const PW: &str = "orbit-velvet-lantern-crisp";
const VALUE: &str = "re_APP_SIDE_VALUE_NEVER_LEAKS_5150";
const CLAUDE: &str = r"C:\Program Files\Claude\claude.exe";

struct T {
    dir: tempfile::TempDir,
    keys: Arc<MemoryKeyStore>,
    session: Arc<Mutex<VaultSession>>,
    desk: AgentDesk,
    notified: Arc<AtomicUsize>,
    clock: Clock,
    replies: Vec<String>,
}

impl Drop for T {
    fn drop(&mut self) {
        // Nothing the app said, and nothing in the vault folder, holds the value.
        for r in &self.replies {
            assert!(!r.contains(VALUE), "{r}");
        }
        for f in std::fs::read_dir(self.dir.path()).unwrap() {
            let bytes = std::fs::read(f.unwrap().path()).unwrap_or_default();
            assert!(!bytes.windows(VALUE.len()).any(|w| w == VALUE.as_bytes()));
        }
    }
}

fn peer(kind: ClientKind, program: Option<&str>) -> Peer {
    Peer {
        kind,
        pid: Some(1),
        exe: None,
        program: program.map(PathBuf::from),
    }
}

fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let keys = Arc::new(MemoryKeyStore::default());
    let mut s = VaultSession::new(dir.path(), keys.clone(), Some(KdfParams::FLOOR));
    s.create(PW, Instant::now()).unwrap();
    s.vault_mut().unwrap().create_project(None, "acme").unwrap();
    let notified = Arc::new(AtomicUsize::new(0));
    let n = notified.clone();
    T {
        dir,
        keys,
        session: Arc::new(Mutex::new(s)),
        desk: AgentDesk::new(move || {
            n.fetch_add(1, Ordering::Relaxed);
        }),
        notified,
        clock: Clock {
            mono: Instant::now(),
            unix: unix_now(),
        },
        replies: Vec::new(),
    }
}

impl T {
    fn ask_as(&mut self, p: &Peer, req: Request) -> Response {
        let r = self.desk.handle(&self.session, p, req, self.clock);
        self.replies.push(serde_json::to_string(&r).unwrap());
        self.replies.push(format!("{r:?}"));
        r
    }
    fn ask(&mut self, req: Request) -> Response {
        self.ask_as(&peer(ClientKind::Mcp, Some(CLAUDE)), req)
    }
    fn lock(&self) {
        self.session.lock().unwrap().lock();
    }
    fn unlock(&self) {
        self.session
            .lock()
            .unwrap()
            .unlock(PW, None, Instant::now())
            .unwrap();
    }
    fn later(&mut self, secs: u64) {
        self.clock.mono += Duration::from_secs(secs);
        self.clock.unix += secs;
    }
}

fn add(name: &str, value: &str) -> Request {
    Request::AddSecret {
        agent: "claude-code".into(),
        project: "acme".into(),
        env: "development".into(),
        name: name.into(),
        value: SecretText::new(value.into()),
        source: Some("resend.com".into()),
    }
}

fn task_of(r: &Response) -> (String, TaskState) {
    match r {
        Response::Task { task_id, status } => (task_id.clone(), *status),
        other => panic!("{other:?}"),
    }
}

fn code(r: &Response) -> ErrorCode {
    match r {
        Response::Error { code } => *code,
        other => panic!("{other:?}"),
    }
}

fn approve(t: &T, id: &str) {
    let mut s = t.session.lock().unwrap();
    let v = s.vault_mut().unwrap();
    let rid = agent::task_id(id).unwrap();
    let fp = v.task_detail(&rid, t.clock.unix).unwrap().fingerprint;
    v.decide(&rid, true, false, fp.as_deref(), t.clock.unix)
        .unwrap();
}

#[test]
fn only_drakos_mcp_may_ask() {
    let mut t = setup();
    for kind in [ClientKind::Cli, ClientKind::Extension] {
        let r = t.ask_as(&peer(kind, None), add("K", VALUE));
        assert_eq!(code(&r), ErrorCode::NotAllowed);
    }
}

#[test]
fn an_add_while_locked_waits_and_is_approved_after_unlock() {
    let mut t = setup();
    t.lock();
    let (id, status) = task_of(&t.ask(add("RESEND_API_KEY", VALUE)));
    assert_eq!(status, TaskState::NeedsYou);
    assert_eq!(t.notified.load(Ordering::Relaxed), 1);
    let r = t.ask(Request::ListProjects {
        agent: "claude-code".into(),
    });
    assert_eq!(code(&r), ErrorCode::Locked);
    let r = t.ask(Request::TaskStatus {
        agent: "c".into(),
        task_id: id.clone(),
    });
    assert_eq!(task_of(&r).1, TaskState::NeedsYou);

    t.unlock();
    {
        let s = t.session.lock().unwrap();
        let v = s.vault().unwrap();
        let d = v
            .task_detail(&agent::task_id(&id).unwrap(), t.clock.unix)
            .unwrap();
        // The OS-verified program is on the card; the agent's name is its own claim.
        assert_eq!(d.program.as_deref(), Some(CLAUDE));
        assert_eq!(d.summary.agent_name, "Claude Code");
    }
    approve(&t, &id);
    assert_eq!(
        &*t.session
            .lock()
            .unwrap()
            .vault()
            .unwrap()
            .value(&["acme".into()], "RESEND_API_KEY", Env::Development)
            .unwrap(),
        VALUE
    );
    let r = t.ask(Request::TaskStatus {
        agent: "c".into(),
        task_id: id,
    });
    assert_eq!(task_of(&r).1, TaskState::Saved);
    let agents = t.session.lock().unwrap().vault().unwrap().agents_view();
    assert_eq!(agents[0].name, "Claude Code");
    assert_eq!(agents[0].program.as_deref(), Some(CLAUDE));
}

#[test]
fn locked_adds_need_an_inbox_key_checked_at_an_unlock() {
    let mut t = setup();
    t.lock();
    // A restarted app: no pin in memory, but the keychain kept the checked key.
    let fresh = VaultSession::new(t.dir.path(), t.keys.clone(), Some(KdfParams::FLOOR));
    *t.session.lock().unwrap() = fresh;
    assert_eq!(task_of(&t.ask(add("A", VALUE))).1, TaskState::NeedsYou);
    // Without it, nothing is sealed to the file's unchecked key.
    let empty = Arc::new(MemoryKeyStore::default());
    let path = t.session.lock().unwrap().path().to_path_buf();
    let vault_id = Store::open(&path).unwrap().header().vault_id;
    let k: String = vault_id.iter().map(|b| format!("{b:02x}")).collect();
    empty.set(&k, &t.keys.get(&k).unwrap());
    *t.session.lock().unwrap() = VaultSession::new(t.dir.path(), empty, Some(KdfParams::FLOOR));
    assert_eq!(code(&t.ask(add("B", VALUE))), ErrorCode::Locked);
    assert_eq!(t.session.lock().unwrap().state(), VaultState::Locked);
}

#[test]
fn retries_make_one_task_and_one_write() {
    let mut t = setup();
    let (a, _) = task_of(&t.ask(add("K", VALUE)));
    let (b, _) = task_of(&t.ask(add("K", VALUE)));
    assert_eq!(a, b, "a retry gets the same task");
    let (c, _) = task_of(&t.ask(add("K", "another value")));
    assert_ne!(a, c, "a different value is a different request");
    let list = t
        .session
        .lock()
        .unwrap()
        .vault()
        .unwrap()
        .task_list(t.clock.unix)
        .unwrap();
    assert_eq!(list.counts.needs_you, 2);
    // Approved once; the retry after that still names the same, saved task.
    approve(&t, &a);
    let (again, status) = task_of(&t.ask(add("K", VALUE)));
    assert_eq!((again.as_str(), status), (a.as_str(), TaskState::Saved));
    let history = t
        .session
        .lock()
        .unwrap()
        .vault()
        .unwrap()
        .history_values(&["acme".into()], "K", Env::Development)
        .unwrap();
    assert_eq!(history.len(), 1, "one write");
}

#[test]
fn rate_limits_and_caps_per_agent() {
    let mut t = setup();
    for i in 0..WRITES_PER_MINUTE {
        task_of(&t.ask(add(&format!("K{i}"), VALUE)));
    }
    assert_eq!(code(&t.ask(add("ONE_MORE", VALUE))), ErrorCode::RateLimited);
    // Another program is another agent, with its own budget.
    let other = peer(ClientKind::Mcp, Some(r"C:\tools\other.exe"));
    task_of(&t.ask_as(&other, add("OTHER", VALUE)));
    t.later(61);
    for i in WRITES_PER_MINUTE..PENDING_PER_AGENT {
        task_of(&t.ask(add(&format!("K{i}"), VALUE)));
    }
    t.later(61);
    assert_eq!(
        code(&t.ask(add("TOO_MANY", VALUE))),
        ErrorCode::TooManyPending
    );
}

/// A restart forgets which agent made which waiting task, so waiting tasks it
/// can't attribute count against every agent: the cap still holds.
#[test]
fn the_per_agent_cap_survives_a_restart() {
    let mut t = setup();
    for i in 0..PENDING_PER_AGENT {
        if i > 0 && i % WRITES_PER_MINUTE == 0 {
            t.later(61);
        }
        task_of(&t.ask(add(&format!("K{i}"), VALUE)));
    }
    t.later(61);
    t.desk = AgentDesk::new(|| {});
    assert_eq!(
        code(&t.ask(add("AFTER_RESTART", VALUE))),
        ErrorCode::TooManyPending
    );
}

/// Expired requests stop counting towards the cap on waiting tasks.
#[test]
fn expired_requests_free_the_cap() {
    let mut t = setup();
    let agents: Vec<Peer> = (0..PENDING_TOTAL / PENDING_PER_AGENT)
        .map(|a| peer(ClientKind::Mcp, Some(&format!(r"C:\tools\agent{a}.exe"))))
        .collect();
    // Each agent's writes per minute are limited: fill in two passes.
    for pass in 0..PENDING_PER_AGENT / WRITES_PER_MINUTE {
        for (a, p) in agents.iter().enumerate() {
            for i in 0..WRITES_PER_MINUTE {
                task_of(&t.ask_as(p, add(&format!("A{a}_{pass}_{i}"), VALUE)));
            }
        }
        t.later(61);
    }
    let newcomer = peer(ClientKind::Mcp, Some(r"C:\tools\newcomer.exe"));
    assert_eq!(
        code(&t.ask_as(&newcomer, add("FULL", VALUE))),
        ErrorCode::TooManyPending
    );
    t.later(EXPIRY_SECS);
    task_of(&t.ask_as(&newcomer, add("ROOM_AGAIN", VALUE)));
}

/// Approved, then locked: a retry can't know the outcome, so it says the
/// vault is locked instead of claiming the task is waiting.
#[test]
fn a_retry_after_approve_and_lock_says_locked() {
    let mut t = setup();
    let (a, _) = task_of(&t.ask(add("K", VALUE)));
    approve(&t, &a);
    t.lock();
    assert_eq!(code(&t.ask(add("K", VALUE))), ErrorCode::Locked);
}

#[test]
fn run_always_refuses_for_now() {
    let mut t = setup();
    let run = || Request::Run {
        agent: "claude-code".into(),
        project: "acme".into(),
        env: "development".into(),
        command: "env".into(),
    };
    assert_eq!(code(&t.ask(run())), ErrorCode::RunOff);
    crate::vault::apply_setting(
        t.session.lock().unwrap().vault_mut().unwrap(),
        "runCommands",
        serde_json::json!(true),
    )
    .unwrap();
    assert_eq!(code(&t.ask(run())), ErrorCode::RunUnavailable);
    t.lock();
    assert_eq!(code(&t.ask(run())), ErrorCode::Locked);
}

#[test]
fn names_and_projects_never_carry_values() {
    let mut t = setup();
    let (id, _) = task_of(&t.ask(add("K", VALUE)));
    approve(&t, &id);
    let r = t.ask(Request::ListSecretNames {
        agent: "c".into(),
        project: "acme".into(),
        env: "development".into(),
    });
    assert_eq!(
        r,
        Response::SecretNames {
            names: vec![NameInfo {
                name: "K".into(),
                set: true,
                inherited: false
            }]
        }
    );
    let r = t.ask(Request::ListProjects { agent: "c".into() });
    assert!(matches!(r, Response::Projects { ref projects } if projects[0].path == "acme"));
    let r = t.ask(Request::ListSecretNames {
        agent: "c".into(),
        project: "nope".into(),
        env: "development".into(),
    });
    assert_eq!(code(&r), ErrorCode::NoSuchProject);
    let r = t.ask(Request::TaskStatus {
        agent: "c".into(),
        task_id: VALUE.into(),
    });
    assert_eq!(code(&r), ErrorCode::UnknownTask);
}

/// The whole path: `drakos mcp` (the library) over the real IPC transport to
/// the app's real handler and vault.
#[tokio::test(flavor = "multi_thread")]
async fn end_to_end_through_drakos_mcp() {
    use drakos_platform::ipc::{Endpoint, serve};
    let t = setup();
    let endpoint = Endpoint::for_test("agents_e2e").unwrap();
    let served = endpoint.clone();
    let ipc = crate::ipc_handler::AppIpc {
        session: t.session.clone(),
        desk: Arc::new(AgentDesk::new(|| {})),
    };
    tokio::spawn(async move { serve(served, Arc::new(ipc)).await });
    tokio::time::sleep(Duration::from_millis(200)).await;
    let lines = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"clientInfo":{"name":"claude-code"}}}"#.to_string(),
        format!(
            r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"add_secret","arguments":{{"project":"acme","env":"development","name":"E2E_KEY","value":"{VALUE}","source":"resend.com"}}}}}}"#
        ),
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_secret_names","arguments":{"project":"acme","env":"development"}}}"#.to_string(),
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"run","arguments":{"project":"acme","env":"development","command":"env"}}}"#.to_string(),
    ];
    let input = lines.join("\n") + "\n";
    let mut out = Vec::new();
    drakos_mcp::serve(
        input.as_bytes(),
        &mut out,
        drakos_mcp::IpcApp::new(endpoint),
    )
    .await
    .unwrap();
    let out = String::from_utf8(out).unwrap();
    assert!(!out.contains(VALUE), "{out}");
    let replies: Vec<serde_json::Value> = out
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let added = replies[1]["result"]["structuredContent"].clone();
    assert_eq!(added["status"], "needs_you", "{out}");
    assert_eq!(
        replies[2]["result"]["structuredContent"]["names"],
        serde_json::json!([])
    );
    assert_eq!(
        replies[3]["result"]["content"][0]["text"],
        "Run commands is off in Drakos"
    );
    // The task is in the vault, waiting, with the program the OS reported.
    let s = t.session.lock().unwrap();
    let v = s.vault().unwrap();
    assert_eq!(v.task_list(unix_now()).unwrap().counts.needs_you, 1);
    let id = agent::task_id(added["task_id"].as_str().unwrap()).unwrap();
    let d = v.task_detail(&id, unix_now()).unwrap();
    // Windows and Linux name the program behind `drakos mcp`. macOS can't yet
    // (needs proc_pidpath), so there's no verified program and no "always allow".
    assert_eq!(
        d.program.is_some(),
        !cfg!(target_os = "macos"),
        "program behind drakos mcp: {:?}",
        d.program
    );
    assert!(!serde_json::to_string(&d).unwrap().contains(VALUE));
}
