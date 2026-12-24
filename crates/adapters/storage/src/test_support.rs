//! Shared fixtures for the unit tests of this crate.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use body::{Confidence, Keypoint, Pose};
use choreography::{
    CandidateJoining, Cast, ExtractionTime, FrameRate, PersonTrack, Timestamp, TrackId, VideoInfo,
    VideoSourceId, VideoTitle, VideoUrl,
};

/// The video source id of the address `text`.
pub fn source_of(text: &str) -> VideoSourceId {
    VideoSourceId::from_url(&VideoUrl::parse(text).unwrap())
}

/// A JPEG image of `width` × `height` pixels as far as its headers tell, without picture data:
/// enough to pass the checks of a video thumbnail.
pub fn jpeg_of(width: u16, height: u16) -> Vec<u8> {
    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0B, 0x08];
    jpeg.extend(height.to_be_bytes());
    jpeg.extend(width.to_be_bytes());
    jpeg.extend([0x01, 0x01, 0x11, 0x00, 0xFF, 0xD9]);
    jpeg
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

/// A two-second cast of two candidates, best first: track 5, with a gap, timestamps with
/// nanosecond detail and a fractional native frame rate, then track 2, seen once.
pub fn cast_with_two_candidates() -> Cast {
    let native = FrameRate::from_ratio(30_000, 1001).unwrap();
    let timeline = vec![
        Timestamp::ZERO,
        Timestamp::from_millis(100),
        native.timestamp_of(7),
        Timestamp::from_millis(2000),
    ];
    let dancer = PersonTrack::new(
        TrackId::new(5),
        vec![
            (timeline[0], awkward_pose(0.0)),
            (timeline[2], awkward_pose(0.01)),
            (timeline[3], awkward_pose(0.02)),
        ],
    )
    .unwrap();
    let passer_by =
        PersonTrack::new(TrackId::new(2), vec![(timeline[1], awkward_pose(0.5))]).unwrap();
    Cast::new(
        VideoInfo::new(core::time::Duration::from_secs(2), native),
        FrameRate::new(10.0).unwrap(),
        timeline,
        vec![dancer, passer_by],
    )
    .unwrap()
}

/// [`cast_with_two_candidates`] with the video title "Kids group dance", extracted at
/// 1 798 000 000 s after the epoch.
pub fn described_cast() -> Cast {
    cast_with_two_candidates()
        .with_video_title(Some(VideoTitle::new("Kids group dance").unwrap()))
        .with_extraction_time(Some(ExtractionTime::from_unix_secs(1_798_000_000)))
}

/// [`cast_with_two_candidates`] with its two candidates joined by the teacher into one, track
/// 2, the reference dancer.
pub fn joined_cast() -> Cast {
    CandidateJoining::new(Confidence::new(0.3).unwrap())
        .join(
            &cast_with_two_candidates(),
            &[TrackId::new(5), TrackId::new(2)],
        )
        .unwrap()
}

/// A one-second cast with a single candidate seen once, told apart by `shift`.
pub fn single_candidate_cast(shift: f32) -> Cast {
    let track = PersonTrack::new(
        TrackId::new(0),
        vec![(Timestamp::ZERO, awkward_pose(shift))],
    )
    .unwrap();
    Cast::new(
        VideoInfo::new(
            core::time::Duration::from_secs(1),
            FrameRate::new(25.0).unwrap(),
        ),
        FrameRate::new(10.0).unwrap(),
        vec![Timestamp::ZERO],
        vec![track],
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
