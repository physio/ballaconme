//! Shared fixtures for the unit tests of this crate.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use body::{Keypoint, Pose};
use choreography::{
    Choreography, FrameRate, PoseSample, Timestamp, VideoInfo, VideoSourceId, VideoUrl,
};

/// The video source id of the address `text`.
pub fn source_of(text: &str) -> VideoSourceId {
    VideoSourceId::from_url(&VideoUrl::parse(text).unwrap())
}

/// The video source id used by most tests.
pub fn source() -> VideoSourceId {
    source_of("https://www.youtube.com/watch?v=cK-nxKOJUY8")
}

/// A pose with awkward values: fractions that are not exact in binary, a keypoint outside the
/// frame and one with zero confidence.
fn awkward_pose(shift: f32) -> Pose {
    Pose::from_fn(|landmark| {
        let index = f32::from(u8::try_from(landmark.index()).unwrap());
        match landmark.index() {
            0 => Keypoint::from_raw(-0.05 + shift, 0.1, 0.0).unwrap(),
            1 => Keypoint::from_raw(1.9 + shift, 1.02, 1.0).unwrap(),
            _ => Keypoint::from_raw(0.1 * index + shift, 0.033_333 * index, 0.123_456_79).unwrap(),
        }
    })
}

/// A two-second choreography with a gap, timestamps with nanosecond detail and a fractional
/// native frame rate.
pub fn choreography_with_gaps() -> Choreography {
    let native = FrameRate::from_ratio(30_000, 1001).unwrap();
    Choreography::new(
        VideoInfo::new(core::time::Duration::from_secs(2), native),
        FrameRate::new(10.0).unwrap(),
        vec![
            PoseSample::found(Timestamp::ZERO, awkward_pose(0.0)),
            PoseSample::gap(Timestamp::from_millis(100)),
            PoseSample::found(native.timestamp_of(7), awkward_pose(0.01)),
            PoseSample::found(Timestamp::from_millis(2000), awkward_pose(0.02)),
        ],
    )
    .unwrap()
}

/// A one-second choreography with a single pose, told apart by `shift`.
pub fn single_pose_choreography(shift: f32) -> Choreography {
    Choreography::new(
        VideoInfo::new(
            core::time::Duration::from_secs(1),
            FrameRate::new(25.0).unwrap(),
        ),
        FrameRate::new(10.0).unwrap(),
        vec![PoseSample::found(Timestamp::ZERO, awkward_pose(shift))],
    )
    .unwrap()
}

/// A fresh temporary folder path, deleted with everything in it when dropped. The folder
/// itself is not created.
pub struct TestFolder {
    path: PathBuf,
}

impl TestFolder {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "ballaconme-test-store-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&path);
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The names of the entries in the folder, sorted.
    pub fn entries(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.path)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}
