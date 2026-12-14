//! The vault: the encrypted file (`store`), the records on top of it (`model`)
//! and `.env` parsing (`dotenv`).

pub mod dotenv;
pub mod model;
pub mod store;

pub use model::tasks;
pub use model::{
    Actor, Env, EnvCounts, EnvPreview, EnvSet, FolderCount, HistoryEntry, Inherited, Kind,
    LoginCounts, LoginDetail, LoginInput, LoginSummary, LoginUrl, LoginsView, MAX_PICTURE_BYTES,
    MAX_URLS, MatchRule, ModelError, OtpView, PasswordVersion, PreviewEntry, PreviewStatus,
    Profile, ProjectNode, STRONG_SCORE, Scorer, SearchLogin, SearchSecret, SecretDetail, SecretRow,
    SecretsView, Settings, TotpChange, Vault, VersionRef,
};
pub use store::{Change, Header, InboxRow, Row, RowId, Store, Unlocked, VaultError, owner_only};
