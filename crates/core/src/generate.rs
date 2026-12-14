//! The password generator. Draws from the OS random source, without modulo
//! bias, and puts at least one of every chosen kind of character in.

use serde::Deserialize;
use zeroize::Zeroizing;

use crate::crypto::{OsRandom, Random};

pub const LOWER: &str = "abcdefghijklmnopqrstuvwxyz";
pub const UPPER: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
pub const DIGITS: &str = "0123456789";
/// No quotes, backslash, backtick or space: they break shells and some forms.
pub const SYMBOLS: &str = "!#$%&()*+,-./:;<=>?@[]^_{|}~";
pub const LENGTHS: std::ops::RangeInclusive<usize> = 8..=128;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GenerateError {
    #[error("Use 8–128 characters")]
    BadLength,
    #[error("Pick at least one kind of character")]
    NoCharacters,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PasswordOptions {
    pub length: usize,
    pub lowercase: bool,
    pub uppercase: bool,
    pub digits: bool,
    pub symbols: bool,
}

impl Default for PasswordOptions {
    fn default() -> Self {
        PasswordOptions {
            length: 20,
            lowercase: true,
            uppercase: true,
            digits: true,
            symbols: true,
        }
    }
}

/// A uniform number below `n` (n > 0), by rejection sampling.
fn below(rng: &mut dyn Random, n: u32) -> u32 {
    let zone = u32::MAX - (u32::MAX % n);
    loop {
        let mut b = [0u8; 4];
        rng.fill(&mut b);
        let v = u32::from_le_bytes(b);
        if v < zone {
            return v % n;
        }
    }
}

fn pick(rng: &mut dyn Random, set: &[u8]) -> u8 {
    set[below(rng, set.len() as u32) as usize]
}

/// A new password from the OS random source.
pub fn generate(o: &PasswordOptions) -> Result<Zeroizing<String>, GenerateError> {
    generate_with(o, &mut OsRandom)
}

pub fn generate_with(
    o: &PasswordOptions,
    rng: &mut dyn Random,
) -> Result<Zeroizing<String>, GenerateError> {
    if !LENGTHS.contains(&o.length) {
        return Err(GenerateError::BadLength);
    }
    let sets: Vec<&[u8]> = [
        (o.lowercase, LOWER),
        (o.uppercase, UPPER),
        (o.digits, DIGITS),
        (o.symbols, SYMBOLS),
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .map(|(_, s)| s.as_bytes())
    .collect();
    if sets.is_empty() {
        return Err(GenerateError::NoCharacters);
    }
    let all: Vec<u8> = sets.concat();
    let mut out = Zeroizing::new(Vec::with_capacity(o.length));
    // One of each chosen kind, the rest from all of them, then shuffle.
    for set in &sets {
        out.push(pick(rng, set));
    }
    while out.len() < o.length {
        out.push(pick(rng, &all));
    }
    // Fisher–Yates.
    for i in (1..out.len()).rev() {
        let j = below(rng, (i + 1) as u32) as usize;
        out.swap(i, j);
    }
    let s = String::from_utf8(out.to_vec()).expect("ASCII only");
    Ok(Zeroizing::new(s))
}
