//! What an agent may send over MCP, checked the same way in `drakos mcp` and
//! in the app. Every error is a fixed sentence: nothing an agent sent (which
//! may be a value put in the wrong field) is ever quoted back.

use crate::vault::{Actor, Env};

/// The largest value an agent may hand over. API keys are small, and the
/// whole IPC frame is 64 KiB.
pub const MAX_VALUE: usize = 16 * 1024;
/// The longest note the approval screen shows.
pub const MAX_NOTE: usize = 500;
/// Most names one `request_secret` may ask for.
pub const MAX_REQUEST_NAMES: usize = 10;
pub const MAX_COMMAND: usize = 4096;
const MAX_NAME: usize = 128;
const MAX_PROJECT_PART: usize = 64;
const MAX_HOST: usize = 253;
const MAX_AGENT_NAME: usize = 40;
/// A request nobody answered in this long expires.
pub const EXPIRY_SECS: u64 = 10 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InputError {
    #[error("Names use A-Z, 0-9 and _, and start with a letter")]
    BadName,
    #[error("Use development, staging or production")]
    BadEnv,
    #[error("Use a project like acme or acme/api")]
    BadProject,
    #[error("Values are 1 byte to 16 KB of text")]
    BadValue,
    #[error("Use a site like stripe.com")]
    BadSite,
    #[error("Notes are at most 500 characters")]
    BadNote,
    #[error("Ask for 1 to 10 names, each once")]
    BadNames,
    #[error("Commands are 1 byte to 4 KB")]
    BadCommand,
    #[error("Unknown task")]
    BadTask,
}

/// An environment-variable name: `^[A-Z][A-Z0-9_]*$`.
pub fn name(s: &str) -> Result<String, InputError> {
    let s = s.trim();
    let mut b = s.bytes();
    let ok = s.len() <= MAX_NAME
        && b.next().is_some_and(|c| c.is_ascii_uppercase())
        && b.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_');
    if ok {
        Ok(s.to_string())
    } else {
        Err(InputError::BadName)
    }
}

pub fn env(s: &str) -> Result<Env, InputError> {
    match s.trim().to_ascii_lowercase().as_str() {
        "development" => Ok(Env::Development),
        "staging" => Ok(Env::Staging),
        "production" => Ok(Env::Production),
        _ => Err(InputError::BadEnv),
    }
}

/// `acme` or `acme/api`. Whether it exists is the vault's question.
pub fn project(s: &str) -> Result<Vec<String>, InputError> {
    let parts: Vec<String> = s.split('/').map(|p| p.trim().to_string()).collect();
    let ok = (1..=2).contains(&parts.len())
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().count() <= MAX_PROJECT_PART);
    if ok {
        Ok(parts)
    } else {
        Err(InputError::BadProject)
    }
}

/// 1 byte to 16 KB, with no control characters except tab and line breaks.
/// (JSON writes a control character as six bytes; without them a value at
/// most doubles, so any value allowed fits in one IPC frame.)
pub fn value(s: &str) -> Result<(), InputError> {
    let control = |c: char| c.is_control() && !matches!(c, '\t' | '\n' | '\r');
    if s.is_empty() || s.len() > MAX_VALUE || s.chars().any(control) {
        return Err(InputError::BadValue);
    }
    Ok(())
}

/// A bare host name, lower-cased. A URL is reduced to its host; a port is dropped.
pub fn site(s: &str) -> Result<String, InputError> {
    let s = s.trim();
    let s = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
        .unwrap_or(s);
    let host_port = s.split(['/', '?', '#']).next().unwrap_or_default();
    let host = match host_port.split_once(':') {
        Some((h, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => h,
        Some(_) => return Err(InputError::BadSite),
        None => host_port,
    };
    let host = host.to_ascii_lowercase();
    let label_ok = |l: &str| {
        (1..=63).contains(&l.len())
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    if host.is_empty() || host.len() > MAX_HOST || !host.split('.').all(label_ok) {
        return Err(InputError::BadSite);
    }
    Ok(host)
}

/// Untrusted text for the approval screen: control characters become spaces,
/// runs of spaces collapse.
pub fn note(s: &str) -> Result<String, InputError> {
    if s.chars().count() > MAX_NOTE {
        return Err(InputError::BadNote);
    }
    let cleaned: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    Ok(cleaned.split_whitespace().collect::<Vec<_>>().join(" "))
}

pub fn names(list: &[String]) -> Result<Vec<String>, InputError> {
    if list.is_empty() || list.len() > MAX_REQUEST_NAMES {
        return Err(InputError::BadNames);
    }
    let mut out: Vec<String> = Vec::with_capacity(list.len());
    for n in list {
        let n = name(n)?;
        if out.contains(&n) {
            return Err(InputError::BadNames);
        }
        out.push(n);
    }
    Ok(out)
}

pub fn command(s: &str) -> Result<(), InputError> {
    if s.trim().is_empty() || s.len() > MAX_COMMAND {
        return Err(InputError::BadCommand);
    }
    Ok(())
}

/// A task id: 32 lower-case hex characters.
pub fn task_id(s: &str) -> Result<[u8; 16], InputError> {
    if s.len() != 32
        || !s
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(InputError::BadTask);
    }
    let mut out = [0u8; 16];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).map_err(|_| InputError::BadTask)?;
    }
    Ok(out)
}

pub fn task_hex(id: &[u8; 16]) -> String {
    id.iter().map(|b| format!("{b:02x}")).collect()
}

/// How an agent is shown, from the name its MCP client sends. Self-reported:
/// good for telling agents apart, not proof of who is calling.
pub fn display_name(client: &str) -> String {
    let lower = client.to_ascii_lowercase();
    if lower.contains("claude") {
        return "Claude Code".into();
    }
    if lower.contains("codex") {
        return "Codex".into();
    }
    let cleaned: String = client
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_AGENT_NAME)
        .collect();
    if cleaned.is_empty() {
        "Unknown agent".into()
    } else {
        cleaned
    }
}

/// The actor history and Activity show for an agent.
pub fn actor(display: &str) -> Actor {
    match display {
        "Claude Code" => Actor::Claude,
        "Codex" => Actor::Codex,
        _ => Actor::Agent,
    }
}
