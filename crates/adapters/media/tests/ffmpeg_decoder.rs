//! Checks of the ffmpeg frame decoder against the real ffmpeg and ffprobe executables.
//!
//! Each test generates a tiny synthetic clip with ffmpeg's `testsrc` source into a temporary
//! folder, which is deleted afterwards.
//!
//! `ffmpeg` and `ffprobe` must be on the `PATH`, or set `BALLACONME_FFMPEG` and
//! `BALLACONME_FFPROBE`. When they are missing, the tests pass without checking anything,
//! unless `BALLACONME_REQUIRE_FFMPEG` is set, as it is in CI: then they fail.

#![allow(missing_docs)]

use std::ffi::OsString;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use std::{env, fs};

use choreography::{
    Cancellation, DecodedFrame, FrameDecoder, FrameDecoderError, FrameRate, Timestamp,
};
use media::FfmpegFrameDecoder;

/// A temporary folder for generated clips, and a decoder that uses the real executables.
struct Fixture {
    folder: PathBuf,
    ffmpeg: OsString,
    decoder: FfmpegFrameDecoder,
}

impl Fixture {
    /// The fixture, or `None` when ffmpeg is not installed and not required.
    fn new() -> Option<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let ffmpeg = env::var_os("BALLACONME_FFMPEG").unwrap_or_else(|| "ffmpeg".into());
        let ffprobe = env::var_os("BALLACONME_FFPROBE").unwrap_or_else(|| "ffprobe".into());
        let installed = [&ffmpeg, &ffprobe].iter().all(|tool| {
            Command::new(tool)
                .arg("-version")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
        });
        if !installed {
            assert!(
                env::var_os("BALLACONME_REQUIRE_FFMPEG").is_none(),
                "ffmpeg and ffprobe are required: put them on the PATH or set \
                 BALLACONME_FFMPEG and BALLACONME_FFPROBE"
            );
            eprintln!("ffmpeg or ffprobe is not installed: skipping");
            return None;
        }
        // A space and an accent check that paths reach ffmpeg intact.
        let folder = env::temp_dir().join(format!(
            "ballaconme ffmpeg è-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&folder).unwrap();
        Some(Self {
            folder,
            decoder: FfmpegFrameDecoder::new(&ffmpeg, ffprobe),
            ffmpeg,
        })
    }

    /// Runs ffmpeg with `args` to write the clip `name` into the folder.
    fn generate(&self, name: &str, args: &[&str]) -> PathBuf {
        let path = self.folder.join(name);
        let status = Command::new(&self.ffmpeg)
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y"])
            .args(args)
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success(), "ffmpeg could not generate {name}");
        path
    }

    /// A two-second test pattern, 32 × 24 pixels at 25 fps.
    fn clip(&self) -> PathBuf {
        self.generate(
            "clip.mp4",
            &[
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=32x24:rate=25:duration=2",
                "-pix_fmt",
                "yuv420p",
            ],
        )
    }

    /// Writes `bytes` as the file `name` into the folder.
    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.folder.join(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    /// Decodes `video` at `sampling` fps, stopping after `stop_after` frames.
    fn decode(
        &self,
        video: &Path,
        sampling: f64,
        stop_after: usize,
    ) -> (Vec<DecodedFrame>, Result<(), FrameDecoderError>) {
        let mut frames = Vec::new();
        let result = self.decoder.decode(
            video,
            FrameRate::new(sampling).unwrap(),
            &mut |decoded| {
                frames.push(decoded);
                if frames.len() == stop_after {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            },
            &Cancellation::new(),
        );
        (frames, result)
    }

    /// Decodes all of `video` at `sampling` fps.
    fn decode_all(&self, video: &Path, sampling: f64) -> Vec<DecodedFrame> {
        let (frames, result) = self.decode(video, sampling, usize::MAX);
        assert_eq!(result, Ok(()));
        frames
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn millis(frames: &[DecodedFrame]) -> Vec<u128> {
    frames
        .iter()
        .map(|decoded| decoded.timestamp().offset().as_millis())
        .collect()
}

fn size(decoded: &DecodedFrame) -> (u32, u32) {
    (decoded.frame().width(), decoded.frame().height())
}

/// Asserts that the frames sit on the grid of `sampling` fps from the start of the video.
fn assert_on_grid(frames: &[DecodedFrame], sampling: f64) {
    let rate = FrameRate::new(sampling).unwrap();
    for (index, decoded) in (0..).zip(frames) {
        assert_eq!(decoded.timestamp(), rate.timestamp_of(index));
    }
}

#[test]
fn probes_the_duration_and_the_native_frame_rate() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    let info = fixture.decoder.probe(&fixture.clip()).unwrap();
    assert_eq!(info.duration(), Duration::from_secs(2));
    assert_eq!(info.native_frame_rate(), FrameRate::new(25.0).unwrap());
}

#[test]
fn decodes_a_clip_at_the_sampling_rate() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    let frames = fixture.decode_all(&fixture.clip(), 4.0);
    assert_eq!(millis(&frames), [0, 250, 500, 750, 1000, 1250, 1500, 1750]);
    assert!(frames.iter().all(|decoded| size(decoded) == (32, 24)));
    assert_ne!(frames[0].frame(), frames[1].frame(), "the pattern moves");
}

#[test]
fn decodes_at_a_sampling_rate_that_does_not_divide_the_native_one() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    let frames = fixture.decode_all(&fixture.clip(), 15.0);
    assert_eq!(frames.len(), 30);
    assert_on_grid(&frames, 15.0);
}

#[test]
fn decodes_at_a_sampling_rate_above_the_native_one() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    let frames = fixture.decode_all(&fixture.clip(), 50.0);
    assert_eq!(frames.len(), 100);
    assert_on_grid(&frames, 50.0);
    assert_eq!(
        frames[0].frame(),
        frames[1].frame(),
        "each picture shows twice"
    );
}

#[test]
fn starts_the_timeline_at_the_start_of_a_file_whose_clock_does_not() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    // MPEG transport streams start their clock at about 1.4 s.
    let video = fixture.generate(
        "clip.ts",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=32x24:rate=25:duration=2",
            "-pix_fmt",
            "yuv420p",
            "-f",
            "mpegts",
        ],
    );
    assert_eq!(
        fixture.decoder.probe(&video).unwrap().duration(),
        Duration::from_secs(2)
    );
    let frames = fixture.decode_all(&video, 4.0);
    assert_eq!(millis(&frames), [0, 250, 500, 750, 1000, 1250, 1500, 1750]);
}

#[test]
fn repeats_the_first_picture_when_the_picture_starts_after_the_sound() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    let video = fixture.generate(
        "late.mp4",
        &[
            "-f",
            "lavfi",
            "-i",
            "sine=duration=3",
            "-itsoffset",
            "0.5",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=32x24:rate=25:duration=2",
            "-map",
            "1:v",
            "-map",
            "0:a",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
        ],
    );
    let frames = fixture.decode_all(&video, 4.0);
    // The picture runs from about 0.5 s to 2.5 s.
    assert!((9..=11).contains(&frames.len()), "{:?}", millis(&frames));
    assert_on_grid(&frames, 4.0);
    assert_eq!(frames[0].frame(), frames[1].frame());
    assert_ne!(frames[2].frame(), frames[4].frame());
}

#[test]
fn keeps_a_portrait_video_upright() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    let clip = fixture.clip();
    // A phone stores portrait video as landscape pictures with a rotation to display them.
    let video = fixture.generate(
        "portrait.mp4",
        &[
            "-display_rotation",
            "90",
            "-i",
            clip.to_str().unwrap(),
            "-c",
            "copy",
        ],
    );
    let frames = fixture.decode_all(&video, 4.0);
    assert_eq!(frames.len(), 8);
    assert!(frames.iter().all(|decoded| size(decoded) == (24, 32)));
}

#[test]
fn decodes_a_single_picture() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    let video = fixture.generate(
        "one.mp4",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=32x24:rate=25",
            "-frames:v",
            "1",
            "-pix_fmt",
            "yuv420p",
        ],
    );
    let frames = fixture.decode_all(&video, 4.0);
    assert_eq!(millis(&frames), [0]);
}

#[test]
fn stops_without_an_error_when_the_consumer_breaks() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    let (frames, result) = fixture.decode(&fixture.clip(), 4.0, 3);
    assert_eq!(result, Ok(()));
    assert_eq!(millis(&frames), [0, 250, 500]);
}

#[test]
fn stops_with_an_error_when_cancelled() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    let cancellation = Cancellation::new();
    let mut frames = Vec::new();
    let result = fixture.decoder.decode(
        &fixture.clip(),
        FrameRate::new(4.0).unwrap(),
        &mut |decoded| {
            frames.push(decoded.timestamp());
            cancellation.cancel();
            ControlFlow::Continue(())
        },
        &cancellation,
    );
    assert_eq!(result, Err(FrameDecoderError::Cancelled));
    assert_eq!(frames, [Timestamp::ZERO]);
}

#[test]
fn reports_a_corrupted_file_as_unreadable() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    let clip = fs::read(fixture.clip()).unwrap();
    let video = fixture.write("corrupted.mp4", &clip[..clip.len() / 4]);
    assert!(matches!(
        fixture.decoder.probe(&video),
        Err(FrameDecoderError::Unreadable(_))
    ));
    let (frames, result) = fixture.decode(&video, 4.0, usize::MAX);
    assert!(
        matches!(result, Err(FrameDecoderError::Unreadable(_))),
        "{result:?}"
    );
    assert_eq!(frames.len(), 0);
}

#[test]
fn reports_an_empty_file_as_unreadable() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    let video = fixture.write("empty.mp4", b"");
    let (_, result) = fixture.decode(&video, 4.0, usize::MAX);
    assert!(
        matches!(result, Err(FrameDecoderError::Unreadable(_))),
        "{result:?}"
    );
}

#[test]
fn reports_a_zero_length_video_as_unreadable() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    // An MP4 file cut to zero length keeps no video stream at all.
    let video = fixture.generate(
        "zero.mp4",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=32x24:rate=25",
            "-t",
            "0",
            "-pix_fmt",
            "yuv420p",
        ],
    );
    let (frames, result) = fixture.decode(&video, 4.0, usize::MAX);
    assert_eq!(
        result,
        Err(FrameDecoderError::Unreadable(
            "the file has no video stream".into()
        ))
    );
    assert_eq!(frames.len(), 0);
}

#[test]
fn reports_a_sound_only_file_as_unreadable() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    let video = fixture.generate(
        "sound.m4a",
        &["-f", "lavfi", "-i", "sine=duration=1", "-c:a", "aac"],
    );
    assert_eq!(
        fixture.decoder.probe(&video),
        Err(FrameDecoderError::Unreadable(
            "the file has no video stream".into()
        ))
    );
}

#[test]
fn reports_a_missing_file_as_unreadable() {
    let Some(fixture) = Fixture::new() else {
        return;
    };
    let (_, result) = fixture.decode(&fixture.folder.join("missing.mp4"), 4.0, usize::MAX);
    assert!(
        matches!(result, Err(FrameDecoderError::Unreadable(_))),
        "{result:?}"
    );
}

#[test]
fn reports_missing_executables() {
    let decoder = FfmpegFrameDecoder::new("ballaconme-no-ffmpeg", "ballaconme-no-ffprobe");
    assert_eq!(
        decoder.probe(Path::new("video.mp4")),
        Err(FrameDecoderError::ToolMissing)
    );
}
