//! The colleagues' server (ADR 0033): an optional, self-hosted server that keeps shared
//! analyses for the teachers the product owner invites.
//!
//! - [`http`]: the `/v1` API, thin handlers over the application layer;
//! - [`AnalysisService`]: the use cases (who is calling, find, download, store, browse), over
//!   the ports of [`ports`];
//! - [`SqliteIndex`] and [`FileAnalysisStore`]: the adapters, an SQLite index and immutable
//!   gzip files under the data folder;
//! - [`Admin`]: the admin command (keys, analyses, backup, statistics); there is no admin over
//!   HTTP;
//! - [`LocalServer`]: the server in-process, for the tests of the app's adapter;
//! - [`check_health`]: the container's health check, a request to the server on this machine.
//!
//! Uploads are checked with the same codec and domain invariants as the app's local store
//! (`storage::decode_analysis`). The server holds no data about students. Its log lines never
//! hold an address, a key, a label or a title.

mod access_key;
mod admin;
mod app;
mod calendar;
mod file_store;
mod health;
pub mod http;
mod limits;
mod local;
pub mod ports;
mod service;
mod sqlite_index;
#[cfg(test)]
mod test_support;

pub use access_key::{AccessKey, AccessKeyError, RANDOM_SYMBOLS};
pub use admin::{
    Admin, AdminError, Backup, Invitation, PublicHost, PublicHostError, analyses_table,
    analysis_key, keys_table, stats_text,
};
pub use app::{DataDir, StartError, Storage, api, recover, serve, shutdown_signal};
pub use calendar::UnixTime;
pub use file_store::FileAnalysisStore;
pub use health::{HEALTH_TIMEOUT, HealthError, check_health, probe_address};
pub use limits::{Action, FailedAuthentications, KeyLimits, RetryAfter};
pub use local::LocalServer;
pub use service::{
    AnalysisService, DEFAULT_QUOTA_BYTES, Recovery, ServiceError, StoredAnalysis, Teacher,
    UploadError,
};
pub use sqlite_index::SqliteIndex;
