//! One-time codes: RFC 4226 (HOTP) and RFC 6238 (TOTP) known answers, and the
//! setup keys and `otpauth://` links people paste.

use drakos_core::totp::{Algorithm, Totp, TotpError, base32_decode, hotp};

const SEED_SHA1: &[u8] = b"12345678901234567890";
const SEED_SHA256: &[u8] = b"12345678901234567890123456789012";
const SEED_SHA512: &[u8] = b"1234567890123456789012345678901234567890123456789012345678901234";

#[test]
fn rfc4226_appendix_d() {
    let want = [
        "755224", "287082", "359152", "969429", "338314", "254676", "287922", "162583", "399871",
        "520489",
    ];
    for (counter, code) in want.iter().enumerate() {
        assert_eq!(
            hotp(SEED_SHA1, counter as u64, 6, Algorithm::Sha1),
            *code,
            "counter {counter}"
        );
    }
}

#[test]
fn rfc6238_appendix_b() {
    // Time, then SHA1, SHA256, SHA512 (8 digits, 30 s steps).
    let table: [(u64, [&str; 3]); 6] = [
        (59, ["94287082", "46119246", "90693936"]),
        (1_111_111_109, ["07081804", "68084774", "25091201"]),
        (1_111_111_111, ["14050471", "67062674", "99943326"]),
        (1_234_567_890, ["89005924", "91819424", "93441116"]),
        (2_000_000_000, ["69279037", "90698825", "38618901"]),
        (20_000_000_000, ["65353130", "77737706", "47863826"]),
    ];
    let seeds = [
        (SEED_SHA1, Algorithm::Sha1),
        (SEED_SHA256, Algorithm::Sha256),
        (SEED_SHA512, Algorithm::Sha512),
    ];
    for (time, codes) in table {
        for ((seed, alg), code) in seeds.iter().zip(codes) {
            let t = Totp::new(seed.to_vec(), *alg, 8, 30).unwrap();
            assert_eq!(t.code_at(time), code, "{alg:?} at {time}");
        }
    }
}

#[test]
fn six_digits_are_the_low_digits() {
    let t = Totp::new(SEED_SHA1.to_vec(), Algorithm::Sha1, 6, 30).unwrap();
    assert_eq!(t.code_at(59), "287082");
    assert_eq!(t.code_at(1_111_111_109), "081804", "leading zero kept");
    assert_eq!(t.seconds_left(59), 1);
    assert_eq!(t.seconds_left(60), 30);
}

#[test]
fn base32_keys() {
    assert_eq!(
        base32_decode("JBSWY3DPEHPK3PXP").unwrap(),
        b"Hello!\xDE\xAD\xBE\xEF"
    );
    assert_eq!(
        base32_decode("jbsw y3dp-ehpk 3pxp").unwrap(),
        b"Hello!\xDE\xAD\xBE\xEF"
    );
    assert_eq!(
        base32_decode("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ").unwrap(),
        SEED_SHA1
    );
    assert_eq!(base32_decode("MZXW6===").unwrap(), b"foo");
    assert_eq!(base32_decode("MZXW6").unwrap(), b"foo");
    for bad in ["", "M", "MZXW1", "MZ=XW6", "MZXW6!", "MZXW6====="] {
        assert!(base32_decode(bad).is_none(), "{bad:?}");
    }
}

#[test]
fn a_pasted_setup_key() {
    let t = Totp::parse(" jbsw y3dp ehpk 3pxp ").unwrap();
    assert_eq!(
        (t.algorithm(), t.digits(), t.period()),
        (Algorithm::Sha1, 6, 30)
    );
    let same = Totp::new(b"Hello!\xDE\xAD\xBE\xEF".to_vec(), Algorithm::Sha1, 6, 30).unwrap();
    assert_eq!(t.code_at(1_700_000_000), same.code_at(1_700_000_000));
}

#[test]
fn an_otpauth_link() {
    let t =
        Totp::parse("otpauth://totp/GitHub:devuser?secret=JBSWY3DPEHPK3PXP&issuer=GitHub").unwrap();
    assert_eq!(
        (t.algorithm(), t.digits(), t.period()),
        (Algorithm::Sha1, 6, 30)
    );
    let t = Totp::parse(
        "otpauth://totp/Acme%3Aalex%40example.com?issuer=Acme&secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&algorithm=SHA256&digits=8&period=60",
    )
    .unwrap();
    assert_eq!(
        (t.algorithm(), t.digits(), t.period()),
        (Algorithm::Sha256, 8, 60)
    );
    // Upper-case scheme and parameter values in lower case are fine too.
    let t = Totp::parse("OTPAUTH://totp/x?secret=jbswy3dpehpk3pxp&algorithm=sha512").unwrap();
    assert_eq!(t.algorithm(), Algorithm::Sha512);
}

#[test]
fn what_is_refused() {
    let cases: [(&str, TotpError); 10] = [
        ("", TotpError::BadKey),
        ("not a key!", TotpError::BadKey),
        ("JBSWY3DP", TotpError::BadKey), // 5 bytes: too short to be a real key
        (
            "otpauth://hotp/x?secret=JBSWY3DPEHPK3PXP&counter=1",
            TotpError::Unsupported,
        ),
        ("otpauth://totp/x?issuer=Acme", TotpError::BadKey),
        (
            "otpauth://totp/x?secret=JBSWY3DPEHPK3PXP&digits=7",
            TotpError::Unsupported,
        ),
        (
            "otpauth://totp/x?secret=JBSWY3DPEHPK3PXP&period=5",
            TotpError::Unsupported,
        ),
        (
            "otpauth://totp/x?secret=JBSWY3DPEHPK3PXP&period=abc",
            TotpError::Unsupported,
        ),
        (
            "otpauth://totp/x?secret=JBSWY3DPEHPK3PXP&algorithm=MD5",
            TotpError::Unsupported,
        ),
        (
            "https://example.com/?secret=JBSWY3DPEHPK3PXP",
            TotpError::BadKey,
        ),
    ];
    for (input, want) in cases {
        assert_eq!(Totp::parse(input).unwrap_err(), want, "{input:?}");
    }
    assert!(Totp::new(SEED_SHA1.to_vec(), Algorithm::Sha1, 9, 30).is_err());
    assert!(Totp::new(SEED_SHA1.to_vec(), Algorithm::Sha1, 6, 301).is_err());
    assert!(Totp::new(vec![1; 129], Algorithm::Sha1, 6, 30).is_err());
}

#[test]
fn never_prints_the_key() {
    let t = Totp::parse("JBSWY3DPEHPK3PXP").unwrap();
    assert!(!format!("{t:?}").contains("JBSW"));
    for e in [TotpError::BadKey, TotpError::Unsupported] {
        assert!(!e.to_string().contains("JBSW"));
    }
}

#[test]
fn stored_form_round_trips() {
    let t = Totp::parse("otpauth://totp/x?secret=JBSWY3DPEHPK3PXP&digits=8&period=45").unwrap();
    let json = serde_json::to_string(&t).unwrap();
    let back: Totp = serde_json::from_str(&json).unwrap();
    assert_eq!(back.code_at(1_234_567), t.code_at(1_234_567));
    assert_eq!((back.digits(), back.period()), (8, 45));
    // A stored record with bad settings is refused rather than producing codes.
    let bad = json.replace("\"digits\":8", "\"digits\":3");
    assert!(serde_json::from_str::<Totp>(&bad).is_err());
}
