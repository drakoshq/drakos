//! Projects, subfolders, secrets per environment, history and inheritance.
//!
//! Every record is one sealed row. Its kind lives inside the plaintext, so the
//! file doesn't reveal how many projects or secrets it holds. The view types
//! serialise to exactly the UI's JSON (`ui/src/backend/types.ts`).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::path::Path;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use zeroize::Zeroizing;

use super::dotenv::{self, LineError, MAX_VALUE};
use super::store::{Change, Header, RowId, Store, Unlocked, VaultError};
use crate::crypto::{self, KdfParams, SecretKey};
use crate::totp::TotpError;

mod logins;
pub use logins::{
    FolderCount, LoginCounts, LoginDetail, LoginInput, LoginSummary, LoginUrl, LoginsView,
    MAX_URLS, MatchRule, OtpView, PasswordVersion, STRONG_SCORE, Scorer, SearchLogin, TotpChange,
};
use logins::{FolderRec, LoginRec};

pub mod tasks;
use tasks::{AgentRec, RuleRec, TaskRec};

pub const DEFAULT_VAULT_NAME: &str = "My vault";
pub const AUTO_LOCK_MINUTES: [u32; 5] = [1, 5, 15, 30, 60];
pub const CLIPBOARD_CLEAR_SECONDS: [u32; 4] = [10, 30, 60, 90];
const MAX_PROJECT_NAME: usize = 64;
const MAX_VAULT_NAME: usize = 64;
const MAX_FULL_NAME: usize = 64;
/// The largest profile picture the vault keeps, in bytes.
pub const MAX_PICTURE_BYTES: usize = 65_536;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ModelError {
    #[error(transparent)]
    Vault(#[from] VaultError),
    #[error("Not found")]
    NotFound,
    #[error("Name taken")]
    NameTaken,
    #[error("Use 1–64 characters, no /")]
    BadProjectName,
    #[error("Use A–Z, 0–9 and _")]
    BadSecretName,
    #[error("Subfolders can't have subfolders")]
    TooDeep,
    #[error("Delete its subfolders first")]
    HasSubfolders,
    #[error("Name needed")]
    NameNeeded,
    #[error("Name too long")]
    NameTooLong,
    #[error("No value")]
    NoValue,
    #[error("Value too long")]
    ValueTooLong,
    #[error("Name repeated")]
    Repeated,
    #[error("Not allowed")]
    BadSetting,
    #[error("Fix the lines with errors first")]
    EnvErrors,
    #[error("Use 1–64 characters")]
    BadFullName,
    #[error("Use 2–32 characters: a–z, 0–9, dots and dashes")]
    BadUsername,
    #[error("Use a PNG, JPEG or WebP under 64 KB")]
    BadPicture,
    #[error("The project has no such environment")]
    NoSuchEnv,
    #[error("Nothing to approve yet")]
    NothingToApprove,
    #[error("This request changed. Check it again")]
    Changed,
    #[error("Use 1–64 characters")]
    BadTitle,
    #[error("Use a web address like github.com")]
    BadUrl,
    #[error("Up to 16 websites")]
    TooManyUrls,
    #[error("Username too long")]
    UsernameTooLong,
    #[error("Notes too long")]
    NotesTooLong,
    #[error(transparent)]
    BadTotp(#[from] TotpError),
}

// ---- Shared vocabulary --------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Env {
    Development,
    Staging,
    Production,
}

impl Env {
    pub const ALL: [Env; 3] = [Env::Development, Env::Staging, Env::Production];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Actor {
    Claude,
    Codex,
    You,
    Extension,
    /// An MCP agent other than Claude Code or Codex, and any actor a newer
    /// Drakos wrote that this build doesn't know.
    #[serde(other)]
    Agent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Added,
    Rotated,
    Captured,
    /// Also any kind of change a newer Drakos wrote that this build doesn't know.
    #[serde(other)]
    Edited,
}

/// A secret value. Zeroised on drop, never printed.
#[derive(Clone)]
pub struct SecretValue(Zeroizing<String>);

impl fmt::Debug for SecretValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[redacted]")
    }
}

impl Serialize for SecretValue {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for SecretValue {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(SecretValue(Zeroizing::new(String::deserialize(d)?)))
    }
}

// ---- The UI's view types --------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct EnvSet {
    #[serde(rename = "Development")]
    pub development: bool,
    #[serde(rename = "Staging")]
    pub staging: bool,
    #[serde(rename = "Production")]
    pub production: bool,
}

impl EnvSet {
    fn get(&self, env: Env) -> bool {
        match env {
            Env::Development => self.development,
            Env::Staging => self.staging,
            Env::Production => self.production,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct EnvCounts {
    #[serde(rename = "Development")]
    pub development: usize,
    #[serde(rename = "Staging")]
    pub staging: usize,
    #[serde(rename = "Production")]
    pub production: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProjectNode {
    pub name: String,
    pub count: usize,
    pub children: Vec<ProjectNode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SecretRow {
    pub name: String,
    pub set: EnvSet,
    pub by: Actor,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Inherited {
    pub from: Option<String>,
    pub secrets: Vec<SecretRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SecretsView {
    pub path: Vec<String>,
    pub own: Vec<SecretRow>,
    pub inherited: Inherited,
    pub missing: EnvCounts,
}

/// Which stored version a history row is, so the UI can restore it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct VersionRef {
    pub env: Env,
    pub index: usize,
    /// The environment's value right now.
    pub current: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HistoryEntry {
    pub kind: Kind,
    pub by: Actor,
    pub envs: Vec<Env>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub site: Option<String>,
    pub at: String,
    pub versions: Vec<VersionRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SecretDetail {
    pub name: String,
    pub path: Vec<String>,
    pub set: EnvSet,
    pub last_used_at: Option<String>,
    pub history: Vec<HistoryEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PreviewStatus {
    New,
    Replaces,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreviewEntry {
    pub line: usize,
    pub name: String,
    pub status: PreviewStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EnvPreview {
    pub entries: Vec<PreviewEntry>,
    pub errors: Vec<LineError>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SearchSecret {
    pub name: String,
    pub path: Vec<String>,
    pub set: EnvSet,
}

/// Security settings. They live in the vault: they're only needed while it's open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub auto_lock_minutes: u32,
    pub lock_on_sleep: bool,
    pub clipboard_clear_seconds: u32,
    pub default_agent: String,
    pub run_commands: bool,
    pub password_changed_at: String,
}

/// Who owns the vault: shown in the sidebar. Teams will add an email.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub full_name: String,
    pub username: String,
    #[serde(default, with = "b64_opt", skip_serializing_if = "Option::is_none")]
    pub picture: Option<Vec<u8>>,
}

impl Profile {
    /// Trims the name, lowercases the username and checks every field.
    fn checked(mut self) -> Result<Profile, ModelError> {
        let name = self.full_name.trim();
        let len = name.chars().count();
        if len == 0 || len > MAX_FULL_NAME || name.chars().any(char::is_control) {
            return Err(ModelError::BadFullName);
        }
        self.full_name = name.to_string();
        let user = self.username.to_ascii_lowercase();
        if !(2..=32).contains(&user.len())
            || !user
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-')
        {
            return Err(ModelError::BadUsername);
        }
        self.username = user;
        if let Some(p) = &self.picture
            && (p.len() > MAX_PICTURE_BYTES || !is_picture(p))
        {
            return Err(ModelError::BadPicture);
        }
        Ok(self)
    }
}

/// PNG, JPEG or WebP, by their first bytes.
fn is_picture(b: &[u8]) -> bool {
    b.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A])
        || b.starts_with(&[0xFF, 0xD8, 0xFF])
        || (b.len() >= 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP")
}

mod b64_opt {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(v: &Option<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(b) => s.serialize_str(&STANDARD.encode(b)),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Vec<u8>>, D::Error> {
        Option::<String>::deserialize(d)?
            .map(|s| {
                STANDARD
                    .decode(s)
                    .map_err(|_| D::Error::custom("bad picture"))
            })
            .transpose()
    }
}

// ---- Records (the sealed plaintext) ---------------------------------------

#[derive(Clone, Serialize, Deserialize)]
struct Meta {
    vault_name: String,
    created_at: String,
    /// A new vault whose Emergency Kit the user hasn't confirmed saving.
    /// Absent (vaults made before it existed, or confirmed) means confirmed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    kit_unconfirmed: bool,
}

#[derive(Clone, Serialize, Deserialize)]
struct ProjectRec {
    #[serde(with = "hex_id")]
    id: RowId,
    name: String,
    #[serde(with = "hex_opt")]
    parent: Option<RowId>,
    envs: Vec<Env>,
    created_at: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct Version {
    value: SecretValue,
    at: String,
    by: Actor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<String>,
    kind: Kind,
}

#[derive(Clone, Serialize, Deserialize)]
struct SecretRec {
    #[serde(with = "hex_id")]
    id: RowId,
    #[serde(with = "hex_id")]
    project: RowId,
    name: String,
    notes: String,
    values: BTreeMap<Env, Vec<Version>>,
}

impl SecretRec {
    fn set(&self) -> EnvSet {
        let has = |e| self.values.get(&e).is_some_and(|v| !v.is_empty());
        EnvSet {
            development: has(Env::Development),
            staging: has(Env::Staging),
            production: has(Env::Production),
        }
    }

    fn latest(&self) -> Option<&Version> {
        // `>=`: a later environment wins a tie in time.
        self.values
            .values()
            .filter_map(|v| v.last())
            .fold(None, |best: Option<&Version>, v| match best {
                Some(b) if b.at > v.at => Some(b),
                _ => Some(v),
            })
    }

    fn row(&self) -> SecretRow {
        let latest = self.latest();
        SecretRow {
            name: self.name.clone(),
            set: self.set(),
            by: latest.map_or(Actor::You, |v| v.by),
            updated_at: latest.map(|v| v.at.clone()).unwrap_or_default(),
        }
    }

    fn push(&mut self, env: Env, value: SecretValue, by: Actor, kind: Kind) {
        self.push_from(env, value, by, kind, None);
    }

    fn push_from(
        &mut self,
        env: Env,
        value: SecretValue,
        by: Actor,
        kind: Kind,
        source: Option<String>,
    ) {
        self.values.entry(env).or_default().push(Version {
            value,
            at: now_iso(),
            by,
            source,
            kind,
        });
    }

    fn has(&self, env: Env) -> bool {
        self.values.get(&env).is_some_and(|v| !v.is_empty())
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Record {
    Meta(Meta),
    Settings(Settings),
    Project(ProjectRec),
    Secret(SecretRec),
    Profile(Profile),
    Task(TaskRec),
    Rule(RuleRec),
    Agent(AgentRec),
    Login(LoginRec),
    LoginFolder(FolderRec),
    /// A kind from a newer Drakos: kept in the file, not touched.
    #[serde(other)]
    Unknown,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum RecordRef<'a> {
    Meta(&'a Meta),
    Settings(&'a Settings),
    Project(&'a ProjectRec),
    Secret(&'a SecretRec),
    Profile(&'a Profile),
    Task(&'a TaskRec),
    Rule(&'a RuleRec),
    Agent(&'a AgentRec),
    Login(&'a LoginRec),
    LoginFolder(&'a FolderRec),
}

/// What kind a sealed record says it is, whatever its other fields.
fn record_kind(plain: &[u8]) -> Option<String> {
    #[derive(Deserialize)]
    struct Kind {
        kind: String,
    }
    serde_json::from_slice::<Kind>(plain).ok().map(|k| k.kind)
}

fn is_profile(plain: &[u8]) -> bool {
    record_kind(plain).as_deref() == Some("profile")
}

/// Agent records (tasks, rules, agents) this build can't read: left in the
/// file untouched. A rule that can't be read just doesn't apply.
fn is_agent_record(plain: &[u8]) -> bool {
    matches!(
        record_kind(plain).as_deref(),
        Some("task" | "rule" | "agent")
    )
}

fn put(id: RowId, rec: RecordRef<'_>) -> Result<Change, ModelError> {
    let plaintext = Zeroizing::new(serde_json::to_vec(&rec).map_err(|_| VaultError::Corrupt)?);
    Ok(Change::Put { id, plaintext })
}

mod hex_id {
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn to_hex(id: &[u8; 16]) -> String {
        id.iter().map(|b| format!("{b:02x}")).collect()
    }

    pub fn from_hex(s: &str) -> Option<[u8; 16]> {
        if s.len() != 32 || !s.is_ascii() {
            return None;
        }
        let mut out = [0u8; 16];
        for (i, b) in out.iter_mut().enumerate() {
            *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
        }
        Some(out)
    }

    pub fn serialize<S: Serializer>(id: &[u8; 16], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&to_hex(id))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 16], D::Error> {
        from_hex(&String::deserialize(d)?).ok_or_else(|| D::Error::custom("bad id"))
    }
}

mod hex_opt {
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(id: &Option<[u8; 16]>, s: S) -> Result<S::Ok, S::Error> {
        match id {
            Some(id) => s.serialize_some(&super::hex_id::to_hex(id)),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<[u8; 16]>, D::Error> {
        match Option::<String>::deserialize(d)? {
            Some(s) => super::hex_id::from_hex(&s)
                .map(Some)
                .ok_or_else(|| D::Error::custom("bad id")),
            None => Ok(None),
        }
    }
}

// ---- Time -----------------------------------------------------------------

/// UTC now as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn now_iso() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    iso(secs)
}

pub(crate) fn iso(secs: u64) -> String {
    // Howard Hinnant's days-to-civil algorithm.
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

// ---- Validation -----------------------------------------------------------

fn project_name(name: &str) -> Result<String, ModelError> {
    let name = name.trim();
    let n = name.chars().count();
    if n == 0 || n > MAX_PROJECT_NAME || name.contains('/') {
        return Err(ModelError::BadProjectName);
    }
    Ok(name.to_string())
}

fn check_value(v: &str) -> Result<(), ModelError> {
    if v.is_empty() {
        return Err(ModelError::NoValue);
    }
    if v.len() > MAX_VALUE {
        return Err(ModelError::ValueTooLong);
    }
    Ok(())
}

// ---- The vault ------------------------------------------------------------

/// An unlocked vault: the file, its keys and the decrypted records. Dropping it
/// zeroises the keys and values.
pub struct Vault {
    store: Store,
    unlocked: Unlocked,
    meta: (RowId, Meta),
    settings: (RowId, Settings),
    /// The first profile read; any others are removed on the next profile save.
    profile: Option<(RowId, Profile)>,
    extra_profiles: Vec<RowId>,
    projects: Vec<ProjectRec>,
    secrets: Vec<SecretRec>,
    /// Answered agent tasks. Waiting ones are in the inbox.
    tasks: Vec<TaskRec>,
    rules: Vec<RuleRec>,
    agents: Vec<AgentRec>,
    logins: Vec<LoginRec>,
    folders: Vec<FolderRec>,
}

impl fmt::Debug for Vault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[redacted]")
    }
}

impl Vault {
    pub fn create(
        path: &Path,
        password: &str,
        kdf: KdfParams,
    ) -> Result<(Vault, SecretKey), VaultError> {
        // Built under a staging name and published only once its first records
        // are written: a failure leaves no half-made vault at `path`.
        let (mut store, unlocked, sk) =
            Store::create_staged(path, password, kdf, Box::new(crypto::OsRandom))?;
        let now = now_iso();
        let meta = Meta {
            vault_name: DEFAULT_VAULT_NAME.into(),
            created_at: now.clone(),
            kit_unconfirmed: true,
        };
        let settings = Settings {
            auto_lock_minutes: 5,
            lock_on_sleep: true,
            clipboard_clear_seconds: 30,
            default_agent: "Claude Code".into(),
            run_commands: false,
            password_changed_at: now,
        };
        let (meta_id, settings_id) = (crypto::random_id(), crypto::random_id());
        let changes = [
            put(meta_id, RecordRef::Meta(&meta)),
            put(settings_id, RecordRef::Settings(&settings)),
        ];
        let changes: Vec<Change> = changes
            .into_iter()
            .collect::<Result<_, _>>()
            .map_err(|_| VaultError::Corrupt)?;
        store.write(&unlocked, &changes)?;
        let store = store.publish()?;
        let vault = Vault {
            store,
            unlocked,
            meta: (meta_id, meta),
            settings: (settings_id, settings),
            profile: None,
            extra_profiles: Vec::new(),
            projects: Vec::new(),
            secrets: Vec::new(),
            tasks: Vec::new(),
            rules: Vec::new(),
            agents: Vec::new(),
            logins: Vec::new(),
            folders: Vec::new(),
        };
        Ok((vault, sk))
    }

    pub fn unlock(store: Store, password: &str, sk: &SecretKey) -> Result<Vault, VaultError> {
        let unlocked = store.unlock(password, sk)?;
        let (mut meta, mut settings) = (None, None);
        let (mut projects, mut secrets) = (Vec::new(), Vec::new());
        let (mut profile, mut extra_profiles) = (None, Vec::new());
        let (mut tasks, mut rules, mut agents) = (Vec::new(), Vec::new(), Vec::new());
        let (mut logins, mut folders) = (Vec::new(), Vec::new());
        for (id, _, plain) in store.read_all(&unlocked)? {
            let record = match serde_json::from_slice::<Record>(&plain) {
                Ok(r) => r,
                // A profile this build can't read is cosmetic: set it aside (the next
                // profile save removes it) rather than refuse the vault.
                Err(_) if is_profile(&plain) => {
                    extra_profiles.push(id);
                    continue;
                }
                Err(_) if is_agent_record(&plain) => continue,
                Err(_) => return Err(VaultError::Corrupt),
            };
            match record {
                Record::Meta(m) if meta.is_none() => meta = Some((id, m)),
                Record::Settings(s) if settings.is_none() => settings = Some((id, s)),
                Record::Project(p) if p.id == id => projects.push(p),
                Record::Secret(s) if s.id == id => secrets.push(s),
                Record::Login(l) if l.id == id => logins.push(l),
                Record::LoginFolder(f) if f.id == id => folders.push(f),
                // A spare profile is cosmetic: never a reason to refuse the vault.
                Record::Profile(p) if profile.is_none() => profile = Some((id, p)),
                Record::Profile(_) => extra_profiles.push(id),
                Record::Task(t) if t.id == id => tasks.push(t),
                Record::Rule(r) if r.id == id => rules.push(r),
                Record::Agent(a) if a.id == id => agents.push(a),
                Record::Unknown => {}
                _ => return Err(VaultError::Corrupt),
            }
        }
        let (Some(meta), Some(settings)) = (meta, settings) else {
            return Err(VaultError::Corrupt);
        };
        Ok(Vault {
            store,
            unlocked,
            meta,
            settings,
            profile,
            extra_profiles,
            projects,
            secrets,
            tasks,
            rules,
            agents,
            logins,
            folders,
        })
    }

    pub fn header(&self) -> &Header {
        self.store.header()
    }

    pub fn backup_to(&self, dest: &Path) -> Result<(), VaultError> {
        self.store.backup_to(dest)
    }

    fn write(&mut self, changes: &[Change]) -> Result<(), ModelError> {
        self.store
            .write(&self.unlocked, changes)
            .map_err(ModelError::from)
    }

    // ---- Name and settings ----

    pub fn name(&self) -> &str {
        &self.meta.1.vault_name
    }

    /// When the vault was created (ISO 8601, UTC).
    pub fn created_at(&self) -> &str {
        &self.meta.1.created_at
    }

    pub fn rename(&mut self, name: &str) -> Result<(), ModelError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(ModelError::NameNeeded);
        }
        if name.chars().count() > MAX_VAULT_NAME {
            return Err(ModelError::NameTooLong);
        }
        let mut meta = self.meta.1.clone();
        meta.vault_name = name.to_string();
        self.write(&[put(self.meta.0, RecordRef::Meta(&meta))?])?;
        self.meta.1 = meta;
        Ok(())
    }

    /// The user hasn't confirmed saving this vault's Emergency Kit yet.
    pub fn kit_unconfirmed(&self) -> bool {
        self.meta.1.kit_unconfirmed
    }

    /// The Emergency Kit is saved: stop asking for it.
    pub fn confirm_kit(&mut self) -> Result<(), ModelError> {
        if !self.meta.1.kit_unconfirmed {
            return Ok(());
        }
        let mut meta = self.meta.1.clone();
        meta.kit_unconfirmed = false;
        self.write(&[put(self.meta.0, RecordRef::Meta(&meta))?])?;
        self.meta.1 = meta;
        Ok(())
    }

    pub fn profile(&self) -> Option<&Profile> {
        self.profile.as_ref().map(|p| &p.1)
    }

    /// Replaces the profile, creating it on first save.
    pub fn set_profile(&mut self, p: Profile) -> Result<(), ModelError> {
        let p = p.checked()?;
        let id = self
            .profile
            .as_ref()
            .map_or_else(crypto::random_id, |(id, _)| *id);
        let mut changes = vec![put(id, RecordRef::Profile(&p))?];
        changes.extend(self.extra_profiles.iter().map(|&id| Change::Delete { id }));
        self.write(&changes)?;
        self.profile = Some((id, p));
        self.extra_profiles.clear();
        Ok(())
    }

    pub fn settings(&self) -> &Settings {
        &self.settings.1
    }

    /// `password_changed_at` can't be set from here; it keeps its value.
    pub fn update_settings(&mut self, mut s: Settings) -> Result<(), ModelError> {
        let agent = s.default_agent.trim();
        if !AUTO_LOCK_MINUTES.contains(&s.auto_lock_minutes)
            || !CLIPBOARD_CLEAR_SECONDS.contains(&s.clipboard_clear_seconds)
            || agent.is_empty()
            || agent.chars().count() > 64
        {
            return Err(ModelError::BadSetting);
        }
        s.default_agent = agent.to_string();
        s.password_changed_at = self.settings.1.password_changed_at.clone();
        self.write(&[put(self.settings.0, RecordRef::Settings(&s))?])?;
        self.settings.1 = s;
        Ok(())
    }

    // ---- Projects ----

    fn find(&self, path: &[String]) -> Result<&ProjectRec, ModelError> {
        let mut parent = None;
        let mut found = None;
        for seg in path {
            let p = self
                .projects
                .iter()
                .find(|p| p.parent == parent && p.name == *seg)
                .ok_or(ModelError::NotFound)?;
            parent = Some(p.id);
            found = Some(p);
        }
        found.ok_or(ModelError::NotFound)
    }

    fn path_of(&self, id: RowId) -> Vec<String> {
        let mut out = Vec::new();
        let mut cur = Some(id);
        while let Some(id) = cur {
            let Some(p) = self.projects.iter().find(|p| p.id == id) else {
                break;
            };
            out.push(p.name.clone());
            cur = p.parent;
            if out.len() > 8 {
                break;
            }
        }
        out.reverse();
        out
    }

    fn sibling_taken(&self, parent: Option<RowId>, name: &str, except: Option<RowId>) -> bool {
        let lower = name.to_lowercase();
        self.projects
            .iter()
            .any(|p| p.parent == parent && Some(p.id) != except && p.name.to_lowercase() == lower)
    }

    /// Sidebar tree. Counts include subfolders' secrets.
    pub fn tree(&self) -> Vec<ProjectNode> {
        let mut own: HashMap<RowId, usize> = HashMap::new();
        for s in &self.secrets {
            *own.entry(s.project).or_default() += 1;
        }
        self.nodes(None, &own, 0)
    }

    fn nodes(
        &self,
        parent: Option<RowId>,
        own: &HashMap<RowId, usize>,
        depth: usize,
    ) -> Vec<ProjectNode> {
        if depth > 8 {
            return Vec::new();
        }
        let mut kids: Vec<&ProjectRec> = self
            .projects
            .iter()
            .filter(|p| p.parent == parent)
            .collect();
        kids.sort_by_cached_key(|p| (p.name.to_lowercase(), p.name.clone()));
        kids.into_iter()
            .map(|p| {
                let children = self.nodes(Some(p.id), own, depth + 1);
                let count = own.get(&p.id).copied().unwrap_or(0)
                    + children.iter().map(|c| c.count).sum::<usize>();
                ProjectNode {
                    name: p.name.clone(),
                    count,
                    children,
                }
            })
            .collect()
    }

    /// One level of subfolders, as the sidebar shows them.
    pub fn create_project(
        &mut self,
        parent: Option<&[String]>,
        name: &str,
    ) -> Result<(), ModelError> {
        let name = project_name(name)?;
        let parent = match parent {
            None => None,
            Some(path) => {
                let p = self.find(path)?;
                if p.parent.is_some() {
                    return Err(ModelError::TooDeep);
                }
                Some(p.id)
            }
        };
        if self.sibling_taken(parent, &name, None) {
            return Err(ModelError::NameTaken);
        }
        let rec = ProjectRec {
            id: crypto::random_id(),
            name,
            parent,
            envs: Env::ALL.to_vec(),
            created_at: now_iso(),
        };
        self.write(&[put(rec.id, RecordRef::Project(&rec))?])?;
        self.projects.push(rec);
        Ok(())
    }

    pub fn rename_project(&mut self, path: &[String], name: &str) -> Result<(), ModelError> {
        let name = project_name(name)?;
        let mut rec = self.find(path)?.clone();
        if self.sibling_taken(rec.parent, &name, Some(rec.id)) {
            return Err(ModelError::NameTaken);
        }
        rec.name = name;
        self.write(&[put(rec.id, RecordRef::Project(&rec))?])?;
        if let Some(p) = self.projects.iter_mut().find(|p| p.id == rec.id) {
            *p = rec;
        }
        Ok(())
    }

    /// Deletes the project and its secrets. Refuses while it has subfolders.
    pub fn delete_project(&mut self, path: &[String]) -> Result<(), ModelError> {
        let id = self.find(path)?.id;
        if self.projects.iter().any(|p| p.parent == Some(id)) {
            return Err(ModelError::HasSubfolders);
        }
        let mut changes = vec![Change::Delete { id }];
        changes.extend(
            self.secrets
                .iter()
                .filter(|s| s.project == id)
                .map(|s| Change::Delete { id: s.id }),
        );
        self.write(&changes)?;
        self.projects.retain(|p| p.id != id);
        self.secrets.retain(|s| s.project != id);
        Ok(())
    }

    // ---- Secrets ----

    fn own_index(&self, project: RowId, name: &str) -> Option<usize> {
        self.secrets
            .iter()
            .position(|s| s.project == project && s.name == name)
    }

    /// The project's own secret, or the parent's when the project doesn't define it.
    fn resolve(&self, path: &[String], name: &str) -> Result<&SecretRec, ModelError> {
        let p = self.find(path)?;
        let find = |project: RowId| {
            self.secrets
                .iter()
                .find(|s| s.project == project && s.name == name)
        };
        find(p.id)
            .or_else(|| p.parent.and_then(find))
            .ok_or(ModelError::NotFound)
    }

    pub fn view(&self, path: &[String]) -> Result<SecretsView, ModelError> {
        let p = self.find(path)?;
        let mut own: Vec<SecretRow> = self
            .secrets
            .iter()
            .filter(|s| s.project == p.id)
            .map(SecretRec::row)
            .collect();
        own.sort_by(|a, b| a.name.cmp(&b.name));
        let (from, mut inherited) = match p.parent {
            Some(parent) => {
                let mine: HashSet<&str> = own.iter().map(|r| r.name.as_str()).collect();
                let rows: Vec<SecretRow> = self
                    .secrets
                    .iter()
                    .filter(|s| s.project == parent && !mine.contains(s.name.as_str()))
                    .map(SecretRec::row)
                    .collect();
                let from = self
                    .projects
                    .iter()
                    .find(|x| x.id == parent)
                    .map(|x| x.name.clone());
                (from, rows)
            }
            None => (None, Vec::new()),
        };
        inherited.sort_by(|a, b| a.name.cmp(&b.name));
        let mut missing = EnvCounts::default();
        for r in own.iter().chain(&inherited) {
            missing.development += usize::from(!r.set.get(Env::Development));
            missing.staging += usize::from(!r.set.get(Env::Staging));
            missing.production += usize::from(!r.set.get(Env::Production));
        }
        Ok(SecretsView {
            path: path.to_vec(),
            own,
            inherited: Inherited {
                from,
                secrets: inherited,
            },
            missing,
        })
    }

    pub fn detail(&self, path: &[String], name: &str) -> Result<SecretDetail, ModelError> {
        let s = self.resolve(path, name)?;
        let mut items: Vec<(&Version, usize, Env)> = Vec::new();
        for (env, versions) in &s.values {
            items.extend(versions.iter().enumerate().map(|(i, v)| (v, i, *env)));
        }
        // Newest first; within one environment the list order is the truth.
        items.sort_by(|a, b| b.0.at.cmp(&a.0.at).then(b.1.cmp(&a.1)));
        // One entry per edit: every write today touches one environment, so two
        // entries that look alike (same second, actor and kind) are still two edits.
        let history: Vec<HistoryEntry> = items
            .into_iter()
            .map(|(v, index, env)| HistoryEntry {
                kind: v.kind,
                by: v.by,
                envs: vec![env],
                site: v.source.clone(),
                at: v.at.clone(),
                versions: vec![VersionRef {
                    env,
                    index,
                    current: s.values.get(&env).is_some_and(|all| all.len() == index + 1),
                }],
            })
            .collect();
        Ok(SecretDetail {
            name: s.name.clone(),
            path: path.to_vec(),
            set: s.set(),
            last_used_at: None,
            history,
        })
    }

    /// The current value in `env`: the project's own, or inherited.
    pub fn value(
        &self,
        path: &[String],
        name: &str,
        env: Env,
    ) -> Result<Zeroizing<String>, ModelError> {
        let s = self.resolve(path, name)?;
        let v = s
            .values
            .get(&env)
            .and_then(|v| v.last())
            .ok_or(ModelError::NotFound)?;
        Ok(Zeroizing::new(v.value.0.as_str().to_owned()))
    }

    /// Every value `env` has had, oldest first.
    pub fn history_values(
        &self,
        path: &[String],
        name: &str,
        env: Env,
    ) -> Result<Vec<Zeroizing<String>>, ModelError> {
        let s = self.resolve(path, name)?;
        let versions = s.values.get(&env).ok_or(ModelError::NotFound)?;
        Ok(versions
            .iter()
            .map(|v| Zeroizing::new(v.value.0.as_str().to_owned()))
            .collect())
    }

    /// A line replaces a value only when the secret already has one in `env`.
    pub fn preview_env(&self, path: &[String], env: Env, text: &str) -> EnvPreview {
        let parsed = dotenv::parse(text);
        let existing: HashSet<&str> = match self.find(path) {
            Ok(p) => self
                .secrets
                .iter()
                .filter(|s| s.project == p.id && s.has(env))
                .map(|s| s.name.as_str())
                .collect(),
            Err(_) => HashSet::new(),
        };
        let entries = parsed
            .entries
            .iter()
            .map(|e| PreviewEntry {
                line: e.line,
                name: e.name.clone(),
                status: if existing.contains(e.name.as_str()) {
                    PreviewStatus::Replaces
                } else {
                    PreviewStatus::New
                },
            })
            .collect();
        EnvPreview {
            entries,
            errors: parsed.errors,
        }
    }

    /// Add or replace values in one environment, all in one write. A replaced
    /// value stays in history.
    pub fn add(
        &mut self,
        path: &[String],
        env: Env,
        entries: Vec<(String, Zeroizing<String>)>,
        by: Actor,
    ) -> Result<(), ModelError> {
        let (changes, updated) = self.prepare_add(path, env, entries, by, None)?;
        self.write(&changes)?;
        self.apply_add(updated);
        Ok(())
    }

    fn apply_add(&mut self, updated: Vec<(Option<usize>, SecretRec)>) {
        for (at, rec) in updated {
            match at {
                Some(i) => self.secrets[i] = rec,
                None => self.secrets.push(rec),
            }
        }
    }

    /// The writes `add` makes, without making them, so another record (an
    /// agent task) can land in the same transaction.
    #[allow(clippy::type_complexity)]
    fn prepare_add(
        &self,
        path: &[String],
        env: Env,
        entries: Vec<(String, Zeroizing<String>)>,
        by: Actor,
        source: Option<String>,
    ) -> Result<(Vec<Change>, Vec<(Option<usize>, SecretRec)>), ModelError> {
        let project = self.find(path)?.id;
        let mut seen = HashSet::new();
        for (name, value) in &entries {
            if !dotenv::valid_name(name) {
                return Err(ModelError::BadSecretName);
            }
            check_value(value)?;
            if !seen.insert(name.as_str()) {
                return Err(ModelError::Repeated);
            }
        }
        let index: HashMap<&str, usize> = self
            .secrets
            .iter()
            .enumerate()
            .filter(|(_, s)| s.project == project)
            .map(|(i, s)| (s.name.as_str(), i))
            .collect();
        let mut updated: Vec<(Option<usize>, SecretRec)> = Vec::with_capacity(entries.len());
        for (name, value) in entries {
            let (at, mut rec) = match index.get(name.as_str()) {
                Some(&i) => (Some(i), self.secrets[i].clone()),
                None => (
                    None,
                    SecretRec {
                        id: crypto::random_id(),
                        project,
                        name,
                        notes: String::new(),
                        values: BTreeMap::new(),
                    },
                ),
            };
            let kind = if rec.has(env) {
                Kind::Rotated
            } else {
                Kind::Added
            };
            rec.push_from(env, SecretValue(value), by, kind, source.clone());
            updated.push((at, rec));
        }
        let changes = updated
            .iter()
            .map(|(_, r)| put(r.id, RecordRef::Secret(r)))
            .collect::<Result<Vec<_>, _>>()?;
        Ok((changes, updated))
    }

    /// Parse `.env` text here (the one parser) and add every entry, or nothing if
    /// any line has an error. Returns how many were added.
    pub fn add_env(
        &mut self,
        path: &[String],
        env: Env,
        text: &str,
        by: Actor,
    ) -> Result<usize, ModelError> {
        let parsed = dotenv::parse(text);
        if !parsed.errors.is_empty() {
            return Err(ModelError::EnvErrors);
        }
        if parsed.entries.is_empty() {
            return Err(ModelError::NoValue);
        }
        let n = parsed.entries.len();
        self.add(
            path,
            env,
            parsed
                .entries
                .into_iter()
                .map(|e| (e.name, e.value))
                .collect(),
            by,
        )?;
        Ok(n)
    }

    fn replace_secret(&mut self, rec: SecretRec) -> Result<(), ModelError> {
        self.write(&[put(rec.id, RecordRef::Secret(&rec))?])?;
        if let Some(s) = self.secrets.iter_mut().find(|s| s.id == rec.id) {
            *s = rec;
        }
        Ok(())
    }

    fn own(&self, path: &[String], name: &str) -> Result<SecretRec, ModelError> {
        let project = self.find(path)?.id;
        let i = self.own_index(project, name).ok_or(ModelError::NotFound)?;
        Ok(self.secrets[i].clone())
    }

    pub fn set_value(
        &mut self,
        path: &[String],
        name: &str,
        env: Env,
        value: Zeroizing<String>,
        by: Actor,
    ) -> Result<(), ModelError> {
        check_value(&value)?;
        let mut rec = self.own(path, name)?;
        let kind = if rec.has(env) {
            Kind::Edited
        } else {
            Kind::Added
        };
        rec.push(env, SecretValue(value), by, kind);
        self.replace_secret(rec)
    }

    /// Bring back an old value by appending a copy of it. History is never rewritten.
    pub fn restore(
        &mut self,
        path: &[String],
        name: &str,
        env: Env,
        version_index: usize,
    ) -> Result<(), ModelError> {
        let mut rec = self.own(path, name)?;
        let old = rec
            .values
            .get(&env)
            .and_then(|v| v.get(version_index))
            .map(|v| v.value.clone())
            .ok_or(ModelError::NotFound)?;
        rec.push(env, old, Actor::You, Kind::Edited);
        self.replace_secret(rec)
    }

    pub fn delete_secret(&mut self, path: &[String], name: &str) -> Result<(), ModelError> {
        let id = self.own(path, name)?.id;
        self.write(&[Change::Delete { id }])?;
        self.secrets.retain(|s| s.id != id);
        Ok(())
    }

    pub fn search_index(&self) -> Vec<SearchSecret> {
        let mut paths: HashMap<RowId, Vec<String>> = HashMap::new();
        let mut out: Vec<SearchSecret> = self
            .secrets
            .iter()
            .map(|s| SearchSecret {
                name: s.name.clone(),
                path: paths
                    .entry(s.project)
                    .or_insert_with(|| self.path_of(s.project))
                    .clone(),
                set: s.set(),
            })
            .collect();
        out.sort_by(|a, b| a.path.cmp(&b.path).then_with(|| a.name.cmp(&b.name)));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::{Meta, iso};

    #[test]
    fn vaults_from_before_the_kit_marker_count_as_confirmed() {
        let m: Meta = serde_json::from_str(r#"{"vault_name":"Work","created_at":"x"}"#).unwrap();
        assert!(!m.kit_unconfirmed);
    }

    #[test]
    fn iso_dates() {
        assert_eq!(iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(iso(1_796_644_800), "2026-12-07T12:00:00Z");
        assert_eq!(iso(4_107_542_399), "2100-02-28T23:59:59Z");
    }
}
