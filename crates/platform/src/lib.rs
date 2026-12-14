//! Drakos OS adapters: the IPC transport, the keychain, the clipboard, sleep
//! detection and the user PATH. Biometrics arrive with release prep.

#[cfg(feature = "desktop")]
pub mod clipboard;
pub mod ipc;
#[cfg(feature = "desktop")]
pub mod keychain;
pub mod private_file;
pub mod sleep;
pub mod user_path;
