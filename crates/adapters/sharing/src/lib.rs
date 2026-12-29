//! Infrastructure adapters for the **colleagues' server** (ADR 0033).
//!
//! Implements the shared analyses port of the `choreography` crate over HTTPS, with the
//! operating system's TLS (the Windows certificate store, as `media` does), the size caps of the
//! shared analysis document (`storage`), short timeouts and a 10-minute cool-down after any
//! failure, so that the server never makes the game wait. It also keeps this computer's **server
//! access** (the server, the access key, the key's label and the sharing switch) in the access
//! file, and the **sharing queue** of analyses waiting to be offered, sent in the background.
//!
//! Only shared analyses go to the server: pose data, a title and a length. Nothing about the
//! players, the rounds or the camera ever goes through this crate. The access key is a secret:
//! no debug output shows it, and no error quotes it.

mod access_key;
mod client;
mod http;
mod invitation;
mod queue;
mod server_access;
#[cfg(test)]
mod test_folder;

pub use access_key::{AccessKey, AccessKeyError, RANDOM_SYMBOLS};
pub use client::{
    COOL_DOWN, Clock, ColleaguesClient, ConnectError, Connection, QueueError, QueueReport,
    ServerHealth, SwitchError, SystemClock,
};
pub use http::{ANALYSIS_MEDIA_TYPE, ServerApi, ServerStatus, StatusError, Timeouts};
pub use invitation::{InvitationError, ServerAddress, ServerInvitation};
pub use queue::{MAX_AGE, MAX_ENTRIES, QueuedAnalysis, SharingQueue};
pub use server_access::{
    ACCESS_FILE, AccessFileError, AccessStore, InvalidLabel, KeyLabel, MAX_LABEL_CHARS,
    ServerAccess,
};
