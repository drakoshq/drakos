//! The vault session (none, locked or unlocked) and the Tauri commands over it.
//!
//! The desktop app is the only process that ever holds the unlocked vault. The
//! webview gets values only from `reveal`; copying happens here.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use drakos_core::crypto::{self, KdfParams, SecretKey};
use drakos_core::ipc::VaultState;
use drakos_core::vault::tasks::{self, AgentView, RuleView, TaskDetail, TaskList};
use drakos_core::vault::{
    Actor, Env, EnvPreview, Header, ModelError, Profile, ProjectNode, SecretDetail, SecretsView,
    Settings, Store, Vault, VaultError, owner_only,
};
use drakos_platform::clipboard::Clipboard;
use drakos_platform::keychain::KeyStore;
use drakos_platform::sleep::SleepDetector;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use zeroize::Zeroizing;

pub const FILE: &str = "vault.drakos";
/// The vault's name in plain text, beside the vault, for the lock screen
/// (General says it's "Shown on the unlock screen"). Nothing else is outside.
pub const LABEL: &str = "vault.label";
/// The create screen asks for "Strong" (zxcvbn 3+); the app checks it too.
pub const MIN_STRENGTH: u8 = 3;
const WORKSPACE_NAME: &str = "Personal";
/// The lock screen's name when the label is missing.
const LOCKED_NAME: &str = "Drakos";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SessionError {
    #[error("locked")]
    Locked,
    #[error("A vault already exists")]
    Exists,
    #[error("No vault yet")]
    NoVault,
    #[error("Password too weak")]
    WeakPassword,
    #[error("wrong-password")]
    WrongPassword,
    #[error("bad-secret-key")]
    BadSecretKey,
    #[error("No Secret Key on this device")]
    NoSecretKey,
    #[error("Clipboard not available")]
    Clipboard,
    #[error("Save the Emergency Kit or copy the Secret Key first")]
    KitNotSaved,
    #[error("{0}")]
    Model(ModelError),
}

impl From<ModelError> for SessionError {
    fn from(e: ModelError) -> Self {
        match e {
            ModelError::Vault(v) => v.into(),
            e => SessionError::Model(e),
        }
    }
}

impl From<VaultError> for SessionError {
    fn from(e: VaultError) -> Self {
        match e {
            VaultError::WrongPassword => SessionError::WrongPassword,
            VaultError::BadSecretKey => SessionError::BadSecretKey,
            e => SessionError::Model(ModelError::Vault(e)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub name: String,
    pub vault_name: String,
    pub locked_at: String,
    pub projects: Vec<ProjectNode>,
}

fn hex(id: &[u8; 16]) -> String {
    id.iter().map(|b| format!("{b:02x}")).collect()
}

fn hex32(b: &[u8; 32]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn parse_hex32(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 || !s.is_ascii() {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

/// The keychain entry holding a vault's checked inbox key (public, but its
/// integrity matters).
fn inbox_account(vault_id: &[u8; 16]) -> String {
    format!("{}.inbox", hex(vault_id))
}

pub fn score_password(password: &str) -> u8 {
    score_with(password, &[])
}

/// The strength score with words the password shouldn't lean on (a login's
/// title, username and website): a password built from them scores lower.
pub fn score_with(password: &str, inputs: &[&str]) -> u8 {
    if password.is_empty() {
        return 0;
    }
    let inputs: Vec<&str> = inputs.iter().copied().filter(|i| !i.is_empty()).collect();
    zxcvbn::zxcvbn(password, &inputs).score().into()
}

pub struct VaultSession {
    path: PathBuf,
    keys: Arc<dyn KeyStore>,
    /// `None`: tune Argon2id on this machine at creation.
    kdf: Option<KdfParams>,
    vault: Option<Vault>,
    /// The Secret Key of a vault created in this run, for the Emergency Kit
    /// when the keychain isn't available. Dropped on lock once the Kit is saved.
    fresh_key: Option<Zeroizing<String>>,
    /// Created, and the user hasn't confirmed saving the Emergency Kit. Until
    /// then the new key may be the only copy: locking (by hand, idle or sleep)
    /// keeps it for this run, and quitting asks first. The vault keeps its own
    /// marker, so the Kit comes back after a restart too.
    kit_pending: bool,
    /// The Kit was confirmed while the vault was locked: record it in the
    /// vault at the next unlock.
    kit_confirm_due: bool,
    /// The Kit was written to a file or the key copied out: a copy exists
    /// outside this process. Confirming the Kit needs this.
    key_saved_elsewhere: bool,
    /// The OS keychain took the new key, so a restart on this device can unlock.
    key_in_keychain: bool,
    last_active: Instant,
    /// Time the machine spent asleep since `last_active`, which a monotonic
    /// clock that stops during suspend (Linux, macOS) doesn't see.
    asleep: Duration,
    /// Sleep the next tick will report that happened before `last_active`:
    /// activity after waking cancels it.
    asleep_before_active: Duration,
    locked_at: String,
    name_hint: Option<String>,
    sleep: SleepDetector,
    /// The inbox key checked at the last unlock (also kept in the keychain).
    /// A locked app seals agent submissions only to this key: the file's own
    /// copy is plaintext, so a swapped file could name someone else's key.
    inbox_pin: Option<([u8; 16], [u8; 32])>,
    /// Agents that called while locked, saved at the next unlock.
    seen_locked: Vec<(String, Option<String>, u64)>,
    /// Inbox entries this app sealed while locked: only these can use an
    /// "always allow" rule (anyone can seal to the public inbox key).
    vouched: tasks::Vouched,
}

impl VaultSession {
    pub fn new(dir: &Path, keys: Arc<dyn KeyStore>, kdf: Option<KdfParams>) -> Self {
        let name_hint = std::fs::read_to_string(dir.join(LABEL))
            .ok()
            .map(|s| s.trim().chars().take(64).collect::<String>())
            .filter(|s| !s.is_empty());
        VaultSession {
            path: dir.join(FILE),
            keys,
            kdf,
            vault: None,
            fresh_key: None,
            kit_pending: false,
            kit_confirm_due: false,
            key_saved_elsewhere: false,
            key_in_keychain: false,
            last_active: Instant::now(),
            asleep: Duration::ZERO,
            asleep_before_active: Duration::ZERO,
            locked_at: drakos_core::vault::model::now_iso(),
            name_hint,
            sleep: SleepDetector::new(),
            inbox_pin: None,
            seen_locked: Vec::new(),
            vouched: tasks::Vouched::default(),
        }
    }

    /// Best effort: a missing label only means the lock screen says "Drakos".
    /// Owner-only, like the vault: the name is private too.
    fn write_label(&self, name: &str) {
        let _ = write_private(&self.path.with_file_name(LABEL), name.as_bytes());
    }

    pub fn rename(&mut self, name: &str) -> Result<(), SessionError> {
        let v = self.vault_mut()?;
        v.rename(name)?;
        let name = v.name().to_string();
        self.write_label(&name);
        self.name_hint = Some(name);
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn state(&self) -> VaultState {
        if self.vault.is_some() {
            VaultState::Unlocked
        } else if self.path.is_file() {
            VaultState::Locked
        } else {
            VaultState::None
        }
    }

    fn stored_key(&self, vault_id: &[u8; 16]) -> Option<SecretKey> {
        self.keys
            .get(&hex(vault_id))
            .and_then(|s| SecretKey::parse(&s).ok())
    }

    /// The new vault's key while its Kit isn't saved yet.
    fn pending_key(&self) -> Option<SecretKey> {
        self.fresh_key
            .as_ref()
            .filter(|_| self.kit_pending)
            .and_then(|k| SecretKey::parse(k).ok())
    }

    /// Locked, and this device's keychain doesn't hold the vault's Secret Key.
    pub fn needs_secret_key(&self) -> bool {
        self.vault.is_none()
            && self.pending_key().is_none()
            && Store::open(&self.path)
                .is_ok_and(|s| self.stored_key(&s.header().vault_id).is_none())
    }

    /// Returns the new Secret Key, to show once.
    pub fn create(
        &mut self,
        password: &str,
        now: Instant,
    ) -> Result<Zeroizing<String>, SessionError> {
        if self.path.exists() {
            return Err(SessionError::Exists);
        }
        if score_password(password) < MIN_STRENGTH {
            return Err(SessionError::WeakPassword);
        }
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|_| VaultError::Io)?;
            owner_only(dir).map_err(|_| VaultError::Io)?;
        }
        let kdf = match self.kdf {
            Some(k) => k,
            None => crypto::tune_kdf(Duration::from_secs(1)).map_err(VaultError::from)?,
        };
        let (vault, sk) = Vault::create(&self.path, password, kdf)?;
        let shown = Zeroizing::new(sk.display());
        self.key_in_keychain = self.keys.set(&hex(&vault.header().vault_id), &shown);
        self.key_saved_elsewhere = false;
        self.write_label(vault.name());
        self.vault = Some(vault);
        self.fresh_key = Some(shown.clone());
        self.kit_pending = true;
        self.active(now);
        self.opened();
        Ok(shown)
    }

    /// With the keychain's Secret Key, or the one the user typed. A typed key
    /// that works is saved to the keychain when possible.
    pub fn unlock(
        &mut self,
        password: &str,
        typed: Option<&str>,
        now: Instant,
    ) -> Result<(), SessionError> {
        if self.vault.is_some() {
            return Ok(());
        }
        if !self.path.is_file() {
            return Err(SessionError::NoVault);
        }
        let store = Store::open(&self.path)?;
        let vault_id = store.header().vault_id;
        let typed = typed.map(str::trim).filter(|t| !t.is_empty());
        let sk = match typed {
            Some(t) => SecretKey::parse(t).map_err(|_| SessionError::BadSecretKey)?,
            None => self
                .stored_key(&vault_id)
                .or_else(|| self.pending_key())
                .ok_or(SessionError::NoSecretKey)?,
        };
        let mut vault = Vault::unlock(store, password, &sk)?;
        // Folders made before they were owner-only. Best effort.
        if let Some(dir) = self.path.parent() {
            let _ = owner_only(dir);
        }
        if typed.is_some() {
            self.keys.set(&hex(&vault_id), &sk.display());
        }
        if vault.kit_unconfirmed() {
            if self.kit_confirm_due {
                // Best effort: if it can't be written, the Kit is asked for again.
                self.kit_confirm_due = vault.confirm_kit().is_err();
            } else if !self.kit_pending {
                // Not confirmed in an earlier run: show the Kit again.
                self.kit_pending = true;
                self.fresh_key = Some(Zeroizing::new(sk.display()));
                // Typing the key proves the user has a copy of it.
                self.key_saved_elsewhere = typed.is_some();
                self.key_in_keychain = self.stored_key(&vault_id).is_some();
            }
        }
        self.name_hint = Some(vault.name().to_string());
        self.write_label(vault.name());
        self.vault = Some(vault);
        self.active(now);
        self.opened();
        Ok(())
    }

    /// Just unlocked (or created): pin the inbox key, save the agents seen
    /// while locked, and settle the inbox (expiry, rules).
    fn opened(&mut self) {
        let now = crate::agents::unix_now();
        let Some(v) = self.vault.as_mut() else { return };
        let h = v.header();
        let (id, pk) = (h.vault_id, h.inbox_pk);
        self.inbox_pin = Some((id, pk));
        self.keys.set(&inbox_account(&id), &hex32(&pk));
        for (name, program, at) in self.seen_locked.drain(..) {
            let _ = v.agent_seen(&name, program.as_deref(), at);
        }
        let _ = v.sweep(now, &self.vouched);
    }

    /// Settle the inbox: expiry, and rules for the entries this app vouches for.
    pub fn sweep(&mut self, now: u64) -> Result<bool, SessionError> {
        let v = self.vault.as_mut().ok_or(SessionError::Locked)?;
        Ok(v.sweep(now, &self.vouched)?)
    }

    /// The app sealed this entry itself (see `vouched`).
    pub fn vouch(&mut self, digest: [u8; 32]) {
        self.vouched.insert(digest);
    }

    /// The inbox key to seal to while locked: only one checked at an unlock.
    pub fn pinned_inbox(&self, header: &Header) -> Option<[u8; 32]> {
        let pk = match self.inbox_pin {
            Some((id, pk)) if id == header.vault_id => Some(pk),
            _ => self
                .keys
                .get(&inbox_account(&header.vault_id))
                .and_then(|s| parse_hex32(&s)),
        };
        pk.filter(|pk| *pk == header.inbox_pk)
    }

    /// An agent called. Saved in the vault when it's open, kept until then.
    pub fn agent_seen(&mut self, name: &str, program: Option<&str>, now: u64) {
        match self.vault.as_mut() {
            Some(v) => {
                let _ = v.agent_seen(name, program, now);
            }
            None => {
                let program = program.map(str::to_string);
                let full = self.seen_locked.len() >= 50;
                match self
                    .seen_locked
                    .iter_mut()
                    .find(|(n, p, _)| n == name && *p == program)
                {
                    Some(seen) => seen.2 = now,
                    None if !full => self.seen_locked.push((name.to_string(), program, now)),
                    None => {}
                }
            }
        }
    }

    /// Drops the vault (keys and values zeroise). `true` if it was unlocked.
    pub fn lock(&mut self) -> bool {
        if !self.kit_pending {
            self.fresh_key = None;
        }
        match self.vault.take() {
            Some(v) => {
                self.name_hint = Some(v.name().to_string());
                drop(v);
                self.locked_at = drakos_core::vault::model::now_iso();
                true
            }
            None => false,
        }
    }

    /// The user confirmed they saved the Emergency Kit. Refused until the Kit
    /// was written to a file or the key copied: the checkbox alone isn't a copy.
    pub fn kit_saved(&mut self) -> Result<(), SessionError> {
        if self.kit_pending && !self.key_saved_elsewhere {
            return Err(SessionError::KitNotSaved);
        }
        self.confirm_kit()?;
        Ok(())
    }

    /// The Kit PDF was written to a file (from setup or Settings): it's saved.
    pub fn kit_written(&mut self) {
        self.key_saved_elsewhere = true;
        if self.confirm_kit().is_err() {
            // The PDF is saved, so this run counts it; the vault records it at
            // the next unlock (until then a restart asks for the Kit again).
            self.kit_confirm_due = true;
            self.kit_pending = false;
        }
    }

    /// Marks the Kit saved: in the vault now, or at the next unlock if it's
    /// locked. Nothing changes here unless that's recorded.
    fn confirm_kit(&mut self) -> Result<(), SessionError> {
        match self.vault.as_mut() {
            Some(v) => {
                v.confirm_kit()?;
                self.kit_confirm_due = false;
            }
            None => self.kit_confirm_due = true,
        }
        self.kit_pending = false;
        Ok(())
    }

    /// The Secret Key was copied to the clipboard. With the box ticked, that's
    /// the user's word they saved it; on its own the clipboard (which clears
    /// itself) isn't a copy, so it doesn't make quitting safe.
    pub fn key_copied(&mut self) {
        self.key_saved_elsewhere = true;
    }

    pub fn kit_pending(&self) -> bool {
        self.kit_pending
    }

    /// The only copy of a new vault's Secret Key is in this process: quitting
    /// now would leave a vault nobody can open.
    pub fn key_at_risk(&self) -> bool {
        self.kit_pending && !self.key_in_keychain
    }

    /// The new vault's key, for the Emergency Kit screen while it's pending.
    pub fn pending_kit_key(&self) -> Result<Option<Zeroizing<String>>, SessionError> {
        self.vault()?;
        Ok(self.fresh_key.clone().filter(|_| self.kit_pending))
    }

    /// The system is suspending: lock now if the vault wants that.
    pub fn suspending(&mut self) -> bool {
        let wants = self
            .vault
            .as_ref()
            .is_some_and(|v| v.settings().lock_on_sleep);
        wants && self.lock()
    }

    pub fn touch(&mut self, mono: Instant, wall: SystemTime) {
        if self.vault.is_some() {
            self.active(mono);
            // Sleep since the last tick happened before this: not idle time.
            // The sleep detector still sees it, for lock on sleep.
            self.asleep_before_active = self.sleep.pending_ahead(wall, mono);
        }
    }

    fn active(&mut self, now: Instant) {
        self.last_active = now;
        self.asleep = Duration::ZERO;
        self.asleep_before_active = Duration::ZERO;
    }

    /// Called every few seconds. Locks after the idle time (time asleep
    /// included), or when the machine slept. `true` if it locked now.
    pub fn tick(&mut self, mono: Instant, wall: SystemTime) -> bool {
        let slept = self.sleep.tick(wall, mono);
        let after_active = self
            .sleep
            .ahead()
            .saturating_sub(std::mem::take(&mut self.asleep_before_active));
        self.asleep = self.asleep.saturating_add(after_active);
        let Some(v) = &self.vault else { return false };
        let s = v.settings();
        let idle = mono
            .saturating_duration_since(self.last_active)
            .saturating_add(self.asleep)
            >= Duration::from_secs(u64::from(s.auto_lock_minutes) * 60);
        if idle || (slept && s.lock_on_sleep) {
            return self.lock();
        }
        false
    }

    pub fn vault(&self) -> Result<&Vault, SessionError> {
        self.vault.as_ref().ok_or(SessionError::Locked)
    }

    pub fn vault_mut(&mut self) -> Result<&mut Vault, SessionError> {
        self.vault.as_mut().ok_or(SessionError::Locked)
    }

    /// Works while locked too: the lock screen shows the name and when it locked.
    pub fn workspace(&self) -> Workspace {
        let (vault_name, projects) = match &self.vault {
            Some(v) => (v.name().to_string(), v.tree()),
            None => (
                self.name_hint.clone().unwrap_or_else(|| LOCKED_NAME.into()),
                Vec::new(),
            ),
        };
        Workspace {
            name: WORKSPACE_NAME.into(),
            vault_name,
            locked_at: self.locked_at.clone(),
            projects,
        }
    }

    /// The open vault's Secret Key: from this run's creation, or the keychain.
    pub fn secret_key(&self) -> Result<Zeroizing<String>, SessionError> {
        let v = self.vault()?;
        match &self.fresh_key {
            Some(k) => Ok(k.clone()),
            None => self
                .keys
                .get(&hex(&v.header().vault_id))
                .ok_or(SessionError::NoSecretKey),
        }
    }

    /// The Emergency Kit for the open vault.
    pub fn kit(&self) -> Result<Zeroizing<Vec<u8>>, SessionError> {
        let key = self.secret_key()?;
        let v = self.vault()?;
        Ok(crate::kit::pdf(v.name(), v.created_at(), &key))
    }
}

// ---- Tauri state and commands ---------------------------------------------
//
// Every command that touches the session runs off the main thread
// (`command(async)`): unlock holds the session for seconds of Argon2id, and a
// command waiting for it on the main thread would freeze the window.

pub struct SessionState(pub Arc<Mutex<VaultSession>>);

impl SessionState {
    pub fn get(&self) -> MutexGuard<'_, VaultSession> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub struct ClipState(pub Clipboard);

type Res<T> = Result<T, String>;

pub(crate) fn with<T>(
    state: &SessionState,
    f: impl FnOnce(&mut VaultSession) -> Result<T, SessionError>,
) -> Res<T> {
    f(&mut state.get()).map_err(|e| e.to_string())
}

/// Lock and tell the window, from anywhere (tray, ticker, command).
pub fn lock_and_notify(app: &AppHandle) {
    let locked = app.state::<SessionState>().get().lock();
    if locked {
        let _ = app.emit("locked", ());
    }
}

/// Every 5 s: auto-lock and lock on sleep.
pub fn start_ticker(app: AppHandle) {
    let _ = std::thread::Builder::new()
        .name("drakos-auto-lock".into())
        .spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(5));
                let locked = app
                    .state::<SessionState>()
                    .get()
                    .tick(Instant::now(), SystemTime::now());
                if locked {
                    let _ = app.emit("locked", ());
                }
            }
        });
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StateView {
    state: VaultState,
    needs_secret_key: bool,
    /// A new vault whose Emergency Kit isn't confirmed: show the Kit after unlock.
    kit_pending: bool,
}

#[tauri::command(async)]
pub fn vault_state(state: State<'_, SessionState>) -> Res<StateView> {
    let s = state.get();
    Ok(StateView {
        state: s.state(),
        needs_secret_key: s.needs_secret_key(),
        kit_pending: s.kit_pending(),
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Created {
    secret_key: String,
}

/// Argon2id takes about a second: off the main thread.
#[tauri::command]
pub async fn vault_create(state: State<'_, SessionState>, password: String) -> Res<Created> {
    let session = Arc::clone(&state.0);
    let password = Zeroizing::new(password);
    tauri::async_runtime::spawn_blocking(move || {
        let mut s = session.lock().unwrap_or_else(PoisonError::into_inner);
        s.create(&password, Instant::now()).map(|k| Created {
            secret_key: k.to_string(),
        })
    })
    .await
    .map_err(|_| "failed".to_string())?
    .map_err(|e| e.to_string())
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum UnlockResult {
    Ok { ok: bool },
    Err { ok: bool, error: &'static str },
}

#[tauri::command]
pub async fn vault_unlock(
    state: State<'_, SessionState>,
    password: String,
    secret_key: Option<String>,
) -> Res<UnlockResult> {
    let session = Arc::clone(&state.0);
    let password = Zeroizing::new(password);
    let typed = secret_key.map(Zeroizing::new);
    let result = tauri::async_runtime::spawn_blocking(move || {
        let mut s = session.lock().unwrap_or_else(PoisonError::into_inner);
        s.unlock(
            &password,
            typed.as_deref().map(String::as_str),
            Instant::now(),
        )
    })
    .await
    .map_err(|_| "failed".to_string())?;
    match result {
        Ok(()) => Ok(UnlockResult::Ok { ok: true }),
        Err(SessionError::WrongPassword) => Ok(UnlockResult::Err {
            ok: false,
            error: "wrong-password",
        }),
        Err(SessionError::BadSecretKey | SessionError::NoSecretKey) => Ok(UnlockResult::Err {
            ok: false,
            error: "bad-secret-key",
        }),
        Err(e) => Err(e.to_string()),
    }
}

#[tauri::command(async)]
pub fn vault_lock(app: AppHandle) -> Res<()> {
    lock_and_notify(&app);
    Ok(())
}

/// The Emergency Kit screen's "Open vault": the user has saved the Kit.
#[tauri::command(async)]
pub fn kit_saved(state: State<'_, SessionState>) -> Res<()> {
    with(&state, |s| s.kit_saved())
}

/// The pending Emergency Kit's Secret Key, to show it again after an unlock.
#[tauri::command(async)]
pub fn kit_key(state: State<'_, SessionState>) -> Res<Option<String>> {
    with(&state, |s| Ok(s.pending_kit_key()?.map(|k| k.to_string())))
}

/// Lock on suspend, before the machine sleeps (where the OS tells us).
pub fn on_suspend(app: &AppHandle) {
    let locked = app.state::<SessionState>().get().suspending();
    if locked {
        let _ = app.emit("locked", ());
    }
}

/// Quit, unless the only copy of a new Secret Key would go with the app: then
/// bring the window back to the Emergency Kit instead.
pub fn quit_or_keep_key(app: &AppHandle) {
    if app.state::<SessionState>().get().key_at_risk() {
        crate::window::summon(app);
        let _ = app.emit("kit-required", ());
    } else {
        app.exit(0);
    }
}

/// Closing the window would end the app with the only copy of a new key.
pub fn close_would_lose_key(app: &AppHandle) -> bool {
    app.state::<SessionState>().get().key_at_risk()
}

#[tauri::command(async)]
pub fn vault_touch(state: State<'_, SessionState>) -> Res<()> {
    state.get().touch(Instant::now(), SystemTime::now());
    Ok(())
}

#[tauri::command]
pub fn password_strength(password: String) -> u8 {
    score_password(&Zeroizing::new(password))
}

#[tauri::command(async)]
pub fn workspace(state: State<'_, SessionState>) -> Res<Workspace> {
    Ok(state.get().workspace())
}

#[tauri::command(async)]
pub fn rename_vault(state: State<'_, SessionState>, name: String) -> Res<()> {
    with(&state, |s| s.rename(&name))
}

/// The profile as the UI shows it: the picture as a data URL.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileView {
    full_name: String,
    username: String,
    picture: Option<String>,
}

/// The profile as the UI sends it: the picture as plain base64.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileInput {
    full_name: String,
    username: String,
    picture: Option<String>,
}

pub fn profile_view(v: &Vault) -> Option<ProfileView> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let p = v.profile()?;
    let picture = p.picture.as_ref().map(|b| {
        let kind = match b.first() {
            Some(0x89) => "png",
            Some(0xFF) => "jpeg",
            _ => "webp",
        };
        format!("data:image/{kind};base64,{}", STANDARD.encode(b))
    });
    Some(ProfileView {
        full_name: p.full_name.clone(),
        username: p.username.clone(),
        picture,
    })
}

pub fn apply_profile(v: &mut Vault, input: ProfileInput) -> Result<(), SessionError> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let picture = input
        .picture
        .map(|b| STANDARD.decode(b))
        .transpose()
        .map_err(|_| SessionError::Model(ModelError::BadPicture))?;
    Ok(v.set_profile(Profile {
        full_name: input.full_name,
        username: input.username,
        picture,
    })?)
}

#[tauri::command(async)]
pub fn profile(state: State<'_, SessionState>) -> Res<Option<ProfileView>> {
    with(&state, |s| Ok(profile_view(s.vault()?)))
}

#[tauri::command(async)]
pub fn set_profile(state: State<'_, SessionState>, profile: ProfileInput) -> Res<()> {
    with(&state, |s| apply_profile(s.vault_mut()?, profile))
}

#[derive(Serialize)]
pub struct VaultInfo {
    path: String,
}

#[tauri::command(async)]
pub fn vault_info(state: State<'_, SessionState>) -> Res<VaultInfo> {
    with(&state, |s| {
        s.vault()?;
        Ok(VaultInfo {
            path: s.path().display().to_string(),
        })
    })
}

/// Opens the folder with the vault file selected.
#[tauri::command(async)]
pub fn show_vault_file(state: State<'_, SessionState>) -> Res<()> {
    let path = with(&state, |s| {
        s.vault()?;
        Ok(s.path().to_path_buf())
    })?;
    reveal_in_folder(&path).map_err(|_| "Couldn't open the folder".to_string())
}

/// Runs off the main thread (the command is async), so waiting is fine.
fn reveal_in_folder(path: &Path) -> std::io::Result<()> {
    // Explorer's exit code is 1 even when it opens the folder: only starting counts.
    #[cfg(windows)]
    {
        let mut arg = std::ffi::OsString::from("/select,");
        arg.push(path);
        let mut child = std::process::Command::new("explorer").arg(arg).spawn()?;
        let _ = child.wait();
        Ok(())
    }
    #[cfg(not(windows))]
    {
        #[cfg(target_os = "macos")]
        let status = std::process::Command::new("open")
            .arg("-R")
            .arg(path)
            .status()?;
        #[cfg(not(target_os = "macos"))]
        let status = std::process::Command::new("xdg-open")
            .arg(path.parent().unwrap_or(path))
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(std::io::Error::other("the file manager reported a failure"))
        }
    }
}

#[tauri::command(async)]
pub fn create_project(
    state: State<'_, SessionState>,
    parent: Option<Vec<String>>,
    name: String,
) -> Res<()> {
    with(&state, |s| {
        Ok(s.vault_mut()?.create_project(parent.as_deref(), &name)?)
    })
}

#[tauri::command(async)]
pub fn rename_project(state: State<'_, SessionState>, path: Vec<String>, name: String) -> Res<()> {
    with(&state, |s| {
        Ok(s.vault_mut()?.rename_project(&path, &name)?)
    })
}

#[tauri::command(async)]
pub fn delete_project(state: State<'_, SessionState>, path: Vec<String>) -> Res<()> {
    with(&state, |s| Ok(s.vault_mut()?.delete_project(&path)?))
}

/// `env` is part of the UI's call; the view covers every environment.
#[tauri::command(async)]
pub fn secrets(state: State<'_, SessionState>, project: Vec<String>, env: Env) -> Res<SecretsView> {
    let _ = env;
    with(&state, |s| Ok(s.vault()?.view(&project)?))
}

#[tauri::command(async)]
pub fn secret_detail(
    state: State<'_, SessionState>,
    project: Vec<String>,
    name: String,
) -> Res<SecretDetail> {
    with(&state, |s| Ok(s.vault()?.detail(&project, &name)?))
}

#[tauri::command(async)]
pub fn reveal(
    state: State<'_, SessionState>,
    project: Vec<String>,
    name: String,
    env: Env,
) -> Res<String> {
    with(&state, |s| {
        Ok(s.vault()?.value(&project, &name, env)?.to_string())
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Copied {
    pub(crate) clears_in_seconds: u32,
}

#[tauri::command(async)]
pub fn copy_secret(
    state: State<'_, SessionState>,
    clip: State<'_, ClipState>,
    project: Vec<String>,
    name: String,
    env: Env,
) -> Res<Copied> {
    let (value, secs) = with(&state, |s| {
        let v = s.vault()?;
        Ok((
            v.value(&project, &name, env)?,
            v.settings().clipboard_clear_seconds,
        ))
    })?;
    clip.0
        .copy_secret(&value, Duration::from_secs(u64::from(secs)))
        .map_err(|_| SessionError::Clipboard.to_string())?;
    Ok(Copied {
        clears_in_seconds: secs,
    })
}

/// The Emergency Kit screen's Copy: kept out of clipboard history, cleared on schedule.
#[tauri::command(async)]
pub fn copy_secret_key(state: State<'_, SessionState>, clip: State<'_, ClipState>) -> Res<Copied> {
    let (key, secs) = with(&state, |s| {
        Ok((
            s.secret_key()?,
            s.vault()?.settings().clipboard_clear_seconds,
        ))
    })?;
    clip.0
        .copy_secret(&key, Duration::from_secs(u64::from(secs)))
        .map_err(|_| SessionError::Clipboard.to_string())?;
    state.get().key_copied();
    Ok(Copied {
        clears_in_seconds: secs,
    })
}

#[tauri::command(async)]
pub fn preview_env(
    state: State<'_, SessionState>,
    text: String,
    project: Vec<String>,
    env: Env,
) -> Res<EnvPreview> {
    let text = Zeroizing::new(text);
    with(&state, |s| Ok(s.vault()?.preview_env(&project, env, &text)))
}

#[derive(Deserialize)]
pub struct EntryIn {
    name: String,
    value: String,
}

#[tauri::command(async)]
pub fn add_secrets(
    state: State<'_, SessionState>,
    project: Vec<String>,
    env: Env,
    entries: Vec<EntryIn>,
) -> Res<()> {
    let entries: Vec<(String, Zeroizing<String>)> = entries
        .into_iter()
        .map(|e| (e.name, Zeroizing::new(e.value)))
        .collect();
    with(&state, |s| {
        Ok(s.vault_mut()?.add(&project, env, entries, Actor::You)?)
    })
}

/// Paste .env: parsed here, all or nothing. Returns how many were added.
#[tauri::command(async)]
pub fn add_env(
    state: State<'_, SessionState>,
    project: Vec<String>,
    env: Env,
    text: String,
) -> Res<usize> {
    let text = Zeroizing::new(text);
    with(&state, |s| {
        Ok(s.vault_mut()?.add_env(&project, env, &text, Actor::You)?)
    })
}

#[tauri::command(async)]
pub fn set_secret(
    state: State<'_, SessionState>,
    project: Vec<String>,
    name: String,
    env: Env,
    value: String,
) -> Res<()> {
    let value = Zeroizing::new(value);
    with(&state, |s| {
        Ok(s.vault_mut()?
            .set_value(&project, &name, env, value, Actor::You)?)
    })
}

#[tauri::command(async)]
pub fn delete_secret(
    state: State<'_, SessionState>,
    project: Vec<String>,
    name: String,
) -> Res<()> {
    with(&state, |s| {
        Ok(s.vault_mut()?.delete_secret(&project, &name)?)
    })
}

#[tauri::command(async)]
pub fn restore_version(
    state: State<'_, SessionState>,
    project: Vec<String>,
    name: String,
    env: Env,
    index: usize,
) -> Res<()> {
    with(&state, |s| {
        Ok(s.vault_mut()?.restore(&project, &name, env, index)?)
    })
}

// ---- Agents: Activity and Settings -> Agents -------------------------------

/// Whether the IPC server `drakos mcp` talks to is up.
pub struct McpState(pub std::sync::Arc<std::sync::atomic::AtomicBool>);

fn task_id(id: &str) -> Result<[u8; 16], SessionError> {
    drakos_core::agent::task_id(id).map_err(|_| SessionError::Model(ModelError::NotFound))
}

/// Every task, newest first. Expires and applies rules first.
#[tauri::command(async)]
pub fn tasks(state: State<'_, SessionState>) -> Res<TaskList> {
    with(&state, |s| {
        let now = crate::agents::unix_now();
        s.sweep(now)?;
        Ok(s.vault()?.task_list(now)?)
    })
}

#[tauri::command(async)]
pub fn task(state: State<'_, SessionState>, id: String) -> Res<TaskDetail> {
    with(&state, |s| {
        let now = crate::agents::unix_now();
        Ok(s.vault()?.task_detail(&task_id(&id)?, now)?)
    })
}

/// `fingerprint` is the one the card showed: approving anything else is refused.
#[tauri::command(async)]
pub fn decide_task(
    state: State<'_, SessionState>,
    id: String,
    decision: String,
    always_allow: bool,
    fingerprint: Option<String>,
) -> Res<()> {
    let approve = match decision.as_str() {
        "approve" => true,
        "deny" => false,
        _ => return Err(SessionError::Model(ModelError::NotFound).to_string()),
    };
    with(&state, |s| {
        let now = crate::agents::unix_now();
        Ok(s.vault_mut()?.decide(
            &task_id(&id)?,
            approve,
            always_allow,
            fingerprint.as_deref(),
            now,
        )?)
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentsView {
    mcp_ready: bool,
    agents: Vec<AgentView>,
    always_allowed: Vec<RuleView>,
}

#[tauri::command(async)]
pub fn agents(state: State<'_, SessionState>, mcp: State<'_, McpState>) -> Res<AgentsView> {
    with(&state, |s| {
        let v = s.vault()?;
        Ok(AgentsView {
            mcp_ready: mcp.0.load(std::sync::atomic::Ordering::Relaxed),
            agents: v.agents_view(),
            always_allowed: v.rules_view(),
        })
    })
}

#[tauri::command(async)]
pub fn remove_rule(state: State<'_, SessionState>, id: String) -> Res<()> {
    with(&state, |s| Ok(s.vault_mut()?.remove_rule(&id)?))
}

/// The UI's Settings. Biometric unlock arrives with release prep: off for now.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    #[serde(flatten)]
    settings: Settings,
    biometric_unlock: bool,
    biometric_before_reveal: bool,
}

#[tauri::command(async)]
pub fn settings(state: State<'_, SessionState>) -> Res<SettingsView> {
    with(&state, |s| {
        Ok(SettingsView {
            settings: s.vault()?.settings().clone(),
            biometric_unlock: false,
            biometric_before_reveal: false,
        })
    })
}

pub fn apply_setting(
    v: &mut Vault,
    key: &str,
    value: serde_json::Value,
) -> Result<(), SessionError> {
    let mut s = v.settings().clone();
    let bad = || SessionError::Model(ModelError::BadSetting);
    let num = |v: &serde_json::Value| {
        v.as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(bad)
    };
    match key {
        "autoLockMinutes" => s.auto_lock_minutes = num(&value)?,
        "clipboardClearSeconds" => s.clipboard_clear_seconds = num(&value)?,
        "lockOnSleep" => s.lock_on_sleep = value.as_bool().ok_or_else(bad)?,
        "runCommands" => s.run_commands = value.as_bool().ok_or_else(bad)?,
        "defaultAgent" => s.default_agent = value.as_str().ok_or_else(bad)?.to_string(),
        _ => return Err(bad()),
    }
    Ok(v.update_settings(s)?)
}

#[tauri::command(async)]
pub fn update_setting(
    state: State<'_, SessionState>,
    key: String,
    value: serde_json::Value,
) -> Res<()> {
    with(&state, |s| apply_setting(s.vault_mut()?, &key, value))
}

/// Ask where to save, then write. "saved" or "cancelled".
async fn save_with_dialog(
    app: &AppHandle,
    filter: (&str, &[&str]),
    file_name: String,
    write: impl FnOnce(PathBuf) -> Result<(), SessionError> + Send + 'static,
) -> Res<String> {
    use tauri_plugin_dialog::DialogExt;
    let dialog = app
        .dialog()
        .file()
        .add_filter(filter.0, filter.1)
        .set_file_name(file_name);
    let picked = tauri::async_runtime::spawn_blocking(move || dialog.blocking_save_file())
        .await
        .map_err(|_| "dialog failed")?;
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok("cancelled".into());
    };
    tauri::async_runtime::spawn_blocking(move || write(path))
        .await
        .map_err(|_| "failed".to_string())?
        .map_err(|e| e.to_string())?;
    Ok("saved".into())
}

/// `dest` is the live vault or one of its files (by any name that resolves to
/// them): saving there would destroy the vault. Other names, including hard
/// links to the vault, are safe because saves replace them by rename.
pub(crate) fn is_vault_file(vault: &Path, dest: &Path) -> bool {
    let canon = |p: &Path| std::fs::canonicalize(p).ok();
    let Some(dir) = vault.parent().and_then(canon) else {
        return false;
    };
    // The file may not exist yet: resolve its folder, keep its name.
    let dest = canon(dest).or_else(|| {
        let parent = canon(dest.parent()?)?;
        Some(parent.join(dest.file_name()?))
    });
    let Some(dest) = dest else { return false };
    let base = vault.file_name().unwrap_or_default().to_string_lossy();
    dest.parent() == Some(dir.as_path())
        && dest
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with(&*base))
}

/// Write a new owner-only file next to `dest`, then move it over `dest`: an
/// existing file (or a hard link to the vault) is replaced, never written
/// through, and keeps no old permissions.
fn write_private(dest: &Path, bytes: &[u8]) -> std::io::Result<()> {
    drakos_platform::private_file::write(dest, bytes)
}

fn io_err() -> SessionError {
    SessionError::Model(ModelError::Vault(VaultError::Io))
}

#[tauri::command]
pub async fn save_emergency_kit(app: AppHandle, state: State<'_, SessionState>) -> Res<String> {
    let (pdf, vault) = with(&state, |s| Ok((s.kit()?, s.path().to_path_buf())))?;
    let session = Arc::clone(&state.0);
    save_with_dialog(
        &app,
        ("PDF", &["pdf"]),
        "Drakos Emergency Kit.pdf".into(),
        move |path| {
            if is_vault_file(&vault, &path) {
                return Err(SessionError::Model(ModelError::Vault(VaultError::Io)));
            }
            write_private(&path, &pdf).map_err(|_| io_err())?;
            session
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .kit_written();
            Ok(())
        },
    )
    .await
}

#[tauri::command]
pub async fn export_backup(app: AppHandle, state: State<'_, SessionState>) -> Res<String> {
    with(&state, |s| s.vault().map(|_| ()))?;
    let session = Arc::clone(&state.0);
    let name = format!(
        "Drakos backup {}.drakos",
        &drakos_core::vault::model::now_iso()[..10]
    );
    save_with_dialog(&app, ("Drakos vault", &["drakos"]), name, move |path| {
        backup_into(
            &session.lock().unwrap_or_else(PoisonError::into_inner),
            &path,
        )
    })
    .await
}

/// Back up the open vault to `path`: into a new private file beside it, then
/// renamed over it, so an existing file there (even a hard link to the live
/// vault) is replaced, never written through.
fn backup_into(s: &VaultSession, path: &Path) -> Result<(), SessionError> {
    if is_vault_file(s.path(), path) {
        return Err(io_err());
    }
    let v = s.vault()?;
    let mut failed = None;
    drakos_platform::private_file::replace(path, |tmp, file| {
        drop(file); // SQLite opens it by path
        v.backup_to(tmp).map_err(|e| {
            failed = Some(e);
            std::io::Error::other("backup failed")
        })
    })
    .map_err(|_| failed.map_or_else(io_err, SessionError::from))
}

#[cfg(test)]
mod tests {
    use super::*;
    use drakos_platform::keychain::MemoryKeyStore;

    const PW: &str = "orbit-velvet-lantern-crisp";
    const MIN: Duration = Duration::from_secs(60);

    struct T {
        _dir: tempfile::TempDir,
        keys: Arc<MemoryKeyStore>,
        s: VaultSession,
    }

    fn session() -> T {
        let dir = tempfile::tempdir().unwrap();
        let keys = Arc::new(MemoryKeyStore::default());
        let s = VaultSession::new(dir.path(), keys.clone(), Some(KdfParams::FLOOR));
        T { _dir: dir, keys, s }
    }

    fn vault_id(t: &T) -> String {
        hex(&Store::open(t.s.path()).unwrap().header().vault_id)
    }

    #[test]
    fn create_stores_secret_key_in_keystore() {
        let mut t = session();
        assert_eq!(t.s.state(), VaultState::None);
        assert_eq!(
            t.s.create("short", Instant::now()).unwrap_err(),
            SessionError::WeakPassword
        );
        let sk = t.s.create(PW, Instant::now()).unwrap();
        assert_eq!(t.s.state(), VaultState::Unlocked);
        assert_eq!(t.keys.get(&vault_id(&t)).as_deref(), Some(&*sk));
        assert_eq!(
            t.s.create(PW, Instant::now()).unwrap_err(),
            SessionError::Exists
        );
    }

    #[test]
    fn unlock_uses_keystore_key() {
        let mut t = session();
        t.s.create(PW, Instant::now()).unwrap();
        assert!(t.s.lock());
        assert!(!t.s.needs_secret_key());
        assert_eq!(
            t.s.unlock("orbit-velvet-lantern-crust", None, Instant::now())
                .unwrap_err(),
            SessionError::WrongPassword
        );
        t.s.unlock(PW, None, Instant::now()).unwrap();
        assert_eq!(t.s.state(), VaultState::Unlocked);
    }

    #[test]
    fn unlock_without_keystore_needs_secret_key() {
        let mut t = session();
        let sk = t.s.create(PW, Instant::now()).unwrap();
        // The same file on another device: an empty keychain.
        let other = Arc::new(MemoryKeyStore::default());
        let mut s = VaultSession::new(t.s.path().parent().unwrap(), other, Some(KdfParams::FLOOR));
        t.s.lock();
        assert_eq!(s.state(), VaultState::Locked);
        assert!(s.needs_secret_key());
        assert_eq!(
            s.unlock(PW, None, Instant::now()).unwrap_err(),
            SessionError::NoSecretKey
        );
        let mut chars: Vec<char> = sk.chars().collect();
        chars[3] = if chars[3] == 'A' { 'B' } else { 'A' };
        let typo: String = chars.into_iter().collect();
        assert_eq!(
            s.unlock(PW, Some(&typo), Instant::now()).unwrap_err(),
            SessionError::BadSecretKey
        );
        let wrong = SecretKey::from_bytes([3; 16]).display();
        assert_eq!(
            s.unlock(PW, Some(&wrong), Instant::now()).unwrap_err(),
            SessionError::WrongPassword
        );
        s.unlock(PW, Some(&sk.to_lowercase()), Instant::now())
            .unwrap();
        assert_eq!(s.state(), VaultState::Unlocked);
    }

    #[test]
    fn typed_secret_key_saved_after_unlock() {
        let mut t = session();
        let sk = t.s.create(PW, Instant::now()).unwrap();
        t.s.key_copied();
        t.s.kit_saved().unwrap();
        let id = vault_id(&t);
        t.keys.delete(&id);
        t.s.lock();
        assert!(t.s.needs_secret_key());
        t.s.unlock(PW, Some(&sk), Instant::now()).unwrap();
        assert_eq!(t.keys.get(&id).as_deref(), Some(&*sk));
        t.s.lock();
        assert!(!t.s.needs_secret_key());
    }

    #[test]
    fn lock_clears_state() {
        let mut t = session();
        t.s.create(PW, Instant::now()).unwrap();
        let v = t.s.vault_mut().unwrap();
        v.rename("Work").unwrap();
        v.create_project(None, "acme").unwrap();
        t.s.key_copied();
        t.s.kit_saved().unwrap();
        assert!(t.s.lock());
        assert!(!t.s.lock(), "already locked");
        assert_eq!(t.s.state(), VaultState::Locked);
        assert!(t.s.vault.is_none() && t.s.fresh_key.is_none());
        assert_eq!(t.s.vault().unwrap_err(), SessionError::Locked);
        assert_eq!(t.s.kit().unwrap_err(), SessionError::Locked);
        // The lock screen still knows the name; the projects are gone.
        let ws = t.s.workspace();
        assert_eq!((ws.vault_name.as_str(), ws.projects.len()), ("Work", 0));
        assert_eq!(SessionError::Locked.to_string(), "locked");
    }

    /// Tick every 20 s (under the sleep detector's 30 s gap, so only idle time
    /// can lock) from `from` until it locks or reaches `to`. Returns when it locked.
    fn tick_until(
        t: &mut T,
        m: Instant,
        w: SystemTime,
        from: Duration,
        to: Duration,
    ) -> Option<Duration> {
        let mut at = from;
        while at < to {
            at += Duration::from_secs(20);
            if t.s.tick(m + at, w + at) {
                return Some(at);
            }
        }
        None
    }

    #[test]
    fn lock_screen_name_survives_a_restart() {
        let mut t = session();
        t.s.create(PW, Instant::now()).unwrap();
        t.s.rename("Work").unwrap();
        assert_eq!(
            t.s.rename(" ").unwrap_err(),
            SessionError::Model(ModelError::NameNeeded)
        );
        t.s.lock();
        let fresh = VaultSession::new(
            t.s.path().parent().unwrap(),
            t.keys.clone(),
            Some(KdfParams::FLOOR),
        );
        assert_eq!(fresh.workspace().vault_name, "Work");
        // Only the name: never anything from inside the vault.
        let label = std::fs::read_to_string(t.s.path().with_file_name(LABEL)).unwrap();
        assert_eq!(label, "Work");
    }

    #[test]
    fn suspending_locks_unless_off() {
        let mut t = session();
        let m = Instant::now();
        t.s.create(PW, m).unwrap();
        t.s.key_copied();
        t.s.kit_saved().unwrap();
        assert!(t.s.suspending());
        assert_eq!(t.s.state(), VaultState::Locked);
        // Lock on sleep off: suspend leaves it open.
        t.s.unlock(PW, None, m).unwrap();
        apply_setting(
            t.s.vault_mut().unwrap(),
            "lockOnSleep",
            serde_json::json!(false),
        )
        .unwrap();
        assert!(!t.s.suspending());
        assert_eq!(t.s.state(), VaultState::Unlocked);
    }

    #[test]
    fn nothing_is_ever_saved_over_the_vault() {
        let t = session();
        let dir = t.s.path().parent().unwrap().to_path_buf();
        std::fs::write(t.s.path(), b"vault").unwrap();
        assert!(is_vault_file(t.s.path(), t.s.path()));
        assert!(is_vault_file(t.s.path(), &dir.join(".").join(FILE)));
        assert!(is_vault_file(t.s.path(), &dir.join(format!("{FILE}-wal"))));
        assert!(!is_vault_file(
            t.s.path(),
            &dir.join("Drakos Emergency Kit.pdf")
        ));
        assert!(!is_vault_file(
            t.s.path(),
            &tempfile::tempdir().unwrap().path().join(FILE)
        ));
        // A kit saved over an old file replaces it with a new private file.
        let kit = dir.join("kit.pdf");
        std::fs::write(&kit, b"an older, longer file").unwrap();
        write_private(&kit, b"new").unwrap();
        assert_eq!(std::fs::read(&kit).unwrap(), b"new");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&kit).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        assert_eq!(
            std::fs::read_dir(&dir).unwrap().count(),
            2,
            "no temp file left"
        );
    }

    /// A keychain that can't store anything (Linux without a Secret Service).
    struct NoKeychain;
    impl KeyStore for NoKeychain {
        fn get(&self, _: &str) -> Option<Zeroizing<String>> {
            None
        }
        fn set(&self, _: &str, _: &str) -> bool {
            false
        }
        fn delete(&self, _: &str) {}
    }

    #[test]
    fn the_new_secret_key_survives_until_the_kit_is_saved() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = VaultSession::new(dir.path(), Arc::new(NoKeychain), Some(KdfParams::FLOOR));
        let (m, w) = (Instant::now(), SystemTime::now());
        let sk = s.create(PW, m).unwrap();
        // Idle on the Kit screen: it auto-locks like any vault, and the key is
        // still known this run, so the password alone opens it again.
        let at = 5 * MIN;
        assert_eq!(
            tick_until_from(&mut s, m, w, Duration::ZERO, 20 * MIN),
            Some(at)
        );
        assert!(!s.needs_secret_key());
        s.unlock(PW, None, m + at).unwrap();
        assert_eq!(&*s.secret_key().unwrap(), &*sk);
        // Ticking the box without saving or copying anything isn't enough.
        assert_eq!(s.kit_saved().unwrap_err(), SessionError::KitNotSaved);
        assert!(
            s.key_at_risk(),
            "no keychain and no copy: quitting would lose it"
        );
        assert_eq!(s.pending_kit_key().unwrap().as_deref(), Some(&*sk));
        // Copied, but the box isn't ticked: the clipboard clears itself, so
        // quitting still warns.
        s.key_copied();
        assert!(s.key_at_risk(), "a clipboard copy alone isn't a saved key");
        // Saved: from now on it's the user's to keep.
        s.kit_written();
        assert!(!s.key_at_risk());
        s.kit_saved().unwrap();
        assert_eq!(
            tick_until_from(&mut s, m, w, at, at + 10 * MIN),
            Some(at + 5 * MIN)
        );
        assert!(s.needs_secret_key());
    }

    fn tick_until_from(
        s: &mut VaultSession,
        m: Instant,
        w: SystemTime,
        from: Duration,
        to: Duration,
    ) -> Option<Duration> {
        let mut at = from;
        while at < to {
            at += Duration::from_secs(20);
            if s.tick(m + at, w + at) {
                return Some(at);
            }
        }
        None
    }

    #[test]
    fn auto_lock_after_idle() {
        let mut t = session();
        let (m, w) = (Instant::now(), SystemTime::now());
        t.s.create(PW, m).unwrap();
        t.s.key_copied();
        t.s.kit_saved().unwrap();
        // Default: 5 minutes. The first tick at or past 300 s locks.
        assert_eq!(
            tick_until(&mut t, m, w, Duration::ZERO, 10 * MIN),
            Some(5 * MIN)
        );
        assert_eq!(t.s.state(), VaultState::Locked);
    }

    #[test]
    fn touch_resets_idle() {
        let mut t = session();
        let (m, w) = (Instant::now(), SystemTime::now());
        t.s.create(PW, m).unwrap();
        t.s.key_copied();
        t.s.kit_saved().unwrap();
        assert_eq!(tick_until(&mut t, m, w, Duration::ZERO, 4 * MIN), None);
        t.s.touch(m + 4 * MIN, w + 4 * MIN);
        assert_eq!(tick_until(&mut t, m, w, 4 * MIN, 20 * MIN), Some(9 * MIN));
    }

    #[test]
    fn auto_lock_follows_the_setting() {
        let mut t = session();
        let (m, w) = (Instant::now(), SystemTime::now());
        t.s.create(PW, m).unwrap();
        t.s.key_copied();
        t.s.kit_saved().unwrap();
        apply_setting(
            t.s.vault_mut().unwrap(),
            "autoLockMinutes",
            serde_json::json!(1),
        )
        .unwrap();
        assert_eq!(
            tick_until(&mut t, m, w, Duration::ZERO, 10 * MIN),
            Some(MIN)
        );
    }

    #[test]
    fn sleep_locks() {
        let mut t = session();
        let (m, w) = (Instant::now(), SystemTime::now());
        t.s.create(PW, m).unwrap();
        t.s.key_copied();
        t.s.kit_saved().unwrap();
        assert!(!t.s.tick(m + Duration::from_secs(5), w + Duration::from_secs(5)));
        // The machine slept for an hour: the monotonic clock barely moved.
        assert!(t.s.tick(m + Duration::from_secs(10), w + Duration::from_secs(3600)));
        assert_eq!(t.s.state(), VaultState::Locked);

        // With lock on sleep off, the same gap doesn't lock.
        t.s.unlock(PW, None, m).unwrap();
        apply_setting(
            t.s.vault_mut().unwrap(),
            "lockOnSleep",
            serde_json::json!(false),
        )
        .unwrap();
        // With lock on sleep off, a short sleep (under the auto-lock time) doesn't lock...
        assert!(!t.s.tick(m + Duration::from_secs(15), w + Duration::from_secs(3720)));
        assert_eq!(t.s.state(), VaultState::Unlocked);
        // ...but time asleep still counts towards auto-lock: macOS and Linux
        // monotonic clocks stop during sleep, so idle can't rely on them alone.
        assert!(t.s.tick(m + Duration::from_secs(20), w + Duration::from_secs(10_800)));
        assert_eq!(t.s.state(), VaultState::Locked);
    }

    #[test]
    fn a_new_vault_auto_locks_and_keeps_its_pending_key() {
        let mut t = session();
        let (m, w) = (Instant::now(), SystemTime::now());
        let sk = t.s.create(PW, m).unwrap();
        // The Emergency Kit isn't confirmed yet: auto-lock still applies.
        assert_eq!(
            tick_until(&mut t, m, w, Duration::ZERO, 10 * MIN),
            Some(5 * MIN)
        );
        assert_eq!(t.s.state(), VaultState::Locked);
        // Locking kept the new key: unlocking brings the Kit back with it.
        t.s.unlock(PW, None, m + 6 * MIN).unwrap();
        assert!(t.s.kit_pending());
        assert_eq!(t.s.pending_kit_key().unwrap().as_deref(), Some(&*sk));
    }

    /// The app quit (allowed: the keychain has the key) before the Kit was
    /// confirmed, and started again.
    #[test]
    fn an_unconfirmed_kit_comes_back_after_a_restart() {
        let mut t = session();
        let sk = t.s.create(PW, Instant::now()).unwrap();
        assert!(!t.s.key_at_risk());
        let dir = t.s.path().parent().unwrap().to_path_buf();
        let mut s = VaultSession::new(&dir, t.keys.clone(), Some(KdfParams::FLOOR));
        s.unlock(PW, None, Instant::now()).unwrap();
        assert!(s.kit_pending());
        assert_eq!(s.pending_kit_key().unwrap().as_deref(), Some(&*sk));
        // The checkbox alone still isn't enough.
        assert_eq!(s.kit_saved().unwrap_err(), SessionError::KitNotSaved);
        s.key_copied();
        s.kit_saved().unwrap();
        // Confirmed for good: the next run doesn't ask.
        let mut s = VaultSession::new(&dir, t.keys.clone(), Some(KdfParams::FLOOR));
        s.unlock(PW, None, Instant::now()).unwrap();
        assert!(!s.kit_pending());
    }

    #[test]
    fn writing_the_kit_confirms_it_for_good() {
        let mut t = session();
        t.s.create(PW, Instant::now()).unwrap();
        t.s.kit_written();
        let dir = t.s.path().parent().unwrap().to_path_buf();
        let mut s = VaultSession::new(&dir, t.keys.clone(), Some(KdfParams::FLOOR));
        s.unlock(PW, None, Instant::now()).unwrap();
        assert!(!s.kit_pending());
    }

    /// Saved while the vault was locked (the save dialog stayed open past
    /// auto-lock): the next unlock records it.
    #[test]
    fn a_kit_saved_while_locked_is_recorded_at_the_next_unlock() {
        let mut t = session();
        let m = Instant::now();
        t.s.create(PW, m).unwrap();
        t.s.lock();
        t.s.kit_written();
        t.s.unlock(PW, None, m).unwrap();
        assert!(!t.s.kit_pending());
        let dir = t.s.path().parent().unwrap().to_path_buf();
        let mut s = VaultSession::new(&dir, t.keys.clone(), Some(KdfParams::FLOOR));
        s.unlock(PW, None, Instant::now()).unwrap();
        assert!(!s.kit_pending());
    }

    /// Typing the Secret Key proves the user has a copy.
    #[test]
    fn a_typed_key_counts_as_a_saved_copy() {
        let mut t = session();
        let sk = t.s.create(PW, Instant::now()).unwrap();
        let dir = t.s.path().parent().unwrap().to_path_buf();
        let mut s = VaultSession::new(&dir, Arc::new(NoKeychain), Some(KdfParams::FLOOR));
        s.unlock(PW, Some(&sk), Instant::now()).unwrap();
        assert!(s.kit_pending());
        s.kit_saved().unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn the_vault_folder_and_label_are_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let mut t = session();
        let dir = t.s.path().parent().unwrap().to_path_buf();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        t.s.create(PW, Instant::now()).unwrap();
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&dir.join(LABEL)), 0o600);
        // An older install: unlocking tightens the folder.
        t.s.lock();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        t.s.unlock(PW, None, Instant::now()).unwrap();
        assert_eq!(mode(&dir), 0o700);
    }

    #[test]
    fn a_backup_never_writes_through_a_hard_link_to_the_vault() {
        use std::io::Write;
        let mut t = session();
        t.s.create(PW, Instant::now()).unwrap();
        t.s.vault_mut().unwrap().rename("Work").unwrap();
        let before = std::fs::read(t.s.path()).unwrap();
        let other = tempfile::tempdir_in(t.s.path().parent().unwrap()).unwrap();
        let link = other.path().join("backup.drakos");
        std::fs::hard_link(t.s.path(), &link).unwrap();
        backup_into(&t.s, &link).unwrap();
        // The vault is as it was, and the link's name now holds a separate copy.
        assert_eq!(std::fs::read(t.s.path()).unwrap(), before);
        let copy = Store::open(&link).unwrap();
        assert_eq!(
            copy.header().vault_id,
            Store::open(t.s.path()).unwrap().header().vault_id
        );
        // No longer the same file: writing to it leaves the vault alone.
        drop(copy);
        std::fs::OpenOptions::new()
            .append(true)
            .open(&link)
            .unwrap()
            .write_all(b"x")
            .unwrap();
        assert_eq!(std::fs::read(t.s.path()).unwrap(), before);
        // Its own name is still refused.
        assert!(backup_into(&t.s, t.s.path()).is_err());
    }

    /// Lock on sleep off: waking after ten minutes and using Drakos before the
    /// ticker runs doesn't lock it; idle time counts from that activity.
    #[test]
    fn activity_after_waking_cancels_the_sleep_before_it() {
        let mut t = session();
        let (m, w) = (Instant::now(), SystemTime::now());
        t.s.create(PW, m).unwrap();
        t.s.key_copied();
        t.s.kit_saved().unwrap();
        apply_setting(
            t.s.vault_mut().unwrap(),
            "lockOnSleep",
            serde_json::json!(false),
        )
        .unwrap();
        let s = Duration::from_secs;
        assert!(!t.s.tick(m + s(5), w + s(5)));
        t.s.touch(m + s(10), w + s(610));
        assert!(!t.s.tick(m + s(15), w + s(615)), "the sleep came first");
        assert_eq!(t.s.state(), VaultState::Unlocked);
        let mut at = s(15);
        let locked = loop {
            at += s(20);
            if t.s.tick(m + at, w + s(600) + at) {
                break at;
            }
            assert!(at < s(900));
        };
        assert_eq!(locked, s(10) + 5 * MIN + s(5), "5 min after the activity");
    }

    #[test]
    fn a_new_vault_locks_on_suspend() {
        let mut t = session();
        t.s.create(PW, Instant::now()).unwrap();
        assert!(t.s.suspending());
        assert_eq!(t.s.state(), VaultState::Locked);
    }

    #[test]
    fn profile_commands_round_trip() {
        const PNG_B64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
        let mut t = session();
        t.s.create(PW, Instant::now()).unwrap();
        assert!(profile_view(t.s.vault().unwrap()).is_none());
        let v = t.s.vault_mut().unwrap();
        apply_profile(
            v,
            ProfileInput {
                full_name: "Alex Morgan".into(),
                username: "alex".into(),
                picture: Some(PNG_B64.into()),
            },
        )
        .unwrap();
        let view = profile_view(v).unwrap();
        assert_eq!(
            (view.full_name.as_str(), view.username.as_str()),
            ("Alex Morgan", "alex")
        );
        assert_eq!(
            view.picture.as_deref(),
            Some(&*format!("data:image/png;base64,{PNG_B64}"))
        );
        let json = serde_json::to_value(&view).unwrap();
        assert_eq!(json["fullName"], "Alex Morgan");
        let bad = apply_profile(
            v,
            ProfileInput {
                full_name: "Alex".into(),
                username: "alex".into(),
                picture: Some("not base64!".into()),
            },
        )
        .unwrap_err();
        assert_eq!(bad.to_string(), "Use a PNG, JPEG or WebP under 64 KB");
        assert!(t.s.lock());
        assert_eq!(t.s.vault().unwrap_err(), SessionError::Locked);
    }

    #[test]
    fn settings_by_key() {
        let mut t = session();
        t.s.create(PW, Instant::now()).unwrap();
        let v = t.s.vault_mut().unwrap();
        apply_setting(v, "autoLockMinutes", serde_json::json!(15)).unwrap();
        apply_setting(v, "defaultAgent", serde_json::json!("Codex")).unwrap();
        assert_eq!(
            (
                v.settings().auto_lock_minutes,
                v.settings().default_agent.as_str()
            ),
            (15, "Codex")
        );
        for (k, val) in [
            ("autoLockMinutes", serde_json::json!(7)),
            ("autoLockMinutes", serde_json::json!("5")),
            (
                "passwordChangedAt",
                serde_json::json!("2000-01-01T00:00:00Z"),
            ),
            ("biometricUnlock", serde_json::json!(true)),
        ] {
            assert_eq!(
                apply_setting(v, k, val).unwrap_err(),
                SessionError::Model(ModelError::BadSetting),
                "{k}"
            );
        }
    }

    #[test]
    fn kit_needs_a_key_and_uses_the_fresh_one() {
        let mut t = session();
        let sk = t.s.create(PW, Instant::now()).unwrap();
        t.keys.delete(&vault_id(&t));
        let pdf = t.s.kit().unwrap();
        assert!(pdf.windows(sk.len()).any(|w| w == sk.as_bytes()));
        t.s.key_copied();
        t.s.kit_saved().unwrap();
        t.s.lock();
        t.s.unlock(PW, Some(&sk), Instant::now()).unwrap();
        t.keys.delete(&vault_id(&t));
        assert_eq!(t.s.kit().unwrap_err(), SessionError::NoSecretKey);
    }

    #[test]
    fn strength_scores() {
        assert_eq!(score_password(""), 0);
        assert!(score_password("password") < MIN_STRENGTH);
        assert!(score_password(PW) >= MIN_STRENGTH);
    }
}
