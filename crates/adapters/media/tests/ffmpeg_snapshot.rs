//! Checks of the ffmpeg snapshot taker against the real ffprobe and ffmpeg executables.
//!
//! Each test generates a short synthetic video with ffmpeg's `testsrc` source into a temporary
//! folder, which is deleted afterwards. No picture of a real video is used.
//!
//! `ffmpeg` and `ffprobe` must be on the `PATH`, or set `BALLACONME_FFMPEG` and
//! `BALLACONME_FFPROBE`. When ffmpeg is missing, the tests pass without checking anything,
//! unless `BALLACONME_REQUIRE_FFMPEG` is set, as it is in CI: then they fail.

#![allow(missing_docs)]

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;
use std::{env, fs};

use choreography::{
    Cancellation, FrameSize, SnapshotCrop, SnapshotError, SnapshotPicture, SnapshotTaker, Timestamp,
};
use media::FfmpegSnapshotTaker;

/// A temporary folder for generated videos, and a taker that uses the real executables.
struct Fixture {
    folder: PathBuf,
    ffmpeg: OsString,
    taker: FfmpegSnapshotTaker,
}

impl Fixture {
    /// The fixture, or `None` when ffmpeg is not installed and not required.
    fn new() -> Option<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let ffmpeg = env::var_os("BALLACONME_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
        let ffprobe = env::var_os("BALLACONME_FFPROBE").unwrap_or_else(|| "ffprobe".into());
        let installed = Command::new(&ffmpeg)
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        if !installed {
            assert!(
                env::var_os("BALLACONME_REQUIRE_FFMPEG").is_none(),
                "ffmpeg is required: put it on the PATH or set BALLACONME_FFMPEG"
            );
            eprintln!("ffmpeg is not installed: skipping");
            return None;
        }
        // A space and an accent check that paths reach ffmpeg intact.
        let folder = env::temp_dir().join(format!(
            "ballaconme snapshot è-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&folder).unwrap();
        Some(Self {
            folder,
            taker: FfmpegSnapshotTaker::new(&ffmpeg, ffprobe),
            ffmpeg,
        })
    }

    /// A synthetic video of `seconds` at 25 fps, `width` × `height` pixels, saved as `name`,
    /// with `extra` output options.
    fn video(&self, name: &str, width: u32, height: u32, seconds: u32, extra: &[&str]) -> PathBuf {
        let path = self.folder.join(name);
        let status = Command::new(&self.ffmpeg)
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y"])
            .args(["-f", "lavfi", "-i"])
            .arg(format!(
                "testsrc=size={width}x{height}:rate=25:duration={seconds}"
            ))
            .args(["-pix_fmt", "yuv420p"])
            .args(extra)
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success(), "ffmpeg could not generate {name}");
        path
    }

    /// The names of the files in the folder.
    fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    fn take(
        &self,
        video: &Path,
        at: Timestamp,
        crop: SnapshotCrop,
    ) -> Result<SnapshotPicture, SnapshotError> {
        self.taker.take(video, at, crop, &Cancellation::new())
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn reads_the_frame_size_of_a_video() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    let video = fixture.video("dance.mp4", 640, 360, 2, &[]);
    let size = fixture
        .taker
        .frame_size(&video, &Cancellation::new())
        .unwrap();
    assert_eq!((size.width(), size.height()), (640, 360));
}

#[test]
fn reads_the_upright_size_of_a_video_recorded_on_its_side() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    let plain = fixture.video("plain.mp4", 640, 360, 1, &[]);
    let turned = fixture.folder.join("turned.mp4");
    let status = Command::new(&fixture.ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y"])
        .args(["-display_rotation", "90", "-i"])
        .arg(&plain)
        .args(["-c", "copy"])
        .arg(&turned)
        .status()
        .unwrap();
    assert!(status.success());
    let size = fixture
        .taker
        .frame_size(&turned, &Cancellation::new())
        .unwrap();
    assert_eq!((size.width(), size.height()), (360, 640));
}

#[test]
fn takes_a_small_portrait_snapshot_without_writing_any_file() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    let video = fixture.video("dance.mp4", 1280, 720, 4, &[]);
    let before = fixture.files();
    let frame = FrameSize::new(1280, 720).unwrap();
    let crop = SnapshotCrop::new(frame, 444, 94, 408, 544).unwrap();
    let started = Instant::now();
    let picture = fixture
        .take(&video, Timestamp::from_millis(2_500), crop)
        .unwrap();
    eprintln!(
        "snapshot of {}×{} in {:?}, {} bytes",
        picture.width(),
        picture.height(),
        started.elapsed(),
        picture.as_jpeg().len()
    );
    assert_eq!((picture.width(), picture.height()), (180, 240));
    assert!(picture.as_jpeg().len() <= 30 * 1024, "{picture:?}");
    assert_eq!(
        fixture.files(),
        before,
        "nothing is written next to the video"
    );
}

#[test]
fn scales_a_small_crop_up_to_the_snapshot_height() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    let video = fixture.video("small.mp4", 320, 180, 1, &[]);
    let crop = SnapshotCrop::new(FrameSize::new(320, 180).unwrap(), 0, 0, 90, 120).unwrap();
    let picture = fixture.take(&video, Timestamp::ZERO, crop).unwrap();
    assert_eq!((picture.width(), picture.height()), (180, 240));
}

#[test]
fn reports_a_missing_video_and_a_file_that_is_no_video() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    let missing = fixture.folder.join("gone.mp4");
    assert!(matches!(
        fixture.taker.frame_size(&missing, &Cancellation::new()),
        Err(SnapshotError::Unreadable(_))
    ));
    let crop = SnapshotCrop::new(FrameSize::new(640, 360).unwrap(), 0, 0, 90, 120).unwrap();
    assert!(matches!(
        fixture.take(&missing, Timestamp::ZERO, crop),
        Err(SnapshotError::Unreadable(_))
    ));
    let text = fixture.folder.join("video.mp4");
    fs::write(&text, b"<html>an error page</html>").unwrap();
    assert!(matches!(
        fixture.take(&text, Timestamp::ZERO, crop),
        Err(SnapshotError::Unreadable(_))
    ));
}

#[test]
fn gives_no_picture_past_the_end_of_the_video() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    let video = fixture.video("short.mp4", 640, 360, 1, &[]);
    let crop = SnapshotCrop::new(FrameSize::new(640, 360).unwrap(), 0, 0, 90, 120).unwrap();
    assert!(
        fixture
            .take(&video, Timestamp::from_millis(30_000), crop)
            .is_err()
    );
}

#[test]
fn stops_once_cancelled() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    let video = fixture.video("dance.mp4", 640, 360, 1, &[]);
    let cancellation = Cancellation::new();
    cancellation.cancel();
    let crop = SnapshotCrop::new(FrameSize::new(640, 360).unwrap(), 0, 0, 90, 120).unwrap();
    assert_eq!(
        fixture
            .taker
            .take(&video, Timestamp::ZERO, crop, &cancellation),
        Err(SnapshotError::Cancelled)
    );
}
