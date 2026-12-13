//! The MCP server against a pretend app: the exact tool list, the protocol,
//! and every way a value might come back out.

use std::sync::{Arc, Mutex};

use drakos_core::ipc::{ErrorCode, NameInfo, ProjectInfo, Request, Response, TaskState};
use drakos_mcp::{App, Server, TOOLS, serve};
use drakos_platform::ipc::ConnectError;
use serde_json::{Value, json};

const VALUE: &str = "sk_live_THIS_MUST_NEVER_COME_BACK_42";

type Reply = dyn Fn(&Request) -> Result<Response, ConnectError> + Send + Sync;

/// Answers every request with `reply` and remembers what it was asked.
#[derive(Clone)]
struct Fake {
    seen: Arc<Mutex<Vec<Request>>>,
    reply: Arc<Reply>,
}

impl Fake {
    fn new(
        reply: impl Fn(&Request) -> Result<Response, ConnectError> + Send + Sync + 'static,
    ) -> Fake {
        Fake {
            seen: Arc::default(),
            reply: Arc::new(reply),
        }
    }
    fn ok() -> Fake {
        Fake::new(|req| {
            Ok(match req {
                Request::ListProjects { .. } => Response::Projects {
                    projects: vec![ProjectInfo {
                        path: "acme/api".into(),
                        envs: vec!["development".into()],
                    }],
                },
                Request::ListSecretNames { .. } => Response::SecretNames {
                    names: vec![NameInfo {
                        name: "RESEND_API_KEY".into(),
                        set: true,
                        inherited: false,
                    }],
                },
                Request::TaskStatus { .. } => Response::Task {
                    task_id: "00112233445566778899aabbccddeeff".into(),
                    status: TaskState::Saved,
                },
                Request::Run { .. } => Response::Error {
                    code: ErrorCode::RunOff,
                },
                _ => Response::Task {
                    task_id: "00112233445566778899aabbccddeeff".into(),
                    status: TaskState::NeedsYou,
                },
            })
        })
    }
    fn requests(&self) -> Vec<Request> {
        self.seen.lock().unwrap().clone()
    }
}

impl App for Fake {
    async fn call(&mut self, req: Request) -> Result<Response, ConnectError> {
        self.seen.lock().unwrap().push(req.clone());
        (self.reply)(&req)
    }
}

async fn server(app: Fake) -> Server<Fake> {
    let mut s = Server::new(app);
    let init = json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{
        "protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"claude-code","version":"2.0"}}});
    s.handle_line(&init.to_string()).await.unwrap();
    s
}

async fn rpc(s: &mut Server<Fake>, method: &str, params: Value) -> Value {
    let line = json!({"jsonrpc":"2.0","id":7,"method":method,"params":params}).to_string();
    let out = s.handle_line(&line).await.unwrap();
    assert!(!out.contains(VALUE), "value came back: {out}");
    serde_json::from_str(&out).unwrap()
}

async fn call(s: &mut Server<Fake>, tool: &str, args: Value) -> (bool, String) {
    let r = rpc(s, "tools/call", json!({"name": tool, "arguments": args})).await;
    let res = &r["result"];
    (
        res["isError"].as_bool().unwrap(),
        res["content"][0]["text"].as_str().unwrap().to_string(),
    )
}

fn add_args() -> Value {
    json!({"project":"acme","env":"development","name":"RESEND_API_KEY","value":VALUE,"source":"resend.com"})
}

#[test]
fn the_tool_list_is_exactly_the_spec() {
    assert_eq!(
        TOOLS,
        [
            "list_projects",
            "list_secret_names",
            "add_secret",
            "request_secret",
            "task_status",
            "run"
        ]
    );
}

#[tokio::test]
async fn tools_list_matches_and_has_no_read_path() {
    let mut s = server(Fake::ok()).await;
    let r = rpc(&mut s, "tools/list", json!({})).await;
    let tools = r["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, TOOLS);
    for t in tools {
        let name = t["name"].as_str().unwrap();
        for bad in ["get", "read", "export", "reveal", "value", "copy"] {
            assert!(!name.contains(bad), "{name}");
        }
        assert_eq!(t["inputSchema"]["type"], "object");
        assert!(!t["description"].as_str().unwrap().is_empty());
    }
}

#[tokio::test]
async fn initialize_names_the_agent_and_offers_tools_only() {
    let mut s = Server::new(Fake::ok());
    let r = rpc(
        &mut s,
        "initialize",
        json!({"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"codex-mcp-client","version":"1"}}),
    )
    .await;
    let res = &r["result"];
    assert_eq!(res["protocolVersion"], "2025-03-26");
    assert_eq!(res["serverInfo"]["name"], "drakos");
    assert!(res["capabilities"]["tools"].is_object());
    assert!(res.get("instructions").is_none());
    // An unknown protocol version gets ours.
    let r = rpc(
        &mut s,
        "initialize",
        json!({"protocolVersion":"1999-01-01"}),
    )
    .await;
    assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
    // Notifications get no reply.
    let n = json!({"jsonrpc":"2.0","method":"notifications/initialized"}).to_string();
    assert_eq!(s.handle_line(&n).await, None);
    assert_eq!(rpc(&mut s, "ping", json!({})).await["result"], json!({}));
    assert_eq!(
        rpc(&mut s, "resources/list", json!({})).await["error"]["code"],
        -32601
    );
}

#[tokio::test]
async fn each_tool_reaches_the_app_as_its_message() {
    let app = Fake::ok();
    let mut s = server(app.clone()).await;
    let (err, text) = call(&mut s, "list_projects", json!({})).await;
    assert!(!err);
    assert_eq!(
        serde_json::from_str::<Value>(&text).unwrap(),
        json!({"projects":[{"path":"acme/api","envs":["development"]}]})
    );
    let (err, text) = call(
        &mut s,
        "list_secret_names",
        json!({"project":"acme","env":"development"}),
    )
    .await;
    assert!(!err, "{text}");
    assert_eq!(
        serde_json::from_str::<Value>(&text).unwrap(),
        json!({"names":[{"name":"RESEND_API_KEY","set":true,"inherited":false}]})
    );
    let (err, text) = call(&mut s, "add_secret", add_args()).await;
    assert!(!err);
    assert_eq!(
        serde_json::from_str::<Value>(&text).unwrap(),
        json!({"task_id":"00112233445566778899aabbccddeeff","status":"needs_you"})
    );
    let (err, _) = call(
        &mut s,
        "request_secret",
        json!({"project":"acme","env":"staging","names":["STRIPE_SECRET_KEY"],"site":"stripe.com","note":"Test key please"}),
    )
    .await;
    assert!(!err);
    let (err, text) = call(
        &mut s,
        "task_status",
        json!({"task_id":"00112233445566778899aabbccddeeff"}),
    )
    .await;
    assert!(!err);
    assert_eq!(
        serde_json::from_str::<Value>(&text).unwrap(),
        json!({"status":"saved"})
    );
    let (err, text) = call(
        &mut s,
        "run",
        json!({"project":"acme","env":"development","command":"npm test"}),
    )
    .await;
    assert!(err);
    assert_eq!(text, "Run commands is off in Drakos");

    let reqs = app.requests();
    assert_eq!(reqs.len(), 6);
    match &reqs[2] {
        Request::AddSecret {
            agent,
            value,
            source,
            ..
        } => {
            assert_eq!(agent, "claude-code");
            assert_eq!(value.expose(), VALUE);
            assert_eq!(source.as_deref(), Some("resend.com"));
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn bad_input_is_refused_before_the_app_and_never_echoed() {
    let app = Fake::ok();
    let mut s = server(app.clone()).await;
    // The value pasted into every other field.
    let cases = [
        (
            "add_secret",
            json!({"project":"acme","env":"development","name":VALUE,"value":"x"}),
        ),
        (
            "add_secret",
            json!({"project":format!("{VALUE}/a/b"),"env":"development","name":"K","value":"x"}),
        ),
        (
            "add_secret",
            json!({"project":"acme","env":VALUE,"name":"K","value":"x"}),
        ),
        (
            "add_secret",
            json!({"project":"acme","env":"development","name":"K","value":"x","source":VALUE}),
        ),
        (
            "add_secret",
            json!({"project":"acme","env":"development","name":"K"}),
        ),
        (
            "add_secret",
            json!({"project":"acme","env":"development","name":"K","value":7}),
        ),
        (
            "add_secret",
            json!({"project":"acme","env":"development","name":"K","value":format!("{VALUE}{}", "x".repeat(20_000))}),
        ),
        (
            "request_secret",
            json!({"project":"acme","env":"development","names":[VALUE],"site":"stripe.com","note":""}),
        ),
        (
            "request_secret",
            json!({"project":"acme","env":"development","names":["K"],"site":VALUE,"note":""}),
        ),
        (
            "request_secret",
            json!({"project":"acme","env":"development","names":["K"],"site":"a.com","note":VALUE.repeat(40)}),
        ),
        ("task_status", json!({"task_id":VALUE})),
        ("list_secret_names", json!({"project":"acme","env":VALUE})),
        (
            "run",
            json!({"project":"acme","env":"development","command":""}),
        ),
        ("get_secret", json!({"name":VALUE})),
    ];
    for (tool, args) in cases {
        let r = rpc(
            &mut s,
            "tools/call",
            json!({"name": tool, "arguments": args}),
        )
        .await;
        let failed = r["result"]["isError"].as_bool() == Some(true) || r.get("error").is_some();
        assert!(failed, "{tool}: {r}");
    }
    assert!(app.requests().is_empty(), "nothing bad reached the app");
}

#[tokio::test]
async fn app_errors_are_fixed_sentences() {
    for code in [
        ErrorCode::Locked,
        ErrorCode::NoSuchProject,
        ErrorCode::RateLimited,
        ErrorCode::TooManyPending,
        ErrorCode::Failed,
        ErrorCode::BadRequest,
    ] {
        let mut s = server(Fake::new(move |_| Ok(Response::Error { code }))).await;
        let (err, text) = call(&mut s, "add_secret", add_args()).await;
        assert!(err);
        assert_eq!(text, code.message());
    }
    let mut s = server(Fake::new(|_| Err(ConnectError::NotRunning))).await;
    assert_eq!(
        call(&mut s, "add_secret", add_args()).await,
        (true, "Drakos isn't running".to_string())
    );
    let mut s = server(Fake::new(|_| Err(ConnectError::Protocol))).await;
    assert_eq!(
        call(&mut s, "add_secret", add_args()).await,
        (true, "Couldn't reach Drakos".to_string())
    );
    // A reply that doesn't fit the tool is an error, never passed through.
    let mut s = server(Fake::new(|_| {
        Ok(Response::Status {
            app_version: VALUE.into(),
            vault: drakos_core::ipc::VaultState::Unlocked,
        })
    }))
    .await;
    assert_eq!(
        call(&mut s, "add_secret", add_args()).await,
        (true, "Couldn't reach Drakos".to_string())
    );
}

#[tokio::test]
async fn malformed_and_oversized_lines() {
    let mut s = server(Fake::ok()).await;
    for line in [
        format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{{\"name\":\"{VALUE}\""
        ),
        format!("[{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"x\":\"{VALUE}\"}}]"),
        format!("\"{VALUE}\""),
    ] {
        let out = s.handle_line(&line).await.unwrap();
        assert!(!out.contains(VALUE), "{out}");
        let r: Value = serde_json::from_str(&out).unwrap();
        assert!(r["error"]["code"].as_i64().unwrap() < -32000);
    }
}

#[tokio::test]
async fn serve_over_streams_and_skip_overlong_lines() {
    let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"clientInfo":{"name":"claude-code"}}});
    let call = json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"add_secret","arguments":add_args()}});
    let huge = format!("{{\"v\":\"{VALUE}{}\"}}", "x".repeat(300_000));
    let input = format!("{init}\n{huge}\n{call}\n");
    let mut out = Vec::new();
    serve(input.as_bytes(), &mut out, Fake::ok()).await.unwrap();
    let out = String::from_utf8(out).unwrap();
    assert!(!out.contains(VALUE));
    let replies: Vec<Value> = out
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(replies.len(), 3);
    assert_eq!(replies[1]["error"]["code"], -32700);
    assert_eq!(replies[2]["id"], 2);
    assert_eq!(replies[2]["result"]["isError"], false);
}
