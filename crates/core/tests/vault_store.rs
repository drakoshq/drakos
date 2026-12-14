//! The encrypted vault file: round trips, wrong keys, tampering, transactions
//! and the frozen file format.

use std::path::{Path, PathBuf};

use drakos_core::crypto::{KdfParams, SecretKey, TestRandom};
use drakos_core::vault::{Change, Store, VaultError};
use zeroize::Zeroizing;

const PW: &str = "correct horse battery staple";
/// Above the floor so a test can lower it and stay allowed.
const KDF: KdfParams = KdfParams {
    m_kib: 65536,
    t: 4,
    p: 1,
};

fn put(id: u8, text: &str) -> Change {
    Change::Put {
        id: [id; 16],
        plaintext: Zeroizing::new(text.as_bytes().to_vec()),
    }
}

fn vault() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.drakos");
    (dir, path)
}

fn read(path: &Path, pw: &str, sk: &SecretKey) -> Result<Vec<([u8; 16], u64, String)>, VaultError> {
    let store = Store::open(path)?;
    let u = store.unlock(pw, sk)?;
    Ok(store
        .read_all(&u)?
        .into_iter()
        .map(|(id, v, p)| (id, v, String::from_utf8(p.to_vec()).unwrap()))
        .collect())
}

/// Run raw SQL on a closed vault file, as an attacker with the file would.
fn sql(path: &Path, f: impl FnOnce(&rusqlite::Connection)) {
    let c = rusqlite::Connection::open(path).unwrap();
    f(&c);
}

fn blob_of(path: &Path, id: u8) -> (Vec<u8>, i64) {
    let c = rusqlite::Connection::open(path).unwrap();
    c.query_row(
        "SELECT blob, version FROM rows WHERE id = ?1",
        [[id; 16].to_vec()],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .unwrap()
}

#[test]
fn create_then_unlock_round_trips() {
    let (_d, path) = vault();
    let (mut store, u, sk) = Store::create(&path, PW, KDF).unwrap();
    store
        .write(&u, &[put(1, "hello"), put(2, "world")])
        .unwrap();
    store
        .write(&u, &[put(1, "hello again"), Change::Delete { id: [2; 16] }])
        .unwrap();
    let header = store.header().clone();
    drop(store);

    // The Secret Key survives being written down and typed back in.
    let typed = SecretKey::parse(&sk.display().to_lowercase()).unwrap();
    assert_eq!(
        read(&path, PW, &typed).unwrap(),
        vec![([1; 16], 2, "hello again".to_string())]
    );

    let reopened = Store::open(&path).unwrap();
    assert_eq!(reopened.header(), &header);
    assert_eq!(header.format, 1);
    assert_eq!(header.kdf, KDF);
}

#[test]
fn wrong_password_and_wrong_key_both_fail() {
    let (_d, path) = vault();
    let (_, _, sk) = Store::create(&path, PW, KDF).unwrap();
    let other = SecretKey::from_bytes([9; 16]);
    assert_eq!(
        read(&path, "Correct horse battery staple", &sk).unwrap_err(),
        VaultError::WrongPassword
    );
    assert_eq!(
        read(&path, PW, &other).unwrap_err(),
        VaultError::WrongPassword
    );
    assert_eq!(
        read(&path, "", &other).unwrap_err(),
        VaultError::WrongPassword
    );
}

#[test]
fn header_is_the_only_plaintext() {
    let (dir, path) = vault();
    let (mut store, u, _) = Store::create(&path, PW, KDF).unwrap();
    let record = r#"{"kind":"secret","project":"acme-payments","name":"STRIPE_LIVE_KEY","value":"sk_live_canary_51x"}"#;
    store
        .write(&u, &[put(1, record), put(2, "acme-payments")])
        .unwrap();
    // Still open: the write-ahead log holds the latest pages too.
    let mut bytes = Vec::new();
    for e in std::fs::read_dir(dir.path()).unwrap() {
        bytes.extend(std::fs::read(e.unwrap().path()).unwrap());
    }
    drop(store);
    bytes.extend(std::fs::read(&path).unwrap());
    for needle in [
        "acme-payments",
        "STRIPE_LIVE_KEY",
        "sk_live_canary_51x",
        "secret",
        "kind",
    ] {
        assert!(
            !bytes.windows(needle.len()).any(|w| w == needle.as_bytes()),
            "{needle} is readable in the file"
        );
    }
}

#[test]
fn tamper_flipped_byte_in_row() {
    let (_d, path) = vault();
    let (mut store, u, sk) = Store::create(&path, PW, KDF).unwrap();
    store.write(&u, &[put(1, "hello")]).unwrap();
    drop(store);
    let (mut blob, _) = blob_of(&path, 1);
    let last = blob.len() - 1;
    blob[last] ^= 1;
    sql(&path, |c| {
        c.execute(
            "UPDATE rows SET blob = ?1 WHERE id = ?2",
            (blob, [1u8; 16].to_vec()),
        )
        .unwrap();
    });
    assert_eq!(read(&path, PW, &sk).unwrap_err(), VaultError::Corrupt);
}

#[test]
fn tamper_swapped_rows() {
    let (_d, path) = vault();
    let (mut store, u, sk) = Store::create(&path, PW, KDF).unwrap();
    store
        .write(&u, &[put(1, "first"), put(2, "second")])
        .unwrap();
    drop(store);
    let (a, _) = blob_of(&path, 1);
    let (b, _) = blob_of(&path, 2);
    sql(&path, |c| {
        c.execute(
            "UPDATE rows SET blob = ?1 WHERE id = ?2",
            (b, [1u8; 16].to_vec()),
        )
        .unwrap();
        c.execute(
            "UPDATE rows SET blob = ?1 WHERE id = ?2",
            (a, [2u8; 16].to_vec()),
        )
        .unwrap();
    });
    assert_eq!(read(&path, PW, &sk).unwrap_err(), VaultError::Corrupt);
}

#[test]
fn tamper_replayed_old_version() {
    let (_d, path) = vault();
    let (mut store, u, sk) = Store::create(&path, PW, KDF).unwrap();
    store.write(&u, &[put(1, "old value")]).unwrap();
    let (old_blob, old_version) = blob_of(&path, 1);
    store.write(&u, &[put(1, "new value")]).unwrap();
    drop(store);
    sql(&path, |c| {
        c.execute(
            "UPDATE rows SET blob = ?1, version = ?2 WHERE id = ?3",
            (old_blob, old_version, [1u8; 16].to_vec()),
        )
        .unwrap();
    });
    assert_eq!(read(&path, PW, &sk).unwrap_err(), VaultError::Corrupt);
}

#[test]
fn tamper_deleted_row() {
    let (_d, path) = vault();
    let (mut store, u, sk) = Store::create(&path, PW, KDF).unwrap();
    store.write(&u, &[put(1, "keep"), put(2, "drop")]).unwrap();
    drop(store);
    sql(&path, |c| {
        c.execute("DELETE FROM rows WHERE id = ?1", [[2u8; 16].to_vec()])
            .unwrap();
    });
    assert_eq!(read(&path, PW, &sk).unwrap_err(), VaultError::Corrupt);
}

#[test]
fn tamper_header_kdf_lowered() {
    let (_d, path) = vault();
    let (_, _, sk) = Store::create(&path, PW, KDF).unwrap();
    sql(&path, |c| {
        c.execute("UPDATE header SET kdf_t = 3", []).unwrap();
    });
    assert_eq!(read(&path, PW, &sk).unwrap_err(), VaultError::WrongPassword);
}

#[test]
fn tamper_header_kdf_out_of_range() {
    let (_d, path) = vault();
    Store::create(&path, PW, KDF).unwrap();
    sql(&path, |c| {
        c.execute("UPDATE header SET kdf_m = 8", []).unwrap();
    });
    assert_eq!(Store::open(&path).err(), Some(VaultError::Corrupt));
}

/// Raised KDF settings in a tampered header must fail fast, not hang unlock for
/// hours or abort on a huge allocation.
#[test]
fn tamper_header_kdf_raised() {
    let (_d, path) = vault();
    Store::create(&path, PW, KDF).unwrap();
    for (col, v) in [
        ("kdf_t", 4_000_000_000_i64),
        ("kdf_m", 4_194_304),
        ("kdf_p", 64),
    ] {
        sql(&path, |c| {
            c.execute("UPDATE header SET kdf_t = 4, kdf_m = 65536, kdf_p = 1", [])
                .unwrap();
            c.execute(&format!("UPDATE header SET {col} = ?1"), [v])
                .unwrap();
        });
        assert_eq!(
            Store::open(&path).err(),
            Some(VaultError::Corrupt),
            "{col} = {v}"
        );
    }
}

#[test]
fn truncated_file() {
    let (_d, path) = vault();
    Store::create(&path, PW, KDF).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    std::fs::write(&path, &bytes[..50]).unwrap();
    assert_eq!(Store::open(&path).err(), Some(VaultError::NotAVault));
    std::fs::write(&path, b"").unwrap();
    assert_eq!(Store::open(&path).err(), Some(VaultError::NotAVault));
    std::fs::write(
        &path,
        b"not a database at all, just some text that is long enough",
    )
    .unwrap();
    assert_eq!(Store::open(&path).err(), Some(VaultError::NotAVault));
}

#[test]
fn missing_file_and_existing_file() {
    let (_d, path) = vault();
    assert_eq!(Store::open(&path).err(), Some(VaultError::Io));
    Store::create(&path, PW, KDF).unwrap();
    // Never overwrite a vault.
    assert_eq!(Store::create(&path, PW, KDF).err(), Some(VaultError::Io));
}

#[test]
fn newer_format() {
    let (_d, path) = vault();
    Store::create(&path, PW, KDF).unwrap();
    sql(&path, |c| {
        c.execute("UPDATE header SET format = 2", []).unwrap();
    });
    assert_eq!(Store::open(&path).err(), Some(VaultError::NewerFormat));
}

#[test]
fn write_is_one_transaction() {
    let (_d, path) = vault();
    let (mut store, u, sk) = Store::create(&path, PW, KDF).unwrap();
    store.write(&u, &[put(1, "before")]).unwrap();
    // The second change refers to a row that doesn't exist: the whole write fails.
    let err = store
        .write(
            &u,
            &[
                put(1, "after"),
                put(3, "new"),
                Change::Delete { id: [2; 16] },
            ],
        )
        .unwrap_err();
    assert_eq!(err, VaultError::Corrupt);
    drop(store);
    assert_eq!(
        read(&path, PW, &sk).unwrap(),
        vec![([1; 16], 1, "before".to_string())]
    );
}

/// Other accounts on the machine can't read the vault, its backups or the
/// files SQLite keeps beside it (CI's umask 022 would make them 0644).
#[cfg(unix)]
#[test]
fn vault_files_are_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    let side = |p: &Path, s: &str| {
        let mut o = p.as_os_str().to_os_string();
        o.push(s);
        PathBuf::from(o)
    };
    let (dir, path) = vault();
    let (mut store, u, _sk) = Store::create(&path, PW, KDF).unwrap();
    store.write(&u, &[put(1, "x")]).unwrap();
    assert_eq!(mode(&path), 0o600);
    let mut sidecars = 0;
    for s in ["-wal", "-shm"] {
        let p = side(&path, s);
        if p.exists() {
            sidecars += 1;
            assert_eq!(mode(&p), 0o600, "{s}");
        }
    }
    assert!(sidecars > 0, "WAL mode keeps -wal/-shm open");
    let copy = dir.path().join("copy.drakos");
    store.backup_to(&copy).unwrap();
    assert_eq!(mode(&copy), 0o600);
    // An existing backup file is tightened, not written through as it was.
    std::fs::set_permissions(&copy, std::fs::Permissions::from_mode(0o644)).unwrap();
    store.backup_to(&copy).unwrap();
    assert_eq!(mode(&copy), 0o600);
    drop(store);
    // A vault from before this: opening it tightens it.
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    drop(Store::open(&path).unwrap());
    assert_eq!(mode(&path), 0o600);
    // A file that isn't a vault is left alone.
    let other = dir.path().join("notes.txt");
    std::fs::write(&other, "hello").unwrap();
    std::fs::set_permissions(&other, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(Store::open(&other).is_err());
    assert_eq!(mode(&other), 0o644);
}

#[test]
fn backup_is_a_working_vault() {
    let (dir, path) = vault();
    let (mut store, u, sk) = Store::create(&path, PW, KDF).unwrap();
    store.write(&u, &[put(1, "backed up")]).unwrap();
    let copy = dir.path().join("copy.drakos");
    store.backup_to(&copy).unwrap();
    drop(store);
    assert_eq!(
        read(&copy, PW, &sk).unwrap(),
        vec![([1; 16], 1, "backed up".to_string())]
    );
    assert_eq!(
        Store::open(&copy).unwrap().header(),
        Store::open(&path).unwrap().header()
    );
}

#[test]
fn a_stale_store_cannot_overwrite_newer_rows() {
    let (_d, path) = vault();
    let (mut store, u, sk) = Store::create(&path, PW, KDF).unwrap();
    store.write(&u, &[put(1, "v1")]).unwrap();
    drop(store);
    let open = || {
        let s = Store::open(&path).unwrap();
        let u = s.unlock(PW, &sk).unwrap();
        s.read_all(&u).unwrap();
        (s, u)
    };
    let (mut a, ua) = open();
    let (mut b, ub) = open();
    a.write(&ua, &[put(1, "from a")]).unwrap();
    // B read before A wrote: its write is refused, not saved over A's.
    assert_eq!(
        b.write(&ub, &[put(1, "from b")]).unwrap_err(),
        VaultError::Conflict
    );
    assert_eq!(read(&path, PW, &sk).unwrap()[0].2, "from a");
    // After reading again, B can write.
    b.read_all(&ub).unwrap();
    b.write(&ub, &[put(1, "from b")]).unwrap();
    assert_eq!(read(&path, PW, &sk).unwrap()[0].2, "from b");
}

#[test]
fn creation_leaves_no_staging_file_and_recovers_from_one() {
    let (dir, path) = vault();
    let staging = dir.path().join("vault.drakos.creating");
    // A crash during an earlier creation left a half-made file behind.
    std::fs::write(&staging, b"half made").unwrap();
    let (store, u, sk) = Store::create(&path, PW, KDF).unwrap();
    assert!(!staging.exists());
    store.read_all(&u).unwrap();
    drop(store);
    assert!(read(&path, PW, &sk).unwrap().is_empty());
    // An unpublished vault never appears at the final path, and its file goes.
    let other = dir.path().join("other.drakos");
    let (staged, _, _) =
        Store::create_staged(&other, PW, KDF, Box::new(drakos_core::crypto::OsRandom)).unwrap();
    assert!(!other.exists());
    drop(staged);
    assert!(!other.exists());
    assert!(!dir.path().join("other.drakos.creating").exists());
}

#[test]
fn each_manifest_entry_matches_exactly_one_row() {
    let (_d, path) = vault();
    let (mut store, u, sk) = Store::create(&path, PW, KDF).unwrap();
    store.write(&u, &[put(1, "one"), put(2, "two")]).unwrap();
    drop(store);
    // Rebuild `rows` without its key, repeat row 1 and drop row 2: the count
    // still matches the manifest.
    sql(&path, |c| {
        c.execute_batch(&format!(
            "CREATE TABLE r2 (id BLOB, version INTEGER, blob BLOB);
             INSERT INTO r2 SELECT * FROM rows;
             DROP TABLE rows;
             ALTER TABLE r2 RENAME TO rows;
             INSERT INTO rows SELECT * FROM rows WHERE id = x'{one}';
             DELETE FROM rows WHERE id = x'{two}';",
            one = "01".repeat(16),
            two = "02".repeat(16),
        ))
        .unwrap();
    });
    assert_eq!(read(&path, PW, &sk).unwrap_err(), VaultError::Corrupt);
}

#[test]
fn a_write_the_file_silently_skips_is_refused() {
    let (_d, path) = vault();
    let (store, _, sk) = Store::create(&path, PW, KDF).unwrap();
    drop(store);
    sql(&path, |c| {
        c.execute_batch(
            "CREATE TRIGGER skip BEFORE UPDATE ON header BEGIN SELECT RAISE(IGNORE); END;",
        )
        .unwrap();
    });
    let mut store = Store::open(&path).unwrap();
    let u = store.unlock(PW, &sk).unwrap();
    store.read_all(&u).unwrap();
    assert_eq!(
        store.write(&u, &[put(1, "lost")]).unwrap_err(),
        VaultError::Corrupt
    );
    drop(store);
    // Nothing landed: the row write was rolled back with the manifest.
    assert!(read(&path, PW, &sk).unwrap().is_empty());
}

#[test]
fn a_blocked_backup_gives_up() {
    let (dir, path) = vault();
    let (store, _, _) = Store::create(&path, PW, KDF).unwrap();
    let dest = dir.path().join("copy.drakos");
    let holder = rusqlite::Connection::open(&dest).unwrap();
    holder
        .execute_batch("CREATE TABLE t (x); BEGIN EXCLUSIVE; INSERT INTO t VALUES (1);")
        .unwrap();
    let started = std::time::Instant::now();
    assert_eq!(
        store
            .backup_within(&dest, std::time::Duration::from_millis(300))
            .unwrap_err(),
        VaultError::Busy
    );
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
}

#[test]
fn debug_never_shows_keys() {
    let (_d, path) = vault();
    let (store, u, sk) = Store::create(&path, PW, KDF).unwrap();
    assert_eq!(format!("{u:?}"), "[redacted]");
    assert_eq!(format!("{sk:?}"), "[redacted]");
    drop(store);
}

// ---- Frozen file format -------------------------------------------------

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[test]
fn format_kat() {
    let (_d, path) = vault();
    let (mut store, u, sk) =
        Store::create_with_rng(&path, PW, KdfParams::FLOOR, Box::new(TestRandom::new(1))).unwrap();
    store
        .write(&u, &[put(7, r#"{"kind":"meta","vault_name":"Personal"}"#)])
        .unwrap();
    drop(store);

    let c = rusqlite::Connection::open(&path).unwrap();
    let cols = [
        "format",
        "vault_id",
        "salt",
        "kdf_m",
        "kdf_t",
        "kdf_p",
        "account_pk",
        "inbox_pk",
        "keyset",
        "vault_keys",
        "manifest",
    ];
    // Values in a list beside their column names: hex under a name like
    // "keyset" reads as a leaked credential to secret scanners.
    let values: Vec<String> = cols
        .iter()
        .map(|col| {
            let v: rusqlite::types::Value = c
                .query_row(&format!("SELECT {col} FROM header"), [], |r| r.get(0))
                .unwrap();
            match v {
                rusqlite::types::Value::Integer(i) => i.to_string(),
                rusqlite::types::Value::Blob(b) => hex(&b),
                other => panic!("{col}: unexpected {other:?}"),
            }
        })
        .collect();
    let (blob, version) = blob_of(&path, 7);
    let got = serde_json::json!({
        "password": PW,
        "sk_display": sk.display(),
        "header_columns": cols,
        "header_values": values,
        "row_07": [version.to_string(), hex(&blob)],
    });

    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/vectors/format_v1.json");
    if std::env::var_os("DRAKOS_WRITE_VECTORS").is_some() {
        std::fs::write(&file, serde_json::to_string_pretty(&got).unwrap() + "\n").unwrap();
    }
    let want: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(got, want, "the v1 file format changed");

    // And the frozen file still opens with the key it printed.
    let typed = SecretKey::parse(want["sk_display"].as_str().unwrap()).unwrap();
    let rows = read(&path, PW, &typed).unwrap();
    assert_eq!(rows[0].2, r#"{"kind":"meta","vault_name":"Personal"}"#);

    // The documented layout, using only the primitives: keyset = seal(unlock key,
    // account key ‖ account private key), vault keys = seal(account key, vault key ‖
    // inbox private key), rows sealed with the vault key. Header blobs use row id 0.
    use drakos_core::crypto::{Key32, Purpose, derive_unlock_key, open};
    let col = |name: &str| {
        unhex(
            want["header_values"][cols.iter().position(|c| *c == name).unwrap()]
                .as_str()
                .unwrap(),
        )
    };
    let id16 = |v: Vec<u8>| -> [u8; 16] { v.try_into().unwrap() };
    let (vault_id, salt) = (id16(col("vault_id")), id16(col("salt")));
    let unlock = derive_unlock_key(PW, &typed, &salt, &vault_id, KdfParams::FLOOR).unwrap();
    let keyset = open(
        &unlock,
        &vault_id,
        &[0; 16],
        0,
        Purpose::Keyset,
        &col("keyset"),
    )
    .unwrap();
    let account_key = Key32::from_bytes(keyset[..32].try_into().unwrap());
    let vault_keys = open(
        &account_key,
        &vault_id,
        &[0; 16],
        0,
        Purpose::VaultKeys,
        &col("vault_keys"),
    )
    .unwrap();
    let vault_key = Key32::from_bytes(vault_keys[..32].try_into().unwrap());
    let row = open(
        &vault_key,
        &vault_id,
        &[7; 16],
        1,
        Purpose::Record,
        &unhex(want["row_07"][1].as_str().unwrap()),
    )
    .unwrap();
    assert_eq!(&row[..], br#"{"kind":"meta","vault_name":"Personal"}"#);
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}
