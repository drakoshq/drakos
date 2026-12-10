//! The vault: the encrypted file (`store`) and, later, the model on top of it.

pub mod store;

pub use store::{Change, Header, Row, RowId, Store, Unlocked, VaultError};
