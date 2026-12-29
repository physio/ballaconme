//! The ports of the server's application layer: the index of keys and analyses, the store of
//! analysis files and the clock. The adapters are [`crate::SqliteIndex`],
//! [`crate::AnalysisFiles`] and [`SystemClock`].

use core::fmt;
use core::time::Duration;
use std::collections::BTreeSet;
use std::io::{self, Read};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use choreography::{
    AnalysisKey, CommunitySearch, ProfileId, Sha256Digest, ShareDate, VideoSourceId, VideoTitle,
};

use crate::calendar::UnixTime;

/// What tells the time. The server reads it through this port, so that tests can move it.
pub trait Clock: Send + Sync {
    /// The current instant.
    fn now(&self) -> UnixTime;
}

/// The computer's clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> UnixTime {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        UnixTime::from_secs(secs)
    }
}

/// A clock that only moves when told: for tests, and for the in-process server.
#[derive(Debug, Default)]
pub struct ManualClock(AtomicU64);

impl ManualClock {
    /// A clock showing `now`.
    #[must_use]
    pub fn new(now: UnixTime) -> Self {
        Self(AtomicU64::new(now.secs()))
    }

    /// Moves the clock `secs` seconds forward.
    pub fn advance(&self, secs: u64) {
        self.0.fetch_add(secs, Ordering::SeqCst);
    }
}

impl Clock for ManualClock {
    fn now(&self) -> UnixTime {
        UnixTime::from_secs(self.0.load(Ordering::SeqCst))
    }
}

/// The id of an access key in the index. Never in the API or a log line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KeyId(pub i64);

impl fmt::Display for KeyId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Why a label is not a key label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyLabelError {
    /// Nothing is left once trimmed.
    Empty,
    /// More than [`KeyLabel::MAX_CHARS`] characters.
    TooLong,
    /// A control character, such as a line break.
    ControlCharacter,
}

impl fmt::Display for KeyLabelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "the label is empty"),
            Self::TooLong => write!(
                f,
                "the label is longer than {} characters",
                KeyLabel::MAX_CHARS
            ),
            Self::ControlCharacter => write!(f, "the label holds a control character"),
        }
    }
}

impl std::error::Error for KeyLabelError {}

/// The label the product owner gives an access key: initials with the school, such as
/// "MG – Liceo X". One line, trimmed, at most [`MAX_CHARS`](Self::MAX_CHARS) characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyLabel(String);

impl KeyLabel {
    /// The most characters of a label.
    pub const MAX_CHARS: usize = 60;

    /// The label `text`, trimmed.
    ///
    /// # Errors
    ///
    /// Returns a [`KeyLabelError`] for an empty label, a label longer than
    /// [`MAX_CHARS`](Self::MAX_CHARS) characters, or one with a control character.
    pub fn new(text: &str) -> Result<Self, KeyLabelError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(KeyLabelError::Empty);
        }
        if text.chars().any(char::is_control) {
            return Err(KeyLabelError::ControlCharacter);
        }
        if text.chars().count() > Self::MAX_CHARS {
            return Err(KeyLabelError::TooLong);
        }
        Ok(Self(text.to_owned()))
    }

    /// The label.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// One access key, as the index keeps it: never the key itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessKeyRecord {
    /// Its id.
    pub id: KeyId,
    /// Its label, `None` once the product owner made the server forget it.
    pub label: Option<KeyLabel>,
    /// The day it was made.
    pub made_on: ShareDate,
    /// The day it was revoked, if it was.
    pub revoked_on: Option<ShareDate>,
    /// The month it was last used, `YYYY-MM`, if it was.
    pub last_used: Option<String>,
    /// How many analyses it uploaded that are still stored.
    pub uploads: u64,
}

impl AccessKeyRecord {
    /// Whether the key still opens the server.
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.revoked_on.is_none()
    }
}

/// One stored analysis, as the index keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisRecord {
    /// Its analysis key.
    pub key: AnalysisKey,
    /// The id of its analysis profile.
    pub profile: ProfileId,
    /// Its video.
    pub source: VideoSourceId,
    /// Its video title.
    pub title: VideoTitle,
    /// The length of its video.
    pub duration: Duration,
    /// The size of its gzip file.
    pub bytes: u64,
    /// The SHA-256 of its gzip file.
    pub sha256: Sha256Digest,
    /// The access key that uploaded it: for the product owner only, never in the API.
    pub uploaded_by: KeyId,
    /// The day it was stored.
    pub shared_on: ShareDate,
    /// How many times it was downloaded.
    pub downloads: u64,
    /// Whether the product owner hid it: then it is never listed or served.
    pub hidden: bool,
}

/// One page of visible analyses of a profile, and how many there are in all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexPage {
    /// How many visible analyses of the profile match, in all pages.
    pub total: u64,
    /// The analyses of the page, the most recently shared first, ties going to the key.
    pub analyses: Vec<AnalysisRecord>,
}

/// What the index counts, for the `stats` command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct IndexStats {
    /// Access keys that still open the server.
    pub active_keys: u64,
    /// Revoked access keys.
    pub revoked_keys: u64,
    /// Stored analyses, hidden ones included.
    pub analyses: u64,
    /// Hidden analyses.
    pub hidden: u64,
    /// The analysis profiles with at least one stored analysis.
    pub profiles: u64,
    /// The size of every stored analysis file.
    pub bytes: u64,
    /// Downloads of every stored analysis.
    pub downloads: u64,
}

/// Why the index failed. Its text holds no key, label or title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexError {
    /// An analysis of this key is already stored.
    AlreadyStored,
    /// The database failed. Holds its explanation.
    Database(String),
}

impl fmt::Display for IndexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyStored => write!(f, "the analysis is already stored"),
            Self::Database(detail) => write!(f, "the index failed: {detail}"),
        }
    }
}

impl std::error::Error for IndexError {}

/// The index of access keys and stored analyses.
pub trait AnalysisIndex: Send + Sync {
    /// Adds an access key of SHA-256 `hash`, labelled `label`, made on `made_on`.
    ///
    /// # Errors
    ///
    /// Returns an [`IndexError`] when the database fails.
    fn add_key(
        &self,
        hash: Sha256Digest,
        label: &KeyLabel,
        made_on: ShareDate,
    ) -> Result<KeyId, IndexError>;

    /// The access key of SHA-256 `hash`, revoked or not.
    ///
    /// # Errors
    ///
    /// Returns an [`IndexError`] when the database fails.
    fn key_by_hash(&self, hash: Sha256Digest) -> Result<Option<AccessKeyRecord>, IndexError>;

    /// Records that key `id` was used in `month` (`YYYY-MM`).
    ///
    /// # Errors
    ///
    /// Returns an [`IndexError`] when the database fails.
    fn touch_key(&self, id: KeyId, month: &str) -> Result<(), IndexError>;

    /// Every access key, by id.
    ///
    /// # Errors
    ///
    /// Returns an [`IndexError`] when the database fails.
    fn keys(&self) -> Result<Vec<AccessKeyRecord>, IndexError>;

    /// Revokes key `id` on `day`, unless it already is. Returns whether the key exists.
    ///
    /// # Errors
    ///
    /// Returns an [`IndexError`] when the database fails.
    fn revoke_key(&self, id: KeyId, day: ShareDate) -> Result<bool, IndexError>;

    /// Erases the label of key `id`. Returns whether the key exists.
    ///
    /// # Errors
    ///
    /// Returns an [`IndexError`] when the database fails.
    fn forget_key(&self, id: KeyId) -> Result<bool, IndexError>;

    /// Whether an analysis of `key` is stored, hidden or not.
    ///
    /// # Errors
    ///
    /// Returns an [`IndexError`] when the database fails.
    fn contains(&self, key: AnalysisKey) -> Result<bool, IndexError>;

    /// The analysis of `key`, hidden or not.
    ///
    /// # Errors
    ///
    /// Returns an [`IndexError`] when the database fails.
    fn analysis(&self, key: AnalysisKey) -> Result<Option<AnalysisRecord>, IndexError>;

    /// Adds `record`.
    ///
    /// # Errors
    ///
    /// Returns [`IndexError::AlreadyStored`] when its key is already stored.
    fn insert(&self, record: &AnalysisRecord) -> Result<(), IndexError>;

    /// Counts one download of `key`.
    ///
    /// # Errors
    ///
    /// Returns an [`IndexError`] when the database fails.
    fn count_download(&self, key: AnalysisKey) -> Result<(), IndexError>;

    /// The visible analyses of `profile` whose folded title holds `search`, if any, skipping
    /// `offset` and at most `limit` of them.
    ///
    /// # Errors
    ///
    /// Returns an [`IndexError`] when the database fails.
    fn page(
        &self,
        profile: ProfileId,
        search: Option<&CommunitySearch>,
        offset: u64,
        limit: u32,
    ) -> Result<IndexPage, IndexError>;

    /// The size of every stored analysis file, hidden ones included.
    ///
    /// # Errors
    ///
    /// Returns an [`IndexError`] when the database fails.
    fn total_bytes(&self) -> Result<u64, IndexError>;

    /// Every stored analysis, or only those `uploaded_by` uploaded, the most recently shared
    /// first.
    ///
    /// # Errors
    ///
    /// Returns an [`IndexError`] when the database fails.
    fn analyses(&self, uploaded_by: Option<KeyId>) -> Result<Vec<AnalysisRecord>, IndexError>;

    /// The keys of every stored analysis.
    ///
    /// # Errors
    ///
    /// Returns an [`IndexError`] when the database fails.
    fn analysis_keys(&self) -> Result<BTreeSet<AnalysisKey>, IndexError>;

    /// Hides or shows the analysis of `key`. Returns whether it is stored.
    ///
    /// # Errors
    ///
    /// Returns an [`IndexError`] when the database fails.
    fn set_hidden(&self, key: AnalysisKey, hidden: bool) -> Result<bool, IndexError>;

    /// Removes the analysis of `key`. Returns whether it was stored.
    ///
    /// # Errors
    ///
    /// Returns an [`IndexError`] when the database fails.
    fn remove(&self, key: AnalysisKey) -> Result<bool, IndexError>;

    /// What the index counts.
    ///
    /// # Errors
    ///
    /// Returns an [`IndexError`] when the database fails.
    fn stats(&self) -> Result<IndexStats, IndexError>;

    /// Copies the whole index into the new file `to`, while it is in use.
    ///
    /// # Errors
    ///
    /// Returns an [`IndexError`] when the database or the copy fails.
    fn back_up(&self, to: &Path) -> Result<(), IndexError>;
}

/// What a start-up clean-up of the analysis files removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CleanUp {
    /// Temporary files of writes that never finished.
    pub temporaries: u64,
    /// Analysis files the index does not know.
    pub orphans: u64,
}

/// Where the gzip files of the analyses are kept, one immutable file per analysis.
pub trait AnalysisStore: Send + Sync {
    /// Writes `gzip` as the file of `key`, whole or not at all.
    ///
    /// # Errors
    ///
    /// Returns the I/O error when the file cannot be written.
    fn write(&self, key: AnalysisKey, gzip: &[u8]) -> io::Result<()>;

    /// The file of `key`, if there is one.
    ///
    /// # Errors
    ///
    /// Returns the I/O error when the file exists but cannot be opened.
    fn open(&self, key: AnalysisKey) -> io::Result<Option<Box<dyn Read + Send>>>;

    /// Whether there is a file of `key`.
    fn exists(&self, key: AnalysisKey) -> bool;

    /// Deletes the file of `key`, if there is one.
    ///
    /// # Errors
    ///
    /// Returns the I/O error when the file cannot be deleted.
    fn remove(&self, key: AnalysisKey) -> io::Result<()>;

    /// Deletes the temporary files and the files whose key `known` does not hold.
    ///
    /// # Errors
    ///
    /// Returns the I/O error when the folder cannot be read.
    fn clean_up(&self, known: &BTreeSet<AnalysisKey>) -> io::Result<CleanUp>;

    /// Copies into the folder `to` the files of `keys` it does not hold yet. Returns how many
    /// it copied.
    ///
    /// # Errors
    ///
    /// Returns the I/O error when a file cannot be copied.
    fn copy_new(&self, keys: &BTreeSet<AnalysisKey>, to: &Path) -> io::Result<u64>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_label_of_initials_and_a_school() {
        let label = KeyLabel::new("  MG – Liceo X ").unwrap();
        assert_eq!(label.as_str(), "MG – Liceo X");
    }

    #[test]
    fn refuses_an_empty_label() {
        assert_eq!(KeyLabel::new(""), Err(KeyLabelError::Empty));
        assert_eq!(KeyLabel::new(" \t "), Err(KeyLabelError::Empty));
    }

    #[test]
    fn refuses_a_label_on_two_lines() {
        assert_eq!(
            KeyLabel::new("MG\nLiceo X"),
            Err(KeyLabelError::ControlCharacter)
        );
    }

    #[test]
    fn accepts_a_label_of_the_most_characters_and_refuses_a_longer_one() {
        let longest = "é".repeat(KeyLabel::MAX_CHARS);
        assert!(KeyLabel::new(&longest).is_ok());
        assert_eq!(
            KeyLabel::new(&format!("{longest}x")),
            Err(KeyLabelError::TooLong)
        );
    }

    #[test]
    fn a_manual_clock_moves_only_when_told() {
        let clock = ManualClock::new(UnixTime::from_secs(100));
        assert_eq!(clock.now(), UnixTime::from_secs(100));
        clock.advance(60);
        assert_eq!(clock.now(), UnixTime::from_secs(160));
    }

    #[test]
    fn the_system_clock_is_after_the_project_started() {
        // 2025-01-01T00:00:00Z.
        assert!(SystemClock.now() > UnixTime::from_secs(1_735_689_600));
    }

    #[test]
    fn a_revoked_key_is_not_active() {
        let mut record = AccessKeyRecord {
            id: KeyId(1),
            label: None,
            made_on: ShareDate::new(2026, 12, 29).unwrap(),
            revoked_on: None,
            last_used: None,
            uploads: 0,
        };
        assert!(record.is_active());
        record.revoked_on = Some(record.made_on);
        assert!(!record.is_active());
    }
}
