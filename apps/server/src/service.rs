//! The server's application layer: who is calling, finding, serving, storing and listing
//! shared analyses. The HTTP layer is a thin translation of these use cases.

use core::fmt;
use std::io::Read;
use std::sync::{Arc, Mutex};

use choreography::{
    AnalysisKey, CommunityEntry, CommunityPage, CommunityQuery, ProfileId, Sha256Digest,
};
use storage::{AnalysisDocumentError, decode_analysis};

use crate::access_key::AccessKey;
use crate::calendar::UnixTime;
use crate::ports::{
    AnalysisIndex, AnalysisRecord, AnalysisStore, CleanUp, Clock, IndexError, KeyId, KeyLabel,
};

/// The disk quota of the analyses, in bytes, unless configured: 20 GB.
pub const DEFAULT_QUOTA_BYTES: u64 = 20_000_000_000;

/// The teacher behind a request: the access key that authenticated it. Its `Debug` shows
/// neither the id nor the label, so that it cannot reach a log line by mistake.
#[derive(Clone, PartialEq, Eq)]
pub struct Teacher {
    /// The id of the access key.
    pub id: KeyId,
    /// Its label, `None` once forgotten.
    pub label: Option<KeyLabel>,
}

impl fmt::Debug for Teacher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Teacher(…)")
    }
}

/// What the server tells of a stored analysis file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredAnalysis {
    /// The size of the gzip file.
    pub bytes: u64,
    /// The SHA-256 of the gzip file.
    pub sha256: Sha256Digest,
}

impl StoredAnalysis {
    fn of(record: &AnalysisRecord) -> Self {
        Self {
            bytes: record.bytes,
            sha256: record.sha256,
        }
    }

    /// The entity tag of the file: `"sha256-<hex>"`.
    #[must_use]
    pub fn etag(&self) -> String {
        format!("\"sha256-{}\"", self.sha256)
    }
}

/// A stored analysis being downloaded: what the server tells of it, and its file.
pub type Download = (StoredAnalysis, Box<dyn Read + Send>);

/// The index or the files failed. The text holds no key, label or title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceError(pub String);

impl fmt::Display for ServiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for ServiceError {}

impl From<IndexError> for ServiceError {
    fn from(error: IndexError) -> Self {
        Self(error.to_string())
    }
}

impl From<std::io::Error> for ServiceError {
    fn from(error: std::io::Error) -> Self {
        Self(format!("the analysis files failed: {error}"))
    }
}

/// Why an upload is not stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UploadError {
    /// An analysis of this key is already stored: the first upload wins.
    AlreadyStored,
    /// The document is not a valid shared analysis.
    Invalid(AnalysisDocumentError),
    /// The document is valid, but of another key than the address.
    KeyMismatch,
    /// Storing it would go beyond the disk quota.
    QuotaExceeded,
    /// The index or the files failed.
    Failed(ServiceError),
}

impl From<IndexError> for UploadError {
    fn from(error: IndexError) -> Self {
        match error {
            IndexError::AlreadyStored => Self::AlreadyStored,
            error @ IndexError::Database(_) => Self::Failed(error.into()),
        }
    }
}

impl fmt::Display for UploadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyStored => write!(f, "an analysis of this key is already stored"),
            Self::Invalid(error) => error.fmt(f),
            Self::KeyMismatch => write!(f, "the key does not match the profile and the source"),
            Self::QuotaExceeded => write!(f, "the server has no room left for analyses"),
            Self::Failed(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for UploadError {}

/// What the start-up recovery removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Recovery {
    /// Index rows whose file is missing.
    pub rows_without_file: u64,
    /// Files removed by the clean-up of the analysis files.
    pub files: CleanUp,
}

/// The use cases of the colleagues' server.
pub struct AnalysisService {
    index: Arc<dyn AnalysisIndex>,
    files: Arc<dyn AnalysisStore>,
    clock: Arc<dyn Clock>,
    quota_bytes: u64,
    /// Makes the check of the key and the quota and the storing of one upload one step.
    storing: Mutex<()>,
}

impl fmt::Debug for AnalysisService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AnalysisService")
            .field("quota_bytes", &self.quota_bytes)
            .finish_non_exhaustive()
    }
}

impl AnalysisService {
    /// The use cases over `index` and `files`, by `clock`, keeping at most `quota_bytes` of
    /// analysis files.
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
            storing: Mutex::new(()),
        }
    }

    /// The current instant, by the service's clock.
    #[must_use]
    pub fn now(&self) -> UnixTime {
        self.clock.now()
    }

    /// Makes the index and the files agree, at start-up and before serving: forgets the
    /// analyses whose file is missing, then deletes the temporary files and the files the
    /// index does not know.
    ///
    /// # Errors
    ///
    /// Returns a [`ServiceError`] when the index or the folder cannot be read.
    pub fn recover(&self) -> Result<Recovery, ServiceError> {
        let mut known = self.index.analysis_keys()?;
        let mut recovery = Recovery::default();
        for key in known.clone() {
            if !self.files.exists(key) {
                self.index.remove(key)?;
                known.remove(&key);
                recovery.rows_without_file += 1;
            }
        }
        recovery.files = self.files.clean_up(&known)?;
        Ok(recovery)
    }

    /// The teacher whose access key `token` is, when it is a known key that is not revoked.
    /// Records the month the key was last used.
    ///
    /// # Errors
    ///
    /// Returns a [`ServiceError`] when the index fails.
    pub fn authenticate(&self, token: &str) -> Result<Option<Teacher>, ServiceError> {
        let Ok(key) = AccessKey::parse(token) else {
            return Ok(None);
        };
        let Some(record) = self.index.key_by_hash(key.hash())? else {
            return Ok(None);
        };
        if !record.is_active() {
            return Ok(None);
        }
        let month = self.clock.now().month();
        if record.last_used.as_deref() != Some(month.as_str()) {
            self.index.touch_key(record.id, &month)?;
        }
        Ok(Some(Teacher {
            id: record.id,
            label: record.label,
        }))
    }

    /// Whether an analysis of `key` is stored, hidden or not: a hidden one still cannot be
    /// replaced.
    ///
    /// # Errors
    ///
    /// Returns a [`ServiceError`] when the index fails.
    pub fn is_stored(&self, key: AnalysisKey) -> Result<bool, ServiceError> {
        Ok(self.index.contains(key)?)
    }

    /// The analysis of `key`, unless it is missing or hidden.
    ///
    /// # Errors
    ///
    /// Returns a [`ServiceError`] when the index fails.
    pub fn find(&self, key: AnalysisKey) -> Result<Option<StoredAnalysis>, ServiceError> {
        Ok(self
            .index
            .analysis(key)?
            .filter(|record| !record.hidden)
            .map(|record| StoredAnalysis::of(&record)))
    }

    /// The analysis of `key` and its file, unless it is missing or hidden, counting one
    /// download.
    ///
    /// # Errors
    ///
    /// Returns a [`ServiceError`] when the index or the file fails.
    pub fn download(&self, key: AnalysisKey) -> Result<Option<Download>, ServiceError> {
        let Some(stored) = self.find(key)? else {
            return Ok(None);
        };
        let Some(file) = self.files.open(key)? else {
            return Err(ServiceError("an indexed analysis has no file".into()));
        };
        self.index.count_download(key)?;
        Ok(Some((stored, file)))
    }

    /// Stores `gzip` as the analysis of `key`, uploaded by `teacher`, after checking it as
    /// section 5 of ADR 0033 says: not stored yet, a valid shared analysis of this key, and
    /// room left within the quota.
    ///
    /// # Errors
    ///
    /// Returns an [`UploadError`] saying why it is not stored.
    pub fn store(
        &self,
        teacher: KeyId,
        key: AnalysisKey,
        gzip: &[u8],
    ) -> Result<StoredAnalysis, UploadError> {
        if self.index.contains(key)? {
            return Err(UploadError::AlreadyStored);
        }
        let analysis = decode_analysis(gzip).map_err(UploadError::Invalid)?;
        if analysis.key() != key {
            return Err(UploadError::KeyMismatch);
        }
        let bytes = u64::try_from(gzip.len()).unwrap_or(u64::MAX);
        let _storing = self
            .storing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if self.index.contains(key)? {
            return Err(UploadError::AlreadyStored);
        }
        if self.index.total_bytes()?.saturating_add(bytes) > self.quota_bytes {
            return Err(UploadError::QuotaExceeded);
        }
        let record = AnalysisRecord {
            key,
            profile: analysis.profile().id(),
            source: analysis.source().clone(),
            title: analysis.video_title().clone(),
            duration: analysis.duration(),
            bytes,
            sha256: Sha256Digest::of(gzip),
            uploaded_by: teacher,
            shared_on: self.clock.now().day(),
            downloads: 0,
            hidden: false,
        };
        self.files
            .write(key, gzip)
            .map_err(|error| UploadError::Failed(error.into()))?;
        if let Err(error) = self.index.insert(&record) {
            let _ = self.files.remove(key);
            return Err(error.into());
        }
        Ok(StoredAnalysis::of(&record))
    }

    /// The page `query` asks for of the community library of `profile`: its visible
    /// analyses, the most recently shared first, ties going to the key.
    ///
    /// # Errors
    ///
    /// Returns a [`ServiceError`] when the index fails or holds an entry that is not valid.
    pub fn browse(
        &self,
        profile: ProfileId,
        query: &CommunityQuery,
    ) -> Result<CommunityPage, ServiceError> {
        let page = self
            .index
            .page(profile, query.search(), query.offset(), query.per_page())?;
        let entries = page
            .analyses
            .into_iter()
            .map(|record| {
                CommunityEntry::new(
                    record.key,
                    record.source,
                    record.title,
                    record.duration,
                    record.shared_on,
                    record.downloads,
                )
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| ServiceError(format!("an indexed analysis is not valid: {error}")))?;
        CommunityPage::new(query.page(), query.per_page(), page.total, entries)
            .map_err(|error| ServiceError(format!("the page is not valid: {error}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Fixture, analysis_gzip, other_analysis_gzip};
    use choreography::CommunitySearch;

    #[test]
    fn authenticates_a_known_key_and_records_the_month() {
        let fixture = Fixture::new();
        let (id, key) = fixture.key("MG – Liceo X");
        let teacher = fixture.service.authenticate(&key).unwrap().unwrap();
        assert_eq!(teacher.id, id);
        assert_eq!(teacher.label.unwrap().as_str(), "MG – Liceo X");
        assert_eq!(
            fixture.index.keys().unwrap()[0].last_used.as_deref(),
            Some("2026-12")
        );
    }

    #[test]
    fn authenticates_a_key_typed_without_dashes_in_lower_case() {
        let fixture = Fixture::new();
        let (_, key) = fixture.key("A");
        let sloppy = key.replace('-', "").to_lowercase();
        assert!(fixture.service.authenticate(&sloppy).unwrap().is_some());
    }

    #[test]
    fn refuses_an_unknown_a_malformed_and_a_revoked_key() {
        let fixture = Fixture::new();
        let (id, key) = fixture.key("A");
        let unknown = crate::access_key::AccessKey::from_random([7; 26]).written();
        assert_eq!(fixture.service.authenticate(&unknown).unwrap(), None);
        assert_eq!(fixture.service.authenticate("").unwrap(), None);
        assert_eq!(fixture.service.authenticate("BCM1-NOPE").unwrap(), None);
        fixture
            .index
            .revoke_key(id, fixture.clock.now().day())
            .unwrap();
        assert_eq!(fixture.service.authenticate(&key).unwrap(), None);
    }

    #[test]
    fn stores_a_valid_analysis_with_its_title_profile_and_day() {
        let fixture = Fixture::new();
        let (id, _) = fixture.key("A");
        let (key, gzip) = analysis_gzip();
        let stored = fixture.service.store(id, key, &gzip).unwrap();
        assert_eq!(stored.sha256, Sha256Digest::of(&gzip));
        assert_eq!(
            stored.etag(),
            format!("\"sha256-{}\"", Sha256Digest::of(&gzip))
        );
        let record = fixture.index.analysis(key).unwrap().unwrap();
        assert_eq!(record.title.as_str(), "Kids group dance");
        assert_eq!(record.shared_on.to_string(), "2026-12-29");
        assert_eq!(record.uploaded_by, id);
        assert_eq!(fixture.service.find(key).unwrap(), Some(stored));
    }

    #[test]
    fn the_first_upload_wins() {
        let fixture = Fixture::new();
        let (id, _) = fixture.key("A");
        let (key, gzip) = analysis_gzip();
        fixture.service.store(id, key, &gzip).unwrap();
        assert_eq!(
            fixture.service.store(id, key, &gzip),
            Err(UploadError::AlreadyStored)
        );
    }

    #[test]
    fn refuses_a_valid_analysis_of_another_key() {
        let fixture = Fixture::new();
        let (id, _) = fixture.key("A");
        let (key, _) = analysis_gzip();
        let (_, other) = other_analysis_gzip();
        assert_eq!(
            fixture.service.store(id, key, &other),
            Err(UploadError::KeyMismatch)
        );
        assert!(!fixture.service.is_stored(key).unwrap());
    }

    #[test]
    fn refuses_bytes_that_are_no_analysis() {
        let fixture = Fixture::new();
        let (id, _) = fixture.key("A");
        let (key, _) = analysis_gzip();
        assert!(matches!(
            fixture.service.store(id, key, b"not gzip"),
            Err(UploadError::Invalid(AnalysisDocumentError::Malformed(_)))
        ));
    }

    #[test]
    fn refuses_an_analysis_beyond_the_quota() {
        let (key, gzip) = analysis_gzip();
        let fixture = Fixture::with_quota(gzip.len() as u64 - 1);
        let (id, _) = fixture.key("A");
        assert_eq!(
            fixture.service.store(id, key, &gzip),
            Err(UploadError::QuotaExceeded)
        );
    }

    #[test]
    fn stores_an_analysis_that_fills_the_quota_exactly() {
        let (key, gzip) = analysis_gzip();
        let fixture = Fixture::with_quota(gzip.len() as u64);
        let (id, _) = fixture.key("A");
        fixture.service.store(id, key, &gzip).unwrap();
        let (other_key, other) = other_analysis_gzip();
        assert_eq!(
            fixture.service.store(id, other_key, &other),
            Err(UploadError::QuotaExceeded)
        );
    }

    #[test]
    fn serves_and_counts_a_download() {
        let fixture = Fixture::new();
        let (id, _) = fixture.key("A");
        let (key, gzip) = analysis_gzip();
        fixture.service.store(id, key, &gzip).unwrap();
        let (stored, mut file) = fixture.service.download(key).unwrap().unwrap();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes, gzip);
        assert_eq!(stored.bytes, gzip.len() as u64);
        assert_eq!(fixture.index.analysis(key).unwrap().unwrap().downloads, 1);
    }

    #[test]
    fn serves_nothing_of_a_missing_or_hidden_analysis() {
        let fixture = Fixture::new();
        let (id, _) = fixture.key("A");
        let (key, gzip) = analysis_gzip();
        assert!(fixture.service.download(key).unwrap().is_none());
        fixture.service.store(id, key, &gzip).unwrap();
        fixture.index.set_hidden(key, true).unwrap();
        assert!(fixture.service.find(key).unwrap().is_none());
        assert!(fixture.service.download(key).unwrap().is_none());
        assert!(fixture.service.is_stored(key).unwrap());
        assert_eq!(fixture.index.analysis(key).unwrap().unwrap().downloads, 0);
    }

    #[test]
    fn fails_a_download_whose_file_is_gone() {
        let fixture = Fixture::new();
        let (id, _) = fixture.key("A");
        let (key, gzip) = analysis_gzip();
        fixture.service.store(id, key, &gzip).unwrap();
        fixture.files.remove(key).unwrap();
        assert!(fixture.service.download(key).is_err());
    }

    #[test]
    fn browses_a_page_of_the_profile_and_searches_titles() {
        let fixture = Fixture::new();
        let (id, _) = fixture.key("A");
        let (key, gzip) = analysis_gzip();
        let stored = fixture.service.store(id, key, &gzip);
        stored.unwrap();
        let profile = fixture.index.analysis(key).unwrap().unwrap().profile;
        let page = fixture
            .service
            .browse(profile, &CommunityQuery::first_page())
            .unwrap();
        assert_eq!(page.total(), 1);
        assert_eq!(page.entries()[0].title().as_str(), "Kids group dance");
        let searched = fixture
            .service
            .browse(profile, &CommunityQuery::first_page().with_search("GROUP"))
            .unwrap();
        assert_eq!(searched.total(), 1);
        let missed = fixture
            .service
            .browse(profile, &CommunityQuery::first_page().with_search("tango"))
            .unwrap();
        assert_eq!(missed.total(), 0);
        assert!(CommunitySearch::new("GROUP").is_some());
    }

    #[test]
    fn browses_an_empty_page_past_the_last() {
        let fixture = Fixture::new();
        let (id, _) = fixture.key("A");
        let (key, gzip) = analysis_gzip();
        fixture.service.store(id, key, &gzip).unwrap();
        let profile = fixture.index.analysis(key).unwrap().unwrap().profile;
        let page = fixture
            .service
            .browse(profile, &CommunityQuery::new(3, 8).unwrap())
            .unwrap();
        assert_eq!(page.total(), 1);
        assert_eq!(page.entries().len(), 0);
    }

    #[test]
    fn recovers_by_forgetting_rows_without_files_and_deleting_unknown_files() {
        let fixture = Fixture::new();
        let (id, _) = fixture.key("A");
        let (key, gzip) = analysis_gzip();
        let (other_key, other) = other_analysis_gzip();
        fixture.service.store(id, key, &gzip).unwrap();
        fixture.service.store(id, other_key, &other).unwrap();
        fixture.files.remove(key).unwrap();
        fixture.index.remove(other_key).unwrap();
        let recovery = fixture.service.recover().unwrap();
        assert_eq!(recovery.rows_without_file, 1);
        assert_eq!(recovery.files.orphans, 1);
        assert!(!fixture.index.contains(key).unwrap());
        assert!(!fixture.files.exists(other_key));
    }

    #[test]
    fn recovers_nothing_when_all_agrees() {
        let fixture = Fixture::new();
        assert_eq!(fixture.service.recover().unwrap(), Recovery::default());
    }

    #[test]
    fn never_shows_the_teacher_when_debugged() {
        let teacher = Teacher {
            id: KeyId(42),
            label: Some(KeyLabel::new("MG – Liceo X").unwrap()),
        };
        let debugged = format!("{teacher:?}");
        assert!(!debugged.contains("42") && !debugged.contains("MG"));
    }
}
