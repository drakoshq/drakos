//! `drakos mcp` as an agent runs it: a child process on stdin and stdout.
//! Only calls that fail before reaching the app are sent, so this never
//! touches a Drakos app that may be running on this machine.

use std::io::Write;
use std::process::{Command, Stdio};

const VALUE: &str = "sk_live_SUBPROCESS_VALUE_NEVER_ECHOED_9";

#[test]
fn drakos_mcp_speaks_mcp_and_never_echoes_a_value() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_drakos"))
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let lines = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"claude-code"}}}"#.to_string(),
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#.to_string(),
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#.to_string(),
        format!(r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"add_secret","arguments":{{"project":"a/b/c","env":"development","name":"K","value":"{VALUE}"}}}}}}"#),
        format!(r#"{{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{{"name":"add_secret","arguments":{{"project":"acme","env":"development","name":"{VALUE}","value":"x"}}}}}}"#),
        format!(r#"{{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{{"name":"get_secret","arguments":{{"name":"{VALUE}"}}}}}}"#),
        format!("{{not json {VALUE}"),
    ];
    {
        let mut stdin = child.stdin.take().unwrap();
        for l in &lines {
            writeln!(stdin, "{l}").unwrap();
        }
    }
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(out.status.success(), "{stderr}");
    assert!(!stdout.contains(VALUE), "{stdout}");
    assert!(stderr.is_empty(), "nothing is logged: {stderr}");
    let replies: Vec<serde_json::Value> = stdout
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(
        replies.len(),
        6,
        "one reply per request, none for the notification"
    );
    assert_eq!(replies[0]["result"]["serverInfo"]["name"], "drakos");
    assert_eq!(replies[1]["result"]["tools"].as_array().unwrap().len(), 6);
    assert_eq!(replies[2]["result"]["isError"], true);
    assert_eq!(replies[3]["result"]["isError"], true);
    assert_eq!(replies[4]["error"]["code"], -32602);
    assert_eq!(replies[5]["error"]["code"], -32700);
}
