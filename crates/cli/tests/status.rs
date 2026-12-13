use std::sync::Arc;
use std::time::Duration;

use drakos_cli::status::{render, run};
use drakos_core::ipc::{Request, Response, VaultState};
use drakos_platform::ipc::{ConnectError, Endpoint, Handler, serve};

#[test]
fn renders_running() {
    let ok = Response::Status {
        app_version: "0.0.1".into(),
        vault: VaultState::None,
    };
    assert_eq!(
        render(Ok(ok)),
        ("Drakos 0.0.1 · running · no vault".to_string(), 0)
    );
}

#[test]
fn renders_locked_and_unlocked() {
    let locked = Response::Status {
        app_version: "0.0.1".into(),
        vault: VaultState::Locked,
    };
    let unlocked = Response::Status {
        app_version: "0.0.1".into(),
        vault: VaultState::Unlocked,
    };
    assert_eq!(render(Ok(locked)), ("Drakos 0.0.1 · locked".to_string(), 0));
    assert_eq!(
        render(Ok(unlocked)),
        ("Drakos 0.0.1 · unlocked".to_string(), 0)
    );
}

#[test]
fn renders_not_running() {
    assert_eq!(
        render(Err(ConnectError::NotRunning)),
        ("Drakos isn't running.".to_string(), 3)
    );
}

#[test]
fn renders_foreign() {
    assert_eq!(
        render(Err(ConnectError::ForeignServer)),
        (
            "Refusing to connect: the Drakos endpoint isn't owned by you.".to_string(),
            4
        )
    );
}

#[test]
fn renders_anything_else() {
    assert_eq!(
        render(Err(ConnectError::Protocol)),
        ("Couldn't reach Drakos.".to_string(), 1)
    );
    assert_eq!(
        render(Ok(Response::Hello {
            app_version: "x".into(),
            protocol: 1
        })),
        ("Couldn't reach Drakos.".to_string(), 1)
    );
}

struct Fixed;
impl Handler for Fixed {
    fn handle(&self, _p: &drakos_platform::ipc::Peer, _r: Request) -> Response {
        Response::Status {
            app_version: "0.0.1".into(),
            vault: VaultState::None,
        }
    }
}

#[tokio::test]
async fn status_against_live_server() {
    let endpoint = Endpoint::for_test("cli_status").unwrap();
    let served = endpoint.clone();
    tokio::spawn(async move { serve(served, Arc::new(Fixed)).await });
    let mut out = (String::new(), -1);
    for _ in 0..100 {
        out = run(&endpoint).await;
        if out.1 == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(out, ("Drakos 0.0.1 · running · no vault".to_string(), 0));
}

#[tokio::test]
async fn status_when_not_running() {
    let endpoint = Endpoint::for_test("cli_not_running").unwrap();
    assert_eq!(run(&endpoint).await.1, 3);
}
