//! The inbox's sealed box: anyone with the vault's public inbox key can seal,
//! only the unlocked vault can open.

use drakos_core::crypto::{self, CryptoError, Key32, Purpose, TestRandom};

const VAULT: [u8; 16] = [7; 16];
const ENTRY: [u8; 16] = [9; 16];

fn keys() -> (Key32, [u8; 32]) {
    let sk = Key32::from_bytes([42; 32]);
    let pk = crypto::public_key(&sk);
    (sk, pk)
}

#[test]
fn round_trips() {
    let (sk, pk) = keys();
    let blob = crypto::seal_to(&pk, &VAULT, &ENTRY, Purpose::InboxValue, b"sk_test_123").unwrap();
    let out = crypto::open_from(&sk, &VAULT, &ENTRY, Purpose::InboxValue, &blob).unwrap();
    assert_eq!(&out[..], b"sk_test_123");
    // Ephemeral key ‖ nonce ‖ ciphertext ‖ tag.
    assert_eq!(blob.len(), 32 + 24 + 11 + 16);
    assert!(!blob.windows(11).any(|w| w == b"sk_test_123"));
}

#[test]
fn each_seal_is_fresh() {
    let (_, pk) = keys();
    let a = crypto::seal_to(&pk, &VAULT, &ENTRY, Purpose::InboxValue, b"x").unwrap();
    let b = crypto::seal_to(&pk, &VAULT, &ENTRY, Purpose::InboxValue, b"x").unwrap();
    assert_ne!(a[..32], b[..32], "a new ephemeral key every time");
}

#[test]
fn only_the_right_key_and_place_open_it() {
    let (sk, pk) = keys();
    let blob = crypto::seal_to(&pk, &VAULT, &ENTRY, Purpose::InboxEntry, b"meta").unwrap();
    let other = Key32::from_bytes([43; 32]);
    let bad = Err(CryptoError::Tampered);
    assert_eq!(
        crypto::open_from(&other, &VAULT, &ENTRY, Purpose::InboxEntry, &blob).map(|_| ()),
        bad
    );
    assert_eq!(
        crypto::open_from(&sk, &[8; 16], &ENTRY, Purpose::InboxEntry, &blob).map(|_| ()),
        bad
    );
    assert_eq!(
        crypto::open_from(&sk, &VAULT, &[1; 16], Purpose::InboxEntry, &blob).map(|_| ()),
        bad
    );
    // An entry can't be opened as a value, or the other way round.
    assert_eq!(
        crypto::open_from(&sk, &VAULT, &ENTRY, Purpose::InboxValue, &blob).map(|_| ()),
        bad
    );
    for i in 0..blob.len() {
        let mut t = blob.clone();
        t[i] ^= 1;
        assert_eq!(
            crypto::open_from(&sk, &VAULT, &ENTRY, Purpose::InboxEntry, &t).map(|_| ()),
            bad,
            "byte {i}"
        );
    }
    assert_eq!(
        crypto::open_from(&sk, &VAULT, &ENTRY, Purpose::InboxEntry, &blob[..40]).map(|_| ()),
        bad
    );
}

#[test]
fn low_order_keys_are_refused() {
    let (sk, _) = keys();
    // The all-zero point gives an all-zero shared secret.
    assert_eq!(
        crypto::seal_to(&[0; 32], &VAULT, &ENTRY, Purpose::InboxValue, b"x").map(|_| ()),
        Err(CryptoError::Tampered)
    );
    let mut blob = vec![0u8; 32 + 24 + 16];
    blob[40] = 1;
    assert_eq!(
        crypto::open_from(&sk, &VAULT, &ENTRY, Purpose::InboxValue, &blob).map(|_| ()),
        Err(CryptoError::Tampered)
    );
}

/// The documented construction: X25519, then HKDF-SHA256 (salt = vault id,
/// info = label ‖ ephemeral key ‖ recipient key), then the vault's usual
/// XChaCha20-Poly1305 seal with entry id, version 0 and the purpose.
#[test]
fn follows_the_documented_formula() {
    use hkdf::Hkdf;
    use sha2::Sha256;
    use x25519_dalek::{PublicKey, StaticSecret};
    let (sk, pk) = keys();
    let mut rng = TestRandom::new(5);
    let blob =
        crypto::seal_to_with(&mut rng, &pk, &VAULT, &ENTRY, Purpose::InboxValue, b"v").unwrap();
    let eph: [u8; 32] = blob[..32].try_into().unwrap();
    let shared = StaticSecret::from(*sk.expose()).diffie_hellman(&PublicKey::from(eph));
    let mut info = b"drakos/inbox/v1".to_vec();
    info.extend_from_slice(&eph);
    info.extend_from_slice(&pk);
    let mut k = [0u8; 32];
    Hkdf::<Sha256>::new(Some(&VAULT), shared.as_bytes())
        .expand(&info, &mut k)
        .unwrap();
    let inner = crypto::open(
        &Key32::from_bytes(k),
        &VAULT,
        &ENTRY,
        0,
        Purpose::InboxValue,
        &blob[32..],
    )
    .unwrap();
    assert_eq!(&inner[..], b"v");
    // Same seed, same bytes: the construction is pinned.
    let again = crypto::seal_to_with(
        &mut TestRandom::new(5),
        &pk,
        &VAULT,
        &ENTRY,
        Purpose::InboxValue,
        b"v",
    )
    .unwrap();
    assert_eq!(blob, again);
}
