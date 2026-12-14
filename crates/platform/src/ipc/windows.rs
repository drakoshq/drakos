//! Named pipe transport (Windows).
//!
//! The pipe's DACL grants only the current user, remote clients are rejected,
//! and the first instance is created with FILE_FLAG_FIRST_PIPE_INSTANCE so a
//! squatter can't pre-create the name. Clients check the server process runs
//! as the current user before sending anything.
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::io;
use std::os::windows::io::{AsRawHandle, RawHandle};
use std::ptr;
use std::time::Duration;

use tokio::net::windows::named_pipe::{
    ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_INSUFFICIENT_BUFFER,
    ERROR_PIPE_BUSY, FILETIME, HANDLE, INVALID_HANDLE_VALUE, LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo,
    SDDL_REVISION_1, SE_KERNEL_OBJECT,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
    SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Pipes::{GetNamedPipeClientProcessId, GetNamedPipeServerProcessId};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetProcessTimes, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};

use super::{ConnectError, ServeError};

pub(crate) type ClientStream = NamedPipeClient;

#[derive(Debug, Clone)]
pub(crate) struct Addr {
    pub name: String,
}

pub(crate) fn user_addr() -> io::Result<Addr> {
    Ok(Addr {
        name: format!(
            r"\\.\pipe\{}-ipc-{}",
            drakos_core::APP_ID,
            current_user_sid()?
        ),
    })
}

pub(crate) fn test_addr(tag: &str) -> io::Result<Addr> {
    Ok(Addr {
        name: format!(
            r"\\.\pipe\{}-test-{}-{tag}-{}",
            drakos_core::APP_ID,
            std::process::id(),
            current_user_sid()?
        ),
    })
}

/// Closes a kernel handle on drop.
struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: the handle came from a successful Open* call and is closed once.
        unsafe { CloseHandle(self.0) };
    }
}

/// Frees memory allocated by the system with LocalAlloc.
struct LocalMem(*mut c_void);

impl Drop for LocalMem {
    fn drop(&mut self) {
        // SAFETY: the pointer came from a Convert* API that documents LocalFree.
        unsafe { LocalFree(self.0) };
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The user SID of a token, as an `S-1-5-…` string.
fn token_user_sid(token: HANDLE) -> io::Result<String> {
    let mut len = 0u32;
    // SAFETY: a null buffer with length 0 asks for the required size.
    let ok = unsafe { GetTokenInformation(token, TokenUser, ptr::null_mut(), 0, &mut len) };
    if ok == 0
        && io::Error::last_os_error().raw_os_error() != Some(ERROR_INSUFFICIENT_BUFFER as i32)
    {
        return Err(io::Error::last_os_error());
    }
    // u64 storage keeps TOKEN_USER (which holds pointers) aligned.
    let mut buf = vec![0u64; (len as usize).div_ceil(8)];
    // SAFETY: buf is at least `len` bytes and lives across the call.
    if unsafe { GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), len, &mut len) } == 0
    {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the call succeeded, so buf starts with a valid TOKEN_USER.
    let sid = unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    // buf (which holds the SID) stays alive until sid_string returns.
    sid_string(sid)
}

/// A SID as an `S-1-5-…` string. `sid` must point to a valid SID for the call.
fn sid_string(sid: PSID) -> io::Result<String> {
    let mut wide: *mut u16 = ptr::null_mut();
    // SAFETY: the caller guarantees sid is valid; wide receives a LocalAlloc string.
    if unsafe { ConvertSidToStringSidW(sid, &mut wide) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let _free = LocalMem(wide.cast());
    // SAFETY: wide is a NUL-terminated UTF-16 string owned by _free.
    let units = unsafe {
        let mut n = 0;
        while *wide.add(n) != 0 {
            n += 1;
        }
        std::slice::from_raw_parts(wide, n)
    };
    String::from_utf16(units).map_err(|_| io::Error::from(io::ErrorKind::InvalidData))
}

pub(crate) fn current_user_sid() -> io::Result<String> {
    let mut token: HANDLE = ptr::null_mut();
    // SAFETY: GetCurrentProcess returns a pseudo-handle; token receives a new handle.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let token = OwnedHandle(token);
    token_user_sid(token.0)
}

fn process_user_sid(pid: u32) -> io::Result<String> {
    // SAFETY: plain query-only open of another process by id.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return Err(io::Error::last_os_error());
    }
    let process = OwnedHandle(process);
    let mut token: HANDLE = ptr::null_mut();
    // SAFETY: process is a valid handle with query rights.
    if unsafe { OpenProcessToken(process.0, TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let token = OwnedHandle(token);
    token_user_sid(token.0)
}

/// The owner SID recorded in a kernel object's security descriptor.
pub(crate) fn pipe_owner_sid(handle: RawHandle) -> io::Result<String> {
    let mut owner: PSID = ptr::null_mut();
    let mut sd: PSECURITY_DESCRIPTOR = ptr::null_mut();
    // SAFETY: handle is a live pipe handle; owner points into sd, which we free after use.
    let rc = unsafe {
        GetSecurityInfo(
            handle,
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &mut owner,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            &mut sd,
        )
    };
    if rc != 0 {
        return Err(io::Error::from_raw_os_error(rc as i32));
    }
    let _free = LocalMem(sd);
    sid_string(owner)
}

/// Both the pipe's owner and the process serving it must be the current user.
/// The owner can't be set to another user's SID without privileges a squatter
/// lacks; the process check alone could be fooled by process-ID reuse.
fn verify_server(client: &NamedPipeClient) -> Result<(), ConnectError> {
    let me = current_user_sid()?;
    let owner = pipe_owner_sid(client.as_raw_handle()).map_err(|_| ConnectError::ForeignServer)?;
    check_owner(&owner, &me)?;
    let mut pid = 0u32;
    // SAFETY: the client handle is valid for the lifetime of `client`.
    if unsafe { GetNamedPipeServerProcessId(client.as_raw_handle(), &mut pid) } == 0 {
        return Err(ConnectError::Io(io::Error::last_os_error()));
    }
    let server_sid = process_user_sid(pid).map_err(|_| ConnectError::ForeignServer)?;
    check_owner(&server_sid, &me)
}

pub(crate) fn check_owner(server_sid: &str, current_sid: &str) -> Result<(), ConnectError> {
    if server_sid == current_sid {
        Ok(())
    } else {
        Err(ConnectError::ForeignServer)
    }
}

/// A security descriptor owned by `sid` that grants GENERIC_ALL to `sid` only, with a protected DACL.
struct OwnerOnly {
    sd: LocalMem,
}

impl OwnerOnly {
    fn new(sid: &str) -> io::Result<OwnerOnly> {
        let sddl = to_wide(&format!("O:{sid}D:P(A;;GA;;;{sid})"));
        let mut sd: PSECURITY_DESCRIPTOR = ptr::null_mut();
        // SAFETY: sddl is NUL-terminated; sd receives a LocalAlloc descriptor.
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(OwnerOnly { sd: LocalMem(sd) })
    }

    fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.sd.0,
            bInheritHandle: 0,
        }
    }
}

pub(crate) fn create_instance(addr: &Addr, sid: &str, first: bool) -> io::Result<NamedPipeServer> {
    let sd = OwnerOnly::new(sid)?;
    let mut attrs = sd.attributes();
    let mut opts = ServerOptions::new();
    opts.first_pipe_instance(first).reject_remote_clients(true);
    // SAFETY: attrs and the descriptor it points to outlive this call.
    unsafe {
        opts.create_with_security_attributes_raw(
            &addr.name,
            (&mut attrs as *mut SECURITY_ATTRIBUTES).cast(),
        )
    }
}

pub(crate) async fn serve<F>(addr: &Addr, mut on_conn: F) -> Result<(), ServeError>
where
    F: FnMut(NamedPipeServer),
{
    let sid = current_user_sid()?;
    let mut server = create_instance(addr, &sid, true).map_err(|e| {
        if e.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) {
            ServeError::AlreadyRunning
        } else {
            ServeError::Io(e)
        }
    })?;
    loop {
        if server.connect().await.is_err() {
            server = create_instance(addr, &sid, false)?;
            continue;
        }
        let next = create_instance(addr, &sid, false)?;
        on_conn(std::mem::replace(&mut server, next));
    }
}

// ---- Who connected ---------------------------------------------------------

/// The process on the other end of a server pipe, as the kernel reports it.
pub(crate) fn peer_pid(server: &NamedPipeServer) -> Option<u32> {
    let mut pid = 0u32;
    // SAFETY: the server handle is valid for the lifetime of `server`.
    let ok = unsafe { GetNamedPipeClientProcessId(server.as_raw_handle(), &mut pid) };
    (ok != 0 && pid != 0).then_some(pid)
}

fn open_query(pid: u32) -> Option<OwnedHandle> {
    // SAFETY: plain query-only open of another process by id.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    (!process.is_null()).then(|| OwnedHandle(process))
}

/// The full path of a process's executable.
pub(crate) fn process_exe(pid: u32) -> Option<std::path::PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let process = open_query(pid)?;
    let mut buf = vec![0u16; 32_768];
    let mut len = buf.len() as u32;
    // SAFETY: buf holds `len` UTF-16 units; the call writes at most that many.
    let ok = unsafe {
        QueryFullProcessImageNameW(process.0, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len)
    };
    if ok == 0 {
        return None;
    }
    buf.truncate(len as usize);
    Some(std::ffi::OsString::from_wide(&buf).into())
}

fn created_at(pid: u32) -> Option<u64> {
    let process = open_query(pid)?;
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: process has query rights; the four outputs live across the call.
    let ok =
        unsafe { GetProcessTimes(process.0, &mut created, &mut exited, &mut kernel, &mut user) };
    (ok != 0).then(|| (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
}

/// The process that started `pid`. A parent id can be reused after the parent
/// exits, so a "parent" that started after its child is no parent.
pub(crate) fn parent_pid(pid: u32) -> Option<u32> {
    // SAFETY: a process snapshot; the handle is closed by OwnedHandle.
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap == INVALID_HANDLE_VALUE || snap.is_null() {
        return None;
    }
    let snap = OwnedHandle(snap);
    // SAFETY: PROCESSENTRY32W is plain data; all zeroes is a valid start.
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
    // SAFETY: snap is a valid snapshot and entry.dwSize is set.
    let mut more = unsafe { Process32FirstW(snap.0, &mut entry) } != 0;
    let mut parent = None;
    while more {
        if entry.th32ProcessID == pid {
            parent = Some(entry.th32ParentProcessID);
            break;
        }
        // SAFETY: as above.
        more = unsafe { Process32NextW(snap.0, &mut entry) } != 0;
    }
    let parent = parent.filter(|&p| p != 0 && p != pid)?;
    match (created_at(parent), created_at(pid)) {
        (Some(p), Some(c)) if p <= c => Some(parent),
        _ => None,
    }
}

pub(crate) async fn connect(addr: &Addr) -> Result<NamedPipeClient, ConnectError> {
    connect_with(addr, verify_server).await
}

/// Open the pipe, then run `verify` before returning it, so nothing is sent to an unverified server.
async fn connect_with<V>(addr: &Addr, verify: V) -> Result<NamedPipeClient, ConnectError>
where
    V: Fn(&NamedPipeClient) -> Result<(), ConnectError>,
{
    let mut attempts = 0;
    let client = loop {
        match ClientOptions::new().open(&addr.name) {
            Ok(client) => break client,
            Err(e) if e.raw_os_error() == Some(ERROR_FILE_NOT_FOUND as i32) => {
                return Err(ConnectError::NotRunning);
            }
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) && attempts < 100 => {
                attempts += 1;
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            Err(e) => return Err(ConnectError::Io(e)),
        }
    };
    verify(&client)?;
    Ok(client)
}

/// A new file (it must not exist) that only the current user and SYSTEM can
/// open: a protected DACL, set as the file is created, so there's no moment
/// when the folder's inherited permissions apply.
pub(crate) fn create_private_file(path: &std::path::Path) -> io::Result<std::fs::File> {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::FromRawHandle;
    use windows_sys::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE};
    use windows_sys::Win32::Storage::FileSystem::{CREATE_NEW, CreateFileW, FILE_ATTRIBUTE_NORMAL};

    let sid = current_user_sid()?;
    let sddl = to_wide(&format!("D:P(A;;FA;;;{sid})(A;;FA;;;SY)"));
    let mut sd: PSECURITY_DESCRIPTOR = ptr::null_mut();
    // SAFETY: sddl is NUL-terminated; sd receives a LocalAlloc descriptor.
    let ok = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut sd,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    let sd = LocalMem(sd);
    let attrs = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0,
        bInheritHandle: 0,
    };
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: wide is NUL-terminated; attrs and the descriptor outlive the call.
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            0,
            &attrs,
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL,
            ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a fresh handle from CreateFileW, owned by the File from here on.
    Ok(unsafe { std::fs::File::from_raw_handle(handle as RawHandle) })
}

/// A file's DACL as SDDL (tests).
#[cfg(test)]
pub(crate) fn file_dacl_sddl(path: &std::path::Path) -> io::Result<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, GetNamedSecurityInfoW, SE_FILE_OBJECT,
    };
    use windows_sys::Win32::Security::DACL_SECURITY_INFORMATION;

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut sd: PSECURITY_DESCRIPTOR = ptr::null_mut();
    // SAFETY: wide is NUL-terminated; sd is freed below.
    let rc = unsafe {
        GetNamedSecurityInfoW(
            wide.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            &mut sd,
        )
    };
    if rc != 0 {
        return Err(io::Error::from_raw_os_error(rc as i32));
    }
    let _sd = LocalMem(sd);
    let mut text: *mut u16 = ptr::null_mut();
    // SAFETY: sd is a valid descriptor; text receives a LocalAlloc string.
    let ok = unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            sd,
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &mut text,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    let _text = LocalMem(text.cast());
    let mut n = 0;
    // SAFETY: text is NUL-terminated.
    while unsafe { *text.add(n) } != 0 {
        n += 1;
    }
    // SAFETY: n units were just read.
    String::from_utf16(unsafe { std::slice::from_raw_parts(text, n) })
        .map_err(|_| io::Error::from(io::ErrorKind::InvalidData))
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW as SidToString;
    use windows_sys::Win32::Security::{
        ACCESS_ALLOWED_ACE, ACL, ACL_SIZE_INFORMATION, AclSizeInformation,
        DACL_SECURITY_INFORMATION, GetAce, GetAclInformation, GetSecurityDescriptorControl,
        SE_DACL_PROTECTED,
    };

    #[tokio::test]
    async fn pipe_owner_is_current_user() {
        let addr = test_addr("owner").unwrap();
        let sid = current_user_sid().unwrap();
        let server = create_instance(&addr, &sid, true).unwrap();
        assert_eq!(pipe_owner_sid(server.as_raw_handle()).unwrap(), sid);
    }

    #[tokio::test]
    async fn refuses_before_sending_when_verification_fails() {
        use tokio::io::AsyncReadExt;
        let addr = test_addr("verify").unwrap();
        let sid = current_user_sid().unwrap();
        let mut server = create_instance(&addr, &sid, true).unwrap();
        let accept = tokio::spawn(async move {
            server.connect().await.unwrap();
            let mut buf = Vec::new();
            let read = server.read_to_end(&mut buf).await.map_err(|e| e.kind());
            (buf, read)
        });
        let result = connect_with(&addr, |_| Err(ConnectError::ForeignServer)).await;
        assert!(matches!(result, Err(ConnectError::ForeignServer)));
        // Nothing arrived, and the pipe just closed (EOF or a broken pipe).
        let (buf, read) = accept.await.unwrap();
        assert!(buf.is_empty(), "client sent {} bytes", buf.len());
        assert!(
            matches!(read, Ok(0) | Err(std::io::ErrorKind::BrokenPipe)),
            "{read:?}"
        );
    }

    #[test]
    fn refuses_foreign_pipe_owner() {
        assert!(check_owner("S-1-5-21-1-2-3-1001", "S-1-5-21-1-2-3-1001").is_ok());
        assert!(matches!(
            check_owner("S-1-5-21-1-2-3-500", "S-1-5-21-1-2-3-1001"),
            Err(ConnectError::ForeignServer)
        ));
    }

    #[tokio::test]
    async fn pipe_dacl_grants_only_current_user() {
        let addr = test_addr("dacl").unwrap();
        let sid = current_user_sid().unwrap();
        let server = create_instance(&addr, &sid, true).unwrap();
        let mut dacl: *mut ACL = ptr::null_mut();
        let mut sd: PSECURITY_DESCRIPTOR = ptr::null_mut();
        // SAFETY: server handle is valid; outputs are written by the call.
        let rc = unsafe {
            GetSecurityInfo(
                server.as_raw_handle(),
                SE_KERNEL_OBJECT,
                DACL_SECURITY_INFORMATION,
                ptr::null_mut(),
                ptr::null_mut(),
                &mut dacl,
                ptr::null_mut(),
                &mut sd,
            )
        };
        assert_eq!(rc, 0);
        let _free = LocalMem(sd);
        let mut control = 0u16;
        let mut rev = 0u32;
        // SAFETY: sd is valid until _free drops.
        assert_ne!(
            unsafe { GetSecurityDescriptorControl(sd, &mut control, &mut rev) },
            0
        );
        assert_ne!(control & SE_DACL_PROTECTED, 0, "DACL is protected");
        let mut info: ACL_SIZE_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: dacl points into sd.
        assert_ne!(
            unsafe {
                GetAclInformation(
                    dacl,
                    (&mut info as *mut ACL_SIZE_INFORMATION).cast(),
                    std::mem::size_of::<ACL_SIZE_INFORMATION>() as u32,
                    AclSizeInformation,
                )
            },
            0
        );
        assert_eq!(info.AceCount, 1, "exactly one ACE");
        let mut ace: *mut c_void = ptr::null_mut();
        // SAFETY: index 0 exists (AceCount == 1).
        assert_ne!(unsafe { GetAce(dacl, 0, &mut ace) }, 0);
        // SAFETY: the only ACE in an `A;;GA;;;SID` DACL is ACCESS_ALLOWED_ACE.
        let sid_ptr = unsafe {
            (&(*ace.cast::<ACCESS_ALLOWED_ACE>()).SidStart as *const u32)
                .cast_mut()
                .cast()
        };
        let mut wide: *mut u16 = ptr::null_mut();
        // SAFETY: sid_ptr points to the SID stored inline in the ACE.
        assert_ne!(unsafe { SidToString(sid_ptr, &mut wide) }, 0);
        let _w = LocalMem(wide.cast());
        let ace_sid = unsafe {
            let mut n = 0;
            while *wide.add(n) != 0 {
                n += 1;
            }
            String::from_utf16(std::slice::from_raw_parts(wide, n)).unwrap()
        };
        assert_eq!(ace_sid, sid);
        drop(server);
    }
}
