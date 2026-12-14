//! Drakos core: vault format, items and the IPC message types.
//! No UI and no OS code lives here.

pub mod agent;
pub mod crypto;
pub mod generate;
pub mod ipc;
pub mod totp;
pub mod vault;

/// The one name every OS-level identifier derives from (app ID, keychain
/// service, native-messaging host, extension name).
pub const APP_ID: &str = "drakos";
/// Product name as people see it.
pub const APP_NAME: &str = "Drakos";
/// Version shared by every crate in the workspace.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
