//! The password generator: right length, only the chosen characters, every
//! chosen kind present, and no visible bias.

use std::collections::HashMap;

use drakos_core::crypto::TestRandom;
use drakos_core::generate::{
    DIGITS, GenerateError, LOWER, PasswordOptions, SYMBOLS, UPPER, generate, generate_with,
};

fn opts(length: usize, lower: bool, upper: bool, digits: bool, symbols: bool) -> PasswordOptions {
    PasswordOptions {
        length,
        lowercase: lower,
        uppercase: upper,
        digits,
        symbols,
    }
}

#[test]
fn defaults() {
    let d = PasswordOptions::default();
    assert_eq!(d.length, 20);
    assert!(d.lowercase && d.uppercase && d.digits && d.symbols);
    let p = generate(&d).unwrap();
    assert_eq!(p.chars().count(), 20);
    assert_ne!(*generate(&d).unwrap(), *p, "two draws from the OS differ");
}

#[test]
fn length_bounds() {
    let mut rng = TestRandom::new(1);
    for n in [8, 9, 64, 128] {
        let p = generate_with(&opts(n, true, true, true, true), &mut rng).unwrap();
        assert_eq!(p.len(), n);
    }
    for n in [0, 7, 129, 10_000] {
        assert_eq!(
            generate_with(&opts(n, true, true, true, true), &mut rng).unwrap_err(),
            GenerateError::BadLength
        );
    }
    assert_eq!(
        generate_with(&opts(20, false, false, false, false), &mut rng).unwrap_err(),
        GenerateError::NoCharacters
    );
}

#[test]
fn only_chosen_kinds_and_each_one_present() {
    let mut rng = TestRandom::new(7);
    let kinds = [LOWER, UPPER, DIGITS, SYMBOLS];
    for mask in 1u8..16 {
        let on = |i: u8| mask & (1 << i) != 0;
        let o = opts(8, on(0), on(1), on(2), on(3));
        for _ in 0..50 {
            let p = generate_with(&o, &mut rng).unwrap();
            for (i, set) in kinds.iter().enumerate() {
                let has = p.bytes().any(|b| set.as_bytes().contains(&b));
                assert_eq!(has, on(i as u8), "mask {mask:04b} set {i}");
            }
        }
    }
}

#[test]
fn symbols_avoid_quotes_and_escapes() {
    for c in ['"', '\'', '`', '\\', ' '] {
        assert!(!SYMBOLS.contains(c), "{c:?}");
    }
}

#[test]
fn characters_are_evenly_spread() {
    // 20 000 digits-only characters: each digit near 2 000.
    let mut rng = TestRandom::new(42);
    let mut counts: HashMap<char, usize> = HashMap::new();
    for _ in 0..200 {
        let p = generate_with(&opts(100, false, false, true, false), &mut rng).unwrap();
        for c in p.chars() {
            *counts.entry(c).or_default() += 1;
        }
    }
    assert_eq!(counts.len(), 10);
    for (c, n) in counts {
        assert!((1_750..=2_250).contains(&n), "{c}: {n}");
    }
}

#[test]
fn the_forced_characters_move_around() {
    // Each chosen kind is forced in once; the shuffle must not leave them at the front.
    let mut rng = TestRandom::new(3);
    let mut first_is_digit = 0;
    for _ in 0..400 {
        let p = generate_with(&opts(20, true, false, true, false), &mut rng).unwrap();
        first_is_digit += usize::from(p.as_bytes()[0].is_ascii_digit());
    }
    // Lower and digits are 26 and 10 characters: about 28% of first places are digits.
    assert!((70..=160).contains(&first_is_digit), "{first_is_digit}");
}
