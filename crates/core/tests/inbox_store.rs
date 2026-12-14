//! The vault file's inbox table: written while locked, outside the manifest,
//! deleted in the same transaction as the write that answers it.

use std::path::PathBuf;

use drakos_core::crypto::KdfParams;
use drakos_core::vault::{Change, Store};
use zeroize::Zeroizing;

const PW: &str = "correct horse battery staple";

fn vault() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vault.drakos");
    (dir, path)
}

#[test]
fn entries_land_while_locked_and_survive_a_reopen() {
    let (_d, path) = vault();
    let (store, _u, _sk) = Store::create(&path, PW, KdfParams::FLOOR).unwrap();
    drop(store);
    // Locked: only the header is read.
    let store = Store::open(&path).unwrap();
    assert_eq!(store.inbox_list().unwrap().len(), 0);
    store.inbox_put(&[1; 16], 100, b"sealed one").unwrap();
    store.inbox_put(&[2; 16], 200, b"sealed two").unwrap();
    drop(store);
    let store = Store::open(&path).unwrap();
    let rows = store.inbox_list().unwrap();
    assert_eq!(
        rows.iter()
            .map(|r| (r.id, r.created, r.blob.clone()))
            .collect::<Vec<_>>(),
        vec![
            ([1; 16], 100, b"sealed one".to_vec()),
            ([2; 16], 200, b"sealed two".to_vec())
        ]
    );
    assert_eq!(store.inbox_count().unwrap(), 2);
    assert_eq!(store.inbox_created(&[2; 16]).unwrap(), Some(200));
    assert_eq!(store.inbox_created(&[3; 16]).unwrap(), None);
    // An id can't be used twice.
    assert!(store.inbox_put(&[1; 16], 300, b"again").is_err());
}

#[test]
fn the_inbox_is_not_in_the_manifest() {
    let (_d, path) = vault();
    let (store, u, _sk) = Store::create(&path, PW, KdfParams::FLOOR).unwrap();
    store.inbox_put(&[1; 16], 100, b"sealed").unwrap();
    // The rows still read cleanly: the inbox doesn't count as a row.
    assert_eq!(store.read_all(&u).unwrap().len(), 0);
}

#[test]
fn an_answer_and_its_inbox_entry_go_together() {
    let (_d, path) = vault();
    let (mut store, u, _sk) = Store::create(&path, PW, KdfParams::FLOOR).unwrap();
    store.read_all(&u).unwrap();
    store.inbox_put(&[1; 16], 100, b"sealed").unwrap();
    store
        .write(
            &u,
            &[
                Change::Put {
                    id: [9; 16],
                    plaintext: Zeroizing::new(b"task".to_vec()),
                },
                Change::DropInbox { id: [1; 16] },
            ],
        )
        .unwrap();
    assert_eq!(store.inbox_count().unwrap(), 0);
    assert_eq!(store.read_all(&u).unwrap().len(), 1);
    // Dropping an entry that isn't there fails the whole write.
    let failed = store.write(
        &u,
        &[
            Change::Put {
                id: [8; 16],
                plaintext: Zeroizing::new(b"x".to_vec()),
            },
            Change::DropInbox { id: [1; 16] },
        ],
    );
    assert!(failed.is_err());
    assert_eq!(store.read_all(&u).unwrap().len(), 1);
}

#[test]
fn a_vault_without_the_table_still_opens_and_reads() {
    let (_d, path) = vault();
    let (store, u, sk) = Store::create(&path, PW, KdfParams::FLOOR).unwrap();
    drop((store, u));
    let has = |path: &PathBuf| {
        rusqlite::Connection::open(path)
            .unwrap()
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name = 'inbox'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .unwrap()
    };
    // Creating and opening a vault doesn't add the table: the file format is unchanged.
    let store = Store::open(&path).unwrap();
    assert_eq!(has(&path), 0);
    let u = store.unlock(PW, &sk).unwrap();
    assert_eq!(store.read_all(&u).unwrap().len(), 0);
    assert_eq!(store.inbox_list().unwrap().len(), 0);
    assert_eq!(store.inbox_count().unwrap(), 0);
    store.inbox_put(&[1; 16], 1, b"x").unwrap();
    assert_eq!(has(&path), 1);
}
