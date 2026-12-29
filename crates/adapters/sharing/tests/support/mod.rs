//! Fixtures of the adapter's tests: analyses, a fake clock, a small colleagues' server that
//! follows ADR 0033 (section 6) in-process, and a misbehaving TCP listener.

#![allow(dead_code, missing_docs)]

pub mod listener;
pub mod server;

use core::time::Duration;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use body::{Keypoint, Pose};
use choreography::{
    AnalysisProfile, Cast, FrameRate, ModelIdentity, PersonTrack, Sha256Digest, SharedAnalysis,
    Timestamp, TrackId, VideoInfo, VideoSourceId, VideoTitle, VideoUrl,
};
use sharing::{AccessKey, Clock, ColleaguesClient, ServerInvitation, Timeouts};

/// A fresh, empty folder, deleted when dropped.
pub struct TempFolder(PathBuf);

impl TempFolder {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "ballaconme-sharing-it-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Clocks that only move when told.
pub struct FakeClock {
    instant: Instant,
    wall: SystemTime,
    elapsed: Mutex<Duration>,
}

impl FakeClock {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            instant: Instant::now(),
            wall: UNIX_EPOCH + Duration::from_secs(1_798_000_000),
            elapsed: Mutex::new(Duration::ZERO),
        })
    }

    pub fn advance(&self, by: Duration) {
        *self.elapsed.lock().unwrap() += by;
    }
}

impl Clock for FakeClock {
    fn instant(&self) -> Instant {
        self.instant + *self.elapsed.lock().unwrap()
    }

    fn wall(&self) -> SystemTime {
        self.wall + *self.elapsed.lock().unwrap()
    }
}

/// Timeouts short enough for the tests: a stall costs a fraction of a second.
pub fn quick_timeouts() -> Timeouts {
    Timeouts {
        connect: Duration::from_millis(1500),
        headers: Duration::from_millis(400),
        stall: Duration::from_millis(400),
        body: Duration::from_millis(1500),
        upload: Duration::from_secs(5),
    }
}

/// A client keeping its files in `folder`, with the quick timeouts and `clock`.
pub fn client_in(folder: &Path, clock: &Arc<FakeClock>) -> ColleaguesClient {
    let (client, problem) = ColleaguesClient::with(folder, quick_timeouts(), clock.clone());
    assert!(problem.is_none(), "{problem:?}");
    client
}

/// The access key whose random symbols are values counting up from `seed`.
pub fn key(seed: u8) -> AccessKey {
    AccessKey::from_values(core::array::from_fn(|index| {
        (seed + u8::try_from(index).unwrap()) % 32
    }))
    .unwrap()
}

/// The invitation to the server at `base` (`http://127.0.0.1:port`) with `key`.
pub fn invitation(base: &str, key: &AccessKey) -> ServerInvitation {
    ServerInvitation::parse(&format!("{base}/#{}", key.header_value())).unwrap()
}

/// The analysis profile of this version of the app.
pub fn profile() -> AnalysisProfile {
    profile_of_revision(choreography::ANALYSIS_REVISION)
}

/// An analysis profile of `revision`.
pub fn profile_of_revision(revision: u32) -> AnalysisProfile {
    let model = |name: &str, seed: u8| {
        ModelIdentity::new(name, Sha256Digest::from_bytes([seed; 32])).unwrap()
    };
    AnalysisProfile::new(
        storage::FORMAT_VERSION,
        revision,
        FrameRate::new(10.0).unwrap(),
        model("rtmpose-s", 7),
        model("yolox-tiny", 3),
    )
    .unwrap()
}

/// The video source id of the `YouTube` video `id`.
pub fn youtube(id: &str) -> VideoSourceId {
    VideoSourceId::from_url(
        &VideoUrl::parse(&format!("https://www.youtube.com/watch?v={id}")).unwrap(),
    )
}

/// A standing person at `x`.
fn pose(x: f32) -> Pose {
    Pose::from_fn(|landmark| {
        let index = f32::from(u8::try_from(landmark.index()).unwrap());
        Keypoint::from_raw(x + 0.01 * index, 0.05 * index, 0.9).unwrap()
    })
}

/// A cast of a video lasting `seconds`, sampled at 10 fps, of two candidates, titled `title`,
/// as an extraction makes it.
pub fn extracted_cast(seconds: u64, title: &str) -> Cast {
    let timeline: Vec<Timestamp> = (0..seconds * 10)
        .map(|tenth| Timestamp::from_millis(tenth * 100))
        .collect();
    let dancer = PersonTrack::new(
        TrackId::new(1),
        timeline.iter().map(|&at| (at, pose(0.3))).collect(),
    )
    .unwrap();
    let other = PersonTrack::new(TrackId::new(2), vec![(timeline[0], pose(0.6))]).unwrap();
    Cast::new(
        VideoInfo::new(Duration::from_secs(seconds), FrameRate::new(25.0).unwrap()),
        FrameRate::new(10.0).unwrap(),
        timeline,
        vec![dancer, other],
    )
    .unwrap()
    .with_video_title(Some(VideoTitle::new(title).unwrap()))
}

/// The shared analysis of the `YouTube` video `id`, lasting `seconds`, of `profile`.
pub fn analysis_of(profile: &AnalysisProfile, id: &str, seconds: u64) -> SharedAnalysis {
    SharedAnalysis::of_extraction(
        profile.clone(),
        &youtube(id),
        extracted_cast(seconds, "Kids group dance"),
    )
    .unwrap()
}

/// The shared analysis of the `YouTube` video `id`, of this app's profile.
pub fn analysis(id: &str) -> SharedAnalysis {
    analysis_of(&profile(), id, 3)
}
