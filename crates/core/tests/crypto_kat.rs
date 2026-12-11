//! Known-answer tests: the primitives against their published vectors, and
//! Drakos's own compositions against vectors committed in `tests/vectors/`.

use drakos_core::crypto::{self, CryptoError, KdfParams, Key32, Purpose, SecretKey};
use proptest::prelude::*;

fn hex(s: &str) -> Vec<u8> {
    let s: String = s.split_whitespace().collect();
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

/// RFC 9106 §5.3 (Argon2id with secret and associated data).
#[test]
fn argon2id_rfc9106() {
    use argon2::{Algorithm, Argon2, AssociatedData, ParamsBuilder, Version};
    let params = ParamsBuilder::new()
        .m_cost(32)
        .t_cost(3)
        .p_cost(4)
        .output_len(32)
        .data(AssociatedData::new(&[4u8; 12]).unwrap())
        .build()
        .unwrap();
    let a =
        Argon2::new_with_secret(&[3u8; 8], Algorithm::Argon2id, Version::V0x13, params).unwrap();
    let mut out = [0u8; 32];
    a.hash_password_into(&[1u8; 32], &[2u8; 16], &mut out)
        .unwrap();
    assert_eq!(
        out.to_vec(),
        hex("0d640df58d78766c08c037a34a8b53c9d01ef0452d75b65eb52520e96b01e659")
    );
}

/// draft-irtf-cfrg-xchacha-03 §A.3.1.
#[test]
fn xchacha20poly1305_draft_vector() {
    use chacha20poly1305::XChaCha20Poly1305;
    use chacha20poly1305::aead::{Aead, KeyInit, Payload};
    let key: Vec<u8> = (0x80u8..=0x9f).collect();
    let nonce: Vec<u8> = (0x40u8..=0x57).collect();
    let aad = hex("50515253c0c1c2c3c4c5c6c7");
    let msg = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
    let cipher = XChaCha20Poly1305::new_from_slice(&key).unwrap();
    let out = cipher
        .encrypt(
            nonce.as_slice().try_into().unwrap(),
            Payload { msg, aad: &aad },
        )
        .unwrap();
    let want = hex(
        "bd6d179d3e83d43b9576579493c0e939572a1700252bfaccbed2902c21396cbb731c7f1b0b4aa6440bf3a82f4eda7e39ae64c6708c54c216cb96b72e1213b452
         2f8c9ba40db5d945b11b69b982c1bb9e3f3fac2bc369488f76b2383565d3fff921f9664c97637da9768812f615c68b13b52e
         c0875924c1c7987947deafd8780acf49",
    );
    assert_eq!(out, want);
}

/// RFC 5869 test case 1.
#[test]
fn hkdf_sha256_rfc5869_case1() {
    let hk = hkdf::Hkdf::<sha2::Sha256>::new(Some(&hex("000102030405060708090a0b0c")), &[0x0b; 22]);
    let mut okm = [0u8; 42];
    hk.expand(&hex("f0f1f2f3f4f5f6f7f8f9"), &mut okm).unwrap();
    assert_eq!(
        okm.to_vec(),
        hex("3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865")
    );
}

const TEST_KDF: KdfParams = KdfParams {
    m_kib: 65536,
    t: 3,
    p: 1,
};

/// Drakos's unlock-key composition, frozen. If this changes, old vaults stop opening.
#[test]
fn unlock_key_vector() {
    let v: serde_json::Value = serde_json::from_str(include_str!("vectors/unlock.json")).unwrap();
    let sk = SecretKey::from_bytes(hex(v["sk_hex"].as_str().unwrap()).try_into().unwrap());
    let salt: [u8; 16] = hex(v["salt"].as_str().unwrap()).try_into().unwrap();
    let vault_id: [u8; 16] = hex(v["vault_id"].as_str().unwrap()).try_into().unwrap();
    let k = crypto::derive_unlock_key(
        v["password"].as_str().unwrap(),
        &sk,
        &salt,
        &vault_id,
        TEST_KDF,
    )
    .unwrap();
    assert_eq!(k.expose().to_vec(), hex(v["derived_hex"].as_str().unwrap()));
}

/// The unlock key is HKDF(k_pw ‖ k_sk), built from the three primitives above.
#[test]
fn unlock_key_follows_the_documented_formula() {
    use argon2::{Algorithm, Argon2, Params, Version};
    let (password, salt, vault_id, skb) = (
        "correct horse battery staple",
        [7u8; 16],
        [9u8; 16],
        [5u8; 16],
    );
    let mut k_pw = [0u8; 32];
    Argon2::new(
        Algorithm::Argon2id,
        Version::V0x13,
        Params::new(65536, 3, 1, Some(32)).unwrap(),
    )
    .hash_password_into(password.as_bytes(), &salt, &mut k_pw)
    .unwrap();
    let mut k_sk = [0u8; 32];
    hkdf::Hkdf::<sha2::Sha256>::new(Some(&vault_id), &skb)
        .expand(b"drakos/secret-key/v1", &mut k_sk)
        .unwrap();
    let mut ikm = k_pw.to_vec();
    ikm.extend_from_slice(&k_sk);
    let mut want = [0u8; 32];
    hkdf::Hkdf::<sha2::Sha256>::new(Some(&vault_id), &ikm)
        .expand(b"drakos/unlock/v1", &mut want)
        .unwrap();
    let got = crypto::derive_unlock_key(
        password,
        &SecretKey::from_bytes(skb),
        &salt,
        &vault_id,
        TEST_KDF,
    )
    .unwrap();
    assert_eq!(got.expose(), &want);
}

/// "é" typed as one code point (macOS, Windows) or as e + accent (some Linux
/// input methods) is the same password.
#[test]
fn password_is_nfc_normalised() {
    let sk = SecretKey::from_bytes([5u8; 16]);
    let composed =
        crypto::derive_unlock_key("caf\u{e9}", &sk, &[7; 16], &[9; 16], TEST_KDF).unwrap();
    let decomposed =
        crypto::derive_unlock_key("cafe\u{301}", &sk, &[7; 16], &[9; 16], TEST_KDF).unwrap();
    let other = crypto::derive_unlock_key("cafe", &sk, &[7; 16], &[9; 16], TEST_KDF).unwrap();
    assert_eq!(composed.expose(), decomposed.expose());
    assert_ne!(composed.expose(), other.expose());
}

#[test]
fn tuning_halves_memory_when_it_cannot_be_had() {
    use drakos_core::crypto::{KdfError, KdfParams, tune_kdf_with};
    use std::time::Duration;
    let budget = Duration::from_secs(1);
    // Every size above the floor fails to allocate: tuning lands on the floor.
    let got = tune_kdf_with(budget, |k| {
        if k.m_kib > KdfParams::FLOOR.m_kib {
            Err(KdfError::NoMemory)
        } else {
            Ok(Duration::ZERO)
        }
    });
    assert_eq!(got.map(|k| k.m_kib), Ok(KdfParams::FLOOR.m_kib));
    // Not even the floor fits: an error, not a panic.
    assert_eq!(
        tune_kdf_with(budget, |_| Err(KdfError::NoMemory)),
        Err(KdfError::NoMemory)
    );
    // Fast enough at the start: kept.
    assert_eq!(
        tune_kdf_with(budget, |_| Ok(Duration::ZERO)),
        Ok(KdfParams::START)
    );
}

#[test]
fn secret_key_parse_accepts_spaced_lowercase() {
    let sk = SecretKey::generate();
    let shown = sk.display();
    let messy = format!("  {} ", shown.to_lowercase().replace('-', " - "));
    assert_eq!(SecretKey::parse(&messy).unwrap().display(), shown);
}

#[test]
fn secret_key_display_round_trips() {
    let sk = SecretKey::generate();
    let shown = sk.display();
    let re = regex_lite(&shown);
    assert!(re, "{shown}");
    assert_eq!(SecretKey::parse(&shown).unwrap().display(), shown);
}

fn regex_lite(s: &str) -> bool {
    const ALPHA: &str = "23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
    let parts: Vec<&str> = s.split('-').collect();
    parts.len() == 6
        && parts[0] == "A3"
        && parts[1..]
            .iter()
            .all(|p| p.len() == 6 && p.chars().all(|c| ALPHA.contains(c)))
}

#[test]
fn secret_key_parse_accepts_lowercase_spaces_and_missing_dashes() {
    let sk = SecretKey::generate();
    let shown = sk.display();
    let messy = shown.to_lowercase().replace('-', " ");
    assert_eq!(SecretKey::parse(&messy).unwrap().display(), shown);
    assert_eq!(
        SecretKey::parse(&shown.replace('-', "")).unwrap().display(),
        shown
    );
}

#[test]
fn secret_key_parse_rejects_bad_checksum() {
    let shown = SecretKey::generate().display();
    let last = shown.chars().last().unwrap();
    let swap = if last == '2' { '3' } else { '2' };
    let bad = format!("{}{}", &shown[..shown.len() - 1], swap);
    assert!(SecretKey::parse(&bad).is_err());
}

#[test]
fn secret_key_parse_rejects_ambiguous_letters() {
    let shown = SecretKey::generate().display();
    for c in ['O', 'I', '0', '1'] {
        let bad = format!("A3-{}{}", c, &shown[4..]);
        assert!(SecretKey::parse(&bad).is_err(), "{bad}");
    }
    assert!(SecretKey::parse("A3-SHORT").is_err());
}

#[test]
fn debug_is_redacted() {
    let sk = SecretKey::generate();
    assert_eq!(format!("{sk:?}"), "[redacted]");
    let k = Key32::random();
    assert_eq!(format!("{k:?}"), "[redacted]");
}

#[test]
fn random_ids_differ() {
    assert_ne!(crypto::random_id(), crypto::random_id());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn seal_open_round_trips(msg in proptest::collection::vec(any::<u8>(), 0..512), version in any::<u64>()) {
        let k = Key32::random();
        let (v, r) = ([1u8; 16], [2u8; 16]);
        let blob = crypto::seal(&k, &v, &r, version, Purpose::Record, &msg);
        prop_assert_eq!(crypto::open(&k, &v, &r, version, Purpose::Record, &blob).unwrap().to_vec(), msg);
    }

    #[test]
    fn any_flipped_byte_fails(msg in proptest::collection::vec(any::<u8>(), 1..128), at in any::<prop::sample::Index>(), bit in 0u8..8) {
        let k = Key32::random();
        let (v, r) = ([1u8; 16], [2u8; 16]);
        let mut blob = crypto::seal(&k, &v, &r, 1, Purpose::Record, &msg);
        let i = at.index(blob.len());
        blob[i] ^= 1 << bit;
        prop_assert_eq!(crypto::open(&k, &v, &r, 1, Purpose::Record, &blob).unwrap_err(), CryptoError::Tampered);
    }
}

#[test]
fn context_must_match() {
    let k = Key32::random();
    let (v, r) = ([1u8; 16], [2u8; 16]);
    let blob = crypto::seal(&k, &v, &r, 5, Purpose::Record, b"value");
    assert!(
        crypto::open(&k, &v, &[3u8; 16], 5, Purpose::Record, &blob).is_err(),
        "wrong row id"
    );
    assert!(
        crypto::open(&k, &v, &r, 4, Purpose::Record, &blob).is_err(),
        "wrong version"
    );
    assert!(
        crypto::open(&k, &v, &r, 5, Purpose::Keyset, &blob).is_err(),
        "wrong purpose"
    );
    assert!(
        crypto::open(&k, &[0u8; 16], &r, 5, Purpose::Record, &blob).is_err(),
        "wrong vault"
    );
    assert!(
        crypto::open(&Key32::random(), &v, &r, 5, Purpose::Record, &blob).is_err(),
        "wrong key"
    );
    assert!(
        crypto::open(&k, &v, &r, 5, Purpose::Record, &blob[..10]).is_err(),
        "truncated"
    );
}
