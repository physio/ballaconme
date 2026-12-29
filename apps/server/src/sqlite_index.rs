//! The index of access keys and analyses in one SQLite file, `index.sqlite3`, in WAL mode so
//! that the admin command can use it while the server runs.

use core::time::Duration;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use choreography::{
    AnalysisKey, CommunitySearch, ProfileId, Sha256Digest, ShareDate, VideoSourceId, VideoTitle,
    fold_for_search,
};
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::ports::{
    AccessKeyRecord, AnalysisIndex, AnalysisRecord, IndexError, IndexPage, IndexStats, KeyId,
    KeyLabel,
};

/// The schema version this server writes, in `PRAGMA user_version`.
const SCHEMA_VERSION: i64 = 1;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS access_keys (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    key_hash TEXT NOT NULL UNIQUE,
    label TEXT,
    made_on TEXT NOT NULL,
    revoked_on TEXT,
    last_used TEXT
);
CREATE TABLE IF NOT EXISTS analyses (
    key TEXT PRIMARY KEY,
    profile TEXT NOT NULL,
    video_source TEXT NOT NULL,
    title TEXT NOT NULL,
    title_folded TEXT NOT NULL,
    duration_ns INTEGER NOT NULL,
    bytes INTEGER NOT NULL,
    sha256 TEXT NOT NULL,
    uploaded_by INTEGER NOT NULL REFERENCES access_keys(id),
    shared_on TEXT NOT NULL,
    downloads INTEGER NOT NULL DEFAULT 0,
    hidden INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS analyses_by_profile
    ON analyses (profile, hidden, shared_on DESC, key);
CREATE INDEX IF NOT EXISTS analyses_by_uploader ON analyses (uploaded_by);
";

const ANALYSIS_COLUMNS: &str = "key, profile, video_source, title, duration_ns, bytes, sha256, \
                                uploaded_by, shared_on, downloads, hidden";

const KEY_COLUMNS: &str = "k.id, k.label, k.made_on, k.revoked_on, k.last_used, \
                           (SELECT COUNT(*) FROM analyses a WHERE a.uploaded_by = k.id)";

/// The index in a SQLite file.
#[derive(Debug)]
pub struct SqliteIndex {
    connection: Mutex<Connection>,
}

impl SqliteIndex {
    /// The index in the file `path`, made with its tables when it does not exist.
    ///
    /// # Errors
    ///
    /// Returns an [`IndexError`] when the file cannot be opened, or was written by a newer
    /// server.
    pub fn open(path: &Path) -> Result<Self, IndexError> {
        let connection = Connection::open(path).map_err(database)?;
        connection
            .busy_timeout(Duration::from_secs(5))
            .map_err(database)?;
        connection
            .pragma_update(None, "journal_mode", "WAL")
            .map_err(database)?;
        connection
            .pragma_update(None, "foreign_keys", "ON")
            .map_err(database)?;
        let version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(database)?;
        if version > SCHEMA_VERSION {
            return Err(IndexError::Database(format!(
                "the index is of schema {version}, newer than this server's {SCHEMA_VERSION}"
            )));
        }
        connection.execute_batch(SCHEMA).map_err(database)?;
        connection
            .pragma_update(None, "user_version", SCHEMA_VERSION)
            .map_err(database)?;
        Ok(Self {
            connection: Mutex::new(connection),
        })
    }

    fn connection(&self) -> MutexGuard<'_, Connection> {
        self.connection
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

#[allow(clippy::needless_pass_by_value, reason = "made for `map_err`")]
fn database(error: rusqlite::Error) -> IndexError {
    IndexError::Database(error.to_string())
}

/// A value read from the index that is not what the server writes.
fn corrupted(what: &str) -> rusqlite::Error {
    rusqlite::Error::InvalidColumnType(0, what.to_owned(), rusqlite::types::Type::Text)
}

fn day_of(text: &str) -> rusqlite::Result<ShareDate> {
    ShareDate::parse(text).map_err(|_| corrupted("day"))
}

fn count_of(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

fn signed(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn key_record(row: &Row<'_>) -> rusqlite::Result<AccessKeyRecord> {
    let label: Option<String> = row.get(1)?;
    let made_on: String = row.get(2)?;
    let revoked_on: Option<String> = row.get(3)?;
    Ok(AccessKeyRecord {
        id: KeyId(row.get(0)?),
        label: label.and_then(|label| KeyLabel::new(&label).ok()),
        made_on: day_of(&made_on)?,
        revoked_on: revoked_on.as_deref().map(day_of).transpose()?,
        last_used: row.get(4)?,
        uploads: count_of(row.get(5)?),
    })
}

fn analysis_record(row: &Row<'_>) -> rusqlite::Result<AnalysisRecord> {
    let key: String = row.get(0)?;
    let profile: String = row.get(1)?;
    let source: String = row.get(2)?;
    let title: String = row.get(3)?;
    let sha256: String = row.get(6)?;
    let shared_on: String = row.get(8)?;
    Ok(AnalysisRecord {
        key: AnalysisKey::parse(&key).map_err(|_| corrupted("key"))?,
        profile: ProfileId::parse(&profile).map_err(|_| corrupted("profile"))?,
        source: VideoSourceId::parse(&source).map_err(|_| corrupted("video source"))?,
        title: VideoTitle::new(&title).map_err(|_| corrupted("title"))?,
        duration: Duration::from_nanos(count_of(row.get(4)?)),
        bytes: count_of(row.get(5)?),
        sha256: Sha256Digest::parse(&sha256).map_err(|_| corrupted("sha256"))?,
        uploaded_by: KeyId(row.get(7)?),
        shared_on: day_of(&shared_on)?,
        downloads: count_of(row.get(9)?),
        hidden: row.get(10)?,
    })
}

impl AnalysisIndex for SqliteIndex {
    fn add_key(
        &self,
        hash: Sha256Digest,
        label: &KeyLabel,
        made_on: ShareDate,
    ) -> Result<KeyId, IndexError> {
        let connection = self.connection();
        connection
            .execute(
                "INSERT INTO access_keys (key_hash, label, made_on) VALUES (?1, ?2, ?3)",
                params![hash.to_string(), label.as_str(), made_on.to_string()],
            )
            .map_err(database)?;
        Ok(KeyId(connection.last_insert_rowid()))
    }

    fn key_by_hash(&self, hash: Sha256Digest) -> Result<Option<AccessKeyRecord>, IndexError> {
        self.connection()
            .query_row(
                &format!("SELECT {KEY_COLUMNS} FROM access_keys k WHERE k.key_hash = ?1"),
                params![hash.to_string()],
                key_record,
            )
            .optional()
            .map_err(database)
    }

    fn touch_key(&self, id: KeyId, month: &str) -> Result<(), IndexError> {
        self.connection()
            .execute(
                "UPDATE access_keys SET last_used = ?2 WHERE id = ?1",
                params![id.0, month],
            )
            .map(drop)
            .map_err(database)
    }

    fn keys(&self) -> Result<Vec<AccessKeyRecord>, IndexError> {
        let connection = self.connection();
        let mut statement = connection
            .prepare(&format!(
                "SELECT {KEY_COLUMNS} FROM access_keys k ORDER BY k.id"
            ))
            .map_err(database)?;
        statement
            .query_map([], key_record)
            .and_then(Iterator::collect)
            .map_err(database)
    }

    fn revoke_key(&self, id: KeyId, day: ShareDate) -> Result<bool, IndexError> {
        let connection = self.connection();
        connection
            .execute(
                "UPDATE access_keys SET revoked_on = ?2 WHERE id = ?1 AND revoked_on IS NULL",
                params![id.0, day.to_string()],
            )
            .map_err(database)?;
        exists(&connection, id)
    }

    fn forget_key(&self, id: KeyId) -> Result<bool, IndexError> {
        let connection = self.connection();
        connection
            .execute(
                "UPDATE access_keys SET label = NULL WHERE id = ?1",
                params![id.0],
            )
            .map_err(database)?;
        exists(&connection, id)
    }

    fn contains(&self, key: AnalysisKey) -> Result<bool, IndexError> {
        self.connection()
            .query_row(
                "SELECT 1 FROM analyses WHERE key = ?1",
                params![key.to_string()],
                |_| Ok(()),
            )
            .optional()
            .map(|found| found.is_some())
            .map_err(database)
    }

    fn analysis(&self, key: AnalysisKey) -> Result<Option<AnalysisRecord>, IndexError> {
        self.connection()
            .query_row(
                &format!("SELECT {ANALYSIS_COLUMNS} FROM analyses WHERE key = ?1"),
                params![key.to_string()],
                analysis_record,
            )
            .optional()
            .map_err(database)
    }

    fn insert(&self, record: &AnalysisRecord) -> Result<(), IndexError> {
        let inserted = self
            .connection()
            .execute(
                "INSERT INTO analyses (key, profile, video_source, title, title_folded, \
                 duration_ns, bytes, sha256, uploaded_by, shared_on, downloads, hidden) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12) \
                 ON CONFLICT (key) DO NOTHING",
                params![
                    record.key.to_string(),
                    record.profile.to_string(),
                    record.source.as_str(),
                    record.title.as_str(),
                    fold_for_search(record.title.as_str()),
                    signed(u64::try_from(record.duration.as_nanos()).unwrap_or(u64::MAX)),
                    signed(record.bytes),
                    record.sha256.to_string(),
                    record.uploaded_by.0,
                    record.shared_on.to_string(),
                    signed(record.downloads),
                    record.hidden,
                ],
            )
            .map_err(database)?;
        if inserted == 0 {
            return Err(IndexError::AlreadyStored);
        }
        Ok(())
    }

    fn count_download(&self, key: AnalysisKey) -> Result<(), IndexError> {
        self.connection()
            .execute(
                "UPDATE analyses SET downloads = downloads + 1 WHERE key = ?1",
                params![key.to_string()],
            )
            .map(drop)
            .map_err(database)
    }

    fn page(
        &self,
        profile: ProfileId,
        search: Option<&CommunitySearch>,
        offset: u64,
        limit: u32,
    ) -> Result<IndexPage, IndexError> {
        let connection = self.connection();
        // `instr` finds the folded search inside the folded title as it is, with no wildcard.
        let filter = "profile = ?1 AND hidden = 0 AND (?2 IS NULL OR instr(title_folded, ?2) > 0)";
        let search = search.map(CommunitySearch::as_str);
        let total: i64 = connection
            .query_row(
                &format!("SELECT COUNT(*) FROM analyses WHERE {filter}"),
                params![profile.to_string(), search],
                |row| row.get(0),
            )
            .map_err(database)?;
        let mut statement = connection
            .prepare(&format!(
                "SELECT {ANALYSIS_COLUMNS} FROM analyses WHERE {filter} \
                 ORDER BY shared_on DESC, key ASC LIMIT ?3 OFFSET ?4"
            ))
            .map_err(database)?;
        let analyses = statement
            .query_map(
                params![profile.to_string(), search, limit, signed(offset)],
                analysis_record,
            )
            .and_then(Iterator::collect)
            .map_err(database)?;
        Ok(IndexPage {
            total: count_of(total),
            analyses,
        })
    }

    fn total_bytes(&self) -> Result<u64, IndexError> {
        self.connection()
            .query_row("SELECT COALESCE(SUM(bytes), 0) FROM analyses", [], |row| {
                row.get(0)
            })
            .map(count_of)
            .map_err(database)
    }

    fn analyses(&self, uploaded_by: Option<KeyId>) -> Result<Vec<AnalysisRecord>, IndexError> {
        let connection = self.connection();
        let mut statement = connection
            .prepare(&format!(
                "SELECT {ANALYSIS_COLUMNS} FROM analyses \
                 WHERE ?1 IS NULL OR uploaded_by = ?1 ORDER BY shared_on DESC, key ASC"
            ))
            .map_err(database)?;
        statement
            .query_map(params![uploaded_by.map(|id| id.0)], analysis_record)
            .and_then(Iterator::collect)
            .map_err(database)
    }

    fn analysis_keys(&self) -> Result<BTreeSet<AnalysisKey>, IndexError> {
        let connection = self.connection();
        let mut statement = connection
            .prepare("SELECT key FROM analyses")
            .map_err(database)?;
        statement
            .query_map([], |row| {
                let key: String = row.get(0)?;
                AnalysisKey::parse(&key).map_err(|_| corrupted("key"))
            })
            .and_then(Iterator::collect)
            .map_err(database)
    }

    fn set_hidden(&self, key: AnalysisKey, hidden: bool) -> Result<bool, IndexError> {
        self.connection()
            .execute(
                "UPDATE analyses SET hidden = ?2 WHERE key = ?1",
                params![key.to_string(), hidden],
            )
            .map(|changed| changed > 0)
            .map_err(database)
    }

    fn remove(&self, key: AnalysisKey) -> Result<bool, IndexError> {
        self.connection()
            .execute(
                "DELETE FROM analyses WHERE key = ?1",
                params![key.to_string()],
            )
            .map(|changed| changed > 0)
            .map_err(database)
    }

    fn stats(&self) -> Result<IndexStats, IndexError> {
        self.connection()
            .query_row(
                "SELECT \
                   (SELECT COUNT(*) FROM access_keys WHERE revoked_on IS NULL), \
                   (SELECT COUNT(*) FROM access_keys WHERE revoked_on IS NOT NULL), \
                   COUNT(*), \
                   COALESCE(SUM(hidden), 0), \
                   COUNT(DISTINCT profile), \
                   COALESCE(SUM(bytes), 0), \
                   COALESCE(SUM(downloads), 0) \
                 FROM analyses",
                [],
                |row| {
                    Ok(IndexStats {
                        active_keys: count_of(row.get(0)?),
                        revoked_keys: count_of(row.get(1)?),
                        analyses: count_of(row.get(2)?),
                        hidden: count_of(row.get(3)?),
                        profiles: count_of(row.get(4)?),
                        bytes: count_of(row.get(5)?),
                        downloads: count_of(row.get(6)?),
                    })
                },
            )
            .map_err(database)
    }

    fn back_up(&self, to: &Path) -> Result<(), IndexError> {
        if to.exists() {
            return Err(IndexError::Database(format!(
                "{} already exists",
                to.display()
            )));
        }
        self.connection()
            .backup(
                rusqlite::MAIN_DB,
                to,
                None::<fn(rusqlite::backup::Progress)>,
            )
            .map_err(database)
    }
}

fn exists(connection: &Connection, id: KeyId) -> Result<bool, IndexError> {
    connection
        .query_row(
            "SELECT 1 FROM access_keys WHERE id = ?1",
            params![id.0],
            |_| Ok(()),
        )
        .optional()
        .map(|found| found.is_some())
        .map_err(database)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{record, today};

    fn index() -> (tempfile::TempDir, SqliteIndex) {
        let folder = tempfile::tempdir().unwrap();
        let index = SqliteIndex::open(&folder.path().join("index.sqlite3")).unwrap();
        (folder, index)
    }

    fn with_key(index: &SqliteIndex) -> KeyId {
        index
            .add_key(
                Sha256Digest::of(b"key"),
                &KeyLabel::new("MG – Liceo X").unwrap(),
                today(),
            )
            .unwrap()
    }

    #[test]
    fn finds_a_key_by_its_hash_with_its_label_and_day() {
        let (_folder, index) = index();
        let id = with_key(&index);
        let found = index
            .key_by_hash(Sha256Digest::of(b"key"))
            .unwrap()
            .unwrap();
        assert_eq!(found.id, id);
        assert_eq!(found.label.as_ref().unwrap().as_str(), "MG – Liceo X");
        assert_eq!(found.made_on, today());
        assert!(found.is_active());
        assert_eq!(found.last_used, None);
    }

    #[test]
    fn finds_no_key_of_an_unknown_hash() {
        let (_folder, index) = index();
        with_key(&index);
        assert_eq!(index.key_by_hash(Sha256Digest::of(b"other")).unwrap(), None);
    }

    #[test]
    fn refuses_a_second_key_of_the_same_hash() {
        let (_folder, index) = index();
        with_key(&index);
        assert!(matches!(
            index.add_key(
                Sha256Digest::of(b"key"),
                &KeyLabel::new("A").unwrap(),
                today()
            ),
            Err(IndexError::Database(_))
        ));
    }

    #[test]
    fn revokes_touches_and_forgets_a_key() {
        let (_folder, index) = index();
        let id = with_key(&index);
        index.touch_key(id, "2026-12").unwrap();
        assert!(index.revoke_key(id, today()).unwrap());
        assert!(index.forget_key(id).unwrap());
        let keys = index.keys().unwrap();
        assert_eq!(keys.len(), 1);
        assert_eq!(keys[0].label, None);
        assert_eq!(keys[0].revoked_on, Some(today()));
        assert_eq!(keys[0].last_used.as_deref(), Some("2026-12"));
    }

    #[test]
    fn keeps_the_first_revocation_day() {
        let (_folder, index) = index();
        let id = with_key(&index);
        index.revoke_key(id, today()).unwrap();
        index
            .revoke_key(id, ShareDate::new(2027, 1, 5).unwrap())
            .unwrap();
        assert_eq!(index.keys().unwrap()[0].revoked_on, Some(today()));
    }

    #[test]
    fn says_an_unknown_key_cannot_be_revoked_or_forgotten() {
        let (_folder, index) = index();
        assert!(!index.revoke_key(KeyId(7), today()).unwrap());
        assert!(!index.forget_key(KeyId(7)).unwrap());
    }

    #[test]
    fn inserts_an_analysis_once() {
        let (_folder, index) = index();
        let id = with_key(&index);
        let record = record(1, id, "Kids group dance");
        index.insert(&record).unwrap();
        assert!(index.contains(record.key).unwrap());
        assert_eq!(index.analysis(record.key).unwrap(), Some(record.clone()));
        assert_eq!(index.insert(&record), Err(IndexError::AlreadyStored));
        assert_eq!(index.total_bytes().unwrap(), record.bytes);
        assert_eq!(index.keys().unwrap()[0].uploads, 1);
    }

    #[test]
    fn counts_downloads() {
        let (_folder, index) = index();
        let record = record(1, with_key(&index), "Kids group dance");
        index.insert(&record).unwrap();
        index.count_download(record.key).unwrap();
        index.count_download(record.key).unwrap();
        assert_eq!(index.analysis(record.key).unwrap().unwrap().downloads, 2);
    }

    #[test]
    fn pages_the_visible_analyses_of_one_profile_newest_first() {
        let (_folder, index) = index();
        let id = with_key(&index);
        let mut older = record(1, id, "Older dance");
        older.shared_on = ShareDate::new(2026, 12, 1).unwrap();
        let newer = record(2, id, "Newer dance");
        let mut hidden = record(3, id, "Hidden dance");
        hidden.hidden = true;
        let mut other_profile = record(4, id, "Other dance");
        other_profile.profile = ProfileId::parse(&"e".repeat(64)).unwrap();
        for record in [&older, &newer, &hidden, &other_profile] {
            index.insert(record).unwrap();
        }
        let page = index.page(newer.profile, None, 0, 8).unwrap();
        assert_eq!(page.total, 2);
        assert_eq!(page.analyses, vec![newer.clone(), older.clone()]);
        let second = index.page(newer.profile, None, 1, 1).unwrap();
        assert_eq!(second.total, 2);
        assert_eq!(second.analyses, vec![older]);
        assert_eq!(
            index
                .page(newer.profile, None, 2, 8)
                .unwrap()
                .analyses
                .len(),
            0
        );
    }

    #[test]
    fn breaks_ties_of_the_same_day_by_key() {
        let (_folder, index) = index();
        let id = with_key(&index);
        let first = record(9, id, "First");
        let second = record(2, id, "Second");
        index.insert(&first).unwrap();
        index.insert(&second).unwrap();
        let page = index.page(first.profile, None, 0, 8).unwrap();
        let keys: Vec<_> = page.analyses.iter().map(|record| record.key).collect();
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(keys, sorted);
    }

    #[test]
    fn searches_titles_without_case_or_accents_and_without_wildcards() {
        let (_folder, index) = index();
        let id = with_key(&index);
        let ballo = record(1, id, "Il BALLO di Gruppo");
        let percent = record(2, id, "100% dance");
        index.insert(&ballo).unwrap();
        index.insert(&percent).unwrap();
        let search = |text: &str| {
            index
                .page(ballo.profile, CommunitySearch::new(text).as_ref(), 0, 8)
                .unwrap()
                .analyses
                .into_iter()
                .map(|record| record.title.as_str().to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(search("ballò"), ["Il BALLO di Gruppo"]);
        assert_eq!(search("0%"), ["100% dance"]);
        assert_eq!(search("_a").len(), 0);
        assert_eq!(search("tango").len(), 0);
    }

    #[test]
    fn hides_shows_and_removes_an_analysis() {
        let (_folder, index) = index();
        let record = record(1, with_key(&index), "Dance");
        index.insert(&record).unwrap();
        assert!(index.set_hidden(record.key, true).unwrap());
        assert_eq!(
            index
                .page(record.profile, None, 0, 8)
                .unwrap()
                .analyses
                .len(),
            0
        );
        assert!(index.set_hidden(record.key, false).unwrap());
        assert_eq!(index.page(record.profile, None, 0, 8).unwrap().total, 1);
        assert!(index.remove(record.key).unwrap());
        assert!(!index.remove(record.key).unwrap());
        assert!(!index.set_hidden(record.key, true).unwrap());
        assert_eq!(index.analysis_keys().unwrap().len(), 0);
    }

    #[test]
    fn lists_the_analyses_of_one_uploader() {
        let (_folder, index) = index();
        let first = with_key(&index);
        let second = index
            .add_key(
                Sha256Digest::of(b"two"),
                &KeyLabel::new("B").unwrap(),
                today(),
            )
            .unwrap();
        index.insert(&record(1, first, "One")).unwrap();
        index.insert(&record(2, second, "Two")).unwrap();
        assert_eq!(index.analyses(None).unwrap().len(), 2);
        let mine = index.analyses(Some(second)).unwrap();
        assert_eq!(mine.len(), 1);
        assert_eq!(mine[0].title.as_str(), "Two");
    }

    #[test]
    fn counts_keys_analyses_and_bytes() {
        let (_folder, index) = index();
        let id = with_key(&index);
        assert_eq!(
            index.stats().unwrap(),
            IndexStats {
                active_keys: 1,
                ..IndexStats::default()
            }
        );
        let mut hidden = record(1, id, "One");
        hidden.hidden = true;
        hidden.downloads = 3;
        index.insert(&hidden).unwrap();
        index.insert(&record(2, id, "Two")).unwrap();
        index.revoke_key(id, today()).unwrap();
        let stats = index.stats().unwrap();
        assert_eq!(stats.active_keys, 0);
        assert_eq!(stats.revoked_keys, 1);
        assert_eq!(stats.analyses, 2);
        assert_eq!(stats.hidden, 1);
        assert_eq!(stats.profiles, 1);
        assert_eq!(stats.bytes, 2 * hidden.bytes);
        assert_eq!(stats.downloads, 3);
    }

    #[test]
    fn keeps_everything_when_opened_again() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("index.sqlite3");
        let record = {
            let index = SqliteIndex::open(&path).unwrap();
            let record = record(1, with_key(&index), "Dance");
            index.insert(&record).unwrap();
            record
        };
        let index = SqliteIndex::open(&path).unwrap();
        assert_eq!(index.analysis(record.key).unwrap(), Some(record));
        assert_eq!(index.keys().unwrap().len(), 1);
    }

    #[test]
    fn refuses_an_index_of_a_newer_schema() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("index.sqlite3");
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .unwrap();
        assert!(matches!(
            SqliteIndex::open(&path),
            Err(IndexError::Database(_))
        ));
    }

    #[test]
    fn backs_up_into_a_new_file_only() {
        let (folder, index) = index();
        let record = record(1, with_key(&index), "Dance");
        index.insert(&record).unwrap();
        let copy = folder.path().join("copy.sqlite3");
        index.back_up(&copy).unwrap();
        let restored = SqliteIndex::open(&copy).unwrap();
        assert_eq!(restored.analysis(record.key).unwrap(), Some(record));
        assert!(matches!(index.back_up(&copy), Err(IndexError::Database(_))));
    }
}
