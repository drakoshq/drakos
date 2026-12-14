//! One-time codes: HOTP (RFC 4226) and TOTP (RFC 6238), and reading the setup
//! keys and `otpauth://` links that sites hand out.
//!
//! The key is zeroised on drop and never printed; it leaves this module only in
//! the sealed vault record.

use std::fmt;

use hmac::{EagerHash, Hmac, KeyInit, Mac};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};
use zeroize::{Zeroize, Zeroizing};

/// Shortest key accepted, in bytes (80 bits: what most sites hand out).
const MIN_KEY: usize = 10;
const MAX_KEY: usize = 128;
pub const PERIODS: std::ops::RangeInclusive<u32> = 15..=300;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Algorithm {
    Sha1,
    Sha256,
    Sha512,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TotpError {
    #[error("Use the setup key or an otpauth:// link")]
    BadKey,
    #[error("This kind of one-time code isn't supported")]
    Unsupported,
}

/// HOTP: the `digits`-long code for `counter`.
pub fn hotp(key: &[u8], counter: u64, digits: u8, alg: Algorithm) -> String {
    let msg = counter.to_be_bytes();
    let mac: Zeroizing<Vec<u8>> = Zeroizing::new(match alg {
        Algorithm::Sha1 => mac::<sha1::Sha1>(key, &msg),
        Algorithm::Sha256 => mac::<sha2::Sha256>(key, &msg),
        Algorithm::Sha512 => mac::<sha2::Sha512>(key, &msg),
    });
    // Dynamic truncation (RFC 4226 §5.3).
    let off = usize::from(mac[mac.len() - 1] & 0x0f);
    let bin = (u32::from(mac[off] & 0x7f) << 24)
        | (u32::from(mac[off + 1]) << 16)
        | (u32::from(mac[off + 2]) << 8)
        | u32::from(mac[off + 3]);
    let code = u64::from(bin) % 10u64.pow(u32::from(digits));
    format!("{code:0width$}", width = usize::from(digits))
}

fn mac<D: EagerHash>(key: &[u8], msg: &[u8]) -> Vec<u8> {
    // HMAC takes a key of any length.
    let mut m = <Hmac<D> as KeyInit>::new_from_slice(key).expect("HMAC takes any key length");
    m.update(msg);
    m.finalize().into_bytes().to_vec()
}

/// RFC 4648 base32 (A–Z, 2–7). Case, spaces and dashes are ignored; padding is
/// optional but must be right when present.
pub fn base32_decode(s: &str) -> Option<Vec<u8>> {
    let clean: Zeroizing<Vec<u8>> = Zeroizing::new(
        s.bytes()
            .filter(|b| !matches!(b, b' ' | b'-' | b'\t'))
            .map(|b| b.to_ascii_uppercase())
            .collect(),
    );
    let body_len = clean.iter().position(|&b| b == b'=').unwrap_or(clean.len());
    let (body, pad) = clean.split_at(body_len);
    if body.is_empty() || !matches!(body.len() % 8, 0 | 2 | 4 | 5 | 7) {
        return None;
    }
    if !pad.is_empty() && (pad.iter().any(|&b| b != b'=') || !clean.len().is_multiple_of(8)) {
        return None;
    }
    let mut out = Vec::with_capacity(body.len() * 5 / 8);
    let (mut acc, mut bits) = (0u32, 0u32);
    for &c in body {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'2'..=b'7' => c - b'2' + 26,
            _ => return None,
        };
        acc = (acc << 5) | u32::from(v);
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    acc.zeroize();
    Some(out)
}

fn base32_encode(b: &[u8]) -> String {
    const ABC: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut out = String::with_capacity(b.len().div_ceil(5) * 8);
    let (mut acc, mut bits) = (0u32, 0u32);
    for &byte in b {
        acc = (acc << 8) | u32::from(byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(char::from(ABC[((acc >> bits) & 31) as usize]));
        }
        acc &= (1 << bits) - 1;
    }
    if bits > 0 {
        out.push(char::from(ABC[((acc << (5 - bits)) & 31) as usize]));
    }
    acc.zeroize();
    out
}

/// A login's one-time-code generator.
#[derive(Clone)]
pub struct Totp {
    key: Zeroizing<Vec<u8>>,
    algorithm: Algorithm,
    digits: u8,
    period: u32,
}

impl fmt::Debug for Totp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[redacted]")
    }
}

impl Totp {
    pub fn new(
        key: Vec<u8>,
        algorithm: Algorithm,
        digits: u8,
        period: u32,
    ) -> Result<Totp, TotpError> {
        let key = Zeroizing::new(key);
        if !(MIN_KEY..=MAX_KEY).contains(&key.len()) {
            return Err(TotpError::BadKey);
        }
        if !matches!(digits, 6 | 8) || !PERIODS.contains(&period) {
            return Err(TotpError::Unsupported);
        }
        Ok(Totp {
            key,
            algorithm,
            digits,
            period,
        })
    }

    /// A base32 setup key (SHA1, 6 digits, 30 s) or an `otpauth://totp/` link.
    pub fn parse(input: &str) -> Result<Totp, TotpError> {
        let input = input.trim();
        let lower = input.get(..10).map(str::to_ascii_lowercase);
        if lower.as_deref() == Some("otpauth://") {
            return Self::parse_link(&input[10..]);
        }
        if input.contains("://") {
            return Err(TotpError::BadKey);
        }
        let key = base32_decode(input).ok_or(TotpError::BadKey)?;
        Totp::new(key, Algorithm::Sha1, 6, 30)
    }

    fn parse_link(rest: &str) -> Result<Totp, TotpError> {
        let (kind, rest) = rest.split_once('/').ok_or(TotpError::BadKey)?;
        if !kind.eq_ignore_ascii_case("totp") {
            return Err(TotpError::Unsupported);
        }
        let query = rest.split_once('?').map_or("", |(_, q)| q);
        let query = query.split('#').next().unwrap_or("");
        let (mut key, mut alg, mut digits, mut period) = (None, Algorithm::Sha1, 6u8, 30u32);
        for pair in query.split('&') {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            let v = Zeroizing::new(percent_decode(v).ok_or(TotpError::BadKey)?);
            match k.to_ascii_lowercase().as_str() {
                // Wiped on every way out, including an error further on.
                "secret" => key = Some(Zeroizing::new(base32_decode(&v).ok_or(TotpError::BadKey)?)),
                "algorithm" => {
                    alg = match v.to_ascii_uppercase().as_str() {
                        "SHA1" => Algorithm::Sha1,
                        "SHA256" => Algorithm::Sha256,
                        "SHA512" => Algorithm::Sha512,
                        _ => return Err(TotpError::Unsupported),
                    }
                }
                "digits" => digits = v.parse().map_err(|_| TotpError::Unsupported)?,
                "period" => period = v.parse().map_err(|_| TotpError::Unsupported)?,
                _ => {}
            }
        }
        let mut key = key.ok_or(TotpError::BadKey)?;
        Totp::new(std::mem::take(&mut *key), alg, digits, period)
    }

    pub fn algorithm(&self) -> Algorithm {
        self.algorithm
    }

    pub fn digits(&self) -> u8 {
        self.digits
    }

    pub fn period(&self) -> u32 {
        self.period
    }

    /// The code at `unix_secs`.
    pub fn code_at(&self, unix_secs: u64) -> String {
        hotp(
            &self.key,
            unix_secs / u64::from(self.period),
            self.digits,
            self.algorithm,
        )
    }

    /// Seconds until the code at `unix_secs` changes (1..=period).
    pub fn seconds_left(&self, unix_secs: u64) -> u32 {
        let p = u64::from(self.period);
        (p - unix_secs % p) as u32
    }
}

fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' => {
                let hex = s.get(i + 1..i + 3)?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// The sealed record's form: the key in base32.
#[derive(Serialize, Deserialize)]
struct Stored {
    key: String,
    algorithm: Algorithm,
    digits: u8,
    period: u32,
}

impl Drop for Stored {
    fn drop(&mut self) {
        self.key.zeroize();
    }
}

impl Serialize for Totp {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        Stored {
            key: base32_encode(&self.key),
            algorithm: self.algorithm,
            digits: self.digits,
            period: self.period,
        }
        .serialize(s)
    }
}

impl<'de> Deserialize<'de> for Totp {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let st = Stored::deserialize(d)?;
        let key = base32_decode(&st.key).ok_or_else(|| D::Error::custom("bad one-time key"))?;
        Totp::new(key, st.algorithm, st.digits, st.period)
            .map_err(|_| D::Error::custom("bad one-time settings"))
    }
}
