//! The user PATH, so terminals and agents can run `drakos` by name.
//!
//! On Windows it lives in `HKCU\Environment\Path`: entries separated by `;`,
//! some written with variables (`%USERPROFILE%\bin`) that Windows expands
//! when it builds a process's PATH. The pure helpers decide the new value:
//! they add or remove our folder and keep every other character as it was.
//! The Windows side reads and writes the value whole, of any length, and
//! keeps its registry type, so variables stay unexpanded.

/// Whether a PATH entry names `dir`: case-insensitive, ignoring quotes and
/// trailing backslashes. An entry written with variables counts when it
/// expands to `dir`. Empty entries never match.
fn names_dir(entry: &str, dir: &str, expand: &dyn Fn(&str) -> String) -> bool {
    // Windows drops the quotes in an entry (`"C:\Program Files\x"`).
    let norm = |s: &str| s.replace('"', "").trim_end_matches('\\').to_lowercase();
    let dir = norm(dir);
    let same = |e: &str| !norm(e).is_empty() && norm(e) == dir;
    same(entry) || (entry.contains('%') && same(&expand(entry)))
}

/// The entries of `path`, split at `;` outside quotes, as written.
fn entries(path: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut start, mut quoted) = (0, false);
    for (i, c) in path.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => {
                out.push(&path[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&path[start..]);
    out
}

/// A folder that can be written as one PATH entry: no `;` (it would split
/// into two) and no `"`.
pub fn is_valid_entry(dir: &str) -> bool {
    !dir.trim_end_matches('\\').is_empty() && !dir.contains([';', '"'])
}

/// Whether `dir` is one of the entries of `path`.
pub fn contains(path: &str, dir: &str, expand: &dyn Fn(&str) -> String) -> bool {
    entries(path).iter().any(|e| names_dir(e, dir, expand))
}

/// `path` with `dir` added at the end, or `None` when it's already there (or
/// `dir` can't be one entry). Everything before it is kept exactly.
pub fn with_dir(path: &str, dir: &str, expand: &dyn Fn(&str) -> String) -> Option<String> {
    if !is_valid_entry(dir) || contains(path, dir, expand) {
        return None;
    }
    let sep = if path.is_empty() || path.ends_with(';') {
        ""
    } else {
        ";"
    };
    Some(format!("{path}{sep}{dir}"))
}

/// `path` without the entries that name `dir`, or `None` when there are none.
/// Every other entry, empty ones included, is kept exactly and in order.
pub fn without_dir(path: &str, dir: &str, expand: &dyn Fn(&str) -> String) -> Option<String> {
    if !contains(path, dir, expand) {
        return None;
    }
    let kept: Vec<&str> = entries(path)
        .into_iter()
        .filter(|e| !names_dir(e, dir, expand))
        .collect();
    Some(kept.join(";"))
}

#[cfg(windows)]
pub use windows::{add, is_on_path, remove};

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows {
    use std::io;
    use std::ptr;

    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS};
    use windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW;
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_EXPAND_SZ,
        REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey, RegCreateKeyExW, RegOpenKeyExW,
        RegQueryValueExW, RegSetValueExW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
    };

    const ENVIRONMENT: &str = "Environment";
    const PATH: &str = "Path";

    /// Add `dir` to the user PATH. `Ok(false)`: it was already there.
    pub fn add(dir: &str) -> io::Result<bool> {
        if !super::is_valid_entry(dir) {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        change(ENVIRONMENT, |path| super::with_dir(path, dir, &expand))
    }

    /// Remove `dir` from the user PATH. `Ok(false)`: it wasn't there.
    pub fn remove(dir: &str) -> io::Result<bool> {
        change(ENVIRONMENT, |path| super::without_dir(path, dir, &expand))
    }

    /// Whether `dir` is on the user PATH (the registry value, not this
    /// process's PATH, which may be older).
    pub fn is_on_path(dir: &str) -> io::Result<bool> {
        let path = read(ENVIRONMENT)?.map(|(v, _)| v).unwrap_or_default();
        Ok(super::contains(&path, dir, &expand))
    }

    /// Held while PATH is read, changed and written, so two Drakos processes
    /// (installer, `drakos path`) can't each write over the other's change.
    struct PathLock(windows_sys::Win32::Foundation::HANDLE);

    impl PathLock {
        fn acquire() -> io::Result<PathLock> {
            use windows_sys::Win32::Foundation::{CloseHandle, WAIT_ABANDONED, WAIT_OBJECT_0};
            use windows_sys::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
            let name = wide(r"Local\dev.drakos.desktop.user-path");
            // SAFETY: `name` is NUL-terminated; default security, not owned yet.
            let handle = unsafe { CreateMutexW(ptr::null(), 0, name.as_ptr()) };
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: a valid mutex handle; 30 s is far longer than an edit.
            match unsafe { WaitForSingleObject(handle, 30_000) } {
                WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(PathLock(handle)),
                _ => {
                    // SAFETY: the handle came from CreateMutexW above.
                    unsafe { CloseHandle(handle) };
                    Err(io::Error::from(io::ErrorKind::TimedOut))
                }
            }
        }
    }

    impl Drop for PathLock {
        fn drop(&mut self) {
            use windows_sys::Win32::Foundation::CloseHandle;
            use windows_sys::Win32::System::Threading::ReleaseMutex;
            // SAFETY: this thread owns the mutex; the handle is closed once.
            unsafe {
                ReleaseMutex(self.0);
                CloseHandle(self.0);
            }
        }
    }

    /// Apply `f` to the PATH value under `HKCU\<subkey>`, keeping its type,
    /// and tell running programs the environment changed.
    pub(super) fn change(subkey: &str, f: impl FnOnce(&str) -> Option<String>) -> io::Result<bool> {
        let _lock = PathLock::acquire()?;
        // A missing value is an empty PATH; Windows creates it as REG_EXPAND_SZ.
        let (path, kind) = read(subkey)?.unwrap_or((String::new(), REG_EXPAND_SZ));
        let Some(new) = f(&path) else {
            return Ok(false);
        };
        write(subkey, &new, kind)?;
        if subkey == ENVIRONMENT {
            broadcast();
        }
        Ok(true)
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn check(code: u32) -> io::Result<()> {
        if code == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(code as i32))
        }
    }

    /// An open registry key, closed on drop.
    struct Key(HKEY);

    impl Drop for Key {
        fn drop(&mut self) {
            // SAFETY: `self.0` is a key this process opened and hasn't closed.
            unsafe { RegCloseKey(self.0) };
        }
    }

    /// Open `HKCU\<subkey>`: for reading only, or (creating it if missing)
    /// for reading and writing. `None`: it doesn't exist and wasn't created.
    fn open(subkey: &str, write: bool) -> io::Result<Option<Key>> {
        let name = wide(subkey);
        let mut key: HKEY = ptr::null_mut();
        let code = if write {
            // SAFETY: `name` is NUL-terminated and `key` is a valid out pointer.
            unsafe {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    name.as_ptr(),
                    0,
                    ptr::null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_QUERY_VALUE | KEY_SET_VALUE,
                    ptr::null(),
                    &mut key,
                    ptr::null_mut(),
                )
            }
        } else {
            // SAFETY: as above.
            unsafe {
                RegOpenKeyExW(
                    HKEY_CURRENT_USER,
                    name.as_ptr(),
                    0,
                    KEY_QUERY_VALUE,
                    &mut key,
                )
            }
        };
        if code == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        check(code)?;
        Ok(Some(Key(key)))
    }

    /// The PATH value under `HKCU\<subkey>` and its type, whole, or `None` if
    /// it isn't set.
    pub(super) fn read(subkey: &str) -> io::Result<Option<(String, u32)>> {
        let Some(key) = open(subkey, false)? else {
            return Ok(None);
        };
        let name = wide(PATH);
        let mut kind = 0u32;
        let mut bytes = 0u32;
        // SAFETY: a size query: no data pointer, valid out pointers.
        let code = unsafe {
            RegQueryValueExW(
                key.0,
                name.as_ptr(),
                ptr::null(),
                &mut kind,
                ptr::null_mut(),
                &mut bytes,
            )
        };
        if code == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        check(code)?;
        // The value can grow between the two calls: retry with the new size.
        let buf = loop {
            let mut buf = vec![0u16; (bytes as usize).div_ceil(2) + 1];
            let mut got = (buf.len() * 2) as u32;
            // SAFETY: `buf` holds `got` bytes, and the other pointers are valid.
            let code = unsafe {
                RegQueryValueExW(
                    key.0,
                    name.as_ptr(),
                    ptr::null(),
                    &mut kind,
                    buf.as_mut_ptr().cast(),
                    &mut got,
                )
            };
            if code == ERROR_MORE_DATA {
                bytes = got;
                continue;
            }
            check(code)?;
            buf.truncate((got as usize).div_ceil(2));
            break buf;
        };
        if kind != REG_SZ && kind != REG_EXPAND_SZ {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the PATH value isn't text, so Drakos leaves it alone",
            ));
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        // Strict decoding: a lossy one would rewrite entries we didn't add.
        let path = String::from_utf16(&buf[..end]).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "the PATH value isn't valid text, so Drakos leaves it alone",
            )
        })?;
        Ok(Some((path, kind)))
    }

    /// Write the PATH value under `HKCU\<subkey>` with the given type.
    pub(super) fn write(subkey: &str, value: &str, kind: u32) -> io::Result<()> {
        let key = open(subkey, true)?.ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        let name = wide(PATH);
        let data = wide(value);
        let bytes = u32::try_from(data.len() * 2)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "PATH too long"))?;
        // SAFETY: `data` holds `bytes` bytes, NUL-terminated as the type requires.
        check(unsafe { RegSetValueExW(key.0, name.as_ptr(), 0, kind, data.as_ptr().cast(), bytes) })
    }

    /// `s` with its `%VARIABLES%` expanded, or `s` itself if that fails.
    pub(super) fn expand(s: &str) -> String {
        let src = wide(s);
        // SAFETY: a size query with no output buffer.
        let need = unsafe { ExpandEnvironmentStringsW(src.as_ptr(), ptr::null_mut(), 0) };
        if need == 0 {
            return s.to_string();
        }
        let mut out = vec![0u16; need as usize];
        // SAFETY: `out` holds `need` characters.
        let got = unsafe { ExpandEnvironmentStringsW(src.as_ptr(), out.as_mut_ptr(), need) };
        if got == 0 || got > need {
            return s.to_string();
        }
        let end = out.iter().position(|&c| c == 0).unwrap_or(out.len());
        String::from_utf16(&out[..end]).unwrap_or_else(|_| s.to_string())
    }

    /// Tell running programs (Explorer, so new terminals) the environment
    /// changed. A hung window doesn't hold us up.
    fn broadcast() {
        let what = wide(ENVIRONMENT);
        let mut result = 0usize;
        // SAFETY: `what` is NUL-terminated and outlives the call, which
        // returns within the timeout.
        unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                0,
                what.as_ptr() as isize,
                SMTO_ABORTIFHUNG,
                5000,
                &mut result,
            )
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none(s: &str) -> String {
        s.to_string()
    }

    const DIR: &str = r"C:\Users\me\AppData\Local\Drakos\bin";

    #[test]
    fn matches_case_insensitively_and_ignores_trailing_backslash() {
        let path = r"C:\Windows;c:\users\ME\appdata\local\drakos\BIN\;C:\x";
        assert!(contains(path, DIR, &none));
        assert!(!contains(r"C:\Windows;C:\x", DIR, &none));
        assert!(!contains(
            r"C:\Users\me\AppData\Local\Drakos\bin2",
            DIR,
            &none
        ));
        assert!(!contains("", DIR, &none));
    }

    #[test]
    fn matches_an_entry_written_with_variables() {
        let expand = |s: &str| s.replace("%LOCALAPPDATA%", r"C:\Users\me\AppData\Local");
        assert!(contains(r"%LOCALAPPDATA%\Drakos\bin", DIR, &expand));
        assert!(!contains(r"%LOCALAPPDATA%\Other\bin", DIR, &expand));
    }

    #[test]
    fn adds_at_the_end_keeping_everything_else() {
        let path = r"%USERPROFILE%\x;C:\a;;C:\b";
        assert_eq!(
            with_dir(path, DIR, &none).as_deref(),
            Some(format!(r"%USERPROFILE%\x;C:\a;;C:\b;{DIR}").as_str())
        );
        assert_eq!(with_dir(r"C:\a;", DIR, &none), Some(format!(r"C:\a;{DIR}")));
        assert_eq!(with_dir("", DIR, &none), Some(DIR.to_string()));
    }

    #[test]
    fn adding_twice_changes_nothing() {
        let once = with_dir(r"C:\a", DIR, &none).unwrap();
        assert_eq!(with_dir(&once, DIR, &none), None);
        let upper = format!(r"C:\a;{}\", DIR.to_uppercase());
        assert_eq!(with_dir(&upper, DIR, &none), None);
    }

    #[test]
    fn never_adds_an_empty_entry() {
        assert_eq!(with_dir(r"C:\a", "", &none), None);
        assert_eq!(with_dir(r"C:\a", r"\", &none), None);
    }

    #[test]
    fn removes_only_our_entry() {
        let path = format!(r"%USERPROFILE%\x;C:\a;;{DIR};C:\b;{DIR}\");
        assert_eq!(
            without_dir(&path, DIR, &none).as_deref(),
            Some(r"%USERPROFILE%\x;C:\a;;C:\b")
        );
        assert_eq!(without_dir(DIR, DIR, &none).as_deref(), Some(""));
        assert_eq!(without_dir(r"C:\a;C:\b", DIR, &none), None);
        let near = format!(r"{DIR}2;C:\a");
        assert_eq!(without_dir(&near, DIR, &none), None);
    }

    #[test]
    fn add_then_remove_restores_the_value() {
        for path in ["", r"C:\a", r"C:\a;", r";C:\a;;%X%\b"] {
            let added = with_dir(path, DIR, &none).unwrap();
            let removed = without_dir(&added, DIR, &none).unwrap();
            // Adding to a value ending in `;` doesn't add a separator, so
            // removing leaves the value without that one trailing `;`.
            assert_eq!(removed.trim_end_matches(';'), path.trim_end_matches(';'));
        }
    }

    #[test]
    fn quoted_entries_match_and_keep_their_text() {
        let path = r#"C:\a;"C:\Program Files\Drakos\bin";"C:\x;y""#;
        let dir = r"C:\Program Files\Drakos\bin";
        assert!(contains(path, dir, &none));
        assert_eq!(with_dir(path, dir, &none), None, "no duplicate");
        assert_eq!(
            without_dir(path, dir, &none).unwrap(),
            r#"C:\a;"C:\x;y""#,
            "a quoted entry with a ; is one entry, kept as written"
        );
    }

    #[test]
    fn a_folder_with_a_semicolon_or_quote_isnt_added() {
        assert!(!is_valid_entry(r"C:\tools;extra\bin"));
        assert!(!is_valid_entry(r#"C:\"x""#));
        assert_eq!(with_dir(r"C:\a", r"C:\tools;extra\bin", &none), None);
        assert!(is_valid_entry(r"C:\Program Files\Drakos\bin"));
    }

    #[test]
    fn long_values_are_kept_whole() {
        let entries: Vec<String> = (0..300).map(|i| format!(r"C:\tools\t{i:04}")).collect();
        let path = entries.join(";");
        assert!(path.len() > 3000);
        let added = with_dir(&path, DIR, &none).unwrap();
        assert!(added.starts_with(&path));
        assert_eq!(without_dir(&added, DIR, &none).unwrap(), path);
    }

    /// The registry side, against a scratch key under `HKCU\Software` (never
    /// the real `Environment` key), deleted afterwards.
    #[cfg(windows)]
    mod registry {
        use super::super::windows::{change, expand, read, write};
        use super::DIR;
        use windows_sys::Win32::System::Registry::{
            HKEY_CURRENT_USER, REG_EXPAND_SZ, REG_SZ, RegDeleteTreeW,
        };

        struct Scratch(String);

        impl Scratch {
            fn new(tag: &str) -> Self {
                let nanos = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos();
                Scratch(format!(
                    r"Software\drakos-test-user-path-{tag}-{}-{nanos}",
                    std::process::id()
                ))
            }
        }

        impl Drop for Scratch {
            #[allow(unsafe_code)]
            fn drop(&mut self) {
                let name: Vec<u16> = self.0.encode_utf16().chain([0]).collect();
                // SAFETY: `name` is NUL-terminated.
                unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, name.as_ptr()) };
            }
        }

        fn add(key: &Scratch) -> bool {
            change(&key.0, |p| super::with_dir(p, DIR, &expand)).unwrap()
        }

        fn remove(key: &Scratch) -> bool {
            change(&key.0, |p| super::without_dir(p, DIR, &expand)).unwrap()
        }

        #[test]
        fn keeps_expand_sz_and_unexpanded_variables() {
            let key = Scratch::new("expand");
            write(&key.0, r"%USERPROFILE%\x;C:\a", REG_EXPAND_SZ).unwrap();
            assert!(add(&key));
            let (value, kind) = read(&key.0).unwrap().unwrap();
            assert_eq!(value, format!(r"%USERPROFILE%\x;C:\a;{DIR}"));
            assert_eq!(kind, REG_EXPAND_SZ);
            assert!(!add(&key));
            assert!(remove(&key));
            assert_eq!(
                read(&key.0).unwrap().unwrap(),
                (r"%USERPROFILE%\x;C:\a".to_string(), REG_EXPAND_SZ)
            );
            assert!(!remove(&key));
        }

        #[test]
        fn keeps_reg_sz() {
            let key = Scratch::new("sz");
            write(&key.0, r"C:\a", REG_SZ).unwrap();
            assert!(add(&key));
            assert_eq!(read(&key.0).unwrap().unwrap().1, REG_SZ);
        }

        #[test]
        fn creates_a_missing_value_as_expand_sz() {
            let key = Scratch::new("missing");
            assert_eq!(read(&key.0).unwrap(), None);
            assert!(add(&key));
            assert_eq!(
                read(&key.0).unwrap().unwrap(),
                (DIR.to_string(), REG_EXPAND_SZ)
            );
        }

        /// Overlapping edits (two installers, or `drakos path` twice) both land.
        #[test]
        fn concurrent_edits_dont_lose_each_other() {
            let key = Scratch::new("race");
            write(&key.0, r"C:\a", REG_EXPAND_SZ).unwrap();
            let threads: Vec<_> = (0..8)
                .map(|i| {
                    let k = key.0.clone();
                    std::thread::spawn(move || {
                        let dir = format!(r"C:\race\t{i}");
                        change(&k, |p| super::with_dir(p, &dir, &expand)).unwrap()
                    })
                })
                .collect();
            for t in threads {
                assert!(t.join().unwrap());
            }
            let value = read(&key.0).unwrap().unwrap().0;
            for i in 0..8 {
                assert!(value.contains(&format!(r"C:\race\t{i}")), "{value}");
            }
        }

        #[test]
        fn handles_values_of_any_length() {
            let key = Scratch::new("long");
            let long: Vec<String> = (0..2000).map(|i| format!(r"C:\tools\t{i:05}")).collect();
            let long = long.join(";");
            assert!(long.len() > 20_000);
            write(&key.0, &long, REG_EXPAND_SZ).unwrap();
            assert!(add(&key));
            assert_eq!(read(&key.0).unwrap().unwrap().0, format!("{long};{DIR}"));
            assert!(remove(&key));
            assert_eq!(read(&key.0).unwrap().unwrap().0, long);
        }
    }
}
