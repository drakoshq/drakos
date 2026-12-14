#![allow(dead_code)]
use std::sync::Arc;
use std::time::Duration;

use drakos_core::ipc::{ClientKind, Request, Response, VaultState};
use drakos_platform::ipc::{Endpoint, Handler, connect, serve};

pub struct StatusHandler;

impl Handler for StatusHandler {
    fn handle(&self, _peer: &drakos_platform::ipc::Peer, req: Request) -> Response {
        match req {
            Request::Status {} => Response::Status {
                app_version: "test".into(),
                vault: VaultState::None,
            },
            // An answer bigger than one frame (thousands of long names).
            Request::ListSecretNames { project, .. } if project == "huge" => {
                Response::SecretNames {
                    names: (0..2000)
                        .map(|i| drakos_core::ipc::NameInfo {
                            name: format!("NAME_{i:04}_{}", "X".repeat(100)),
                            set: true,
                            inherited: false,
                        })
                        .collect(),
                }
            }
            Request::Hello { .. } => unreachable!("hello is handled by the transport"),
            _ => Response::Error {
                code: drakos_core::ipc::ErrorCode::BadRequest,
            },
        }
    }
}

/// Start a server on a fresh test endpoint and wait until it accepts.
pub async fn start(tag: &str) -> Endpoint {
    let endpoint = Endpoint::for_test(tag).unwrap();
    let served = endpoint.clone();
    tokio::spawn(async move { serve(served, Arc::new(StatusHandler)).await });
    for _ in 0..100 {
        if connect(&endpoint, ClientKind::Cli).await.is_ok() {
            return endpoint;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("server on {tag} never came up");
}
