//! Shared fixtures for the unit tests of this crate.

use core::time::Duration;
use std::io::{Read, Write};
use std::sync::Arc;

use body::{Keypoint, Pose};
use choreography::{
    AnalysisKey, AnalysisProfile, Cast, FrameRate, ModelIdentity, PersonTrack, ProfileId,
    Sha256Digest, ShareDate, SharedAnalysis, Timestamp, TrackId, VideoInfo, VideoSourceId,
    VideoTitle, VideoUrl,
};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use serde_json::Value;

use crate::access_key::AccessKey;
use crate::calendar::UnixTime;
use crate::file_store::FileAnalysisStore;
use crate::ports::{AnalysisIndex, AnalysisRecord, Clock, KeyId, KeyLabel, ManualClock};
use crate::service::{AnalysisService, DEFAULT_QUOTA_BYTES};
use crate::sqlite_index::SqliteIndex;

/// 2026-12-29T10:00:00Z, when the tests run.
pub const NOW: u64 = 1_798_538_400;

/// The day of [`NOW`].
pub fn today() -> ShareDate {
    UnixTime::from_secs(NOW).day()
}

/// A service over a fresh data folder, with its parts at hand.
pub struct Fixture {
    pub folder: tempfile::TempDir,
    pub index: Arc<SqliteIndex>,
    pub files: Arc<FileAnalysisStore>,
    pub clock: Arc<ManualClock>,
    pub service: Arc<AnalysisService>,
}

impl Fixture {
    pub fn new() -> Self {
        Self::with_quota(DEFAULT_QUOTA_BYTES)
    }

    pub fn with_quota(quota_bytes: u64) -> Self {
        let folder = tempfile::tempdir().unwrap();
        Self::in_folder(folder, quota_bytes)
    }

    /// A fixture over the data folder `folder`, which may hold data already.
    pub fn in_folder(folder: tempfile::TempDir, quota_bytes: u64) -> Self {
        let index = Arc::new(SqliteIndex::open(&folder.path().join("index.sqlite3")).unwrap());
        let files = Arc::new(FileAnalysisStore::open(&folder.path().join("analyses")).unwrap());
        let clock = Arc::new(ManualClock::new(UnixTime::from_secs(NOW)));
        let service = Arc::new(AnalysisService::new(
            index.clone(),
            files.clone(),
            clock.clone(),
            quota_bytes,
        ));
        Self {
            folder,
            index,
            files,
            clock,
            service,
        }
    }

    /// Adds an access key labelled `label`: its id and the key as the invitation writes it.
    pub fn key(&self, label: &str) -> (KeyId, String) {
        let seed = u8::try_from(self.index.keys().unwrap().len() + 1).unwrap();
        let mut random = [0; 26];
        for (index, byte) in random.iter_mut().enumerate() {
            *byte = seed
                .wrapping_mul(31)
                .wrapping_add(u8::try_from(index).unwrap());
        }
        let key = AccessKey::from_random(random);
        let id = self
            .index
            .add_key(
                key.hash(),
                &KeyLabel::new(label).unwrap(),
                self.clock.now().day(),
            )
            .unwrap();
        (id, key.written())
    }
}

fn model(name: &str) -> ModelIdentity {
    ModelIdentity::new(name, Sha256Digest::of(name.as_bytes())).unwrap()
}

/// The analysis profile of the tests.
pub fn profile() -> AnalysisProfile {
    AnalysisProfile::new(
        storage::FORMAT_VERSION,
        1,
        FrameRate::new(10.0).unwrap(),
        model("rtmpose-s"),
        model("yolox-tiny"),
    )
    .unwrap()
}

/// The video source id of the youtube.com video `id`.
pub fn youtube(id: &str) -> VideoSourceId {
    VideoSourceId::from_url(
        &VideoUrl::parse(&format!("https://www.youtube.com/watch?v={id}")).unwrap(),
    )
}

fn pose(shift: f32) -> Pose {
    Pose::from_fn(|landmark| {
        let index = f32::from(u8::try_from(landmark.index()).unwrap());
        Keypoint::from_raw(0.1 + 0.03 * index + shift, 0.2 + 0.04 * index, 0.9).unwrap()
    })
}

/// A shared analysis of the youtube.com video `id`, titled `title`: one dancer seen in three
/// frames of a 2-second video.
pub fn analysis(id: &str, title: &str) -> SharedAnalysis {
    let timeline = vec![
        Timestamp::ZERO,
        Timestamp::from_millis(100),
        Timestamp::from_millis(200),
    ];
    let dancer = PersonTrack::new(
        TrackId::new(1),
        timeline
            .iter()
            .zip([0.0, 0.01, 0.02])
            .map(|(timestamp, shift)| (*timestamp, pose(shift)))
            .collect(),
    )
    .unwrap();
    let cast = Cast::new(
        VideoInfo::new(Duration::from_secs(2), FrameRate::new(25.0).unwrap()),
        FrameRate::new(10.0).unwrap(),
        timeline,
        vec![dancer],
    )
    .unwrap()
    .with_video_title(Some(VideoTitle::new(title).unwrap()));
    SharedAnalysis::of_extraction(profile(), &youtube(id), cast).unwrap()
}

/// The key and the gzip document of the analysis of `cK-nxKOJUY8`, "Kids group dance".
pub fn analysis_gzip() -> (AnalysisKey, Vec<u8>) {
    let analysis = analysis("cK-nxKOJUY8", "Kids group dance");
    (analysis.key(), storage::encode_analysis(&analysis).unwrap())
}

/// The key and the gzip document of the analysis of `aEOgKkd-4mM`, "Competition final".
pub fn other_analysis_gzip() -> (AnalysisKey, Vec<u8>) {
    let analysis = analysis("aEOgKkd-4mM", "Competition final");
    (analysis.key(), storage::encode_analysis(&analysis).unwrap())
}

/// `json` compressed with gzip.
pub fn gzip(json: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(json).unwrap();
    encoder.finish().unwrap()
}

/// The document of [`analysis_gzip`] as JSON, changed by `change`, compressed again.
pub fn changed_analysis(change: impl FnOnce(&mut Value)) -> Vec<u8> {
    let (_, compressed) = analysis_gzip();
    let mut json = Vec::new();
    GzDecoder::new(compressed.as_slice())
        .read_to_end(&mut json)
        .unwrap();
    let mut document: Value = serde_json::from_slice(&json).unwrap();
    change(&mut document);
    gzip(&serde_json::to_vec(&document).unwrap())
}

/// A gzip stream that decompresses to `bytes` zeros: a decompression bomb, when large.
pub fn zeros_gzip(bytes: usize) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    let chunk = vec![0; 1024 * 1024];
    let mut left = bytes;
    while left > 0 {
        let take = left.min(chunk.len());
        encoder.write_all(&chunk[..take]).unwrap();
        left -= take;
    }
    encoder.finish().unwrap()
}

/// An index record of analysis number `number`, uploaded by `by`, titled `title`, shared
/// [`today`].
pub fn record(number: u8, by: KeyId, title: &str) -> AnalysisRecord {
    AnalysisRecord {
        key: AnalysisKey::parse(&format!("{number:02x}").repeat(32)).unwrap(),
        profile: ProfileId::parse(&"d".repeat(64)).unwrap(),
        source: youtube(&format!("video{number:06}")),
        title: VideoTitle::new(title).unwrap(),
        duration: Duration::from_secs(180),
        bytes: 1000,
        sha256: Sha256Digest::of(&[number]),
        uploaded_by: by,
        shared_on: today(),
        downloads: 0,
        hidden: false,
    }
}
