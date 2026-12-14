//! The vault file: one SQLite database whose only plaintext is the header.
//!
//! Every row is sealed with the vault key and bound (by AAD) to the vault, its
//! row id and its version. A sealed manifest lists every row and its version,
//! so a deleted, added or replayed row is caught, not silently skipped.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rusqlite::{Connection, ErrorCode, OpenFlags, OptionalExtension, Transaction};
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::Zeroizing;

use crate::crypto::{
    self, KdfParams, Key32, OsRandom, Purpose, Random, SecretKey, derive_unlock_key,
};

pub const FORMAT: u32 = 1;
/// Row id used in the AAD of the header's sealed blobs (their purposes differ).
const HEADER_ROW: [u8; 16] = [0; 16];
const MANIFEST_ENTRY: usize = 16 + 8;

pub type RowId = [u8; 16];
/// A decrypted row: its id, version and plaintext.
pub type Row = (RowId, u64, Zeroizing<Vec<u8>>);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum VaultError {
    #[error("Wrong password")]
    WrongPassword,
    #[error("Wrong Secret Key")]
    BadSecretKey,
    #[error("The vault file is damaged")]
    Corrupt,
    #[error("Couldn't read or write the vault file")]
    Io,
    #[error("Not a Drakos vault")]
    NotAVault,
    #[error("Made by a newer version of Drakos")]
    NewerFormat,
    #[error("Not enough memory to unlock the vault")]
    NoMemory,
    #[error("The vault was changed elsewhere. Lock and unlock it, then try again")]
    Conflict,
    #[error("The vault file is busy. Try again")]
    Busy,
}

impl From<crypto::KdfError> for VaultError {
    fn from(_: crypto::KdfError) -> Self {
        VaultError::NoMemory
    }
}

impl From<crypto::KeyFormatError> for VaultError {
    fn from(_: crypto::KeyFormatError) -> Self {
        VaultError::BadSecretKey
    }
}

/// Before the header is read, a file SQLite can't make sense of isn't a vault.
fn not_vault(e: VaultError) -> VaultError {
    match e {
        VaultError::Corrupt => VaultError::NotAVault,
        e => e,
    }
}

fn sql_err(e: rusqlite::Error) -> VaultError {
    match e.sqlite_error_code() {
        Some(ErrorCode::NotADatabase) => VaultError::NotAVault,
        Some(ErrorCode::DatabaseCorrupt) => VaultError::Corrupt,
        _ => VaultError::Io,
    }
}

/// The plaintext part of the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub format: u32,
    pub vault_id: [u8; 16],
    pub salt: [u8; 16],
    pub kdf: KdfParams,
    pub account_pk: [u8; 32],
    pub inbox_pk: [u8; 32],
}

/// A change to apply in one transaction. `Put` replaces a row and bumps its version.
pub enum Change {
    Put {
        id: RowId,
        plaintext: Zeroizing<Vec<u8>>,
    },
    Delete {
        id: RowId,
    },
    /// Remove an answered inbox entry, in the same transaction as the answer.
    DropInbox {
        id: RowId,
    },
}

/// A sealed inbox entry as stored: its id (the task id), when it arrived
/// (Unix seconds, plaintext so a locked app can expire it) and the sealed blob.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboxRow {
    pub id: RowId,
    pub created: u64,
    pub blob: Vec<u8>,
}

/// The inbox lives outside the manifest: entries arrive while the vault is
/// locked, when the manifest's key isn't available. Created on first use, so
/// vaults made before it (and the format test vector) are unchanged.
const INBOX_TABLE: &str = "CREATE TABLE IF NOT EXISTS inbox (
    id BLOB PRIMARY KEY,
    created INTEGER NOT NULL,
    blob BLOB NOT NULL
)";

fn has_inbox(conn: &Connection) -> Result<bool, VaultError> {
    let n: i64 = conn
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'inbox'",
            [],
            |r| r.get(0),
        )
        .map_err(sql_err)?;
    Ok(n == 1)
}

/// The keys of an unlocked vault. Zeroised on drop.
pub struct Unlocked {
    vault_id: [u8; 16],
    #[allow(dead_code)] // signs and shares in later steps
    account_key: Key32,
    #[allow(dead_code)]
    account_sk: Key32,
    vault_key: Key32,
    inbox_sk: Key32,
}

impl Unlocked {
    /// Opens inbox entries. Only the unlocked vault holds it.
    pub(crate) fn inbox_sk(&self) -> &Key32 {
        &self.inbox_sk
    }
}

impl fmt::Debug for Unlocked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[redacted]")
    }
}

pub struct Store {
    // Declared first so the connection closes before `staged` removes its file.
    conn: Connection,
    header: Header,
    keyset: Vec<u8>,
    vault_keys: Vec<u8>,
    rng: Box<dyn Random>,
    /// The row versions this store last read or wrote. A write is refused when
    /// the file no longer matches, so a stale view can't overwrite newer rows.
    seen: RefCell<Option<Manifest>>,
    /// Set while a new vault is being built next to its final path.
    staged: Option<Staged>,
}

/// A vault being created. It lives at `<path>.creating` until `publish` moves
/// it into place, so a failed creation never leaves a half-made vault behind.
struct Staged {
    tmp: PathBuf,
    dest: PathBuf,
}

fn staging_path(dest: &Path) -> PathBuf {
    let mut name = dest.file_name().unwrap_or_default().to_os_string();
    name.push(".creating");
    dest.with_file_name(name)
}

/// Unix: readable and writable by the owner only (`0600`, or `0700` for a
/// folder). Elsewhere a no-op: on Windows the per-user profile folder's ACL
/// already keeps other accounts out.
pub fn owner_only(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if path.is_dir() { 0o700 } else { 0o600 };
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// Create an empty owner-only file for SQLite to open. SQLite gives its
/// `-journal`, `-wal` and `-shm` files the main file's permissions.
fn create_private(path: &Path) -> Result<(), VaultError> {
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path).map(drop).map_err(|_| VaultError::Io)
}

/// An existing vault made before files were owner-only: tighten it and any
/// sidecar files SQLite left. Best effort.
fn tighten(path: &Path) {
    for suffix in ["", "-journal", "-wal", "-shm"] {
        let mut p = path.as_os_str().to_os_string();
        p.push(suffix);
        let p = PathBuf::from(p);
        if p.is_file() {
            let _ = owner_only(&p);
        }
    }
}

fn remove_staged(tmp: &Path) {
    for suffix in ["", "-journal", "-wal", "-shm"] {
        let mut p = tmp.as_os_str().to_os_string();
        p.push(suffix);
        let _ = std::fs::remove_file(PathBuf::from(p));
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        remove_staged(&self.tmp);
    }
}

/// Put the finished file at `dest` without ever replacing an existing one.
fn publish_file(tmp: &Path, dest: &Path) -> Result<(), VaultError> {
    match std::fs::hard_link(tmp, dest) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(VaultError::Io),
        // File systems without hard links: rename, after checking nothing is there.
        Err(_) if !dest.exists() => std::fs::rename(tmp, dest).map_err(|_| VaultError::Io),
        Err(_) => Err(VaultError::Io),
    }
}

fn public_of(sk: &Key32) -> [u8; 32] {
    PublicKey::from(&StaticSecret::from(*sk.expose())).to_bytes()
}

fn concat(a: &Key32, b: &Key32) -> Zeroizing<Vec<u8>> {
    let mut v = Zeroizing::new(Vec::with_capacity(64));
    v.extend_from_slice(a.expose());
    v.extend_from_slice(b.expose());
    v
}

fn split(v: &[u8]) -> Option<(Key32, Key32)> {
    if v.len() != 64 {
        return None;
    }
    let a: [u8; 32] = v[..32].try_into().ok()?;
    let b: [u8; 32] = v[32..].try_into().ok()?;
    Some((Key32::from_bytes(a), Key32::from_bytes(b)))
}

/// One affected row, or the schema isn't the one this code wrote.
fn one(n: usize) -> Result<(), VaultError> {
    if n == 1 {
        Ok(())
    } else {
        Err(VaultError::Corrupt)
    }
}

fn pragmas(conn: &Connection) -> Result<(), VaultError> {
    conn.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))
        .map_err(sql_err)?;
    conn.pragma_update(None, "secure_delete", "ON")
        .map_err(sql_err)?;
    Ok(())
}

type Manifest = BTreeMap<RowId, u64>;

fn encode_manifest(m: &Manifest) -> Zeroizing<Vec<u8>> {
    let mut v = Zeroizing::new(Vec::with_capacity(m.len() * MANIFEST_ENTRY));
    for (id, version) in m {
        v.extend_from_slice(id);
        v.extend_from_slice(&version.to_be_bytes());
    }
    v
}

fn decode_manifest(v: &[u8]) -> Result<Manifest, VaultError> {
    if !v.len().is_multiple_of(MANIFEST_ENTRY) {
        return Err(VaultError::Corrupt);
    }
    let mut m = Manifest::new();
    for e in v.chunks(MANIFEST_ENTRY) {
        let id: RowId = e[..16].try_into().map_err(|_| VaultError::Corrupt)?;
        let version = u64::from_be_bytes(e[16..].try_into().map_err(|_| VaultError::Corrupt)?);
        if m.insert(id, version).is_some() {
            return Err(VaultError::Corrupt);
        }
    }
    Ok(m)
}

fn blob16(v: Vec<u8>) -> Result<[u8; 16], VaultError> {
    v.try_into().map_err(|_| VaultError::Corrupt)
}

fn blob32(v: Vec<u8>) -> Result<[u8; 32], VaultError> {
    v.try_into().map_err(|_| VaultError::Corrupt)
}

fn version_of(v: i64) -> Result<u64, VaultError> {
    u64::try_from(v).map_err(|_| VaultError::Corrupt)
}

impl Store {
    /// Create a new vault at `path` (which must not exist). Returns the open
    /// store, its keys, and the Secret Key to show the user once.
    pub fn create(
        path: &Path,
        password: &str,
        kdf: KdfParams,
    ) -> Result<(Store, Unlocked, SecretKey), VaultError> {
        Self::create_with_rng(path, password, kdf, Box::new(OsRandom))
    }

    /// `create` with a chosen random source: the OS source, or a seeded one in the
    /// file-format known-answer test.
    pub fn create_with_rng(
        path: &Path,
        password: &str,
        kdf: KdfParams,
        rng: Box<dyn Random>,
    ) -> Result<(Store, Unlocked, SecretKey), VaultError> {
        let (store, unlocked, sk) = Self::create_staged(path, password, kdf, rng)?;
        Ok((store.publish()?, unlocked, sk))
    }

    /// Build a new vault at `<path>.creating`. Write its first records, then
    /// `publish` it. Dropping it unpublished removes the file.
    pub fn create_staged(
        path: &Path,
        password: &str,
        kdf: KdfParams,
        mut rng: Box<dyn Random>,
    ) -> Result<(Store, Unlocked, SecretKey), VaultError> {
        if !kdf.is_allowed() {
            return Err(VaultError::Corrupt);
        }
        if path.exists() {
            return Err(VaultError::Io);
        }
        let r = rng.as_mut();
        let vault_id = crypto::random_id_with(r);
        let salt = crypto::random_id_with(r);
        let sk = SecretKey::generate_with(r);
        let account_key = Key32::random_with(r);
        let account_sk = Key32::random_with(r);
        let vault_key = Key32::random_with(r);
        let inbox_sk = Key32::random_with(r);

        let header = Header {
            format: FORMAT,
            vault_id,
            salt,
            kdf,
            account_pk: public_of(&account_sk),
            inbox_pk: public_of(&inbox_sk),
        };
        let unlock_key = derive_unlock_key(password, &sk, &salt, &vault_id, kdf)?;
        let keyset = crypto::seal_with(
            r,
            &unlock_key,
            &vault_id,
            &HEADER_ROW,
            0,
            Purpose::Keyset,
            &concat(&account_key, &account_sk),
        );
        let vault_keys = crypto::seal_with(
            r,
            &account_key,
            &vault_id,
            &HEADER_ROW,
            0,
            Purpose::VaultKeys,
            &concat(&vault_key, &inbox_sk),
        );
        let manifest = crypto::seal_with(
            r,
            &vault_key,
            &vault_id,
            &HEADER_ROW,
            0,
            Purpose::Manifest,
            &encode_manifest(&Manifest::new()),
        );

        // Only an earlier failed creation leaves this file; it was never a vault.
        let tmp = staging_path(path);
        remove_staged(&tmp);
        create_private(&tmp)?;
        let staged = Staged {
            tmp: tmp.clone(),
            dest: path.to_path_buf(),
        };
        let mut conn = Connection::open(&tmp).map_err(sql_err)?;
        // Rollback journal while staging: the finished file is one file to move.
        conn.pragma_update(None, "secure_delete", "ON")
            .map_err(sql_err)?;
        let tx = conn.transaction().map_err(sql_err)?;
        tx.execute_batch(
            "CREATE TABLE header (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                format INTEGER NOT NULL,
                vault_id BLOB NOT NULL,
                salt BLOB NOT NULL,
                kdf_m INTEGER NOT NULL,
                kdf_t INTEGER NOT NULL,
                kdf_p INTEGER NOT NULL,
                account_pk BLOB NOT NULL,
                inbox_pk BLOB NOT NULL,
                keyset BLOB NOT NULL,
                vault_keys BLOB NOT NULL,
                manifest BLOB NOT NULL
            );
            CREATE TABLE rows (
                id BLOB PRIMARY KEY,
                version INTEGER NOT NULL,
                blob BLOB NOT NULL
            );",
        )
        .map_err(sql_err)?;
        tx.execute(
            "INSERT INTO header VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            rusqlite::params![
                header.format,
                header.vault_id.as_slice(),
                header.salt.as_slice(),
                header.kdf.m_kib,
                header.kdf.t,
                header.kdf.p,
                header.account_pk.as_slice(),
                header.inbox_pk.as_slice(),
                keyset,
                vault_keys,
                manifest,
            ],
        )
        .map_err(sql_err)?;
        tx.commit().map_err(sql_err)?;

        let unlocked = Unlocked {
            vault_id,
            account_key,
            account_sk,
            vault_key,
            inbox_sk,
        };
        Ok((
            Store {
                conn,
                header,
                keyset,
                vault_keys,
                rng,
                seen: RefCell::new(Some(Manifest::new())),
                staged: Some(staged),
            },
            unlocked,
            sk,
        ))
    }

    /// Move a staged vault to its final path (never over an existing file) and
    /// reopen it there. A store that isn't staged is returned as it is.
    pub fn publish(mut self) -> Result<Store, VaultError> {
        let Some(staged) = self.staged.take() else {
            return Ok(self);
        };
        let Store {
            conn,
            header,
            keyset,
            vault_keys,
            rng,
            seen,
            staged: _,
        } = self;
        conn.close().map_err(|(_, e)| sql_err(e))?;
        publish_file(&staged.tmp, &staged.dest)?;
        let opened = Connection::open_with_flags(
            &staged.dest,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(sql_err)
        .and_then(|conn| pragmas(&conn).map(|()| conn));
        let conn = match opened {
            Ok(conn) => conn,
            Err(e) => {
                // Never leave a vault whose Secret Key nobody will see: the
                // name is ours (publish never replaces a file), so remove it.
                remove_staged(&staged.dest);
                return Err(e);
            }
        };
        drop(staged); // removes the staging name; the vault keeps its own
        Ok(Store {
            conn,
            header,
            keyset,
            vault_keys,
            rng,
            seen,
            staged: None,
        })
    }

    /// Open an existing vault and read its header. Nothing is decrypted.
    pub fn open(path: &Path) -> Result<Store, VaultError> {
        if !path.is_file() {
            return Err(VaultError::Io);
        }
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|e| not_vault(sql_err(e)))?;
        pragmas(&conn).map_err(not_vault)?;
        let has_header: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name IN ('header', 'rows')",
                [],
                |r| r.get(0),
            )
            .map_err(|e| not_vault(sql_err(e)))?;
        if has_header != 2 {
            return Err(VaultError::NotAVault);
        }
        tighten(path);
        type Raw = (
            i64,
            Vec<u8>,
            Vec<u8>,
            i64,
            i64,
            i64,
            Vec<u8>,
            Vec<u8>,
            Vec<u8>,
            Vec<u8>,
        );
        let raw: Option<Raw> = conn
            .query_row(
                "SELECT format, vault_id, salt, kdf_m, kdf_t, kdf_p, account_pk, inbox_pk, keyset, vault_keys
                 FROM header WHERE id = 1",
                [],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                        r.get(8)?,
                        r.get(9)?,
                    ))
                },
            )
            .optional()
            .map_err(|_| VaultError::Corrupt)?;
        let (format, vault_id, salt, m, t, p, account_pk, inbox_pk, keyset, vault_keys) =
            raw.ok_or(VaultError::NotAVault)?;
        match format {
            1 => {}
            f if f > 1 => return Err(VaultError::NewerFormat),
            _ => return Err(VaultError::NotAVault),
        }
        let num = |v: i64| u32::try_from(v).map_err(|_| VaultError::Corrupt);
        let kdf = KdfParams {
            m_kib: num(m)?,
            t: num(t)?,
            p: num(p)?,
        };
        if !kdf.is_allowed() {
            return Err(VaultError::Corrupt);
        }
        let header = Header {
            format: FORMAT,
            vault_id: blob16(vault_id)?,
            salt: blob16(salt)?,
            kdf,
            account_pk: blob32(account_pk)?,
            inbox_pk: blob32(inbox_pk)?,
        };
        Ok(Store {
            conn,
            header,
            keyset,
            vault_keys,
            rng: Box::new(OsRandom),
            seen: RefCell::new(None),
            staged: None,
        })
    }

    pub fn header(&self) -> &Header {
        &self.header
    }

    /// Both halves are needed. A wrong password and a wrong Secret Key look the same.
    pub fn unlock(&self, password: &str, sk: &SecretKey) -> Result<Unlocked, VaultError> {
        let h = &self.header;
        let unlock_key = derive_unlock_key(password, sk, &h.salt, &h.vault_id, h.kdf)?;
        let keyset = crypto::open(
            &unlock_key,
            &h.vault_id,
            &HEADER_ROW,
            0,
            Purpose::Keyset,
            &self.keyset,
        )
        .map_err(|_| VaultError::WrongPassword)?;
        let (account_key, account_sk) = split(&keyset).ok_or(VaultError::Corrupt)?;
        let vault_keys = crypto::open(
            &account_key,
            &h.vault_id,
            &HEADER_ROW,
            0,
            Purpose::VaultKeys,
            &self.vault_keys,
        )
        .map_err(|_| VaultError::Corrupt)?;
        let (vault_key, inbox_sk) = split(&vault_keys).ok_or(VaultError::Corrupt)?;
        // The public keys sit in the clear; make sure nobody swapped them.
        if public_of(&account_sk) != h.account_pk || public_of(&inbox_sk) != h.inbox_pk {
            return Err(VaultError::Corrupt);
        }
        Ok(Unlocked {
            vault_id: h.vault_id,
            account_key,
            account_sk,
            vault_key,
            inbox_sk,
        })
    }

    fn check(&self, u: &Unlocked) -> Result<(), VaultError> {
        if u.vault_id != self.header.vault_id {
            return Err(VaultError::WrongPassword);
        }
        Ok(())
    }

    fn manifest(&self, conn: &Connection, u: &Unlocked) -> Result<Manifest, VaultError> {
        let blob: Vec<u8> = conn
            .query_row("SELECT manifest FROM header WHERE id = 1", [], |r| r.get(0))
            .map_err(sql_err)?;
        let plain = crypto::open(
            &u.vault_key,
            &self.header.vault_id,
            &HEADER_ROW,
            0,
            Purpose::Manifest,
            &blob,
        )
        .map_err(|_| VaultError::Corrupt)?;
        decode_manifest(&plain)
    }

    /// Every row, decrypted. Any damaged, replayed, added, repeated or missing
    /// row fails the whole read. The manifest and rows come from one snapshot.
    pub fn read_all(&self, u: &Unlocked) -> Result<Vec<Row>, VaultError> {
        self.check(u)?;
        let tx = self.conn.unchecked_transaction().map_err(sql_err)?;
        let manifest = self.manifest(&tx, u)?;
        let mut unmatched = manifest.clone();
        let mut stmt = tx
            .prepare("SELECT id, version, blob FROM rows ORDER BY id")
            .map_err(sql_err)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, Vec<u8>>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, Vec<u8>>(2)?,
                ))
            })
            .map_err(sql_err)?;
        let mut out = Vec::with_capacity(manifest.len());
        for row in rows {
            let (id, version, blob) = row.map_err(sql_err)?;
            let id = blob16(id)?;
            let version = version_of(version)?;
            // Each manifest entry matches exactly one row.
            if unmatched.remove(&id) != Some(version) {
                return Err(VaultError::Corrupt);
            }
            let plain = crypto::open(
                &u.vault_key,
                &self.header.vault_id,
                &id,
                version,
                Purpose::Record,
                &blob,
            )
            .map_err(|_| VaultError::Corrupt)?;
            out.push((id, version, plain));
        }
        if !unmatched.is_empty() {
            return Err(VaultError::Corrupt);
        }
        *self.seen.borrow_mut() = Some(manifest);
        Ok(out)
    }

    /// Apply all changes in one SQLite transaction: all of them land, or none.
    pub fn write(&mut self, u: &Unlocked, changes: &[Change]) -> Result<(), VaultError> {
        self.check(u)?;
        let vault_id = self.header.vault_id;
        let tx: Transaction<'_> = self.conn.transaction().map_err(sql_err)?;
        let blob: Vec<u8> = tx
            .query_row("SELECT manifest FROM header WHERE id = 1", [], |r| r.get(0))
            .map_err(sql_err)?;
        let plain = crypto::open(
            &u.vault_key,
            &vault_id,
            &HEADER_ROW,
            0,
            Purpose::Manifest,
            &blob,
        )
        .map_err(|_| VaultError::Corrupt)?;
        let mut manifest = decode_manifest(&plain)?;
        // Writes are built from what this store last read; refuse if that's stale.
        if self.seen.borrow().as_ref() != Some(&manifest) {
            return Err(VaultError::Conflict);
        }
        for change in changes {
            match change {
                Change::Put { id, plaintext } => {
                    let version = manifest.get(id).map_or(1, |v| v + 1);
                    let blob = crypto::seal_with(
                        self.rng.as_mut(),
                        &u.vault_key,
                        &vault_id,
                        id,
                        version,
                        Purpose::Record,
                        plaintext,
                    );
                    let version_sql = i64::try_from(version).map_err(|_| VaultError::Corrupt)?;
                    one(tx
                        .execute(
                            "INSERT INTO rows (id, version, blob) VALUES (?1, ?2, ?3)
                             ON CONFLICT(id) DO UPDATE SET version = excluded.version, blob = excluded.blob",
                            rusqlite::params![id.as_slice(), version_sql, blob],
                        )
                        .map_err(sql_err)?)?;
                    manifest.insert(*id, version);
                }
                Change::DropInbox { id } => {
                    if !has_inbox(&tx)? {
                        return Err(VaultError::Corrupt);
                    }
                    one(tx
                        .execute("DELETE FROM inbox WHERE id = ?1", [id.as_slice()])
                        .map_err(sql_err)?)?;
                }
                Change::Delete { id } => {
                    // Deleting a row that isn't there means the caller's view is out of date.
                    if manifest.remove(id).is_none() {
                        return Err(VaultError::Corrupt);
                    }
                    one(tx
                        .execute("DELETE FROM rows WHERE id = ?1", [id.as_slice()])
                        .map_err(sql_err)?)?;
                }
            }
        }
        let sealed = crypto::seal_with(
            self.rng.as_mut(),
            &u.vault_key,
            &vault_id,
            &HEADER_ROW,
            0,
            Purpose::Manifest,
            &encode_manifest(&manifest),
        );
        one(tx
            .execute("UPDATE header SET manifest = ?1 WHERE id = 1", [sealed])
            .map_err(sql_err)?)?;
        tx.commit().map_err(sql_err)?;
        *self.seen.borrow_mut() = Some(manifest);
        Ok(())
    }

    // ---- The inbox: no key needed ----

    /// Store a sealed entry. Fails if the id is already there.
    pub fn inbox_put(&self, id: &RowId, created: u64, blob: &[u8]) -> Result<(), VaultError> {
        self.conn.execute(INBOX_TABLE, []).map_err(sql_err)?;
        let created = i64::try_from(created).map_err(|_| VaultError::Corrupt)?;
        one(self
            .conn
            .execute(
                "INSERT INTO inbox (id, created, blob) VALUES (?1, ?2, ?3)",
                rusqlite::params![id.as_slice(), created, blob],
            )
            .map_err(sql_err)?)
    }

    /// Every entry, oldest first.
    pub fn inbox_list(&self) -> Result<Vec<InboxRow>, VaultError> {
        if !has_inbox(&self.conn)? {
            return Ok(Vec::new());
        }
        let mut stmt = self
            .conn
            // Outside the manifest, so anyone with the file can write here:
            // read whatever is there as bytes, and skip what can't be an entry.
            .prepare(
                "SELECT CAST(id AS BLOB), created, CAST(blob AS BLOB) FROM inbox ORDER BY created, id",
            )
            .map_err(sql_err)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, Vec<u8>>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, Vec<u8>>(2)?,
                ))
            })
            .map_err(sql_err)?;
        let mut out = Vec::new();
        for row in rows {
            let Ok((id, created, blob)) = row else {
                continue;
            };
            if let (Ok(id), Ok(created)) = (blob16(id), version_of(created)) {
                out.push(InboxRow { id, created, blob });
            }
        }
        Ok(out)
    }

    pub fn inbox_count(&self) -> Result<usize, VaultError> {
        if !has_inbox(&self.conn)? {
            return Ok(0);
        }
        let n: i64 = self
            .conn
            .query_row("SELECT count(*) FROM inbox", [], |r| r.get(0))
            .map_err(sql_err)?;
        usize::try_from(n).map_err(|_| VaultError::Corrupt)
    }

    /// When the entry arrived, if it's still waiting.
    pub fn inbox_created(&self, id: &RowId) -> Result<Option<u64>, VaultError> {
        if !has_inbox(&self.conn)? {
            return Ok(None);
        }
        let created: Option<i64> = self
            .conn
            .query_row(
                "SELECT created FROM inbox WHERE id = ?1",
                [id.as_slice()],
                |r| r.get(0),
            )
            .optional()
            .map_err(sql_err)?;
        created.map(version_of).transpose()
    }

    /// Copy the encrypted file to `dest` with SQLite's online backup. Gives up
    /// with `Busy` if the copy stays blocked, so the caller isn't held forever.
    pub fn backup_to(&self, dest: &Path) -> Result<(), VaultError> {
        self.backup_within(dest, Duration::from_secs(10))
    }

    #[doc(hidden)]
    pub fn backup_within(&self, dest: &Path, limit: Duration) -> Result<(), VaultError> {
        use rusqlite::backup::{Backup, StepResult};
        if dest.exists() {
            owner_only(dest).map_err(|_| VaultError::Io)?;
        } else {
            create_private(dest)?;
        }
        let mut out = Connection::open(dest).map_err(sql_err)?;
        // This loop does the waiting, against `limit`; no per-step busy wait.
        out.busy_timeout(Duration::ZERO).map_err(sql_err)?;
        let backup = Backup::new(&self.conn, &mut out).map_err(sql_err)?;
        let deadline = Instant::now() + limit;
        loop {
            match backup.step(256).map_err(sql_err)? {
                StepResult::Done => return Ok(()),
                StepResult::More => {}
                StepResult::Busy | StepResult::Locked => {
                    if Instant::now() >= deadline {
                        return Err(VaultError::Busy);
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                _ => return Err(VaultError::Io),
            }
        }
    }
}
