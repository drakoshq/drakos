//! Messages between the desktop app and its local clients (CLI, MCP, extension).
//!
//! Wire format: a 4-byte little-endian body length, then a JSON body.
//! Errors never carry payload bytes, so a value sent by a client can't leak
//! back out through an error message.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::DeserializeOwned};
use zeroize::Zeroizing;

use crate::agent::InputError;

/// Protocol version both sides must agree on in `Hello`.
pub const PROTOCOL: u16 = 1;
/// Largest body either side will read.
pub const MAX_FRAME: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientKind {
    Cli,
    Mcp,
    Extension,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Hello {
        client: ClientKind,
        client_version: String,
        protocol: u16,
    },
    Status {},
    // ---- From `drakos mcp`. `agent` is the name the agent's MCP client sent.
    // Everything here is checked by the app; nothing is trusted as sent.
    ListProjects {
        agent: String,
    },
    ListSecretNames {
        agent: String,
        project: String,
        env: String,
    },
    AddSecret {
        agent: String,
        project: String,
        env: String,
        name: String,
        value: SecretText,
        source: Option<String>,
    },
    RequestSecret {
        agent: String,
        project: String,
        env: String,
        names: Vec<String>,
        site: String,
        note: String,
    },
    TaskStatus {
        agent: String,
        task_id: String,
    },
    Run {
        agent: String,
        project: String,
        env: String,
        command: String,
    },
}

/// A value on its way into the vault. Zeroised on drop, never printed.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretText(Zeroizing<String>);

impl SecretText {
    pub fn new(s: String) -> Self {
        SecretText(Zeroizing::new(s))
    }
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[redacted]")
    }
}

impl Serialize for SecretText {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for SecretText {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(SecretText(Zeroizing::new(String::deserialize(d)?)))
    }
}

/// A project as an agent sees it: its path and environments. Names only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectInfo {
    /// `acme` or `acme/api`.
    pub path: String,
    /// `development`, `staging`, `production`.
    pub envs: Vec<String>,
}

/// A secret name in one environment. Never its value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NameInfo {
    pub name: String,
    /// Has a value in the environment asked about.
    pub set: bool,
    /// Comes from the parent project.
    pub inherited: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskState {
    NeedsYou,
    Running,
    Saved,
    Denied,
    Expired,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Response {
    Hello {
        app_version: String,
        protocol: u16,
    },
    Status {
        app_version: String,
        vault: VaultState,
    },
    Error {
        code: ErrorCode,
    },
    Projects {
        projects: Vec<ProjectInfo>,
    },
    SecretNames {
        names: Vec<NameInfo>,
    },
    Task {
        task_id: String,
        status: TaskState,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VaultState {
    None,
    Locked,
    Unlocked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    BadRequest,
    ProtocolMismatch,
    HelloRequired,
    /// Only `drakos mcp` may make agent requests.
    NotAllowed,
    NoVault,
    Locked,
    BadName,
    BadEnv,
    BadProject,
    BadValue,
    BadSite,
    BadNote,
    BadNames,
    BadCommand,
    UnknownTask,
    NoSuchProject,
    NoSuchEnv,
    RateLimited,
    TooManyPending,
    RunOff,
    RunUnavailable,
    /// The answer doesn't fit in one frame.
    TooLarge,
    Failed,
}

impl ErrorCode {
    /// What the agent is told. Fixed text: an error never quotes a request.
    pub fn message(self) -> &'static str {
        match self {
            ErrorCode::BadRequest => "Bad request",
            ErrorCode::ProtocolMismatch => "This drakos doesn't match the Drakos app's version",
            ErrorCode::HelloRequired => "Bad request",
            ErrorCode::NotAllowed => "Not allowed",
            ErrorCode::NoVault => "Drakos has no vault yet",
            ErrorCode::Locked => "Drakos is locked",
            ErrorCode::BadName => "Names use A-Z, 0-9 and _, and start with a letter",
            ErrorCode::BadEnv => "Use development, staging or production",
            ErrorCode::BadProject => "Use a project like acme or acme/api",
            ErrorCode::BadValue => "Values are 1 byte to 16 KB of text",
            ErrorCode::BadSite => "Use a site like stripe.com",
            ErrorCode::BadNote => "Notes are at most 500 characters",
            ErrorCode::BadNames => "Ask for 1 to 10 names, each once",
            ErrorCode::BadCommand => "Commands are 1 byte to 4 KB",
            ErrorCode::UnknownTask => "Unknown task",
            ErrorCode::NoSuchProject => "No such project",
            ErrorCode::NoSuchEnv => "The project has no such environment",
            ErrorCode::RateLimited => "Too many requests. Try again in a minute",
            ErrorCode::TooManyPending => "Too many requests are waiting for approval",
            ErrorCode::RunOff => "Run commands is off in Drakos",
            ErrorCode::RunUnavailable => "Running commands isn't available yet",
            ErrorCode::TooLarge => "The answer is too large to send. Ask about a smaller project",
            ErrorCode::Failed => "Drakos couldn't do that",
        }
    }
}

impl From<InputError> for ErrorCode {
    fn from(e: InputError) -> Self {
        match e {
            InputError::BadName => ErrorCode::BadName,
            InputError::BadEnv => ErrorCode::BadEnv,
            InputError::BadProject => ErrorCode::BadProject,
            InputError::BadValue => ErrorCode::BadValue,
            InputError::BadSite => ErrorCode::BadSite,
            InputError::BadNote => ErrorCode::BadNote,
            InputError::BadNames => ErrorCode::BadNames,
            InputError::BadCommand => ErrorCode::BadCommand,
            InputError::BadTask => ErrorCode::UnknownTask,
        }
    }
}

/// Framing errors. No variant carries data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FrameError {
    #[error("empty frame")]
    Empty,
    #[error("frame too large")]
    TooLarge,
    #[error("malformed message")]
    Malformed,
}

/// Serialise `msg` as one frame: length prefix, then JSON.
pub fn encode<T: Serialize>(msg: &T) -> Result<Vec<u8>, FrameError> {
    let body = serde_json::to_vec(msg).map_err(|_| FrameError::Malformed)?;
    if body.len() > MAX_FRAME {
        return Err(FrameError::TooLarge);
    }
    let len = u32::try_from(body.len()).map_err(|_| FrameError::TooLarge)?;
    let mut out = Vec::with_capacity(4 + body.len());
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

/// Read the body length from a frame header, rejecting empty and oversized frames
/// before anything is allocated.
pub fn body_len(header: [u8; 4]) -> Result<usize, FrameError> {
    let len = u32::from_le_bytes(header) as usize;
    match len {
        0 => Err(FrameError::Empty),
        n if n > MAX_FRAME => Err(FrameError::TooLarge),
        n => Ok(n),
    }
}

/// Parse a frame body. Every parse failure maps to `Malformed`; serde's
/// message is dropped because it can quote the input.
pub fn decode<T: DeserializeOwned>(body: &[u8]) -> Result<T, FrameError> {
    serde_json::from_slice(body).map_err(|_| FrameError::Malformed)
}
