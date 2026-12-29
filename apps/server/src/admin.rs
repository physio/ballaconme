//! The admin command: the product owner's only way to manage keys and analyses. There is no
//! admin over HTTP.

use core::fmt;
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use choreography::AnalysisKey;

use crate::access_key::{AccessKey, RANDOM_SYMBOLS};
use crate::ports::{
    AccessKeyRecord, AnalysisIndex, AnalysisRecord, AnalysisStore, Clock, IndexError, IndexStats,
    KeyId, KeyLabel, KeyLabelError,
};

/// Why a host name is not the public host of the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublicHostError {
    /// Nothing was given.
    Empty,
    /// The text holds a scheme, a path or a character a host name cannot hold.
    NotAHost,
}

impl fmt::Display for PublicHostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "the public host name is missing"),
            Self::NotAHost => write!(
                f,
                "give the public host name only, such as ballaconme.192-0-2-1.sslip.io, \
                 without https:// or a path"
            ),
        }
    }
}

impl std::error::Error for PublicHostError {}

/// The host name the teachers reach the server at, with a port if not 443: the invitation
/// line is `https://<host>/#<key>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicHost(String);

impl PublicHost {
    /// The host `text`, in lower case.
    ///
    /// # Errors
    ///
    /// Returns a [`PublicHostError`] for an empty text, or one that is not a host name with an
    /// optional port.
    pub fn new(text: &str) -> Result<Self, PublicHostError> {
        let text = text.trim().to_ascii_lowercase();
        if text.is_empty() {
            return Err(PublicHostError::Empty);
        }
        let (name, port) = match text.split_once(':') {
            Some((name, port)) => (name, Some(port)),
            None => (text.as_str(), None),
        };
        let name_ok = name.len() <= 253
            && !name.starts_with(['.', '-'])
            && !name.ends_with(['.', '-'])
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
        let port_ok = port.is_none_or(|port| port.parse::<u16>().is_ok_and(|port| port > 0));
        if name.is_empty() || !name_ok || !port_ok {
            return Err(PublicHostError::NotAHost);
        }
        Ok(Self(text))
    }

    /// The host.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A new access key: what the product owner gives the teacher, shown once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invitation {
    /// The id of the key in the index.
    pub id: KeyId,
    /// The access key itself, never stored.
    pub key: AccessKey,
    /// The invitation line: `https://<host>/#<key>`.
    pub line: String,
}

/// Why an admin command failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdminError {
    /// No access key has this id.
    UnknownKey(KeyId),
    /// No analysis has this key.
    UnknownAnalysis,
    /// The label is not a key label.
    InvalidLabel(KeyLabelError),
    /// The host is not a public host name.
    InvalidHost(PublicHostError),
    /// The text is not an analysis key.
    NotAnAnalysisKey,
    /// The system gave no random bytes.
    NoRandomness(String),
    /// The index failed.
    Index(IndexError),
    /// A file or a folder failed.
    Files(String),
}

impl fmt::Display for AdminError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownKey(id) => write!(f, "there is no access key {id}"),
            Self::UnknownAnalysis => write!(f, "there is no analysis of this key"),
            Self::InvalidLabel(error) => error.fmt(f),
            Self::InvalidHost(error) => error.fmt(f),
            Self::NotAnAnalysisKey => {
                write!(f, "an analysis key is 64 lowercase hexadecimal digits")
            }
            Self::NoRandomness(detail) => write!(f, "no random bytes for the key: {detail}"),
            Self::Index(error) => error.fmt(f),
            Self::Files(detail) => write!(f, "the analysis files failed: {detail}"),
        }
    }
}

impl std::error::Error for AdminError {}

impl From<IndexError> for AdminError {
    fn from(error: IndexError) -> Self {
        Self::Index(error)
    }
}

impl From<std::io::Error> for AdminError {
    fn from(error: std::io::Error) -> Self {
        Self::Files(error.to_string())
    }
}

/// What a backup wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backup {
    /// The copy of the index.
    pub index: PathBuf,
    /// How many analysis files it copied: those the folder did not hold yet.
    pub copied: u64,
}

/// The admin command's use cases.
#[derive(Clone)]
pub struct Admin {
    index: Arc<dyn AnalysisIndex>,
    files: Arc<dyn AnalysisStore>,
    clock: Arc<dyn Clock>,
    quota_bytes: u64,
}

impl fmt::Debug for Admin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Admin")
            .field("quota_bytes", &self.quota_bytes)
            .finish_non_exhaustive()
    }
}

/// The analysis key written in `text`.
///
/// # Errors
///
/// Returns [`AdminError::NotAnAnalysisKey`] for any other text.
pub fn analysis_key(text: &str) -> Result<AnalysisKey, AdminError> {
    AnalysisKey::parse(text.trim()).map_err(|_| AdminError::NotAnAnalysisKey)
}

impl Admin {
    /// The commands over `index` and `files`, by `clock`, with the quota `quota_bytes` for
    /// the statistics.
    pub fn new(
        index: Arc<dyn AnalysisIndex>,
        files: Arc<dyn AnalysisStore>,
        clock: Arc<dyn Clock>,
        quota_bytes: u64,
    ) -> Self {
        Self {
            index,
            files,
            clock,
            quota_bytes,
        }
    }

    /// Makes an access key labelled `label` for a teacher reaching the server at `host`.
    ///
    /// # Errors
    ///
    /// Returns an [`AdminError`] when the system gives no random bytes or the index fails.
    pub fn create_key(
        &self,
        label: &KeyLabel,
        host: &PublicHost,
    ) -> Result<Invitation, AdminError> {
        let mut random = [0; RANDOM_SYMBOLS];
        getrandom::fill(&mut random)
            .map_err(|error| AdminError::NoRandomness(error.to_string()))?;
        self.create_key_from(label, host, random)
    }

    /// [`create_key`](Self::create_key) with the random bytes given.
    ///
    /// # Errors
    ///
    /// Returns an [`AdminError`] when the index fails.
    pub fn create_key_from(
        &self,
        label: &KeyLabel,
        host: &PublicHost,
        random: [u8; RANDOM_SYMBOLS],
    ) -> Result<Invitation, AdminError> {
        let key = AccessKey::from_random(random);
        let id = self
            .index
            .add_key(key.hash(), label, self.clock.now().day())?;
        let line = format!("https://{}/#{}", host.as_str(), key.written());
        Ok(Invitation { id, key, line })
    }

    /// Every access key.
    ///
    /// # Errors
    ///
    /// Returns an [`AdminError`] when the index fails.
    pub fn keys(&self) -> Result<Vec<AccessKeyRecord>, AdminError> {
        Ok(self.index.keys()?)
    }

    /// Revokes key `id`, and with `delete_uploads` deletes every analysis it uploaded. Returns
    /// how many analyses it deleted.
    ///
    /// # Errors
    ///
    /// Returns [`AdminError::UnknownKey`] for an unknown key, or an [`AdminError`] when the
    /// index or the files fail.
    pub fn revoke_key(&self, id: KeyId, delete_uploads: bool) -> Result<u64, AdminError> {
        if !self.index.revoke_key(id, self.clock.now().day())? {
            return Err(AdminError::UnknownKey(id));
        }
        if !delete_uploads {
            return Ok(0);
        }
        let mut deleted = 0;
        for analysis in self.index.analyses(Some(id))? {
            self.delete(analysis.key)?;
            deleted += 1;
        }
        Ok(deleted)
    }

    /// Erases the label of key `id`, revoking it first if it is not: a key without a label
    /// opens nothing.
    ///
    /// # Errors
    ///
    /// Returns [`AdminError::UnknownKey`] for an unknown key, or an [`AdminError`] when the
    /// index fails.
    pub fn forget_key(&self, id: KeyId) -> Result<(), AdminError> {
        if !self.index.revoke_key(id, self.clock.now().day())? || !self.index.forget_key(id)? {
            return Err(AdminError::UnknownKey(id));
        }
        Ok(())
    }

    /// Every stored analysis, or only those key `uploaded_by` uploaded, or only the hidden
    /// ones, the most recently shared first.
    ///
    /// # Errors
    ///
    /// Returns an [`AdminError`] when the index fails.
    pub fn analyses(
        &self,
        uploaded_by: Option<KeyId>,
        hidden_only: bool,
    ) -> Result<Vec<AnalysisRecord>, AdminError> {
        let mut analyses = self.index.analyses(uploaded_by)?;
        analyses.retain(|analysis| analysis.hidden || !hidden_only);
        Ok(analyses)
    }

    /// Hides the analysis of `key`, or shows it again: a hidden analysis is never listed or
    /// served, and cannot be uploaded again.
    ///
    /// # Errors
    ///
    /// Returns [`AdminError::UnknownAnalysis`] when it is not stored, or an [`AdminError`] when
    /// the index fails.
    pub fn set_hidden(&self, key: AnalysisKey, hidden: bool) -> Result<(), AdminError> {
        if !self.index.set_hidden(key, hidden)? {
            return Err(AdminError::UnknownAnalysis);
        }
        Ok(())
    }

    /// Deletes the analysis of `key`, its index row first, then its file: it may then be
    /// uploaded again.
    ///
    /// # Errors
    ///
    /// Returns [`AdminError::UnknownAnalysis`] when it is not stored, or an [`AdminError`] when
    /// the index or the file fails.
    pub fn delete(&self, key: AnalysisKey) -> Result<(), AdminError> {
        if !self.index.remove(key)? {
            return Err(AdminError::UnknownAnalysis);
        }
        self.files.remove(key)?;
        Ok(())
    }

    /// Backs up into `folder`: an online copy of the index, named after the instant, and the
    /// analysis files the folder does not hold yet, under `analyses/`.
    ///
    /// # Errors
    ///
    /// Returns an [`AdminError`] when the folder cannot be written or the index fails.
    pub fn back_up(&self, folder: &Path) -> Result<Backup, AdminError> {
        fs::create_dir_all(folder)?;
        let now = self.clock.now();
        let secs_of_day = now.secs() % 86_400;
        let index = folder.join(format!(
            "index-{}T{:02}{:02}{:02}Z.sqlite3",
            now.day(),
            secs_of_day / 3600,
            secs_of_day % 3600 / 60,
            secs_of_day % 60
        ));
        self.index.back_up(&index)?;
        let keys: BTreeSet<AnalysisKey> = self.index.analysis_keys()?;
        let copied = self.files.copy_new(&keys, &folder.join("analyses"))?;
        Ok(Backup { index, copied })
    }

    /// What the index counts, and the quota.
    ///
    /// # Errors
    ///
    /// Returns an [`AdminError`] when the index fails.
    pub fn stats(&self) -> Result<(IndexStats, u64), AdminError> {
        Ok((self.index.stats()?, self.quota_bytes))
    }
}

/// The access keys as a table, for the terminal.
#[must_use]
pub fn keys_table(keys: &[AccessKeyRecord]) -> String {
    let mut table = String::from("id\tlabel\tmade on\trevoked on\tlast used\tuploads\n");
    for key in keys {
        let _ = writeln!(
            table,
            "{}\t{}\t{}\t{}\t{}\t{}",
            key.id,
            key.label.as_ref().map_or("(forgotten)", KeyLabel::as_str),
            key.made_on,
            key.revoked_on
                .map_or_else(|| "-".to_owned(), |day| day.to_string()),
            key.last_used.as_deref().unwrap_or("-"),
            key.uploads
        );
    }
    table
}

/// The analyses as a table, for the terminal.
#[must_use]
pub fn analyses_table(analyses: &[AnalysisRecord]) -> String {
    let mut table =
        String::from("key\tshared on\tby key\tbytes\tdownloads\thidden\tduration\ttitle\n");
    for analysis in analyses {
        let secs = analysis.duration.as_secs();
        let _ = writeln!(
            table,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}:{:02}\t{}",
            analysis.key,
            analysis.shared_on,
            analysis.uploaded_by,
            analysis.bytes,
            analysis.downloads,
            if analysis.hidden { "yes" } else { "no" },
            secs / 60,
            secs % 60,
            analysis.title
        );
    }
    table
}

/// The statistics, for the terminal.
#[must_use]
pub fn stats_text(stats: &IndexStats, quota_bytes: u64) -> String {
    #[allow(clippy::cast_precision_loss)]
    let gigabytes = |bytes: u64| bytes as f64 / 1e9;
    #[allow(clippy::cast_precision_loss)]
    let used = if quota_bytes == 0 {
        0.0
    } else {
        stats.bytes as f64 / quota_bytes as f64 * 100.0
    };
    format!(
        "access keys: {} active, {} revoked\n\
         analyses: {} ({} hidden), {} profiles\n\
         downloads: {}\n\
         disk: {:.2} GB of {:.2} GB ({used:.1} %)\n",
        stats.active_keys,
        stats.revoked_keys,
        stats.analyses,
        stats.hidden,
        stats.profiles,
        stats.downloads,
        gigabytes(stats.bytes),
        gigabytes(quota_bytes),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Fixture, analysis_gzip, other_analysis_gzip};

    fn admin(fixture: &Fixture) -> Admin {
        Admin::new(
            fixture.index.clone(),
            fixture.files.clone(),
            fixture.clock.clone(),
            1_000_000_000,
        )
    }

    fn host() -> PublicHost {
        PublicHost::new("ballaconme.192-0-2-1.sslip.io").unwrap()
    }

    #[test]
    fn creates_a_key_and_its_invitation_line_storing_only_its_hash() {
        let fixture = Fixture::new();
        let label = KeyLabel::new("MG – Liceo X").unwrap();
        let invitation = admin(&fixture).create_key(&label, &host()).unwrap();
        assert_eq!(
            invitation.line,
            format!(
                "https://ballaconme.192-0-2-1.sslip.io/#{}",
                invitation.key.written()
            )
        );
        let teacher = fixture
            .service
            .authenticate(&invitation.key.written())
            .unwrap()
            .unwrap();
        assert_eq!(teacher.id, invitation.id);
        let index = fs::read(fixture.folder.path().join("index.sqlite3")).unwrap();
        let secret = invitation.key.canonical_text();
        assert!(
            !index
                .windows(secret.len())
                .any(|window| window == secret.as_bytes())
        );
    }

    #[test]
    fn creates_a_different_key_each_time() {
        let fixture = Fixture::new();
        let label = KeyLabel::new("A").unwrap();
        let first = admin(&fixture).create_key(&label, &host()).unwrap();
        let second = admin(&fixture).create_key(&label, &host()).unwrap();
        assert_ne!(first.key, second.key);
        assert_ne!(first.id, second.id);
    }

    #[test]
    fn lists_the_keys_with_their_labels_and_uploads() {
        let fixture = Fixture::new();
        let (id, key) = fixture.key("MG – Liceo X");
        fixture.service.authenticate(&key).unwrap();
        let (analysis, gzip) = analysis_gzip();
        fixture.service.store(id, analysis, &gzip).unwrap();
        let table = keys_table(&admin(&fixture).keys().unwrap());
        assert!(table.contains("MG – Liceo X\t2026-12-29\t-\t2026-12\t1"));
    }

    #[test]
    fn revokes_a_key_and_keeps_its_uploads() {
        let fixture = Fixture::new();
        let (id, key) = fixture.key("A");
        let (analysis, gzip) = analysis_gzip();
        fixture.service.store(id, analysis, &gzip).unwrap();
        assert_eq!(admin(&fixture).revoke_key(id, false).unwrap(), 0);
        assert!(fixture.service.authenticate(&key).unwrap().is_none());
        assert!(fixture.service.find(analysis).unwrap().is_some());
    }

    #[test]
    fn revokes_a_key_and_deletes_its_uploads() {
        let fixture = Fixture::new();
        let (first, _) = fixture.key("A");
        let (second, _) = fixture.key("B");
        let (analysis, gzip) = analysis_gzip();
        let (other, other_gzip) = other_analysis_gzip();
        fixture.service.store(first, analysis, &gzip).unwrap();
        fixture.service.store(second, other, &other_gzip).unwrap();
        assert_eq!(admin(&fixture).revoke_key(first, true).unwrap(), 1);
        assert!(!fixture.index.contains(analysis).unwrap());
        assert!(!fixture.files.exists(analysis));
        assert!(fixture.index.contains(other).unwrap());
    }

    #[test]
    fn refuses_to_revoke_or_forget_an_unknown_key() {
        let fixture = Fixture::new();
        assert_eq!(
            admin(&fixture).revoke_key(KeyId(9), true),
            Err(AdminError::UnknownKey(KeyId(9)))
        );
        assert_eq!(
            admin(&fixture).forget_key(KeyId(9)),
            Err(AdminError::UnknownKey(KeyId(9)))
        );
    }

    #[test]
    fn forgetting_a_key_erases_its_label_and_revokes_it() {
        let fixture = Fixture::new();
        let (id, key) = fixture.key("MG – Liceo X");
        admin(&fixture).forget_key(id).unwrap();
        let keys = admin(&fixture).keys().unwrap();
        assert_eq!(keys[0].label, None);
        assert!(!keys[0].is_active());
        assert!(fixture.service.authenticate(&key).unwrap().is_none());
        assert!(keys_table(&keys).contains("(forgotten)"));
        assert!(!keys_table(&keys).contains("MG"));
    }

    #[test]
    fn hides_shows_and_deletes_an_analysis() {
        let fixture = Fixture::new();
        let (id, _) = fixture.key("A");
        let (analysis, gzip) = analysis_gzip();
        fixture.service.store(id, analysis, &gzip).unwrap();
        let admin = admin(&fixture);
        admin.set_hidden(analysis, true).unwrap();
        assert!(fixture.service.find(analysis).unwrap().is_none());
        assert_eq!(admin.analyses(None, true).unwrap().len(), 1);
        admin.set_hidden(analysis, false).unwrap();
        assert!(fixture.service.find(analysis).unwrap().is_some());
        assert_eq!(admin.analyses(None, true).unwrap().len(), 0);
        admin.delete(analysis).unwrap();
        assert!(!fixture.files.exists(analysis));
        assert_eq!(admin.delete(analysis), Err(AdminError::UnknownAnalysis));
        assert_eq!(
            admin.set_hidden(analysis, true),
            Err(AdminError::UnknownAnalysis)
        );
        // Deleted, it may be uploaded again.
        fixture.service.store(id, analysis, &gzip).unwrap();
    }

    #[test]
    fn lists_the_analyses_with_their_uploader_for_the_product_owner() {
        let fixture = Fixture::new();
        let (id, _) = fixture.key("A");
        let (analysis, gzip) = analysis_gzip();
        fixture.service.store(id, analysis, &gzip).unwrap();
        let admin = admin(&fixture);
        let table = analyses_table(&admin.analyses(None, false).unwrap());
        assert!(table.contains(&analysis.to_string()));
        assert!(table.contains("\t1\t"));
        assert!(table.contains("0:02\tKids group dance"));
        assert_eq!(admin.analyses(Some(KeyId(99)), false).unwrap().len(), 0);
    }

    #[test]
    fn reads_an_analysis_key_and_refuses_other_text() {
        let (key, _) = analysis_gzip();
        assert_eq!(analysis_key(&format!(" {key} ")), Ok(key));
        assert_eq!(analysis_key("abc"), Err(AdminError::NotAnAnalysisKey));
        assert_eq!(
            analysis_key(&key.to_string().to_uppercase()),
            Err(AdminError::NotAnAnalysisKey)
        );
    }

    #[test]
    fn backs_up_the_index_and_the_new_files() {
        let fixture = Fixture::new();
        let (id, _) = fixture.key("A");
        let (analysis, gzip) = analysis_gzip();
        fixture.service.store(id, analysis, &gzip).unwrap();
        let folder = fixture.folder.path().join("backup");
        let admin = admin(&fixture);
        let backup = admin.back_up(&folder).unwrap();
        assert_eq!(backup.copied, 1);
        assert_eq!(
            backup.index.file_name().unwrap().to_str().unwrap(),
            "index-2026-12-29T100000Z.sqlite3"
        );
        let restored = crate::SqliteIndex::open(&backup.index).unwrap();
        assert!(restored.contains(analysis).unwrap());
        fixture.clock.advance(86_400);
        assert_eq!(admin.back_up(&folder).unwrap().copied, 0);
    }

    #[test]
    fn refuses_a_second_backup_of_the_index_at_the_same_second() {
        let fixture = Fixture::new();
        let folder = fixture.folder.path().join("backup");
        admin(&fixture).back_up(&folder).unwrap();
        assert!(matches!(
            admin(&fixture).back_up(&folder),
            Err(AdminError::Index(_))
        ));
    }

    #[test]
    fn counts_keys_analyses_and_the_disk_used() {
        let fixture = Fixture::new();
        let (id, _) = fixture.key("A");
        let (analysis, gzip) = analysis_gzip();
        fixture.service.store(id, analysis, &gzip).unwrap();
        let (stats, quota) = admin(&fixture).stats().unwrap();
        assert_eq!(stats.active_keys, 1);
        assert_eq!(stats.analyses, 1);
        let text = stats_text(&stats, quota);
        assert!(text.contains("access keys: 1 active, 0 revoked"));
        assert!(text.contains("analyses: 1 (0 hidden), 1 profiles"));
        assert!(text.contains("of 1.00 GB"));
        assert!(stats_text(&IndexStats::default(), 0).contains("(0.0 %)"));
    }

    #[test]
    fn accepts_a_host_name_with_or_without_a_port() {
        assert_eq!(host().as_str(), "ballaconme.192-0-2-1.sslip.io");
        assert_eq!(
            PublicHost::new(" Example.ORG:8443 ").unwrap().as_str(),
            "example.org:8443"
        );
        assert_eq!(PublicHost::new("localhost").unwrap().as_str(), "localhost");
    }

    #[test]
    fn refuses_an_address_with_a_scheme_or_a_path() {
        assert_eq!(PublicHost::new(""), Err(PublicHostError::Empty));
        for text in [
            "https://example.org",
            "example.org/path",
            "example.org:0",
            "example.org:99999",
            ".example.org",
            "exa mple.org",
            ":8080",
        ] {
            assert_eq!(
                PublicHost::new(text),
                Err(PublicHostError::NotAHost),
                "{text}"
            );
        }
    }
}
