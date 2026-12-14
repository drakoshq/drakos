//! Copying a secret: kept out of clipboard history and cloud sync, and cleared
//! after a delay, but only if the clipboard still holds what we put there.
//!
//! One worker thread does the clearing. It starts before the first copy, so a
//! copy is never left without its clear. Each copy replaces the pending clear,
//! so an earlier deadline never clears a later copy, even of the same value.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ClipError {
    #[error("Clipboard not available")]
    Unavailable,
}

/// What a clear attempt found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cleared {
    /// Our value was there and is gone.
    Yes,
    /// Something else is on the clipboard now; it was left alone.
    NotOurs,
    /// The clipboard was busy (another program had it open) or the clear failed.
    Busy,
}

/// How long the worker keeps retrying a busy clipboard after the deadline.
const RETRY_FOR: Duration = Duration::from_secs(30);
const RETRY_EVERY: Duration = Duration::from_millis(250);

struct Pending {
    want: [u8; 32],
    at: Instant,
}

struct Shared {
    /// One long-lived system clipboard handle: on Linux the copying process has
    /// to keep serving the contents, so the handle lives as long as the app.
    cb: Mutex<Option<arboard::Clipboard>>,
    /// The clear for the latest copy. Set while `cb` is held, with the write.
    pending: Mutex<Option<Pending>>,
    /// The copy the worker is clearing now (past its deadline, maybe waiting
    /// for a busy clipboard). Quit can still clear it until the worker is done.
    retiring: Mutex<Option<[u8; 32]>>,
    wake: Condvar,
}

pub struct Clipboard {
    shared: Arc<Shared>,
    worker: OnceLock<()>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Clear the clipboard if it still holds the value with this hash.
fn clear_if(cb: &mut arboard::Clipboard, want: &[u8; 32]) -> Cleared {
    match cb.get_text().map(Zeroizing::new) {
        Ok(t) if digest(&t) == *want => match cb.clear() {
            Ok(()) => Cleared::Yes,
            Err(_) => Cleared::Busy,
        },
        Ok(_) | Err(arboard::Error::ContentNotAvailable) => Cleared::NotOurs,
        Err(_) => Cleared::Busy,
    }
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

/// Wait for the pending deadline, then clear, retrying while the clipboard is
/// busy. A newer copy replaces the pending clear and wins.
fn run_worker(shared: &Shared) {
    loop {
        let want = {
            let mut pending = lock(&shared.pending);
            loop {
                match pending.as_ref() {
                    None => {
                        pending = shared
                            .wake
                            .wait(pending)
                            .unwrap_or_else(PoisonError::into_inner);
                    }
                    Some(p) if Instant::now() < p.at => {
                        let left = p.at - Instant::now();
                        pending = shared
                            .wake
                            .wait_timeout(pending, left)
                            .unwrap_or_else(PoisonError::into_inner)
                            .0;
                    }
                    Some(p) => {
                        let want = p.want;
                        // Handed over under the same lock: never a moment
                        // when quit can't see this copy.
                        *lock(&shared.retiring) = Some(want);
                        *pending = None;
                        break want;
                    }
                }
            }
        };
        let give_up = Instant::now() + RETRY_FOR;
        loop {
            let outcome = {
                let mut cb = lock(&shared.cb);
                // A copy made since we took this clear has its own; leave it.
                if lock(&shared.pending).is_some() {
                    break;
                }
                match cb.as_mut() {
                    Some(cb) => clear_if(cb, &want),
                    None => Cleared::NotOurs,
                }
            };
            if outcome != Cleared::Busy || Instant::now() >= give_up {
                break;
            }
            std::thread::sleep(RETRY_EVERY);
        }
        let mut retiring = lock(&shared.retiring);
        if *retiring == Some(want) {
            *retiring = None;
        }
    }
}

impl Clipboard {
    pub fn new() -> Self {
        Clipboard {
            shared: Arc::new(Shared {
                cb: Mutex::new(None),
                pending: Mutex::new(None),
                retiring: Mutex::new(None),
                wake: Condvar::new(),
            }),
            worker: OnceLock::new(),
        }
    }

    fn start_worker(&self) -> Result<(), ClipError> {
        if self.worker.get().is_some() {
            return Ok(());
        }
        let shared = Arc::clone(&self.shared);
        std::thread::Builder::new()
            .name("drakos-clipboard-clear".into())
            .spawn(move || run_worker(&shared))
            .map_err(|_| ClipError::Unavailable)?;
        let _ = self.worker.set(());
        Ok(())
    }

    /// Copy `value`, marked so clipboard history and cloud sync skip it, then clear
    /// it after `clear_after` if it's still there.
    pub fn copy_secret(&self, value: &str, clear_after: Duration) -> Result<(), ClipError> {
        // The worker exists before anything is copied: no copy without its clear.
        self.start_worker()?;
        let mut guard = lock(&self.shared.cb);
        if guard.is_none() {
            *guard = Some(arboard::Clipboard::new().map_err(|_| ClipError::Unavailable)?);
        }
        let cb = guard.as_mut().ok_or(ClipError::Unavailable)?;
        set_excluded(cb, value).map_err(|_| ClipError::Unavailable)?;
        // Recorded while the clipboard is still held, so overlapping copies
        // can't leave the record pointing at a value that isn't there.
        *lock(&self.shared.pending) = Some(Pending {
            want: digest(value),
            at: Instant::now() + clear_after,
        });
        self.shared.wake.notify_all();
        Ok(())
    }

    /// On quit: clear our pending copy now if it's still on the clipboard,
    /// retrying briefly if another program has it open. Something the user
    /// copied stays.
    pub fn clear_now_if_ours(&self) -> Cleared {
        let mut cb = lock(&self.shared.cb);
        // The latest copy: still waiting for its deadline, or past it and
        // being cleared by the worker (which may be waiting out a busy
        // clipboard). Only ever cleared if it's still on the clipboard.
        let want = match lock(&self.shared.pending).take() {
            Some(p) => p.want,
            None => match lock(&self.shared.retiring).take() {
                Some(w) => w,
                None => return Cleared::NotOurs,
            },
        };
        let Some(cb) = cb.as_mut() else {
            return Cleared::NotOurs;
        };
        let give_up = Instant::now() + Duration::from_secs(2);
        loop {
            let outcome = clear_if(cb, &want);
            if outcome != Cleared::Busy || Instant::now() >= give_up {
                return outcome;
            }
            std::thread::sleep(Duration::from_millis(100));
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

    /// The tests share the one system clipboard: one at a time.
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn turn() -> std::sync::MutexGuard<'static, ()> {
        ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn read() -> String {
        arboard::Clipboard::new()
            .unwrap()
            .get_text()
            .unwrap_or_default()
    }

    // These two use the real system clipboard, so a plain `cargo test` on a
    // developer's machine would overwrite what they copied. CI runs them on
    // Windows with `cargo test -p drakos-platform -- --ignored clipboard::`.
    #[test]
    #[ignore = "uses the real clipboard: CI runs it (cargo test -p drakos-platform -- --ignored clipboard::)"]
    fn copy_then_clear_only_if_unchanged() {
        let _turn = turn();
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

        // The same value copied again: the first deadline must not clear the second copy.
        clip.copy_secret("drakos-test-value-7", wait).unwrap();
        std::thread::sleep(wait / 2);
        clip.copy_secret("drakos-test-value-7", wait * 4).unwrap();
        std::thread::sleep(wait * 2);
        assert_eq!(
            read(),
            "drakos-test-value-7",
            "the second copy keeps its own time"
        );
        std::thread::sleep(wait * 3);
        assert_eq!(read(), "");
    }

    /// Another program holds the clipboard open past the deadline: the clear
    /// waits for it, then still happens.
    #[test]
    #[cfg(windows)]
    #[ignore = "uses the real clipboard: CI runs it (cargo test -p drakos-platform -- --ignored clipboard::)"]
    #[allow(unsafe_code)]
    fn a_busy_clipboard_is_cleared_once_free() {
        let _turn = turn();
        use windows_sys::Win32::System::DataExchange::{CloseClipboard, OpenClipboard};
        let clip = Clipboard::new();
        let wait = Duration::from_millis(300);
        clip.copy_secret("drakos-test-value-busy", wait).unwrap();
        // SAFETY: opened and closed on this thread; no window handle needed.
        assert_ne!(unsafe { OpenClipboard(std::ptr::null_mut()) }, 0);
        std::thread::sleep(wait * 4);
        // SAFETY: this thread opened it above.
        unsafe { CloseClipboard() };
        std::thread::sleep(Duration::from_millis(1500));
        assert_eq!(read(), "", "cleared once the clipboard was free");
    }
}
