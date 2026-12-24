//! Checks of the ffmpeg thumbnail maker against the real ffmpeg executable.
//!
//! Each test generates a synthetic picture with ffmpeg's `testsrc` source into a temporary
//! folder, which is deleted afterwards. No picture of a real video is used.
//!
//! `ffmpeg` must be on the `PATH`, or set `BALLACONME_FFMPEG`. When it is missing, the tests
//! pass without checking anything, unless `BALLACONME_REQUIRE_FFMPEG` is set, as it is in CI:
//! then they fail.

#![allow(missing_docs)]

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::{env, fs};

use choreography::{Cancellation, VideoThumbnail};
use media::{FfmpegThumbnailMaker, ThumbnailError};

/// A temporary folder for generated pictures, and a maker that uses the real executable.
struct Fixture {
    folder: PathBuf,
    ffmpeg: OsString,
    maker: FfmpegThumbnailMaker,
}

impl Fixture {
    /// The fixture, or `None` when ffmpeg is not installed and not required.
    fn new() -> Option<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let ffmpeg = env::var_os("BALLACONME_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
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
            "ballaconme thumbnail è-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&folder).unwrap();
        Some(Self {
            folder,
            maker: FfmpegThumbnailMaker::new(&ffmpeg),
            ffmpeg,
        })
    }

    /// A synthetic test picture of `width` × `height` pixels, saved as `name`.
    fn picture(&self, name: &str, width: u32, height: u32) -> PathBuf {
        let path = self.folder.join(name);
        let status = Command::new(&self.ffmpeg)
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y"])
            .args(["-f", "lavfi", "-i"])
            .arg(format!("testsrc=size={width}x{height}"))
            .args(["-frames:v", "1"])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success(), "ffmpeg could not generate {name}");
        path
    }

    fn make(&self, picture: &std::path::Path) -> Result<VideoThumbnail, ThumbnailError> {
        self.maker.make(picture, &Cancellation::new())
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn makes_a_small_jpeg_of_a_wide_picture() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    let picture = fixture.picture("published.png", 1280, 720);
    let thumbnail = fixture.make(&picture).unwrap();
    assert_eq!((thumbnail.width(), thumbnail.height()), (320, 180));
    assert!(thumbnail.as_jpeg().len() <= 40 * 1024, "{thumbnail:?}");
    assert!(picture.is_file(), "the published picture is left as it is");
}

#[test]
fn keeps_the_proportions_of_a_tall_picture() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    let picture = fixture.picture("published.jpg", 720, 1280);
    let thumbnail = fixture.make(&picture).unwrap();
    assert_eq!((thumbnail.width(), thumbnail.height()), (180, 320));
}

#[test]
fn fits_a_small_picture_into_the_box_too() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    let picture = fixture.picture("small.png", 160, 90);
    let thumbnail = fixture.make(&picture).unwrap();
    assert_eq!((thumbnail.width(), thumbnail.height()), (320, 180));
}

#[test]
fn reports_a_file_that_is_no_picture_and_a_missing_one() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    let text = fixture.folder.join("thumbnail.webp");
    fs::write(&text, b"<html>an error page</html>").unwrap();
    assert!(matches!(
        fixture.make(&text),
        Err(ThumbnailError::Failed(_))
    ));
    let missing = fixture.folder.join("missing.jpg");
    assert!(matches!(
        fixture.make(&missing),
        Err(ThumbnailError::Failed(_))
    ));
}
