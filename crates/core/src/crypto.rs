//! Drakos's cryptography: the Secret Key, the unlock key, and sealing records.
//! Only audited or very widely used RustCrypto crates do the work.

use std::fmt;
use std::time::Duration;

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::XChaCha20Poly1305;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use hkdf::Hkdf;
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

/// Secret Key characters: base32 without 0, 1, I or O.
const ALPHABET: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
const SK_PREFIX: &str = "A3";
/// 26 characters carry the 128-bit key, 4 more carry a checksum.
const SK_KEY_CHARS: usize = 26;
const SK_CHARS: usize = 30;
const NONCE: usize = 24;
const TAG: usize = 16;

// The cipher wipes its key when dropped: fails to build if the `zeroize`
// feature on chacha20poly1305 is ever turned off.
const _: fn() = || {
    fn wipes_on_drop<T: ZeroizeOnDrop>() {}
    wipes_on_drop::<XChaCha20Poly1305>();
};
const AAD_LABEL: &[u8] = b"drakos/v1";

/// Fill `buf` from the operating system's secure random source.
pub fn fill_random(buf: &mut [u8]) {
    getrandom::fill(buf).expect("the OS random source failed");
}

/// A source of random bytes. The OS source in the app; a seeded one in the
/// file-format known-answer test.
pub trait Random: Send {
    fn fill(&mut self, buf: &mut [u8]);
}

/// The operating system's secure random source.
pub struct OsRandom;

impl Random for OsRandom {
    fn fill(&mut self, buf: &mut [u8]) {
        fill_random(buf);
    }
}

/// Deterministic bytes (SHA-256 of seed and counter). Only for known-answer tests.
#[doc(hidden)]
pub struct TestRandom {
    seed: u64,
    counter: u64,
}

impl TestRandom {
    pub fn new(seed: u64) -> Self {
        TestRandom { seed, counter: 0 }
    }
}

impl Random for TestRandom {
    fn fill(&mut self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(32) {
            let mut h = Sha256::new();
            h.update(b"drakos/test-random");
            h.update(self.seed.to_be_bytes());
            h.update(self.counter.to_be_bytes());
            self.counter += 1;
            chunk.copy_from_slice(&h.finalize()[..chunk.len()]);
        }
    }
}

fn checksum(key: &[u8; 16]) -> u32 {
    let h = Sha256::digest(key);
    (u32::from(h[0]) << 12) | (u32::from(h[1]) << 4) | (u32::from(h[2]) >> 4)
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CryptoError {
    #[error("data was changed or doesn't belong here")]
    Tampered,
}

/// Argon2 couldn't get its working memory.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum KdfError {
    #[error("not enough memory to derive the key")]
    NoMemory,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum KeyFormatError {
    #[error("that isn't a Secret Key")]
    Invalid,
}

/// The 128-bit Secret Key that, with the master password, unlocks a vault.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct SecretKey([u8; 16]);

impl fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[redacted]")
    }
}

impl SecretKey {
    pub fn generate() -> Self {
        Self::generate_with(&mut OsRandom)
    }
    pub fn generate_with(rng: &mut dyn Random) -> Self {
        let mut b = [0u8; 16];
        rng.fill(&mut b);
        SecretKey(b)
    }
    pub fn from_bytes(b: [u8; 16]) -> Self {
        SecretKey(b)
    }
    pub fn bytes(&self) -> &[u8; 16] {
        &self.0
    }
    /// `A3-XXXXXX-XXXXXX-XXXXXX-XXXXXX-XXXXXX`.
    pub fn display(&self) -> String {
        let n = u128::from_be_bytes(self.0);
        let mut chars = Vec::with_capacity(SK_CHARS);
        // 26 × 5 = 130 bits: the top two are always zero.
        for i in (0..SK_KEY_CHARS).rev() {
            chars.push(ALPHABET[((n >> (5 * i)) & 31) as usize]);
        }
        let c = checksum(&self.0);
        for i in (0..4).rev() {
            chars.push(ALPHABET[((c >> (5 * i)) & 31) as usize]);
        }
        let mut out = String::from(SK_PREFIX);
        for group in chars.chunks(6) {
            out.push('-');
            out.push_str(std::str::from_utf8(group).unwrap_or_default());
        }
        out
    }

    /// Accepts any case, spaces and dashes. Rejects other characters and a bad checksum.
    pub fn parse(s: &str) -> Result<Self, KeyFormatError> {
        // One buffer, uppercased in place, so no unwiped copy of the key is left behind.
        let mut clean: Zeroizing<String> = Zeroizing::new(String::with_capacity(s.len()));
        clean.extend(s.chars().filter(|c| !c.is_whitespace() && *c != '-'));
        clean.make_ascii_uppercase();
        let body = clean
            .strip_prefix(SK_PREFIX)
            .ok_or(KeyFormatError::Invalid)?;
        if body.len() != SK_CHARS {
            return Err(KeyFormatError::Invalid);
        }
        let mut vals = [0u8; SK_CHARS];
        for (v, b) in vals.iter_mut().zip(body.bytes()) {
            *v = ALPHABET
                .iter()
                .position(|a| *a == b)
                .ok_or(KeyFormatError::Invalid)? as u8;
        }
        let mut n: u128 = 0;
        for (i, v) in vals[..SK_KEY_CHARS].iter().enumerate() {
            if i == 0 && *v > 7 {
                return Err(KeyFormatError::Invalid); // more than 128 bits
            }
            n = (n << 5) | u128::from(*v);
        }
        let c = vals[SK_KEY_CHARS..]
            .iter()
            .fold(0u32, |c, v| (c << 5) | u32::from(*v));
        let key = SecretKey(n.to_be_bytes());
        if checksum(&key.0) != c {
            return Err(KeyFormatError::Invalid);
        }
        Ok(key)
    }
}

/// A 256-bit symmetric key, wiped when dropped.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct Key32([u8; 32]);

impl fmt::Debug for Key32 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[redacted]")
    }
}

impl Key32 {
    pub fn random() -> Self {
        Self::random_with(&mut OsRandom)
    }
    pub fn random_with(rng: &mut dyn Random) -> Self {
        let mut b = [0u8; 32];
        rng.fill(&mut b);
        Key32(b)
    }
    pub fn from_bytes(b: [u8; 32]) -> Self {
        Key32(b)
    }
    pub fn expose(&self) -> &[u8; 32] {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KdfParams {
    pub m_kib: u32,
    pub t: u32,
    pub p: u32,
}

impl KdfParams {
    /// The weakest settings Drakos accepts (above OWASP's minimum).
    pub const FLOOR: KdfParams = KdfParams {
        m_kib: 65536,
        t: 3,
        p: 1,
    };
    pub const START: KdfParams = KdfParams {
        m_kib: 262_144,
        t: 3,
        p: 4,
    };

    /// The header's KDF settings are plaintext: bound them both ways, so a
    /// tampered file can't make unlock run for hours or allocate gigabytes.
    pub const MAX_M_KIB: u32 = 1024 * 1024;
    pub const MAX_T: u32 = 10;

    pub fn is_allowed(&self) -> bool {
        (Self::FLOOR.m_kib..=Self::MAX_M_KIB).contains(&self.m_kib)
            && (Self::FLOOR.t..=Self::MAX_T).contains(&self.t)
            && (1..=16).contains(&self.p)
    }
}

/// The inputs are fixed-size and the settings bounded, so the one way this can
/// fail is Argon2 not getting its working memory.
fn argon2id(
    password: &[u8],
    salt: &[u8; 16],
    kdf: KdfParams,
) -> Result<Zeroizing<[u8; 32]>, KdfError> {
    let params = Params::new(kdf.m_kib, kdf.t, kdf.p, Some(32)).map_err(|_| KdfError::NoMemory)?;
    let mut out = Zeroizing::new([0u8; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(password, salt, out.as_mut())
        .map_err(|_| KdfError::NoMemory)?;
    Ok(out)
}

fn hkdf32(salt: &[u8], ikm: &[u8], info: &[u8]) -> Zeroizing<[u8; 32]> {
    let mut out = Zeroizing::new([0u8; 32]);
    Hkdf::<Sha256>::new(Some(salt), ikm)
        .expand(info, out.as_mut())
        .expect("32 bytes is a valid HKDF length");
    out
}

/// `HKDF(Argon2id(password) ‖ HKDF(secret key))`: both halves are needed.
/// The password is NFC-normalised, so the same text typed on any system matches.
pub fn derive_unlock_key(
    password: &str,
    sk: &SecretKey,
    salt: &[u8; 16],
    vault_id: &[u8; 16],
    kdf: KdfParams,
) -> Result<Key32, KdfError> {
    let nfc: Zeroizing<String> = Zeroizing::new(password.nfc().collect());
    let k_pw = argon2id(nfc.as_bytes(), salt, kdf)?;
    let k_sk = hkdf32(vault_id, &sk.0, b"drakos/secret-key/v1");
    let mut ikm = Zeroizing::new([0u8; 64]);
    ikm[..32].copy_from_slice(k_pw.as_ref());
    ikm[32..].copy_from_slice(k_sk.as_ref());
    Ok(Key32(*hkdf32(vault_id, ikm.as_ref(), b"drakos/unlock/v1")))
}

/// Start at 256 MiB and halve memory until one derivation fits the budget,
/// never going below the floor. Memory the system can't give also halves it;
/// only the floor failing is an error.
pub fn tune_kdf(budget: Duration) -> Result<KdfParams, KdfError> {
    tune_kdf_with(budget, |kdf| {
        let started = std::time::Instant::now();
        argon2id(b"drakos tuning", &[0u8; 16], kdf)?;
        Ok(started.elapsed())
    })
}

/// `tune_kdf` with the derivation passed in, so the halving can be tested.
#[doc(hidden)]
pub fn tune_kdf_with(
    budget: Duration,
    mut run: impl FnMut(KdfParams) -> Result<Duration, KdfError>,
) -> Result<KdfParams, KdfError> {
    let mut kdf = KdfParams::START;
    loop {
        let at_floor = kdf.m_kib / 2 < KdfParams::FLOOR.m_kib;
        match run(kdf) {
            Ok(took) if took <= budget || at_floor => return Ok(kdf),
            Err(e) if at_floor => return Err(e),
            _ => kdf.m_kib /= 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Keyset = 0,
    VaultKeys = 1,
    Record = 2,
    /// The list of rows and their versions, so a replayed or deleted row is caught.
    Manifest = 3,
    /// An agent's submission in the inbox: who, where, which names. Never the value.
    InboxEntry = 4,
    /// The value inside an inbox entry, opened only when the user approves.
    InboxValue = 5,
}

fn aad(vault_id: &[u8; 16], row_id: &[u8; 16], version: u64, purpose: Purpose) -> Vec<u8> {
    let mut a = Vec::with_capacity(AAD_LABEL.len() + 16 + 16 + 8 + 1);
    a.extend_from_slice(AAD_LABEL);
    a.extend_from_slice(vault_id);
    a.extend_from_slice(row_id);
    a.extend_from_slice(&version.to_be_bytes());
    a.push(purpose as u8);
    a
}

/// XChaCha20-Poly1305 with a random nonce, bound to where the blob lives.
/// Returns `nonce ‖ ciphertext ‖ tag`.
pub fn seal(
    key: &Key32,
    vault_id: &[u8; 16],
    row_id: &[u8; 16],
    version: u64,
    purpose: Purpose,
    plaintext: &[u8],
) -> Vec<u8> {
    seal_with(
        &mut OsRandom,
        key,
        vault_id,
        row_id,
        version,
        purpose,
        plaintext,
    )
}

/// `seal` with the nonce drawn from `rng`.
pub fn seal_with(
    rng: &mut dyn Random,
    key: &Key32,
    vault_id: &[u8; 16],
    row_id: &[u8; 16],
    version: u64,
    purpose: Purpose,
    plaintext: &[u8],
) -> Vec<u8> {
    let mut n = [0u8; NONCE];
    rng.fill(&mut n);
    seal_with_nonce(key, vault_id, row_id, version, purpose, plaintext, n)
}

/// `seal` with a caller-chosen nonce: only for known-answer tests of the file format.
#[doc(hidden)]
pub fn seal_with_nonce(
    key: &Key32,
    vault_id: &[u8; 16],
    row_id: &[u8; 16],
    version: u64,
    purpose: Purpose,
    plaintext: &[u8],
    nonce: [u8; NONCE],
) -> Vec<u8> {
    let cipher = XChaCha20Poly1305::new_from_slice(&key.0).expect("32-byte key");
    let ct = cipher
        .encrypt(
            (&nonce).into(),
            Payload {
                msg: plaintext,
                aad: &aad(vault_id, row_id, version, purpose),
            },
        )
        .expect("encryption of an in-memory buffer can't fail");
    let mut out = Vec::with_capacity(NONCE + ct.len());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    out
}

pub fn open(
    key: &Key32,
    vault_id: &[u8; 16],
    row_id: &[u8; 16],
    version: u64,
    purpose: Purpose,
    blob: &[u8],
) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    if blob.len() < NONCE + TAG {
        return Err(CryptoError::Tampered);
    }
    let (nonce, ct) = blob.split_at(NONCE);
    let nonce: &[u8; NONCE] = nonce.try_into().map_err(|_| CryptoError::Tampered)?;
    let cipher = XChaCha20Poly1305::new_from_slice(&key.0).expect("32-byte key");
    cipher
        .decrypt(
            nonce.into(),
            Payload {
                msg: ct,
                aad: &aad(vault_id, row_id, version, purpose),
            },
        )
        .map(Zeroizing::new)
        .map_err(|_| CryptoError::Tampered)
}

// ---- The inbox's sealed box ------------------------------------------------
//
// Anyone holding the vault's public inbox key can seal; only the unlocked
// vault (its inbox secret key) can open. An ephemeral X25519 key per seal,
// HKDF-SHA256 over the shared secret, then the usual XChaCha20-Poly1305 seal
// bound to the vault, the entry and the purpose.
// Blob: `ephemeral public key ‖ nonce ‖ ciphertext ‖ tag`.

const BOX_LABEL: &[u8] = b"drakos/inbox/v1";
const PK: usize = 32;

/// The X25519 public key for a secret key.
pub fn public_key(sk: &Key32) -> [u8; 32] {
    x25519_dalek::PublicKey::from(&x25519_dalek::StaticSecret::from(sk.0)).to_bytes()
}

fn box_key(
    shared: &x25519_dalek::SharedSecret,
    vault_id: &[u8; 16],
    eph_pk: &[u8; 32],
    recipient: &[u8; 32],
) -> Result<Key32, CryptoError> {
    // A low-order point gives a shared secret everyone knows.
    if !shared.was_contributory() {
        return Err(CryptoError::Tampered);
    }
    let mut info = Vec::with_capacity(BOX_LABEL.len() + 2 * PK);
    info.extend_from_slice(BOX_LABEL);
    info.extend_from_slice(eph_pk);
    info.extend_from_slice(recipient);
    Ok(Key32(*hkdf32(vault_id, shared.as_bytes(), &info)))
}

/// Seal `plaintext` to the inbox public key `pk`.
pub fn seal_to(
    pk: &[u8; 32],
    vault_id: &[u8; 16],
    entry_id: &[u8; 16],
    purpose: Purpose,
    plaintext: &[u8],
) -> Result<Vec<u8>, CryptoError> {
    seal_to_with(&mut OsRandom, pk, vault_id, entry_id, purpose, plaintext)
}

/// `seal_to` with the ephemeral key and nonce drawn from `rng`.
pub fn seal_to_with(
    rng: &mut dyn Random,
    pk: &[u8; 32],
    vault_id: &[u8; 16],
    entry_id: &[u8; 16],
    purpose: Purpose,
    plaintext: &[u8],
) -> Result<Vec<u8>, CryptoError> {
    let eph = Key32::random_with(rng);
    let eph_pk = public_key(&eph);
    let shared =
        x25519_dalek::StaticSecret::from(eph.0).diffie_hellman(&x25519_dalek::PublicKey::from(*pk));
    let key = box_key(&shared, vault_id, &eph_pk, pk)?;
    let mut out = Vec::with_capacity(PK + NONCE + plaintext.len() + TAG);
    out.extend_from_slice(&eph_pk);
    out.extend(seal_with(
        rng, &key, vault_id, entry_id, 0, purpose, plaintext,
    ));
    Ok(out)
}

/// Open a blob sealed to the public key of `sk`.
pub fn open_from(
    sk: &Key32,
    vault_id: &[u8; 16],
    entry_id: &[u8; 16],
    purpose: Purpose,
    blob: &[u8],
) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    if blob.len() < PK + NONCE + TAG {
        return Err(CryptoError::Tampered);
    }
    let (eph_pk, rest) = blob.split_at(PK);
    let eph_pk: [u8; 32] = eph_pk.try_into().map_err(|_| CryptoError::Tampered)?;
    let shared = x25519_dalek::StaticSecret::from(sk.0)
        .diffie_hellman(&x25519_dalek::PublicKey::from(eph_pk));
    let key = box_key(&shared, vault_id, &eph_pk, &public_key(sk))?;
    open(&key, vault_id, entry_id, 0, purpose, rest)
}

pub fn random_id() -> [u8; 16] {
    random_id_with(&mut OsRandom)
}

pub fn random_id_with(rng: &mut dyn Random) -> [u8; 16] {
    let mut b = [0u8; 16];
    rng.fill(&mut b);
    b
}
