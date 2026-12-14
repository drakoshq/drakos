//! The app's side of `drakos mcp`: every agent request arrives here over local
//! IPC, is checked again (nothing from `drakos mcp` is trusted), rate-limited,
//! and handed to the vault. Values are sealed into the inbox at once.
//!
//! Who is calling comes from two places: the name the agent's MCP client sent
//! (self-reported, shown as such) and the program the OS says started
//! `drakos mcp` (`Peer::program`). Rules and rate limits key on both.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use drakos_core::agent::{self, EXPIRY_SECS, InputError};
use drakos_core::ipc::{
    ClientKind, ErrorCode, NameInfo, ProjectInfo, Request, Response, SecretText, TaskState,
};
use drakos_core::vault::tasks::{self, Submission, TaskKind};
use drakos_core::vault::{Env, ModelError, RowId, Store, VaultError};
use drakos_platform::ipc::Peer;
use sha2::{Digest, Sha256};

use crate::vault::VaultSession;

/// Calls per agent per minute.
const CALLS_PER_MINUTE: usize = 60;
/// `add_secret` and `request_secret` per agent per minute.
const WRITES_PER_MINUTE: usize = 10;
/// Waiting tasks per agent.
const PENDING_PER_AGENT: usize = 20;
/// Waiting tasks in all: holds against an agent that keeps changing its name.
const PENDING_TOTAL: usize = 100;
const MINUTE: Duration = Duration::from_secs(60);

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// One agent as the app tells them apart: its name and the program behind it.
type AgentKey = (String, Option<String>);

#[derive(Default)]
struct Limits {
    calls: HashMap<AgentKey, Vec<Instant>>,
    writes: HashMap<AgentKey, Vec<Instant>>,
}

fn allow(log: &mut Vec<Instant>, max: usize, now: Instant) -> bool {
    log.retain(|t| now.saturating_duration_since(*t) < MINUTE);
    if log.len() >= max {
        return false;
    }
    log.push(now);
    true
}

/// Retried submissions (timeouts, a reconnecting agent) map to the task they
/// already made, so the same request is never written twice. Keyed by a hash
/// salted per run, so nothing here outlives the process or reveals a value.
struct Dedupe {
    salt: [u8; 32],
    seen: HashMap<[u8; 32], (RowId, u64)>,
}

impl Dedupe {
    fn new() -> Dedupe {
        let mut salt = [0u8; 32];
        drakos_core::crypto::fill_random(&mut salt);
        Dedupe {
            salt,
            seen: HashMap::new(),
        }
    }

    fn key(&self, sub: &Submission, value: Option<&str>) -> [u8; 32] {
        let mut h = Sha256::new();
        h.update(self.salt);
        let mut field = |b: &[u8]| {
            h.update((b.len() as u64).to_be_bytes());
            h.update(b);
        };
        field(sub.agent.as_bytes());
        field(sub.program.as_deref().unwrap_or_default().as_bytes());
        field(&[sub.kind as u8]);
        for p in &sub.project {
            field(p.as_bytes());
        }
        field(&[sub.env as u8]);
        for n in &sub.names {
            field(n.as_bytes());
        }
        field(sub.site.as_deref().unwrap_or_default().as_bytes());
        field(sub.note.as_bytes());
        field(value.unwrap_or_default().as_bytes());
        h.finalize().into()
    }

    fn get(&mut self, key: &[u8; 32], now: u64) -> Option<RowId> {
        self.seen
            .retain(|_, (_, at)| now < at.saturating_add(EXPIRY_SECS));
        self.seen.get(key).map(|(id, _)| *id)
    }
}

pub struct AgentDesk {
    limits: Mutex<Limits>,
    dedupe: Mutex<Dedupe>,
    /// Waiting tasks per agent, to cap them.
    pending: Mutex<HashMap<AgentKey, Vec<(RowId, u64)>>>,
    /// Tells the window a task arrived or changed.
    notify: Box<dyn Fn() + Send + Sync>,
}

/// The clock, passed in so tests can move it.
#[derive(Debug, Clone, Copy)]
pub struct Clock {
    pub mono: Instant,
    pub unix: u64,
}

impl Clock {
    pub fn now() -> Clock {
        Clock {
            mono: Instant::now(),
            unix: unix_now(),
        }
    }
}

fn err(code: ErrorCode) -> Response {
    Response::Error { code }
}

fn input(e: InputError) -> Response {
    err(e.into())
}

fn model_err(e: &ModelError) -> ErrorCode {
    match e {
        ModelError::NotFound => ErrorCode::NoSuchProject,
        ModelError::NoSuchEnv => ErrorCode::NoSuchEnv,
        _ => ErrorCode::Failed,
    }
}

fn env_name(e: Env) -> &'static str {
    match e {
        Env::Development => "development",
        Env::Staging => "staging",
        Env::Production => "production",
    }
}

fn task(id: &RowId, status: TaskState) -> Response {
    Response::Task {
        task_id: agent::task_hex(id),
        status,
    }
}

impl AgentDesk {
    pub fn new(notify: impl Fn() + Send + Sync + 'static) -> AgentDesk {
        AgentDesk {
            limits: Mutex::default(),
            dedupe: Mutex::new(Dedupe::new()),
            pending: Mutex::default(),
            notify: Box::new(notify),
        }
    }

    /// Answer one agent request.
    pub fn handle(
        &self,
        session: &Mutex<VaultSession>,
        peer: &Peer,
        req: Request,
        clock: Clock,
    ) -> Response {
        if peer.kind != ClientKind::Mcp {
            return err(ErrorCode::NotAllowed);
        }
        let raw_agent = match &req {
            Request::ListProjects { agent }
            | Request::ListSecretNames { agent, .. }
            | Request::AddSecret { agent, .. }
            | Request::RequestSecret { agent, .. }
            | Request::TaskStatus { agent, .. }
            | Request::Run { agent, .. } => agent.clone(),
            _ => return err(ErrorCode::BadRequest),
        };
        let name = agent::display_name(&raw_agent);
        let program = peer.program.as_ref().map(|p| p.display().to_string());
        let key: AgentKey = (name.clone(), program.clone());
        let is_write = matches!(
            req,
            Request::AddSecret { .. } | Request::RequestSecret { .. }
        );
        {
            let mut l = self.limits.lock().unwrap_or_else(PoisonError::into_inner);
            let calls = l.calls.entry(key.clone()).or_default();
            if !allow(calls, CALLS_PER_MINUTE, clock.mono) {
                return err(ErrorCode::RateLimited);
            }
            if is_write
                && !allow(
                    l.writes.entry(key.clone()).or_default(),
                    WRITES_PER_MINUTE,
                    clock.mono,
                )
            {
                return err(ErrorCode::RateLimited);
            }
        }
        let mut s = session.lock().unwrap_or_else(PoisonError::into_inner);
        s.agent_seen(&name, program.as_deref(), clock.unix);
        match req {
            Request::ListProjects { .. } => match s.vault() {
                Ok(v) => Response::Projects {
                    projects: v
                        .project_list()
                        .into_iter()
                        .map(|(path, envs)| ProjectInfo {
                            path,
                            envs: envs.into_iter().map(|e| env_name(e).to_string()).collect(),
                        })
                        .collect(),
                },
                Err(_) => err(locked_or_none(&s)),
            },
            Request::ListSecretNames { project, env, .. } => {
                let (path, env) = match (agent::project(&project), agent::env(&env)) {
                    (Ok(p), Ok(e)) => (p, e),
                    (Err(e), _) | (_, Err(e)) => return input(e),
                };
                let Ok(v) = s.vault() else {
                    return err(locked_or_none(&s));
                };
                match v.names_in(&path, env) {
                    Ok(names) => Response::SecretNames {
                        names: names
                            .into_iter()
                            .map(|(name, set, inherited)| NameInfo {
                                name,
                                set,
                                inherited,
                            })
                            .collect(),
                    },
                    Err(e) => err(model_err(&e)),
                }
            }
            Request::AddSecret {
                project,
                env,
                name: secret,
                value,
                source,
                ..
            } => {
                let sub = (|| {
                    let site = source.as_deref().map(agent::site).transpose()?;
                    agent::value(value.expose())?;
                    Ok::<_, InputError>(Submission {
                        agent: name.clone(),
                        program: program.clone(),
                        kind: TaskKind::Add,
                        project: agent::project(&project)?,
                        env: agent::env(&env)?,
                        names: vec![agent::name(&secret)?],
                        site,
                        note: String::new(),
                    })
                })();
                match sub {
                    Ok(sub) => self.submit(&mut s, &key, sub, Some(&value), clock.unix),
                    Err(e) => input(e),
                }
            }
            Request::RequestSecret {
                project,
                env,
                names,
                site,
                note,
                ..
            } => {
                let sub = (|| {
                    Ok::<_, InputError>(Submission {
                        agent: name.clone(),
                        program: program.clone(),
                        kind: TaskKind::Request,
                        project: agent::project(&project)?,
                        env: agent::env(&env)?,
                        names: agent::names(&names)?,
                        site: Some(agent::site(&site)?),
                        note: agent::note(&note)?,
                    })
                })();
                match sub {
                    Ok(sub) => self.submit(&mut s, &key, sub, None, clock.unix),
                    Err(e) => input(e),
                }
            }
            Request::TaskStatus { task_id, .. } => {
                let Ok(id) = agent::task_id(&task_id) else {
                    return err(ErrorCode::UnknownTask);
                };
                let status = match s.vault() {
                    Ok(v) => v.task_status(&id, clock.unix),
                    Err(_) => match Store::open(s.path()) {
                        // Only a waiting task can be known while locked.
                        Ok(store) => match tasks::locked_status(&store, &id, clock.unix) {
                            Some(st) => Some(st),
                            None => return err(locked_or_none(&s)),
                        },
                        Err(_) => None,
                    },
                };
                match status {
                    Some(st) => task(&id, st.wire()),
                    None => err(ErrorCode::UnknownTask),
                }
            }
            Request::Run {
                project,
                env,
                command,
                ..
            } => {
                let checked = agent::project(&project)
                    .and_then(|p| Ok((p, agent::env(&env)?)))
                    .and_then(|t| agent::command(&command).map(|()| t));
                let (path, env) = match checked {
                    Ok(t) => t,
                    Err(e) => return input(e),
                };
                let Ok(v) = s.vault() else {
                    return err(locked_or_none(&s));
                };
                if !v.settings().run_commands {
                    return err(ErrorCode::RunOff);
                }
                if let Err(e) = v.check_target(&path, env) {
                    return err(model_err(&e));
                }
                run_command(&path, env, &command)
            }
            Request::Hello { .. } | Request::Status {} => err(ErrorCode::BadRequest),
        }
    }

    fn submit(
        &self,
        s: &mut VaultSession,
        key: &AgentKey,
        sub: Submission,
        value: Option<&SecretText>,
        now: u64,
    ) -> Response {
        let value = value.map(SecretText::expose);
        let dkey = {
            let d = self.dedupe.lock().unwrap_or_else(PoisonError::into_inner);
            d.key(&sub, value)
        };
        if let Some(id) = self
            .dedupe
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&dkey, now)
        {
            return status_of(s, &id, now);
        }
        // Caps on waiting tasks, from the inbox itself (expired entries don't
        // count). Per agent: the tasks this run knows it made, plus any
        // waiting task it can't attribute (made before a restart), which
        // could be this agent's.
        {
            let live: Vec<RowId> = Store::open(s.path())
                .and_then(|st| st.inbox_list())
                .map(|rows| {
                    rows.into_iter()
                        .filter(|r| now < r.created.saturating_add(EXPIRY_SECS))
                        .map(|r| r.id)
                        .collect()
                })
                .unwrap_or_default();
            let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
            for list in pending.values_mut() {
                list.retain(|(id, _)| live.contains(id));
            }
            let known: HashSet<RowId> = pending.values().flatten().map(|(id, _)| *id).collect();
            let unattributed = live.iter().filter(|id| !known.contains(*id)).count();
            let mine = pending.get(key).map_or(0, Vec::len);
            if mine + unattributed >= PENDING_PER_AGENT || live.len() >= PENDING_TOTAL {
                return err(ErrorCode::TooManyPending);
            }
        }
        let id = match s.vault_mut() {
            Ok(v) => match v.submit(&sub, value, now) {
                Ok(id) => id,
                Err(e) => return err(model_err(&e)),
            },
            Err(_) => {
                let Ok(store) = Store::open(s.path()) else {
                    return err(ErrorCode::NoVault);
                };
                // Seal only to the inbox key this app verified at an unlock:
                // the file's own copy is plaintext and could be swapped.
                let Some(pin) = s.pinned_inbox(store.header()) else {
                    return err(ErrorCode::Locked);
                };
                match tasks::submit_locked(&store, &pin, &sub, value, now) {
                    Ok((id, digest)) => {
                        s.vouch(digest);
                        id
                    }
                    Err(VaultError::Corrupt) => return err(ErrorCode::Locked),
                    Err(_) => return err(ErrorCode::Failed),
                }
            }
        };
        self.dedupe
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .seen
            .insert(dkey, (id, now));
        self.pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(key.clone())
            .or_default()
            .push((id, now));
        (self.notify)();
        status_of(s, &id, now)
    }
}

fn locked_or_none(s: &VaultSession) -> ErrorCode {
    match s.state() {
        drakos_core::ipc::VaultState::None => ErrorCode::NoVault,
        _ => ErrorCode::Locked,
    }
}

fn status_of(s: &VaultSession, id: &RowId, now: u64) -> Response {
    let status = match s.vault() {
        Ok(v) => v.task_status(id, now),
        Err(_) => Store::open(s.path())
            .ok()
            .and_then(|st| tasks::locked_status(&st, id, now)),
    };
    match status {
        Some(st) => task(id, st.wire()),
        // Locked, and it's no longer waiting (answered): the outcome is
        // sealed until unlock. Never guess "waiting".
        None if s.vault().is_err() => err(locked_or_none(s)),
        None => err(ErrorCode::UnknownTask),
    }
}

/// The seam for running a command with a project's secrets. Running needs its
/// own approval showing the exact command, and output masking; that design is
/// shared with `drakos run` and isn't built yet, so nothing runs here.
fn run_command(_project: &[String], _env: Env, _command: &str) -> Response {
    err(ErrorCode::RunUnavailable)
}

#[cfg(test)]
#[path = "agents_tests.rs"]
mod tests;
