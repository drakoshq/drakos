//! Same-user local IPC between the desktop app and its clients.
//!
//! Windows: a named pipe whose DACL grants only the current user, and clients
//! check the server process belongs to them. macOS/Linux: a Unix socket inside
//! a `0700` directory owned by the current user, checked by both sides.
//!
//! The first frame on every connection must be `Hello`. Bad frames get one
//! `Error { BadRequest }` and the connection closes. Nothing larger than
//! `MAX_FRAME` is ever read.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use drakos_core::ipc::{
    ClientKind, ErrorCode, FrameError, PROTOCOL, Request, Response, body_len, decode, encode,
};
use serde::Serialize;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as sys;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as sys;
#[cfg(windows)]
pub(crate) use windows::create_private_file;
#[cfg(all(windows, test))]
pub(crate) use windows::file_dacl_sddl;
#[cfg(all(windows, test))]
pub(crate) fn current_user_sid_string() -> std::io::Result<String> {
    windows::current_user_sid()
}

/// A connection opened without the `Hello` handshake. Tests use it to send raw bytes.
#[doc(hidden)]
pub type RawStream = sys::ClientStream;

/// Close a connection that sends nothing for this long.
const IDLE: Duration = Duration::from_secs(30);
/// Give up on an app that accepts but never answers (stopped, wedged, under a debugger).
const REPLY: Duration = Duration::from_secs(5);

/// Where the app listens.
#[derive(Debug, Clone)]
pub struct Endpoint {
    addr: sys::Addr,
}

impl Endpoint {
    /// The endpoint for the current OS user.
    pub fn for_current_user() -> io::Result<Endpoint> {
        Ok(Endpoint {
            addr: sys::user_addr()?,
        })
    }

    /// An isolated endpoint for tests; `tag` keeps parallel tests apart.
    pub fn for_test(tag: &str) -> io::Result<Endpoint> {
        Ok(Endpoint {
            addr: sys::test_addr(tag)?,
        })
    }

    /// The directory that holds the socket.
    #[cfg(unix)]
    pub fn socket_dir(&self) -> &std::path::Path {
        &self.addr.dir
    }
}

/// Who is on the other end of a connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Peer {
    /// What the client says it is (its `Hello`). Not proof of anything.
    pub kind: ClientKind,
    /// The connecting process, from the OS.
    pub pid: Option<u32>,
    /// That process's executable, from the OS.
    pub exe: Option<PathBuf>,
    /// The program that started it, skipping shells, from the OS. For
    /// `drakos mcp` this is the agent (Claude Code, Codex).
    pub program: Option<PathBuf>,
}

impl Peer {
    fn identify(kind: ClientKind, pid: Option<u32>) -> Peer {
        Peer {
            kind,
            pid,
            exe: pid.and_then(sys::process_exe),
            program: pid.and_then(launcher),
        }
    }
}

/// Shells sit between an agent and the commands it starts.
fn is_shell(exe: &Path) -> bool {
    let name = exe.to_string_lossy().to_ascii_lowercase();
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let stem = base.strip_suffix(".exe").unwrap_or(base);
    matches!(
        stem,
        "cmd" | "powershell" | "pwsh" | "sh" | "bash" | "zsh" | "dash" | "fish"
    )
}

/// The nearest ancestor of `pid` that isn't a shell.
fn launcher(pid: u32) -> Option<PathBuf> {
    let mut cur = pid;
    for _ in 0..4 {
        let parent = sys::parent_pid(cur)?;
        let exe = sys::process_exe(parent)?;
        if !is_shell(&exe) {
            return Some(exe);
        }
        cur = parent;
    }
    None
}

/// Answers requests after the handshake. `Hello` never reaches it.
pub trait Handler: Send + Sync + 'static {
    fn handle(&self, peer: &Peer, req: Request) -> Response;
}

#[derive(Debug, thiserror::Error)]
pub enum ServeError {
    #[error("Drakos is already running")]
    AlreadyRunning,
    #[error("the Drakos IPC folder has unsafe permissions")]
    Insecure,
    #[error("IPC error: {0}")]
    Io(#[from] io::Error),
}

#[derive(Debug, thiserror::Error)]
pub enum ConnectError {
    #[error("Drakos isn't running")]
    NotRunning,
    #[error("the Drakos endpoint isn't owned by this user")]
    ForeignServer,
    #[error("unexpected reply from Drakos")]
    Protocol,
    #[error("Drakos didn't answer")]
    Timeout,
    #[error("IPC error: {0}")]
    Io(#[from] io::Error),
}

/// Accept connections until the returned future is dropped.
pub async fn serve(endpoint: Endpoint, handler: Arc<dyn Handler>) -> Result<(), ServeError> {
    sys::serve(&endpoint.addr, move |stream| {
        let handler = handler.clone();
        // Asked now, while the connection is certainly the client's own.
        let pid = sys::peer_pid(&stream);
        tokio::spawn(handle_connection(stream, pid, handler));
    })
    .await
}

/// Connect as `client` and complete the handshake.
pub async fn connect(endpoint: &Endpoint, client: ClientKind) -> Result<Client, ConnectError> {
    connect_within(endpoint, client, REPLY).await
}

async fn connect_within(
    endpoint: &Endpoint,
    client: ClientKind,
    limit: Duration,
) -> Result<Client, ConnectError> {
    tokio::time::timeout(limit, handshake(endpoint, client, limit))
        .await
        .map_err(|_| ConnectError::Timeout)?
}

async fn handshake(
    endpoint: &Endpoint,
    client: ClientKind,
    limit: Duration,
) -> Result<Client, ConnectError> {
    let mut stream = sys::connect(&endpoint.addr).await?;
    let hello = Request::Hello {
        client,
        client_version: drakos_core::VERSION.to_string(),
        protocol: PROTOCOL,
    };
    write_frame(&mut stream, &hello)
        .await
        .map_err(|_| ConnectError::Protocol)?;
    match read_frame::<_, Response>(&mut stream).await {
        Ok(Some(Response::Hello { protocol, .. })) if protocol == PROTOCOL => {
            Ok(Client { stream, limit })
        }
        _ => Err(ConnectError::Protocol),
    }
}

/// Open a connection without the handshake.
#[doc(hidden)]
pub async fn connect_raw(endpoint: &Endpoint) -> Result<RawStream, ConnectError> {
    sys::connect(&endpoint.addr).await
}

/// A connected, greeted client.
pub struct Client {
    stream: sys::ClientStream,
    limit: Duration,
}

impl Client {
    pub async fn request(&mut self, req: Request) -> Result<Response, ConnectError> {
        let exchange = async {
            write_frame(&mut self.stream, &req)
                .await
                .map_err(|_| ConnectError::Protocol)?;
            match read_frame(&mut self.stream).await {
                Ok(Some(resp)) => Ok(resp),
                _ => Err(ConnectError::Protocol),
            }
        };
        tokio::time::timeout(self.limit, exchange)
            .await
            .map_err(|_| ConnectError::Timeout)?
    }
}

#[derive(Debug)]
enum ReadError {
    Frame,
    Io,
}

/// Read one frame. `Ok(None)` is a clean end of stream before a header.
async fn read_frame<S, T>(stream: &mut S) -> Result<Option<T>, ReadError>
where
    S: AsyncRead + Unpin,
    T: serde::de::DeserializeOwned,
{
    // A clean end is EOF before any byte of a frame; EOF inside a header or
    // body is a broken frame.
    let mut header = [0u8; 4];
    match stream.read(&mut header[..1]).await {
        Ok(0) => return Ok(None),
        Ok(_) => {}
        Err(_) => return Err(ReadError::Io),
    }
    let truncated = |e: io::Error| match e.kind() {
        io::ErrorKind::UnexpectedEof => ReadError::Frame,
        _ => ReadError::Io,
    };
    stream
        .read_exact(&mut header[1..])
        .await
        .map_err(truncated)?;
    let len = body_len(header).map_err(|_| ReadError::Frame)?;
    let mut body = vec![0u8; len];
    stream.read_exact(&mut body).await.map_err(truncated)?;
    decode(&body)
        .map(Some)
        .map_err(|_: FrameError| ReadError::Frame)
}

async fn write_frame<S, T>(stream: &mut S, msg: &T) -> io::Result<()>
where
    S: AsyncWrite + Unpin,
    T: Serialize,
{
    let bytes = encode(msg).map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
    stream.write_all(&bytes).await?;
    stream.flush().await
}

async fn reject<S: AsyncWrite + Unpin>(stream: &mut S, code: ErrorCode) {
    let _ = write_frame(stream, &Response::Error { code }).await;
    let _ = stream.shutdown().await;
}

async fn handle_connection<S>(mut stream: S, pid: Option<u32>, handler: Arc<dyn Handler>)
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let client = match tokio::time::timeout(IDLE, read_frame::<_, Request>(&mut stream)).await {
        Ok(Ok(Some(Request::Hello {
            client, protocol, ..
        }))) => {
            if protocol != PROTOCOL {
                return reject(&mut stream, ErrorCode::ProtocolMismatch).await;
            }
            client
        }
        Ok(Ok(Some(_))) => return reject(&mut stream, ErrorCode::HelloRequired).await,
        Ok(Err(ReadError::Frame)) => return reject(&mut stream, ErrorCode::BadRequest).await,
        _ => return,
    };
    let peer = Peer::identify(client, pid);
    let hello = Response::Hello {
        app_version: drakos_core::VERSION.to_string(),
        protocol: PROTOCOL,
    };
    if write_frame(&mut stream, &hello).await.is_err() {
        return;
    }
    loop {
        let req = match tokio::time::timeout(IDLE, read_frame::<_, Request>(&mut stream)).await {
            Ok(Ok(Some(Request::Hello { .. }))) => {
                return reject(&mut stream, ErrorCode::BadRequest).await;
            }
            Ok(Ok(Some(req))) => req,
            Ok(Err(ReadError::Frame)) => return reject(&mut stream, ErrorCode::BadRequest).await,
            _ => return,
        };
        let resp = handler.handle(&peer, req);
        // An answer too big for one frame is an error the client can read,
        // not a dropped connection.
        let bytes = encode(&resp).or_else(|_| {
            encode(&Response::Error {
                code: ErrorCode::TooLarge,
            })
        });
        let Ok(bytes) = bytes else { return };
        if stream.write_all(&bytes).await.is_err() || stream.flush().await.is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shells_are_skipped() {
        for s in [
            r"C:\Windows\System32\cmd.exe",
            "/bin/bash",
            "/usr/bin/pwsh",
            "PowerShell.EXE",
        ] {
            assert!(is_shell(Path::new(s)), "{s}");
        }
        for s in [r"C:\Users\a\claude.exe", "/usr/bin/node", "codex"] {
            assert!(!is_shell(Path::new(s)), "{s}");
        }
    }

    /// A server that accepts connections and never answers (a stopped or wedged app).
    async fn silent_server(tag: &str) -> Endpoint {
        let endpoint = Endpoint::for_test(tag).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            let addr = endpoint.addr.clone();
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(&addr.dir)
                .unwrap();
            let listener = tokio::net::UnixListener::bind(&addr.socket).unwrap();
            tokio::spawn(async move {
                let mut held = Vec::new();
                while let Ok((s, _)) = listener.accept().await {
                    held.push(s);
                }
            });
        }
        #[cfg(windows)]
        {
            let sid = windows::current_user_sid().unwrap();
            let mut server = windows::create_instance(&endpoint.addr, &sid, true).unwrap();
            let addr = endpoint.addr.clone();
            tokio::spawn(async move {
                let mut held = Vec::new();
                while server.connect().await.is_ok() {
                    let next = windows::create_instance(&addr, &sid, false).unwrap();
                    held.push(std::mem::replace(&mut server, next));
                }
            });
        }
        endpoint
    }

    #[tokio::test]
    async fn connect_times_out_on_a_silent_server() {
        let endpoint = silent_server("silent").await;
        let started = std::time::Instant::now();
        let result = connect_within(&endpoint, ClientKind::Cli, Duration::from_millis(300)).await;
        assert!(
            matches!(result, Err(ConnectError::Timeout)),
            "{:?}",
            result.err()
        );
        assert!(started.elapsed() < Duration::from_secs(3));
    }
}
