//! Drakos OS adapters: the IPC transport, the keychain, the clipboard and sleep
//! detection. Biometrics arrive with release prep.

#[cfg(feature = "desktop")]
pub mod clipboard;
pub mod ipc;
#[cfg(feature = "desktop")]
pub mod keychain;
pub mod sleep;
