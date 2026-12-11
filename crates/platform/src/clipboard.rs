//! Copying a secret: kept out of clipboard history and cloud sync, and cleared
//! after a delay, but only if the clipboard still holds what we put there.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ClipError {
    #[error("Clipboard not available")]
    Unavailable,
}

/// One long-lived system clipboard handle: on Linux the copying process has to
/// keep serving the contents, so the handle lives as long as the app.
pub struct Clipboard {
    inner: Arc<Mutex<Option<arboard::Clipboard>>>,
    /// Hash of the last value we copied, so quitting can clear it early.
    last: Mutex<Option<[u8; 32]>>,
}

/// Clear the clipboard if it still holds the value with this hash.
fn clear_if(cb: &mut arboard::Clipboard, want: &[u8; 32]) {
    let now = cb.get_text().map(Zeroizing::new);
    if now.is_ok_and(|t| digest(&t) == *want) {
        let _ = cb.clear();
    }
}

fn lock(m: &Mutex<Option<arboard::Clipboard>>) -> MutexGuard<'_, Option<arboard::Clipboard>> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Compare by hash, so the value isn't kept in memory while waiting to clear.
fn digest(s: &str) -> [u8; 32] {
    Sha256::digest(s.as_bytes()).into()
}

fn set_excluded(cb: &mut arboard::Clipboard, value: &str) -> Result<(), arboard::Error> {
    #[cfg(windows)]
    {
        use arboard::SetExtWindows;
        cb.set()
            .exclude_from_history()
            .exclude_from_cloud()
            .text(value)
    }
    #[cfg(target_os = "macos")]
    {
        use arboard::SetExtApple;
        cb.set().exclude_from_history().text(value)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use arboard::SetExtLinux;
        cb.set().exclude_from_history().text(value)
    }
}

impl Clipboard {
    pub fn new() -> Self {
        Clipboard {
            inner: Arc::new(Mutex::new(None)),
            last: Mutex::new(None),
        }
    }

    /// Copy `value`, marked so clipboard history and cloud sync skip it, then clear
    /// it after `clear_after` if it's still there.
    pub fn copy_secret(&self, value: &str, clear_after: Duration) -> Result<(), ClipError> {
        {
            let mut guard = lock(&self.inner);
            if guard.is_none() {
                *guard = Some(arboard::Clipboard::new().map_err(|_| ClipError::Unavailable)?);
            }
            let cb = guard.as_mut().ok_or(ClipError::Unavailable)?;
            set_excluded(cb, value).map_err(|_| ClipError::Unavailable)?;
        }
        let want = digest(value);
        *self.last.lock().unwrap_or_else(PoisonError::into_inner) = Some(want);
        let inner = Arc::clone(&self.inner);
        std::thread::Builder::new()
            .name("drakos-clipboard-clear".into())
            .spawn(move || {
                std::thread::sleep(clear_after);
                if let Some(cb) = lock(&inner).as_mut() {
                    clear_if(cb, &want);
                }
            })
            .map_err(|_| ClipError::Unavailable)?;
        Ok(())
    }

    /// On quit: the clear timers die with the process, so clear our last copy
    /// now if it's still on the clipboard. Something the user copied stays.
    pub fn clear_now_if_ours(&self) {
        let Some(want) = self
            .last
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        else {
            return;
        };
        if let Some(cb) = lock(&self.inner).as_mut() {
            clear_if(cb, &want);
        }
    }
}

impl Default for Clipboard {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::Clipboard;
    use std::time::Duration;

    /// Windows clipboard history and cloud sync skip data that carries these formats.
    #[cfg(windows)]
    #[allow(unsafe_code)]
    fn excluded_from_history() -> bool {
        use windows_sys::Win32::System::DataExchange::{
            IsClipboardFormatAvailable, RegisterClipboardFormatW,
        };
        let has = |name: &str| {
            let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
            // SAFETY: `wide` is a NUL-terminated UTF-16 string that outlives the call.
            let id = unsafe { RegisterClipboardFormatW(wide.as_ptr()) };
            // SAFETY: plain query of a registered format id.
            id != 0 && unsafe { IsClipboardFormatAvailable(id) } != 0
        };
        has("CanIncludeInClipboardHistory") && has("CanUploadToCloudClipboard")
    }

    fn read() -> String {
        arboard::Clipboard::new()
            .unwrap()
            .get_text()
            .unwrap_or_default()
    }

    #[test]
    #[cfg_attr(
        not(windows),
        ignore = "needs a desktop clipboard; runs on Windows CI and locally"
    )]
    fn copy_then_clear_only_if_unchanged() {
        let clip = Clipboard::new();
        let wait = Duration::from_millis(400);

        clip.copy_secret("drakos-test-value-1", wait).unwrap();
        assert_eq!(read(), "drakos-test-value-1");
        #[cfg(windows)]
        assert!(
            excluded_from_history(),
            "Windows history and cloud markers are on the clipboard"
        );
        std::thread::sleep(wait * 3);
        assert_eq!(read(), "", "cleared after the delay");

        clip.copy_secret("drakos-test-value-2", wait).unwrap();
        arboard::Clipboard::new()
            .unwrap()
            .set_text("something the user copied")
            .unwrap();
        std::thread::sleep(wait * 3);
        assert_eq!(
            read(),
            "something the user copied",
            "left alone once the user copied something else"
        );

        // A second copy before the first clears: the first timer must not clear the second.
        clip.copy_secret("drakos-test-value-3", wait).unwrap();
        std::thread::sleep(wait / 2);
        clip.copy_secret("drakos-test-value-4", wait * 4).unwrap();
        std::thread::sleep(wait * 2);
        assert_eq!(read(), "drakos-test-value-4");
        std::thread::sleep(wait * 3);
        assert_eq!(read(), "");

        // Quitting before the timer: clear now, but only our own copy.
        clip.copy_secret("drakos-test-value-5", Duration::from_secs(600))
            .unwrap();
        clip.clear_now_if_ours();
        assert_eq!(read(), "", "cleared on quit");
        clip.copy_secret("drakos-test-value-6", Duration::from_secs(600))
            .unwrap();
        arboard::Clipboard::new()
            .unwrap()
            .set_text("the user's own text")
            .unwrap();
        clip.clear_now_if_ours();
        assert_eq!(read(), "the user's own text");
    }
}
