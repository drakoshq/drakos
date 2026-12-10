//! `.env` parsing for the Add dialog. Messages are a few words and never
//! contain a value.

use zeroize::Zeroizing;

pub const MAX_LINES: usize = 1000;
pub const MAX_VALUE: usize = 64 * 1024;
pub const MAX_NAME: usize = 128;

pub struct Entry {
    pub line: usize,
    pub name: String,
    pub value: Zeroizing<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LineError {
    pub line: usize,
    pub message: String,
}

pub struct Parsed {
    pub entries: Vec<Entry>,
    pub errors: Vec<LineError>,
}

/// `^[A-Z][A-Z0-9_]*$`, at most 128 characters.
pub fn valid_name(name: &str) -> bool {
    let mut chars = name.bytes();
    name.len() <= MAX_NAME
        && chars.next().is_some_and(|c| c.is_ascii_uppercase())
        && chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
}

enum Value {
    Ok(Zeroizing<String>),
    Unclosed,
}

/// The value after `=`: quoted values are unquoted (`\n`, `\"`, `\\` escapes in
/// double quotes), and an unquoted value loses a trailing ` # comment`.
fn value(raw: &str) -> Value {
    let raw = raw.trim_start();
    if let Some(rest) = raw.strip_prefix('"') {
        let mut out = Zeroizing::new(String::with_capacity(rest.len()));
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => return Value::Ok(out),
                '\\' => match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some(other) => out.push(other),
                    None => return Value::Unclosed,
                },
                c => out.push(c),
            }
        }
        return Value::Unclosed;
    }
    if let Some(rest) = raw.strip_prefix('\'') {
        return match rest.find('\'') {
            Some(end) => Value::Ok(Zeroizing::new(rest[..end].to_string())),
            None => Value::Unclosed,
        };
    }
    let cut = raw
        .char_indices()
        .find(|&(i, c)| c == '#' && raw[..i].ends_with(char::is_whitespace))
        .map_or(raw.len(), |(i, _)| i);
    Value::Ok(Zeroizing::new(raw[..cut].trim_end().to_string()))
}

/// The fake backend's rules, plus quotes and inline comments.
pub fn parse(text: &str) -> Parsed {
    let mut out = Parsed {
        entries: Vec::new(),
        errors: Vec::new(),
    };
    if text.lines().count() > MAX_LINES {
        out.errors.push(LineError {
            line: MAX_LINES + 1,
            message: "Paste up to 1,000 lines".into(),
        });
        return out;
    }
    let mut seen = std::collections::HashSet::new();
    for (i, raw) in text.lines().enumerate() {
        let line = i + 1;
        let err = |message: String| LineError { line, message };
        let s = raw.trim();
        let s = s
            .strip_prefix("export")
            .filter(|r| r.starts_with(char::is_whitespace))
            .map_or(s, str::trim_start);
        if s.is_empty() || s.starts_with('#') {
            continue;
        }
        let (name, rest) = match s.find('=') {
            Some(eq) => (s[..eq].trim(), Some(&s[eq + 1..])),
            None => (s, None),
        };
        if !valid_name(name) {
            let message = if name.len() > MAX_NAME
                && name.is_char_boundary(MAX_NAME)
                && valid_name(&name[..MAX_NAME])
            {
                format!("Line {line}: name too long")
            } else {
                format!("Line {line}: use A–Z, 0–9 and _")
            };
            out.errors.push(err(message));
            continue;
        }
        let Some(rest) = rest.filter(|r| !r.trim().is_empty()) else {
            out.errors.push(err(format!("Line {line} has no value")));
            continue;
        };
        let value = match value(rest) {
            Value::Ok(v) => v,
            Value::Unclosed => {
                out.errors
                    .push(err(format!("Line {line}: missing closing quote")));
                continue;
            }
        };
        if value.is_empty() {
            out.errors.push(err(format!("Line {line} has no value")));
            continue;
        }
        if value.len() > MAX_VALUE {
            out.errors.push(err(format!("Line {line}: value too long")));
            continue;
        }
        if !seen.insert(name.to_string()) {
            out.errors.push(err(format!("Line {line} repeats {name}")));
            continue;
        }
        out.entries.push(Entry {
            line,
            name: name.to_string(),
            value,
        });
    }
    out
}
