//! The MCP server behind `drakos mcp`: the user's own agents (Claude Code,
//! Codex) can add secrets and ask for them to be captured, and can never read
//! one back.
//!
//! It speaks MCP's stdio transport (one JSON-RPC message per line) and passes
//! each tool call to the running Drakos app over the local IPC channel. It
//! holds no key, never opens the vault file, and keeps a value only until it
//! has been sent.
//!
//! Every error is a fixed sentence chosen by code. Nothing an agent sent is
//! quoted back, so a value put in the wrong field can't return through an
//! error. Hand-written rather than built on an SDK for exactly that reason:
//! SDK argument parsing reports serde errors, which quote the input.

use std::future::Future;

use drakos_core::agent::{self, InputError};
use drakos_core::ipc::{ClientKind, ErrorCode, Request, Response, SecretText, TaskState};
use drakos_platform::ipc::{ConnectError, Endpoint, connect};
use serde_json::{Map, Value, json};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// The complete tool list. There is no read, export or get-value tool.
pub const TOOLS: [&str; 6] = [
    "list_projects",
    "list_secret_names",
    "add_secret",
    "request_secret",
    "task_status",
    "run",
];

/// Protocol versions this server speaks, newest first.
const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
/// The longest line read. A 16 KiB value fits many times over.
const MAX_LINE: u64 = 256 * 1024;

/// The running app, as `drakos mcp` sees it.
pub trait App {
    fn call(&mut self, req: Request) -> impl Future<Output = Result<Response, ConnectError>>;
}

/// The app over local IPC. One connection per call: the app closes idle ones.
pub struct IpcApp {
    endpoint: Endpoint,
}

impl IpcApp {
    pub fn new(endpoint: Endpoint) -> IpcApp {
        IpcApp { endpoint }
    }
}

impl App for IpcApp {
    async fn call(&mut self, req: Request) -> Result<Response, ConnectError> {
        let mut client = connect(&self.endpoint, ClientKind::Mcp).await?;
        client.request(req).await
    }
}

fn tool_list() -> Value {
    let s = |d: &str| json!({"type": "string", "description": d});
    let project = s("Project path, like acme or acme/api");
    let env = s("development, staging or production");
    json!([
        {
            "name": "list_projects",
            "description": "List the vault's projects and their environments. Names only.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}
        },
        {
            "name": "list_secret_names",
            "description": "List the secret names in a project and whether each is set in an environment. Never returns values.",
            "inputSchema": {"type": "object", "properties": {"project": project, "env": env},
                "required": ["project", "env"], "additionalProperties": false}
        },
        {
            "name": "add_secret",
            "description": "Hand a secret value to the vault. The user approves it in Drakos before it is saved. Returns a task id and status.",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "env": env,
                "name": s("Environment variable name, like RESEND_API_KEY"),
                "value": s("The value. It can't be read back."),
                "source": s("Optional site the value came from, like resend.com")},
                "required": ["project", "env", "name", "value"], "additionalProperties": false}
        },
        {
            "name": "request_secret",
            "description": "Ask for keys to be captured from a site by the Drakos browser extension after the user signs in. Returns a task id.",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "env": env,
                "names": {"type": "array", "items": {"type": "string"}, "minItems": 1, "maxItems": 10,
                    "description": "Environment variable names to capture"},
                "site": s("The site, like stripe.com"),
                "note": s("What you need, shown to the user")},
                "required": ["project", "env", "names", "site", "note"], "additionalProperties": false}
        },
        {
            "name": "task_status",
            "description": "The status of a task: needs_you, running, saved, denied or expired.",
            "inputSchema": {"type": "object", "properties": {"task_id": s("The task id")},
                "required": ["task_id"], "additionalProperties": false}
        },
        {
            "name": "run",
            "description": "Run a command with a project's secrets in its environment. Off unless the user turns it on; every run needs approval.",
            "inputSchema": {"type": "object", "properties": {
                "project": project, "env": env, "command": s("The command line")},
                "required": ["project", "env", "command"], "additionalProperties": false}
        }
    ])
}

/// Why a tool call failed. Every variant shows as a fixed sentence.
enum Fail {
    Code(ErrorCode),
    Input(InputError),
    /// A required input is missing or isn't the right type. Names the field
    /// (a fixed word), never its contents.
    Missing(&'static str),
    NotRunning,
    Unreachable,
}

impl Fail {
    fn message(&self) -> String {
        match self {
            Fail::Code(c) => c.message().to_string(),
            Fail::Input(e) => e.to_string(),
            Fail::Missing(field) => format!("Missing or wrong input: {field}"),
            Fail::NotRunning => "Drakos isn't running".into(),
            Fail::Unreachable => "Couldn't reach Drakos".into(),
        }
    }
}

impl From<InputError> for Fail {
    fn from(e: InputError) -> Self {
        Fail::Input(e)
    }
}

fn text<'a>(args: &'a Map<String, Value>, field: &'static str) -> Result<&'a str, Fail> {
    args.get(field)
        .and_then(Value::as_str)
        .ok_or(Fail::Missing(field))
}

fn opt_text<'a>(
    args: &'a Map<String, Value>,
    field: &'static str,
) -> Result<Option<&'a str>, Fail> {
    match args.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(_) => Err(Fail::Missing(field)),
    }
}

/// Checks `project` and `env` and returns them as sent (the app checks again).
fn target(args: &Map<String, Value>) -> Result<(String, String), Fail> {
    let project = text(args, "project")?;
    let env = text(args, "env")?;
    agent::project(project)?;
    agent::env(env)?;
    Ok((project.trim().to_string(), env.trim().to_ascii_lowercase()))
}

fn state(s: TaskState) -> &'static str {
    match s {
        TaskState::NeedsYou => "needs_you",
        TaskState::Running => "running",
        TaskState::Saved => "saved",
        TaskState::Denied => "denied",
        TaskState::Expired => "expired",
    }
}

pub struct Server<A> {
    app: A,
    /// The name the agent's MCP client sent. Self-reported.
    agent: String,
}

impl<A: App> Server<A> {
    pub fn new(app: A) -> Server<A> {
        Server {
            app,
            agent: String::new(),
        }
    }

    /// Answer one line. `None` for notifications, which get no reply.
    pub async fn handle_line(&mut self, line: &str) -> Option<String> {
        let msg: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => return Some(error(Value::Null, -32700, "Parse error")),
        };
        let Value::Object(msg) = msg else {
            return Some(error(Value::Null, -32600, "Invalid request"));
        };
        let id = match msg.get("id") {
            None => return None,
            Some(id @ (Value::String(_) | Value::Number(_))) => id.clone(),
            Some(_) => return Some(error(Value::Null, -32600, "Invalid request")),
        };
        let Some(method) = msg.get("method").and_then(Value::as_str) else {
            // A reply to something we never asked: nothing to say.
            return None;
        };
        let empty = Map::new();
        let params = msg
            .get("params")
            .and_then(Value::as_object)
            .unwrap_or(&empty);
        let result = match method {
            "initialize" => self.initialize(params),
            "ping" => json!({}),
            "tools/list" => json!({"tools": tool_list()}),
            "tools/call" => {
                let Some(name) = params.get("name").and_then(Value::as_str) else {
                    return Some(error(id, -32602, "Invalid params"));
                };
                if !TOOLS.contains(&name) {
                    return Some(error(id, -32602, "Unknown tool"));
                }
                let args = params
                    .get("arguments")
                    .and_then(Value::as_object)
                    .unwrap_or(&empty);
                match self.call_tool(name, args).await {
                    Ok(out) => json!({
                        "content": [{"type": "text", "text": out.to_string()}],
                        "structuredContent": out,
                        "isError": false
                    }),
                    Err(f) => json!({
                        "content": [{"type": "text", "text": f.message()}],
                        "isError": true
                    }),
                }
            }
            _ => return Some(error(id, -32601, "Method not found")),
        };
        Some(json!({"jsonrpc": "2.0", "id": id, "result": result}).to_string())
    }

    fn initialize(&mut self, params: &Map<String, Value>) -> Value {
        self.agent = params
            .get("clientInfo")
            .and_then(|c| c.get("name"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .chars()
            .take(64)
            .collect();
        let asked = params.get("protocolVersion").and_then(Value::as_str);
        let version = VERSIONS
            .iter()
            .find(|v| Some(**v) == asked)
            .unwrap_or(&VERSIONS[0]);
        json!({
            "protocolVersion": version,
            "capabilities": {"tools": {"listChanged": false}},
            "serverInfo": {"name": drakos_core::APP_ID, "version": drakos_core::VERSION}
        })
    }

    async fn ask(&mut self, req: Request) -> Result<Response, Fail> {
        match self.app.call(req).await {
            Ok(Response::Error { code }) => Err(Fail::Code(code)),
            Ok(r) => Ok(r),
            Err(ConnectError::NotRunning) => Err(Fail::NotRunning),
            Err(_) => Err(Fail::Unreachable),
        }
    }

    async fn call_tool(&mut self, name: &str, args: &Map<String, Value>) -> Result<Value, Fail> {
        let agent = self.agent.clone();
        let req = match name {
            "list_projects" => Request::ListProjects { agent },
            "list_secret_names" => {
                let (project, env) = target(args)?;
                Request::ListSecretNames {
                    agent,
                    project,
                    env,
                }
            }
            "add_secret" => {
                let (project, env) = target(args)?;
                let name = agent::name(text(args, "name")?)?;
                let value = text(args, "value")?;
                agent::value(value)?;
                let source = opt_text(args, "source")?.map(agent::site).transpose()?;
                Request::AddSecret {
                    agent,
                    project,
                    env,
                    name,
                    value: SecretText::new(value.to_string()),
                    source,
                }
            }
            "request_secret" => {
                let (project, env) = target(args)?;
                let names: Vec<String> = args
                    .get("names")
                    .and_then(Value::as_array)
                    .ok_or(Fail::Missing("names"))?
                    .iter()
                    .map(|n| n.as_str().map(str::to_string).ok_or(Fail::Missing("names")))
                    .collect::<Result<_, _>>()?;
                let names = agent::names(&names)?;
                let site = agent::site(text(args, "site")?)?;
                let note = agent::note(text(args, "note")?)?;
                Request::RequestSecret {
                    agent,
                    project,
                    env,
                    names,
                    site,
                    note,
                }
            }
            "task_status" => {
                let id = text(args, "task_id")?;
                agent::task_id(id)?;
                Request::TaskStatus {
                    agent,
                    task_id: id.to_string(),
                }
            }
            "run" => {
                let (project, env) = target(args)?;
                let command = text(args, "command")?;
                agent::command(command)?;
                Request::Run {
                    agent,
                    project,
                    env,
                    command: command.to_string(),
                }
            }
            _ => return Err(Fail::Code(ErrorCode::BadRequest)),
        };
        let resp = self.ask(req).await?;
        match (name, resp) {
            ("list_projects", Response::Projects { projects }) => Ok(json!({
                "projects": projects.iter().map(|p| json!({"path": p.path, "envs": p.envs})).collect::<Vec<_>>()
            })),
            ("list_secret_names", Response::SecretNames { names }) => Ok(json!({
                "names": names.iter().map(|n| json!({"name": n.name, "set": n.set, "inherited": n.inherited})).collect::<Vec<_>>()
            })),
            ("add_secret" | "request_secret", Response::Task { task_id, status }) => {
                agent::task_id(&task_id).map_err(|_| Fail::Unreachable)?;
                Ok(json!({"task_id": task_id, "status": state(status)}))
            }
            ("task_status", Response::Task { status, .. }) => Ok(json!({"status": state(status)})),
            // Anything else isn't an answer to this tool: never pass it on.
            _ => Err(Fail::Unreachable),
        }
    }
}

fn error(id: Value, code: i64, message: &str) -> String {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}).to_string()
}

/// Serve MCP over a pair of streams until the input ends.
pub async fn serve<R, W, A>(input: R, mut output: W, app: A) -> std::io::Result<()>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
    A: App,
{
    let mut input = input;
    let mut server = Server::new(app);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        let n = (&mut input)
            .take(MAX_LINE)
            .read_until(b'\n', &mut buf)
            .await?;
        if n == 0 {
            return Ok(());
        }
        let reply = if buf.last() != Some(&b'\n') && n as u64 == MAX_LINE {
            // Too long: drop the rest of the line, unread.
            skip_line(&mut input).await?;
            Some(error(Value::Null, -32700, "Parse error"))
        } else {
            match std::str::from_utf8(&buf) {
                Ok(line) if line.trim().is_empty() => None,
                Ok(line) => server.handle_line(line.trim_end()).await,
                Err(_) => Some(error(Value::Null, -32700, "Parse error")),
            }
        };
        // The line may hold a value: don't keep it around.
        buf.iter_mut().for_each(|b| *b = 0);
        if let Some(reply) = reply {
            output.write_all(reply.as_bytes()).await?;
            output.write_all(b"\n").await?;
            output.flush().await?;
        }
    }
}

async fn skip_line<R: AsyncBufRead + Unpin>(input: &mut R) -> std::io::Result<()> {
    loop {
        let chunk = input.fill_buf().await?;
        if chunk.is_empty() {
            return Ok(());
        }
        match chunk.iter().position(|&b| b == b'\n') {
            Some(i) => {
                input.consume(i + 1);
                return Ok(());
            }
            None => {
                let len = chunk.len();
                input.consume(len);
            }
        }
    }
}

/// `drakos mcp`: serve on stdin and stdout, against the app for this user.
pub async fn run_stdio(endpoint: Endpoint) -> std::io::Result<()> {
    let stdin = tokio::io::BufReader::new(tokio::io::stdin());
    serve(stdin, tokio::io::stdout(), IpcApp::new(endpoint)).await
}
