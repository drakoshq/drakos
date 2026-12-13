//! Answers the app's local clients (CLI, MCP, extension). They only ever learn
//! whether the vault is locked; the vault key never leaves this process.

use std::sync::{Arc, Mutex, PoisonError};

use drakos_core::ipc::{ErrorCode, Request, Response};
use drakos_platform::ipc::{Handler, Peer};

use crate::vault::VaultSession;

pub struct AppIpc {
    pub session: Arc<Mutex<VaultSession>>,
}

impl Handler for AppIpc {
    fn handle(&self, _peer: &Peer, req: Request) -> Response {
        match req {
            // A status probe isn't activity: polling it mustn't keep the vault open.
            Request::Status {} => Response::Status {
                app_version: drakos_core::VERSION.to_string(),
                vault: self
                    .session
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .state(),
            },
            Request::Hello { .. } => Response::Error {
                code: ErrorCode::BadRequest,
            },
            _ => Response::Error {
                code: ErrorCode::NotAllowed,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use drakos_core::crypto::KdfParams;
    use drakos_core::ipc::ClientKind;
    use drakos_core::ipc::VaultState;
    use drakos_platform::keychain::MemoryKeyStore;
    use std::time::Instant;

    fn cli() -> Peer {
        Peer {
            kind: ClientKind::Cli,
            pid: None,
            exe: None,
            program: None,
        }
    }

    fn ipc() -> (tempfile::TempDir, AppIpc) {
        let dir = tempfile::tempdir().unwrap();
        let session = VaultSession::new(
            dir.path(),
            Arc::new(MemoryKeyStore::default()),
            Some(KdfParams::FLOOR),
        );
        (
            dir,
            AppIpc {
                session: Arc::new(Mutex::new(session)),
            },
        )
    }

    fn status(ipc: &AppIpc) -> VaultState {
        match ipc.handle(&cli(), Request::Status {}) {
            Response::Status { vault, app_version } => {
                assert_eq!(app_version, drakos_core::VERSION);
                vault
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn ipc_status_reflects_state() {
        let (_d, ipc) = ipc();
        assert_eq!(status(&ipc), VaultState::None);
        ipc.session
            .lock()
            .unwrap()
            .create("orbit-velvet-lantern-crisp", Instant::now())
            .unwrap();
        assert_eq!(status(&ipc), VaultState::Unlocked);
        ipc.session.lock().unwrap().lock();
        assert_eq!(status(&ipc), VaultState::Locked);
    }

    #[test]
    fn a_late_hello_is_a_bad_request() {
        let (_d, ipc) = ipc();
        let hello = Request::Hello {
            client: ClientKind::Cli,
            client_version: "0".into(),
            protocol: 1,
        };
        assert_eq!(
            ipc.handle(&cli(), hello),
            Response::Error {
                code: ErrorCode::BadRequest
            }
        );
    }
}
