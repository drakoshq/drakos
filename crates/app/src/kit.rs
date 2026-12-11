//! The Emergency Kit: a one-page PDF (A4, Helvetica and Courier, text only),
//! written here so no PDF library ever sees the Secret Key.

use std::fmt::Write as _;

use zeroize::Zeroizing;

const STEPS: [&str; 3] = [
    "1. Write your master password on the line above, or keep it only in your head.",
    "2. Keep this page somewhere safe, like a locked drawer. Don't store it online.",
    "3. On a new device, open Drakos and enter this Secret Key and your master password.",
];

/// A PDF string in WinAnsi: Latin-1 characters as octal escapes, others as `?`.
#[cfg(test)]
fn pdf_string(s: &str) -> String {
    let mut out = String::new();
    push_pdf_string(&mut out, s);
    out
}

/// Append `s` as a PDF string straight into `out`, so the Secret Key is never
/// copied into a buffer that isn't wiped.
fn push_pdf_string(out: &mut String, s: &str) {
    out.push('(');
    for c in s.chars() {
        match c {
            '(' | ')' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            ' '..='~' => out.push(c),
            '\u{a0}'..='\u{ff}' => {
                let _ = write!(out, "\\{:03o}", c as u32);
            }
            _ => out.push('?'),
        }
    }
    out.push(')');
}

/// `2026-12-10T15:12:00Z` → `10 December 2026`.
fn long_date(iso: &str) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let part = |r: std::ops::Range<usize>| iso.get(r).and_then(|s| s.parse::<usize>().ok());
    match (part(0..4), part(5..7), part(8..10)) {
        (Some(y), Some(m @ 1..=12), Some(d)) => format!("{d} {} {y}", MONTHS[m - 1]),
        _ => iso.to_string(),
    }
}

pub fn pdf(vault_name: &str, created_at: &str, secret_key: &str) -> Zeroizing<Vec<u8>> {
    // Sized up front so it never reallocates and leaves an unwiped copy behind.
    let mut content = Zeroizing::new(String::with_capacity(16 * 1024));
    let mut text = |font: &str, size: u32, y: u32, s: &str| {
        let _ = write!(content, "BT /{font} {size} Tf 64 {y} Td ");
        push_pdf_string(&mut content, s);
        content.push_str(
            " Tj ET
",
        );
    };
    text("F1", 24, 760, "Drakos Emergency Kit");
    text(
        "F1",
        11,
        736,
        "Everything you need to open your vault if this device is lost.",
    );
    text("F1", 9, 690, "VAULT");
    text("F1", 14, 672, vault_name);
    text("F1", 9, 636, "CREATED");
    text("F1", 14, 618, &long_date(created_at));
    text("F1", 9, 582, "SECRET KEY");
    text("F2", 16, 560, secret_key);
    text("F1", 9, 524, "MASTER PASSWORD");
    for (i, step) in STEPS.iter().enumerate() {
        text("F1", 11, 440 - 20 * u32::try_from(i).unwrap_or(0), step);
    }
    // The blank line for the master password.
    let _ = writeln!(content, "0.5 w 64 490 m 531 490 l S");

    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] \
         /Resources << /Font << /F1 4 0 R /F2 5 0 R >> >> /Contents 6 0 R >>"
            .to_string(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_string(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>"
            .to_string(),
    ];
    // Room for the content and the fixed objects: no reallocation, no stray copy.
    let mut out = Zeroizing::new(Vec::with_capacity(content.len() + 4096));
    out.extend_from_slice(b"%PDF-1.4\n");
    let mut offsets = Vec::with_capacity(6);
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    offsets.push(out.len());
    out.extend_from_slice(format!("6 0 obj\n<< /Length {} >>\nstream\n", content.len()).as_bytes());
    out.extend_from_slice(content.as_bytes());
    out.extend_from_slice(b"\nendstream\nendobj\n");
    let xref = out.len();
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1);
    for o in &offsets {
        let _ = writeln!(table, "{o:010} 00000 n ");
    }
    let _ = write!(
        table,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        offsets.len() + 1
    );
    out.extend_from_slice(table.as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "A3-ABCDEF-GHJKLM-NPQRST-UVWXYZ-234567";

    fn find(hay: &[u8], needle: &str) -> Option<usize> {
        hay.windows(needle.len())
            .position(|w| w == needle.as_bytes())
    }

    #[test]
    fn kit_pdf_contains_key_and_name() {
        let pdf = pdf("Work (main)", "2026-12-10T15:12:00Z", KEY);
        assert!(pdf.starts_with(b"%PDF-1.4\n"));
        assert!(pdf.ends_with(b"%%EOF\n"));
        assert!(find(&pdf, &format!("({KEY}) Tj")).is_some());
        assert!(
            find(&pdf, r"(Work \(main\)) Tj").is_some(),
            "parentheses escaped"
        );
        assert!(find(&pdf, "(10 December 2026) Tj").is_some());
        assert!(find(&pdf, "Master password").is_none() && find(&pdf, "MASTER PASSWORD").is_some());
        // `DRAKOS_KIT_OUT=<file>` saves the sample, to look at it in a PDF viewer.
        if let Some(out) = std::env::var_os("DRAKOS_KIT_OUT") {
            std::fs::write(out, &*pdf).unwrap();
        }
    }

    #[test]
    fn xref_offsets_point_at_objects() {
        let pdf = pdf("Personal", "2026-12-10T15:12:00Z", KEY);
        let text = String::from_utf8_lossy(&pdf);
        let start: usize = text
            .rsplit("startxref\n")
            .next()
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert!(text[start..].starts_with("xref\n0 7\n"));
        for (i, line) in text[start..].lines().skip(3).take(6).enumerate() {
            let off: usize = line[..10].parse().unwrap();
            assert!(
                text[off..].starts_with(&format!("{} 0 obj", i + 1)),
                "object {}",
                i + 1
            );
        }
        let len_at = find(&pdf, "/Length ").unwrap() + 8;
        let len: usize = text[len_at..]
            .split_whitespace()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        let body = find(&pdf, "stream\n").unwrap() + 7;
        assert_eq!(&text[body + len..body + len + 10], "\nendstream");
    }

    #[test]
    fn non_latin_names_degrade_safely() {
        assert_eq!(pdf_string("Café ✓"), "(Caf\\351 ?)");
        assert_eq!(long_date("garbage"), "garbage");
    }
}
