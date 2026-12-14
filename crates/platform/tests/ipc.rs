mod support;

use std::sync::Arc;
use std::time::Duration;

use drakos_core::ipc::ClientKind;
use drakos_core::ipc::{
    ErrorCode, MAX_FRAME, Request, Response, VaultState, body_len, decode, encode,
};
use drakos_platform::ipc::{ConnectError, Endpoint, ServeError, connect, connect_raw, serve};
use support::{StatusHandler, start};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

async fn read_response<S: AsyncReadExt + Unpin>(s: &mut S) -> Response {
    let mut header = [0u8; 4];
    s.read_exact(&mut header).await.unwrap();
    let mut body = vec![0u8; body_len(header).unwrap()];
    s.read_exact(&mut body).await.unwrap();
    decode(&body).unwrap()
}

#[tokio::test]
async fn status_round_trip() {
    let endpoint = start("status_round_trip").await;
    let mut client = connect(&endpoint, ClientKind::Cli).await.unwrap();
    let resp = client.request(Request::Status {}).await.unwrap();
    assert_eq!(
        resp,
        Response::Status {
            app_version: "test".into(),
            vault: VaultState::None
        }
    );
}

/// An answer too big for one frame is a typed error, and the connection
/// stays open for the next request.
#[tokio::test]
async fn an_answer_too_large_for_a_frame_is_an_error_not_a_hang_up() {
    let endpoint = start("too_large_answer").await;
    let mut client = connect(&endpoint, ClientKind::Mcp).await.unwrap();
    let resp = client
        .request(Request::ListSecretNames {
            agent: "t".into(),
            project: "huge".into(),
            env: "development".into(),
        })
        .await
        .unwrap();
    assert_eq!(
        resp,
        Response::Error {
            code: ErrorCode::TooLarge
        }
    );
    assert!(matches!(
        client.request(Request::Status {}).await.unwrap(),
        Response::Status { .. }
    ));
}

/// A frame cut short (EOF inside the header or body) is a bad request, not a
/// clean goodbye. Unix only: a named pipe can't close just its write side.
#[cfg(unix)]
#[tokio::test]
async fn a_truncated_frame_is_a_bad_request() {
    for (tag, sent) in [
        ("trunc_header", vec![1u8]),
        ("trunc_body", {
            let mut f = 10u32.to_le_bytes().to_vec();
            f.extend_from_slice(b"abc");
            f
        }),
    ] {
        let endpoint = start(tag).await;
        let mut raw = connect_raw(&endpoint).await.unwrap();
        raw.write_all(&sent).await.unwrap();
        raw.shutdown().await.unwrap();
        let resp = tokio::time::timeout(Duration::from_secs(2), read_response(&mut raw))
            .await
            .unwrap();
        assert_eq!(
            resp,
            Response::Error {
                code: ErrorCode::BadRequest
            },
            "{tag}"
        );
    }
}

#[tokio::test]
async fn not_running_is_reported() {
    let endpoint = Endpoint::for_test("not_running_is_reported").unwrap();
    assert!(matches!(
        connect(&endpoint, ClientKind::Cli).await,
        Err(ConnectError::NotRunning)
    ));
}

#[tokio::test]
async fn second_server_is_refused() {
    let endpoint = start("second_server_is_refused").await;
    let second = serve(endpoint, Arc::new(StatusHandler)).await;
    assert!(
        matches!(second, Err(ServeError::AlreadyRunning)),
        "{second:?}"
    );
}

#[tokio::test]
async fn non_hello_first_message_is_rejected() {
    let endpoint = start("non_hello_first").await;
    let mut raw = connect_raw(&endpoint).await.unwrap();
    raw.write_all(&encode(&Request::Status {}).unwrap())
        .await
        .unwrap();
    assert_eq!(
        read_response(&mut raw).await,
        Response::Error {
            code: ErrorCode::HelloRequired
        }
    );
}

#[tokio::test]
async fn oversized_length_closes_without_allocating() {
    let endpoint = start("oversized_length").await;
    let mut raw = connect_raw(&endpoint).await.unwrap();
    raw.write_all(&u32::MAX.to_le_bytes()).await.unwrap();
    let (resp, rest, end) = tokio::time::timeout(Duration::from_secs(1), async {
        let resp = read_response(&mut raw).await;
        let mut rest = Vec::new();
        let end = raw.read_to_end(&mut rest).await.map_err(|e| e.kind());
        (resp, rest, end)
    })
    .await
    .expect("server answered within 1 s");
    assert_eq!(
        resp,
        Response::Error {
            code: ErrorCode::BadRequest
        }
    );
    // Nothing after the error, then the connection closed (EOF, or a broken
    // pipe on Windows).
    assert!(rest.is_empty(), "{} more bytes", rest.len());
    assert!(
        matches!(end, Ok(0) | Err(std::io::ErrorKind::BrokenPipe)),
        "{end:?}"
    );
    assert!(MAX_FRAME < u32::MAX as usize);
}

#[tokio::test]
async fn server_survives_garbage_client() {
    let endpoint = start("garbage_client").await;
    {
        let mut raw = connect_raw(&endpoint).await.unwrap();
        let garbage: Vec<u8> = (0..1024u32)
            .map(|i| (i.wrapping_mul(2654435761) >> 13) as u8)
            .collect();
        let _ = raw.write_all(&garbage).await;
    }
    let mut client = connect(&endpoint, ClientKind::Cli).await.unwrap();
    assert!(matches!(
        client.request(Request::Status {}).await,
        Ok(Response::Status { .. })
    ));
}

#[cfg(unix)]
#[tokio::test]
async fn refuses_insecure_socket_dir() {
    use std::os::unix::fs::PermissionsExt;
    let endpoint = Endpoint::for_test("insecure_dir").unwrap();
    std::fs::create_dir_all(endpoint.socket_dir()).unwrap();
    std::fs::set_permissions(
        endpoint.socket_dir(),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    let served = serve(endpoint.clone(), Arc::new(StatusHandler)).await;
    assert!(matches!(served, Err(ServeError::Insecure)), "{served:?}");
    assert!(matches!(
        connect(&endpoint, ClientKind::Cli).await,
        Err(ConnectError::ForeignServer)
    ));
}

/// The app learns who connected from the OS, not from what the client says.
#[tokio::test]
async fn the_server_sees_the_clients_process() {
    use drakos_platform::ipc::{Handler, Peer};
    use std::sync::Mutex;
    struct Record(Mutex<Option<Peer>>);
    impl Handler for Record {
        fn handle(&self, peer: &Peer, _req: Request) -> Response {
            *self.0.lock().unwrap() = Some(peer.clone());
            Response::Error {
                code: ErrorCode::BadRequest,
            }
        }
    }
    let endpoint = Endpoint::for_test("peer_identity").unwrap();
    let seen = Arc::new(Record(Mutex::new(None)));
    let served = endpoint.clone();
    let handler = seen.clone();
    tokio::spawn(async move { serve(served, handler).await });
    let mut client = None;
    for _ in 0..100 {
        if let Ok(c) = connect(&endpoint, ClientKind::Mcp).await {
            client = Some(c);
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    client.unwrap().request(Request::Status {}).await.unwrap();
    let peer = seen.0.lock().unwrap().clone().unwrap();
    assert_eq!(peer.kind, ClientKind::Mcp);
    assert_eq!(peer.pid, Some(std::process::id()));
    if cfg!(any(windows, target_os = "linux")) {
        let me = std::fs::canonicalize(std::env::current_exe().unwrap()).unwrap();
        let exe = std::fs::canonicalize(peer.exe.clone().unwrap()).unwrap();
        assert_eq!(exe, me);
        // Whatever started this test binary (cargo, or a shell above it).
        assert!(peer.program.is_some());
    }
}
