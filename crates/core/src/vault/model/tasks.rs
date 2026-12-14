//! Agent tasks: the sealed inbox, approvals, always-allow rules and the agents
//! that have connected.
//!
//! An agent's submission is sealed to the vault's inbox key the moment it
//! arrives, in two layers: the value on its own, then the whole entry. Showing
//! a task opens only the entry; approving it opens the value and writes the
//! secret in the same transaction that removes the entry. Answered tasks become
//! sealed records that never hold a value.

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use super::{Env, ModelError, RecordRef, Vault, hex_id, iso, put};
use crate::agent::{self, EXPIRY_SECS};
use crate::crypto::{self, Purpose};
use crate::vault::Actor;
use crate::vault::store::{Change, InboxRow, RowId, Store, VaultError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskKind {
    /// `add_secret`: carries one sealed value.
    Add,
    /// `request_secret`: asks for keys the browser extension will capture.
    Request,
}

/// As the UI shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TaskStatus {
    NeedsYou,
    Running,
    Done,
    Denied,
    Expired,
}

impl TaskStatus {
    /// As `task_status` reports it to the agent.
    pub fn wire(self) -> crate::ipc::TaskState {
        use crate::ipc::TaskState;
        match self {
            TaskStatus::NeedsYou => TaskState::NeedsYou,
            TaskStatus::Running => TaskState::Running,
            TaskStatus::Done => TaskState::Saved,
            TaskStatus::Denied => TaskState::Denied,
            TaskStatus::Expired => TaskState::Expired,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DecidedBy {
    You,
    Rule,
    Expiry,
}

/// What an agent sent, already checked (`crate::agent`). `agent` is the name
/// its MCP client gave (self-reported); `program` is the executable the OS
/// says started `drakos mcp`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Submission {
    pub agent: String,
    pub program: Option<String>,
    pub kind: TaskKind,
    pub project: Vec<String>,
    pub env: Env,
    pub names: Vec<String>,
    pub site: Option<String>,
    pub note: String,
}

// ---- Sealed plaintext ------------------------------------------------------

/// An inbox entry, sealed to the inbox key. `value` is sealed again on its own.
#[derive(Serialize, Deserialize)]
struct Entry {
    kind: TaskKind,
    agent: String,
    program: Option<String>,
    project: Vec<String>,
    env: Env,
    names: Vec<String>,
    site: Option<String>,
    note: String,
    created: u64,
    value: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct TaskRec {
    #[serde(with = "hex_id")]
    pub(super) id: RowId,
    /// `kind` is the record tag.
    #[serde(rename = "task")]
    kind: TaskKind,
    agent: String,
    program: Option<String>,
    project: Vec<String>,
    env: Env,
    names: Vec<String>,
    /// Names that already had a value when it was answered.
    replaced: Vec<String>,
    site: Option<String>,
    note: String,
    created: u64,
    resolved: u64,
    status: TaskStatus,
    decided_by: DecidedBy,
}

/// "Always allow": one agent, program and site, adding new names to one
/// project (by identity, not path) in one environment, until it expires.
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct RuleRec {
    #[serde(with = "hex_id")]
    pub(super) id: RowId,
    agent: String,
    program: String,
    site: String,
    #[serde(with = "hex_id")]
    project: RowId,
    env: Env,
    created: u64,
    expires: u64,
}

/// How long an "always allow" rule lasts. After that the next request asks,
/// and approving it can make a new rule.
pub const RULE_SECS: u64 = 30 * 86_400;

/// Inbox entries this app sealed itself while locked (digests of the sealed
/// blobs). Only these, and submissions while open, can ride a rule: anyone
/// with the public inbox key can seal an entry claiming any program.
pub type Vouched = std::collections::HashSet<[u8; 32]>;

fn digest(blob: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    Sha256::digest(blob).into()
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct AgentRec {
    #[serde(with = "hex_id")]
    pub(super) id: RowId,
    name: String,
    program: Option<String>,
    first_seen: u64,
    last_active: u64,
}

// ---- Views (the UI's JSON) -------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskSummary {
    pub id: String,
    pub title: String,
    pub destination: String,
    pub by: Actor,
    /// The name the agent gave. Self-reported.
    pub agent_name: String,
    pub status: TaskStatus,
    pub at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskDetail {
    #[serde(flatten)]
    pub summary: TaskSummary,
    pub kind: TaskKind,
    /// The agent's note: untrusted text, shown for context only.
    pub quote: String,
    pub names: Vec<String>,
    /// Names that would replace (or override an inherited) value.
    pub replaces: Vec<String>,
    pub project: Vec<String>,
    pub env: Env,
    pub site: Option<String>,
    /// The program the OS says started `drakos mcp`.
    pub program: Option<String>,
    pub resolved_at: Option<String>,
    pub decided_by: Option<DecidedBy>,
    /// An always-allow rule can be made from this task.
    pub can_always_allow: bool,
    /// For a task waiting on the user: what the card shows. Approving needs it.
    pub fingerprint: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct TaskCounts {
    pub all: usize,
    #[serde(rename = "needs-you")]
    pub needs_you: usize,
    pub running: usize,
    pub done: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskList {
    pub tasks: Vec<TaskSummary>,
    pub counts: TaskCounts,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RuleView {
    pub id: String,
    pub site: String,
    /// `acme / api`.
    pub target: String,
    pub agent: String,
    pub program: String,
    pub since: String,
    /// When it stops applying (ISO 8601).
    pub until: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentView {
    pub id: String,
    pub name: String,
    pub program: Option<String>,
    pub active_at: String,
}

// ---- Sealing ----------------------------------------------------------------

fn seal_entry(
    pk: &[u8; 32],
    vault_id: &[u8; 16],
    id: &RowId,
    sub: &Submission,
    value: Option<&str>,
    created: u64,
) -> Result<Vec<u8>, VaultError> {
    let value = value
        .map(|v| {
            crypto::seal_to(pk, vault_id, id, Purpose::InboxValue, v.as_bytes())
                .map(|b| STANDARD.encode(b))
        })
        .transpose()
        .map_err(|_| VaultError::Corrupt)?;
    let entry = Entry {
        kind: sub.kind,
        agent: sub.agent.clone(),
        program: sub.program.clone(),
        project: sub.project.clone(),
        env: sub.env,
        names: sub.names.clone(),
        site: sub.site.clone(),
        note: sub.note.clone(),
        created,
        value,
    };
    let plain = Zeroizing::new(serde_json::to_vec(&entry).map_err(|_| VaultError::Corrupt)?);
    crypto::seal_to(pk, vault_id, id, Purpose::InboxEntry, &plain).map_err(|_| VaultError::Corrupt)
}

fn shape_ok(sub: &Submission, value: Option<&str>) -> bool {
    match sub.kind {
        TaskKind::Add => sub.names.len() == 1 && value.is_some(),
        TaskKind::Request => !sub.names.is_empty() && value.is_none(),
    }
}

/// Seal a submission into a locked vault's inbox. `pinned` is the inbox key
/// the app verified at its last unlock: the header's copy is plaintext, so a
/// file swapped under us could name a key someone else holds. Returns the
/// entry's id and its digest, for the app's [`Vouched`] set.
pub fn submit_locked(
    store: &Store,
    pinned: &[u8; 32],
    sub: &Submission,
    value: Option<&str>,
    now: u64,
) -> Result<(RowId, [u8; 32]), VaultError> {
    let h = store.header();
    if &h.inbox_pk != pinned || !shape_ok(sub, value) {
        return Err(VaultError::Corrupt);
    }
    let id = crypto::random_id();
    let blob = seal_entry(pinned, &h.vault_id, &id, sub, value, now)?;
    store.inbox_put(&id, now, &blob)?;
    Ok((id, digest(&blob)))
}

fn expired(created: u64, now: u64) -> bool {
    now >= created.saturating_add(EXPIRY_SECS)
}

/// A task's state while the vault is locked: only waiting ones can be known.
pub fn locked_status(store: &Store, id: &RowId, now: u64) -> Option<TaskStatus> {
    let created = store.inbox_created(id).ok()??;
    Some(if expired(created, now) {
        TaskStatus::Expired
    } else {
        TaskStatus::NeedsYou
    })
}

fn destination(project: &[String], env: Env) -> String {
    let env = match env {
        Env::Development => "development",
        Env::Staging => "staging",
        Env::Production => "production",
    };
    format!("{} / {env}", project.join(" / "))
}

/// A waiting task, opened (never its value).
struct Pending {
    id: RowId,
    entry: Entry,
    /// The sealed entry as stored, for the approval fingerprint.
    blob: Vec<u8>,
}

/// What an approval card showed: the sealed entry (so its target, names and
/// value), the project it resolved to (by identity: a different project at
/// the same path is a different card) and which names replace a value.
/// Approving needs the same one.
fn fingerprint(blob: &[u8], project: Option<RowId>, replaces: &[String]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(b"drakos/approval/v2");
    h.update((blob.len() as u64).to_be_bytes());
    h.update(blob);
    h.update(project.unwrap_or([0; 16]));
    for r in replaces {
        h.update([0]);
        h.update(r.as_bytes());
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

// ---- The vault side --------------------------------------------------------

impl Vault {
    /// The project exists and has the environment.
    pub fn check_target(&self, path: &[String], env: Env) -> Result<(), ModelError> {
        let p = self.find(path)?;
        if !p.envs.contains(&env) {
            return Err(ModelError::NoSuchEnv);
        }
        Ok(())
    }

    /// Every project as `acme` / `acme/api`, with its environments.
    pub fn project_list(&self) -> Vec<(String, Vec<Env>)> {
        let mut out: Vec<(String, Vec<Env>)> = self
            .projects
            .iter()
            .map(|p| (self.path_of(p.id).join("/"), p.envs.clone()))
            .collect();
        out.sort();
        out
    }

    /// Names visible in a project: `(name, set in env, inherited)`. Never values.
    pub fn names_in(
        &self,
        path: &[String],
        env: Env,
    ) -> Result<Vec<(String, bool, bool)>, ModelError> {
        self.check_target(path, env)?;
        let view = self.view(path)?;
        let get = |set: &super::EnvSet| match env {
            Env::Development => set.development,
            Env::Staging => set.staging,
            Env::Production => set.production,
        };
        let mut out: Vec<(String, bool, bool)> = view
            .own
            .iter()
            .map(|r| (r.name.clone(), get(&r.set), false))
            .chain(
                view.inherited
                    .secrets
                    .iter()
                    .map(|r| (r.name.clone(), get(&r.set), true)),
            )
            .collect();
        out.sort();
        Ok(out)
    }

    /// Would saving `name` in `env` replace a value (its own or an inherited one)?
    fn replaces(&self, path: &[String], env: Env, name: &str) -> bool {
        self.resolve(path, name).is_ok_and(|s| s.has(env))
    }

    /// Is `name` new to the project: not its own and not inherited, in any env?
    fn is_new(&self, path: &[String], name: &str) -> bool {
        self.resolve(path, name).is_err()
    }

    /// Seal a submission into the inbox, then apply a rule if one covers it.
    pub fn submit(
        &mut self,
        sub: &Submission,
        value: Option<&str>,
        now: u64,
    ) -> Result<RowId, ModelError> {
        self.check_target(&sub.project, sub.env)?;
        let pk = self.header().inbox_pk;
        if !shape_ok(sub, value) {
            return Err(ModelError::NoValue);
        }
        let id = crypto::random_id();
        let blob = seal_entry(&pk, &self.header().vault_id, &id, sub, value, now)?;
        self.store.inbox_put(&id, now, &blob)?;
        // Received by the app itself just now: a rule may apply. The entry is
        // accepted either way: if the automatic save fails, it waits for a
        // person, and the agent still gets its task id.
        if let Ok(Some(p)) = self.open_pending(&id) {
            let _ = self.try_rule(p, now);
        }
        Ok(id)
    }

    fn open_row(&self, row: &InboxRow) -> Option<Pending> {
        let plain = crypto::open_from(
            self.unlocked.inbox_sk(),
            &self.header().vault_id,
            &row.id,
            Purpose::InboxEntry,
            &row.blob,
        )
        .ok()?;
        let entry: Entry = serde_json::from_slice(&plain).ok()?;
        Some(Pending {
            id: row.id,
            entry,
            blob: row.blob.clone(),
        })
    }

    fn open_pending(&self, id: &RowId) -> Result<Option<Pending>, ModelError> {
        Ok(self
            .store
            .inbox_list()?
            .iter()
            .find(|r| &r.id == id)
            .and_then(|r| self.open_row(r)))
    }

    fn pending(&self) -> Result<Vec<Pending>, ModelError> {
        Ok(self
            .store
            .inbox_list()?
            .iter()
            .filter_map(|r| self.open_row(r))
            .collect())
    }

    fn pending_status(e: &Entry, now: u64) -> TaskStatus {
        if expired(e.created, now) {
            TaskStatus::Expired
        } else if e.kind == TaskKind::Add {
            TaskStatus::NeedsYou
        } else {
            TaskStatus::Running
        }
    }

    fn record(
        p: &Pending,
        replaced: Vec<String>,
        status: TaskStatus,
        by: DecidedBy,
        now: u64,
    ) -> TaskRec {
        let e = &p.entry;
        TaskRec {
            id: p.id,
            kind: e.kind,
            agent: e.agent.clone(),
            program: e.program.clone(),
            project: e.project.clone(),
            env: e.env,
            names: e.names.clone(),
            replaced,
            site: e.site.clone(),
            note: e.note.clone(),
            created: e.created,
            resolved: now,
            status,
            decided_by: by,
        }
    }

    /// Record the answer and drop the entry, in one transaction.
    fn close(
        &mut self,
        p: &Pending,
        status: TaskStatus,
        by: DecidedBy,
        now: u64,
    ) -> Result<(), ModelError> {
        let rec = Self::record(p, Vec::new(), status, by, now);
        self.write(&[
            put(rec.id, RecordRef::Task(&rec))?,
            Change::DropInbox { id: p.id },
        ])?;
        self.tasks.push(rec);
        Ok(())
    }

    /// Open the value and save it, with the task record, removing the entry,
    /// and the new rule if there is one: all in one transaction.
    fn save(
        &mut self,
        p: &Pending,
        by: DecidedBy,
        rule: Option<RuleRec>,
        now: u64,
    ) -> Result<(), ModelError> {
        let e = &p.entry;
        let sealed = e
            .value
            .as_deref()
            .and_then(|b| STANDARD.decode(b).ok())
            .ok_or(ModelError::NothingToApprove)?;
        let value = crypto::open_from(
            self.unlocked.inbox_sk(),
            &self.header().vault_id,
            &p.id,
            Purpose::InboxValue,
            &sealed,
        )
        .map_err(|_| VaultError::Corrupt)?;
        let value =
            Zeroizing::new(String::from_utf8(value.to_vec()).map_err(|_| VaultError::Corrupt)?);
        let name = e
            .names
            .first()
            .cloned()
            .ok_or(ModelError::NothingToApprove)?;
        let replaced: Vec<String> = e
            .names
            .iter()
            .filter(|n| self.replaces(&e.project, e.env, n))
            .cloned()
            .collect();
        let (mut changes, updated) = self.prepare_add(
            &e.project,
            e.env,
            vec![(name, value)],
            agent::actor(&e.agent),
            e.site.clone(),
        )?;
        let rec = Self::record(p, replaced, TaskStatus::Done, by, now);
        changes.push(put(rec.id, RecordRef::Task(&rec))?);
        changes.push(Change::DropInbox { id: p.id });
        if let Some(r) = &rule {
            changes.push(put(r.id, RecordRef::Rule(r))?);
        }
        self.write(&changes)?;
        self.apply_add(updated);
        self.tasks.push(rec);
        self.rules.extend(rule);
        Ok(())
    }

    fn project_id(&self, path: &[String]) -> Option<RowId> {
        self.find(path).ok().map(|p| p.id)
    }

    fn rule_covers(&self, e: &Entry, now: u64) -> bool {
        let (Some(site), Some(program)) = (&e.site, &e.program) else {
            return false;
        };
        let Some(project) = self.project_id(&e.project) else {
            return false;
        };
        e.kind == TaskKind::Add
            && self.rules.iter().any(|r| {
                &r.site == site
                    && &r.program == program
                    && r.agent == e.agent
                    && r.project == project
                    && r.env == e.env
                    && now < r.expires
            })
            && e.names.iter().all(|n| self.is_new(&e.project, n))
            && self.check_target(&e.project, e.env).is_ok()
    }

    fn try_rule(&mut self, p: Pending, now: u64) -> Result<bool, ModelError> {
        if expired(p.entry.created, now) || !self.rule_covers(&p.entry, now) {
            return Ok(false);
        }
        self.save(&p, DecidedBy::Rule, None, now)?;
        Ok(true)
    }

    /// Drop damaged entries and expired rules, expire old entries, and apply
    /// rules to the entries the app vouches for. `true` if anything changed.
    pub fn sweep(&mut self, now: u64, vouched: &Vouched) -> Result<bool, ModelError> {
        let mut changed = false;
        let stale: Vec<RowId> = self
            .rules
            .iter()
            .filter(|r| now >= r.expires)
            .map(|r| r.id)
            .collect();
        if !stale.is_empty() {
            let drops: Vec<Change> = stale.iter().map(|&id| Change::Delete { id }).collect();
            self.write(&drops)?;
            self.rules.retain(|r| !stale.contains(&r.id));
            changed = true;
        }
        for row in self.store.inbox_list()? {
            let Some(p) = self.open_row(&row) else {
                // Sealed to another key or damaged: never opened, never shown.
                self.write(&[Change::DropInbox { id: row.id }])?;
                changed = true;
                continue;
            };
            if self.tasks.iter().any(|t| t.id == p.id) {
                self.write(&[Change::DropInbox { id: p.id }])?;
                changed = true;
            } else if expired(p.entry.created, now) {
                self.close(&p, TaskStatus::Expired, DecidedBy::Expiry, now)?;
                changed = true;
            } else if vouched.contains(&digest(&p.blob)) {
                changed |= self.try_rule(p, now)?;
            }
        }
        Ok(changed)
    }

    /// Approve or deny a waiting task. Approving needs the fingerprint of the
    /// card the user saw (`TaskDetail::fingerprint`): if the entry or its
    /// replace answer changed since, nothing is saved. Approving a capture
    /// request that has captured nothing is refused. `always_allow` adds a
    /// rule when the task allows one.
    pub fn decide(
        &mut self,
        id: &RowId,
        approve: bool,
        always_allow: bool,
        shown: Option<&str>,
        now: u64,
    ) -> Result<(), ModelError> {
        let p = self.open_pending(id)?.ok_or(ModelError::NotFound)?;
        if self.tasks.iter().any(|t| &t.id == id) {
            return Err(ModelError::NotFound);
        }
        if expired(p.entry.created, now) {
            self.close(&p, TaskStatus::Expired, DecidedBy::Expiry, now)?;
            return Err(ModelError::NotFound);
        }
        if !approve {
            return self.close(&p, TaskStatus::Denied, DecidedBy::You, now);
        }
        if p.entry.kind != TaskKind::Add {
            return Err(ModelError::NothingToApprove);
        }
        self.check_target(&p.entry.project, p.entry.env)?;
        if shown != Some(self.fingerprint_of(&p).as_str()) {
            return Err(ModelError::Changed);
        }
        let rule = if always_allow && Self::can_rule(&p.entry) {
            self.new_rule(&p.entry, now)
        } else {
            None
        };
        self.save(&p, DecidedBy::You, rule, now)
    }

    fn fingerprint_of(&self, p: &Pending) -> String {
        fingerprint(
            &p.blob,
            self.project_id(&p.entry.project),
            &self.replaced_now(&p.entry),
        )
    }

    fn can_rule(e: &Entry) -> bool {
        e.kind == TaskKind::Add && e.site.is_some() && e.program.is_some()
    }

    /// The rule an approval with "always allow" makes, unless a live one
    /// already covers the same scope.
    fn new_rule(&self, e: &Entry, now: u64) -> Option<RuleRec> {
        let (Some(site), Some(program)) = (&e.site, &e.program) else {
            return None;
        };
        let project = self.project_id(&e.project)?;
        let exists = self.rules.iter().any(|r| {
            &r.site == site
                && &r.program == program
                && r.agent == e.agent
                && r.project == project
                && r.env == e.env
                && now < r.expires
        });
        (!exists).then(|| RuleRec {
            id: crypto::random_id(),
            agent: e.agent.clone(),
            program: program.clone(),
            site: site.clone(),
            project,
            env: e.env,
            created: now,
            expires: now.saturating_add(RULE_SECS),
        })
    }

    fn summary_of(
        id: &RowId,
        kind_names: &[String],
        project: &[String],
        env: Env,
        agent_name: &str,
        status: TaskStatus,
        created: u64,
    ) -> TaskSummary {
        TaskSummary {
            id: agent::task_hex(id),
            title: kind_names.join(", "),
            destination: destination(project, env),
            by: agent::actor(agent_name),
            agent_name: agent_name.to_string(),
            status,
            at: iso(created),
        }
    }

    fn replaced_now(&self, e: &Entry) -> Vec<String> {
        e.names
            .iter()
            .filter(|n| self.replaces(&e.project, e.env, n))
            .cloned()
            .collect()
    }

    fn pending_detail(&self, p: &Pending, now: u64) -> TaskDetail {
        let e = &p.entry;
        let status = Self::pending_status(e, now);
        let replaces = self.replaced_now(e);
        let fingerprint = (status == TaskStatus::NeedsYou).then(|| self.fingerprint_of(p));
        TaskDetail {
            summary: Self::summary_of(
                &p.id, &e.names, &e.project, e.env, &e.agent, status, e.created,
            ),
            kind: e.kind,
            quote: e.note.clone(),
            names: e.names.clone(),
            replaces,
            project: e.project.clone(),
            env: e.env,
            site: e.site.clone(),
            program: e.program.clone(),
            resolved_at: None,
            decided_by: None,
            can_always_allow: Self::can_rule(e) && status == TaskStatus::NeedsYou,
            fingerprint,
        }
    }

    fn record_detail(t: &TaskRec) -> TaskDetail {
        TaskDetail {
            summary: Self::summary_of(
                &t.id, &t.names, &t.project, t.env, &t.agent, t.status, t.created,
            ),
            kind: t.kind,
            quote: t.note.clone(),
            names: t.names.clone(),
            replaces: t.replaced.clone(),
            project: t.project.clone(),
            env: t.env,
            site: t.site.clone(),
            program: t.program.clone(),
            resolved_at: Some(iso(t.resolved)),
            decided_by: Some(t.decided_by),
            can_always_allow: false,
            fingerprint: None,
        }
    }

    /// Every task, newest first.
    pub fn task_list(&self, now: u64) -> Result<TaskList, ModelError> {
        let mut all: Vec<(u64, TaskSummary)> = self
            .pending()?
            .iter()
            .filter(|p| !self.tasks.iter().any(|t| t.id == p.id))
            .map(|p| (p.entry.created, self.pending_detail(p, now).summary))
            .chain(
                self.tasks
                    .iter()
                    .map(|t| (t.created, Self::record_detail(t).summary)),
            )
            .collect();
        all.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
        let mut counts = TaskCounts::default();
        for (_, t) in &all {
            counts.all += 1;
            match t.status {
                TaskStatus::NeedsYou => counts.needs_you += 1,
                TaskStatus::Running => counts.running += 1,
                _ => counts.done += 1,
            }
        }
        Ok(TaskList {
            tasks: all.into_iter().map(|(_, t)| t).collect(),
            counts,
        })
    }

    pub fn task_detail(&self, id: &RowId, now: u64) -> Result<TaskDetail, ModelError> {
        if let Some(t) = self.tasks.iter().find(|t| &t.id == id) {
            return Ok(Self::record_detail(t));
        }
        let p = self.open_pending(id)?.ok_or(ModelError::NotFound)?;
        Ok(self.pending_detail(&p, now))
    }

    pub fn task_status(&self, id: &RowId, now: u64) -> Option<TaskStatus> {
        if let Some(t) = self.tasks.iter().find(|t| &t.id == id) {
            return Some(t.status);
        }
        let p = self.open_pending(id).ok()??;
        Some(Self::pending_status(&p.entry, now))
    }

    pub fn rules_view(&self) -> Vec<RuleView> {
        let mut out: Vec<(u64, RuleView)> = self
            .rules
            .iter()
            .map(|r| {
                (
                    r.created,
                    RuleView {
                        id: agent::task_hex(&r.id),
                        site: r.site.clone(),
                        target: destination(&self.path_of(r.project), r.env),
                        agent: r.agent.clone(),
                        program: r.program.clone(),
                        since: iso(r.created),
                        until: iso(r.expires),
                    },
                )
            })
            .collect();
        out.sort_by_key(|r| std::cmp::Reverse(r.0));
        out.into_iter().map(|(_, r)| r).collect()
    }

    pub fn remove_rule(&mut self, id: &str) -> Result<(), ModelError> {
        let id = agent::task_id(id).map_err(|_| ModelError::NotFound)?;
        if !self.rules.iter().any(|r| r.id == id) {
            return Err(ModelError::NotFound);
        }
        self.write(&[Change::Delete { id }])?;
        self.rules.retain(|r| r.id != id);
        Ok(())
    }

    /// Note that an agent was active. Saved at most once a minute per agent.
    pub fn agent_seen(
        &mut self,
        name: &str,
        program: Option<&str>,
        now: u64,
    ) -> Result<(), ModelError> {
        let program = program.map(str::to_string);
        let found = self
            .agents
            .iter()
            .position(|a| a.name == name && a.program == program);
        let rec = match found {
            Some(i) if now < self.agents[i].last_active.saturating_add(60) => return Ok(()),
            Some(i) => AgentRec {
                last_active: now,
                ..self.agents[i].clone()
            },
            None => AgentRec {
                id: crypto::random_id(),
                name: name.to_string(),
                program,
                first_seen: now,
                last_active: now,
            },
        };
        self.write(&[put(rec.id, RecordRef::Agent(&rec))?])?;
        match found {
            Some(i) => self.agents[i] = rec,
            None => self.agents.push(rec),
        }
        Ok(())
    }

    /// Connected agents, most recently active first.
    pub fn agents_view(&self) -> Vec<AgentView> {
        let mut list: Vec<&AgentRec> = self.agents.iter().collect();
        list.sort_by_key(|a| std::cmp::Reverse(a.last_active));
        list.into_iter()
            .map(|a| AgentView {
                id: agent::task_hex(&a.id),
                name: a.name.clone(),
                program: a.program.clone(),
                active_at: iso(a.last_active),
            })
            .collect()
    }
}
