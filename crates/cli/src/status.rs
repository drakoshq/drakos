//! `drakos status`: is the app running, and is the vault locked?

use drakos_core::ipc::{ClientKind, Request, Response, VaultState};
use drakos_platform::ipc::{ConnectError, Endpoint, connect};

/// The line to print and the exit code.
pub fn render(result: Result<Response, ConnectError>) -> (String, i32) {
    match result {
        Ok(Response::Status { app_version, vault }) => {
            let state = match vault {
                VaultState::None => "running · no vault",
                VaultState::Locked => "locked",
                VaultState::Unlocked => "unlocked",
            };
            (format!("Drakos {app_version} · {state}"), 0)
        }
        Err(ConnectError::NotRunning) => ("Drakos isn't running.".to_string(), 3),
        Err(ConnectError::ForeignServer) => (
            "Refusing to connect: the Drakos endpoint isn't owned by you.".to_string(),
            4,
        ),
        _ => ("Couldn't reach Drakos.".to_string(), 1),
    }
}

pub async fn run(endpoint: &Endpoint) -> (String, i32) {
    let result = async {
        let mut client = connect(endpoint, ClientKind::Cli).await?;
        client.request(Request::Status {}).await
    }
    .await;
    render(result)
}
