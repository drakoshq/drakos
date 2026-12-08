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

/// A connection opened without the `Hello` handshake. Tests use it to send raw bytes.
#[doc(hidden)]
pub type RawStream = sys::ClientStream;

/// Close a connection that sends nothing for this long.
const IDLE: Duration = Duration::from_secs(30);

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

/// Answers requests after the handshake. `Hello` never reaches it.
pub trait Handler: Send + Sync + 'static {
    fn handle(&self, client: ClientKind, req: Request) -> Response;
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
    #[error("IPC error: {0}")]
    Io(#[from] io::Error),
}

/// Accept connections until the returned future is dropped.
pub async fn serve(endpoint: Endpoint, handler: Arc<dyn Handler>) -> Result<(), ServeError> {
    sys::serve(&endpoint.addr, move |stream| {
        let handler = handler.clone();
        tokio::spawn(handle_connection(stream, handler));
    })
    .await
}

/// Connect as `client` and complete the handshake.
pub async fn connect(endpoint: &Endpoint, client: ClientKind) -> Result<Client, ConnectError> {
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
        Ok(Some(Response::Hello { protocol, .. })) if protocol == PROTOCOL => Ok(Client { stream }),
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
}

impl Client {
    pub async fn request(&mut self, req: Request) -> Result<Response, ConnectError> {
        write_frame(&mut self.stream, &req)
            .await
            .map_err(|_| ConnectError::Protocol)?;
        match read_frame(&mut self.stream).await {
            Ok(Some(resp)) => Ok(resp),
            _ => Err(ConnectError::Protocol),
        }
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
    let mut header = [0u8; 4];
    match stream.read_exact(&mut header).await {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(_) => return Err(ReadError::Io),
    }
    let len = body_len(header).map_err(|_| ReadError::Frame)?;
    let mut body = vec![0u8; len];
    stream
        .read_exact(&mut body)
        .await
        .map_err(|_| ReadError::Io)?;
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

async fn handle_connection<S>(mut stream: S, handler: Arc<dyn Handler>)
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
        let resp = handler.handle(client, req);
        if write_frame(&mut stream, &resp).await.is_err() {
            return;
        }
    }
}
