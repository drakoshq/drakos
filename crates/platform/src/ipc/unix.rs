//! Unix domain socket transport (macOS, Linux).

use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use tokio::net::{UnixListener, UnixStream};

use super::{ConnectError, ServeError};

pub(crate) type ClientStream = UnixStream;

#[derive(Debug, Clone)]
pub(crate) struct Addr {
    pub dir: PathBuf,
    pub socket: PathBuf,
}

impl Addr {
    fn in_dir(dir: PathBuf) -> Addr {
        let socket = dir.join("ipc.sock");
        Addr { dir, socket }
    }
}

fn uid() -> u32 {
    rustix::process::geteuid().as_raw()
}

/// The socket's folder. It comes from the user id and the OS, never from
/// environment variables: the app and a CLI started from another shell, an
/// IDE or an agent may have different `XDG_RUNTIME_DIR` or `TMPDIR`, and they
/// must find the same address.
pub(crate) fn user_addr() -> io::Result<Addr> {
    Ok(Addr::in_dir(user_dir()))
}

fn fallback_dir() -> PathBuf {
    PathBuf::from(format!("/tmp/{}-{}", drakos_core::APP_ID, uid()))
}

/// Linux: the login session's runtime folder (`/run/user/<uid>`, private to
/// the user) when there is one, else a per-user folder in /tmp.
#[cfg(not(target_os = "macos"))]
fn user_dir() -> PathBuf {
    let run = PathBuf::from(format!("/run/user/{}", uid()));
    match dir_is_private(&run) {
        Ok(true) => run.join(drakos_core::APP_ID),
        _ => fallback_dir(),
    }
}

/// macOS: the per-user temporary folder the OS keeps (what `TMPDIR` is set
/// to at login), asked of the OS rather than read from the environment.
#[cfg(target_os = "macos")]
fn user_dir() -> PathBuf {
    darwin_user_temp_dir().map_or_else(fallback_dir, |d| d.join(drakos_core::APP_ID))
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
fn darwin_user_temp_dir() -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let mut buf = vec![0u8; 1024];
    // SAFETY: buf is writable for buf.len() bytes; confstr writes at most that
    // many, NUL-terminated, and returns the length it needed (0 on error).
    let n = unsafe {
        libc::confstr(
            libc::_CS_DARWIN_USER_TEMP_DIR,
            buf.as_mut_ptr().cast(),
            buf.len(),
        )
    };
    if n == 0 || n > buf.len() {
        return None;
    }
    buf.truncate(n - 1);
    let dir = PathBuf::from(std::ffi::OsString::from_vec(buf));
    dir.is_absolute().then_some(dir)
}

pub(crate) fn test_addr(tag: &str) -> io::Result<Addr> {
    // Short names: macOS limits socket paths to 104 bytes.
    let hash = tag.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100_0000_01b3)
    });
    let dir = std::env::temp_dir().join(format!("dkt-{}-{:08x}", std::process::id(), hash as u32));
    Ok(Addr::in_dir(dir))
}

/// The directory must be a real directory (not a symlink), owned by us, mode 0700.
fn dir_is_private(dir: &Path) -> io::Result<bool> {
    let meta = std::fs::symlink_metadata(dir)?;
    Ok(meta.is_dir() && meta.uid() == uid() && meta.permissions().mode() & 0o777 == 0o700)
}

pub(crate) async fn serve<F>(addr: &Addr, mut on_conn: F) -> Result<(), ServeError>
where
    F: FnMut(UnixStream),
{
    match std::fs::DirBuilder::new().mode(0o700).create(&addr.dir) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(ServeError::Io(e)),
    }
    if !dir_is_private(&addr.dir)? {
        return Err(ServeError::Insecure);
    }
    if addr.socket.exists() {
        // Only a socket nobody answers on is stale. Any other failure (out of
        // file descriptors, say) proves nothing: never unlink a live server.
        match UnixStream::connect(&addr.socket).await {
            Ok(_) => return Err(ServeError::AlreadyRunning),
            Err(e) if e.kind() == io::ErrorKind::ConnectionRefused => {
                std::fs::remove_file(&addr.socket)?;
            }
            Err(e) => return Err(ServeError::Io(e)),
        }
    }
    let listener = UnixListener::bind(&addr.socket)?;
    loop {
        match listener.accept().await {
            Ok((stream, _)) => on_conn(stream),
            Err(_) => tokio::time::sleep(std::time::Duration::from_millis(50)).await,
        }
    }
}

pub(crate) async fn connect(addr: &Addr) -> Result<UnixStream, ConnectError> {
    match dir_is_private(&addr.dir) {
        Ok(true) => {}
        Ok(false) => return Err(ConnectError::ForeignServer),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(ConnectError::NotRunning),
        Err(e) => return Err(ConnectError::Io(e)),
    }
    UnixStream::connect(&addr.socket)
        .await
        .map_err(|e| match e.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused => ConnectError::NotRunning,
            _ => ConnectError::Io(e),
        })
}

// ---- Who connected ---------------------------------------------------------

/// The process on the other end of the socket, as the kernel reports it.
pub(crate) fn peer_pid(stream: &UnixStream) -> Option<u32> {
    let pid = stream.peer_cred().ok()?.pid()?;
    u32::try_from(pid).ok().filter(|&p| p != 0)
}

/// The full path of a process's executable. Linux only for now: macOS needs
/// `proc_pidpath`, which arrives with the macOS hardware check.
pub(crate) fn process_exe(pid: u32) -> Option<PathBuf> {
    if cfg!(target_os = "linux") {
        std::fs::read_link(format!("/proc/{pid}/exe")).ok()
    } else {
        None
    }
}

/// The process that started `pid` (Linux: field 4 of `/proc/<pid>/stat`).
pub(crate) fn parent_pid(pid: u32) -> Option<u32> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The command name is in parentheses and may contain spaces.
    let after = &stat[stat.rfind(')')? + 1..];
    let ppid: u32 = after.split_whitespace().nth(1)?.parse().ok()?;
    (ppid != 0 && ppid != pid).then_some(ppid)
}

// Linux only: macOS takes its address from confstr, not the environment.
#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn the_address_ignores_the_environment() {
        let before = user_addr().unwrap().socket;
        let old = std::env::var_os("XDG_RUNTIME_DIR");
        // SAFETY: no other test in this crate reads XDG_RUNTIME_DIR.
        #[allow(unsafe_code)]
        unsafe {
            std::env::set_var("XDG_RUNTIME_DIR", "/somewhere/else");
        }
        let after = user_addr().unwrap().socket;
        #[allow(unsafe_code)]
        unsafe {
            match old {
                Some(v) => std::env::set_var("XDG_RUNTIME_DIR", v),
                None => std::env::remove_var("XDG_RUNTIME_DIR"),
            }
        }
        assert_eq!(before, after);
        assert!(after.starts_with("/run/user/") || after.starts_with("/tmp/"));
    }
}
