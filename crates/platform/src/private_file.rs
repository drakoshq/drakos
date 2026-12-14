//! Files that hold secrets outside the vault (the Emergency Kit, backups,
//! exports). They're created new, so only the current user can open them
//! (`0600` on Unix; on Windows a protected DACL for the user and SYSTEM), and
//! they reach their destination by rename, so an existing file there is
//! replaced, never written through: not even a hard link to the vault.

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Create `path`, which must not exist, readable and writable by the current
/// user only.
pub fn create_new(path: &Path) -> io::Result<File> {
    #[cfg(windows)]
    {
        crate::ipc::create_private_file(path)
    }
    #[cfg(not(windows))]
    {
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        opts.open(path)
    }
}

/// Make `dest` through a new private file beside it: `fill` writes it (by
/// handle, or by path for tools that open it themselves), then it's renamed
/// over `dest`. On failure only that new file is removed.
pub fn replace(dest: &Path, fill: impl FnOnce(&Path, File) -> io::Result<()>) -> io::Result<()> {
    let (tmp, file) = temp_beside(dest)?;
    let result = fill(&tmp, file).and_then(|()| std::fs::rename(&tmp, dest));
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Write `bytes` to `dest` as a private file (see [`replace`]).
pub fn write(dest: &Path, bytes: &[u8]) -> io::Result<()> {
    replace(dest, |_, mut f| {
        f.write_all(bytes)?;
        f.sync_all()
    })
}

/// A new, uniquely named private file in `dest`'s folder.
fn temp_beside(dest: &Path) -> io::Result<(PathBuf, File)> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let name = dest
        .file_name()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    for _ in 0..16 {
        let mut tmp = OsString::from(".");
        tmp.push(name);
        tmp.push(format!(
            ".{}-{nanos}-{}.tmp",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let tmp = dest.with_file_name(tmp);
        match create_new(&tmp) {
            Ok(file) => return Ok((tmp, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::from(io::ErrorKind::AlreadyExists))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_without_writing_through_a_hard_link() {
        let dir = tempfile::tempdir().unwrap();
        let live = dir.path().join("vault.drakos");
        std::fs::write(&live, b"live").unwrap();
        let link = dir.path().join("elsewhere.drakos");
        std::fs::hard_link(&live, &link).unwrap();
        write(&link, b"export").unwrap();
        assert_eq!(std::fs::read(&live).unwrap(), b"live");
        assert_eq!(std::fs::read(&link).unwrap(), b"export");
    }

    #[test]
    fn a_failed_fill_removes_only_its_own_file() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("kit.pdf");
        std::fs::write(&dest, b"old").unwrap();
        let other = dir.path().join(".kit.pdf.someone-else.tmp");
        std::fs::write(&other, b"theirs").unwrap();
        let err = replace(&dest, |_, _| Err(io::Error::other("boom"))).unwrap_err();
        assert_eq!(err.to_string(), "boom");
        assert_eq!(std::fs::read(&dest).unwrap(), b"old");
        assert_eq!(std::fs::read(&other).unwrap(), b"theirs");
        let left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(left.len(), 2, "no temp file left behind");
    }

    #[test]
    fn create_new_refuses_an_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x");
        std::fs::write(&p, b"keep").unwrap();
        assert_eq!(
            create_new(&p).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(std::fs::read(&p).unwrap(), b"keep");
    }

    #[cfg(unix)]
    #[test]
    fn private_files_are_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("kit.pdf");
        write(&p, b"x").unwrap();
        let mode = std::fs::metadata(&p).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    /// The file's DACL is protected and grants only the current user and SYSTEM.
    #[cfg(windows)]
    #[test]
    fn private_files_are_owner_only() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("kit.pdf");
        write(&p, b"x").unwrap();
        let sddl = crate::ipc::file_dacl_sddl(&p).unwrap();
        let me = crate::ipc::current_user_sid_string().unwrap();
        assert!(sddl.starts_with("D:P"), "{sddl}");
        let aces: Vec<&str> = sddl[3..].split(')').filter(|a| !a.is_empty()).collect();
        assert_eq!(aces.len(), 2, "{sddl}");
        // The SDDL writer shortens well-known accounts: the built-in
        // Administrator (RID 500, as on CI runners) comes out as "LA".
        let alias = me.ends_with("-500").then_some("LA");
        assert!(
            aces.iter().any(|a| a.ends_with(&format!(";;;{me}"))
                || alias.is_some_and(|al| a.ends_with(&format!(";;;{al}")))),
            "{sddl} (user {me})"
        );
        assert!(aces.iter().any(|a| a.ends_with(";;;SY")), "{sddl}");
    }
}
