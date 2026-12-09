//! Answers the app's local clients (CLI, MCP, extension).

use drakos_core::ipc::{ClientKind, ErrorCode, Request, Response, VaultState};
use drakos_platform::ipc::Handler;

pub struct AppIpc;

impl Handler for AppIpc {
    fn handle(&self, _client: ClientKind, req: Request) -> Response {
        match req {
            // Step 0 has no vault yet.
            Request::Status {} => Response::Status {
                app_version: drakos_core::VERSION.to_string(),
                vault: VaultState::None,
            },
            Request::Hello { .. } => Response::Error {
                code: ErrorCode::BadRequest,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_reports_no_vault() {
        assert_eq!(
            AppIpc.handle(ClientKind::Cli, Request::Status {}),
            Response::Status {
                app_version: drakos_core::VERSION.to_string(),
                vault: VaultState::None
            }
        );
    }

    #[test]
    fn a_late_hello_is_a_bad_request() {
        let hello = Request::Hello {
            client: ClientKind::Cli,
            client_version: "0".into(),
            protocol: 1,
        };
        assert_eq!(
            AppIpc.handle(ClientKind::Cli, hello),
            Response::Error {
                code: ErrorCode::BadRequest
            }
        );
    }
}
