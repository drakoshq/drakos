//! The vault: the encrypted file (`store`), the records on top of it (`model`)
//! and `.env` parsing (`dotenv`).

pub mod dotenv;
pub mod model;
pub mod store;

pub use model::tasks;
pub use model::{
    Actor, Env, EnvCounts, EnvPreview, EnvSet, HistoryEntry, Inherited, Kind, MAX_PICTURE_BYTES,
    ModelError, PreviewEntry, PreviewStatus, Profile, ProjectNode, SearchSecret, SecretDetail,
    SecretRow, SecretsView, Settings, Vault, VersionRef,
};
pub use store::{Change, Header, InboxRow, Row, RowId, Store, Unlocked, VaultError};
