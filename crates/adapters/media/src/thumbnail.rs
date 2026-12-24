//! The ffmpeg thumbnail maker: turns the picture a video site publishes for a video into a
//! small JPEG, the video thumbnail kept in the choreography library.

use core::fmt;
use std::ffi::OsString;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use choreography::{Cancellation, VideoThumbnail, VideoThumbnailError};

use crate::process::{CommandSpec, ProcessExit, ProcessRunner, RunError, SystemProcessRunner};

/// The box a video thumbnail is fitted into, in pixels a side: a 16:9 picture becomes 320×180.
pub const THUMBNAIL_BOX: u16 = 320;

/// The JPEG quality scale of ffmpeg, from 2 (best) to 31 (smallest): 5 keeps a 320×180 picture
/// sharp at around 10 to 20 KiB.
const JPEG_QUALITY: &str = "5";

/// Why a video thumbnail could not be made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThumbnailError {
    /// ffmpeg is not installed.
    ToolMissing,
    /// Making it was cancelled.
    Cancelled,
    /// ffmpeg failed, for example because the picture cannot be read. Holds its explanation.
    Failed(String),
    /// ffmpeg wrote something that is no valid video thumbnail.
    Invalid(VideoThumbnailError),
}

impl fmt::Display for ThumbnailError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ToolMissing => write!(f, "ffmpeg is not installed"),
            Self::Cancelled => write!(f, "making the video thumbnail was cancelled"),
            Self::Failed(detail) => write!(f, "the video thumbnail could not be made: {detail}"),
            Self::Invalid(error) => write!(f, "ffmpeg made no valid video thumbnail: {error}"),
        }
    }
}

impl std::error::Error for ThumbnailError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Invalid(error) => Some(error),
            _ => None,
        }
    }
}

/// Makes video thumbnails with the ffmpeg executable: the first picture of the file, fitted
/// into [`THUMBNAIL_BOX`] pixels a side with its proportions kept, as a JPEG piped from ffmpeg,
/// which never writes a file. At most [`VideoThumbnail::MAX_BYTES`] are read.
#[derive(Debug, Clone)]
pub struct FfmpegThumbnailMaker<R = SystemProcessRunner> {
    ffmpeg: PathBuf,
    runner: R,
}

impl FfmpegThumbnailMaker {
    /// A maker that runs the `ffmpeg` executable (a path, or a name looked up on the `PATH`).
    #[must_use]
    pub fn new(ffmpeg: impl Into<PathBuf>) -> Self {
        Self::with_runner(ffmpeg, SystemProcessRunner)
    }
}

impl<R> FfmpegThumbnailMaker<R> {
    /// Like [`FfmpegThumbnailMaker::new`], with a custom process runner.
    #[must_use]
    pub fn with_runner(ffmpeg: impl Into<PathBuf>, runner: R) -> Self {
        Self {
            ffmpeg: ffmpeg.into(),
            runner,
        }
    }

    /// The ffmpeg command line that pipes `picture` as a small JPEG.
    fn command(&self, picture: &Path) -> CommandSpec {
        let mut args: Vec<OsString> = ["-hide_banner", "-nostdin", "-loglevel", "error", "-i"]
            .into_iter()
            .map(OsString::from)
            .collect();
        // Always read as a local file, never as a URL or another protocol.
        let mut input = OsString::from("file:");
        input.push(picture.as_os_str());
        args.push(input);
        let scale = format!(
            "scale={THUMBNAIL_BOX}:{THUMBNAIL_BOX}:force_original_aspect_ratio=decrease:\
             force_divisible_by=2"
        );
        args.extend(
            [
                "-frames:v",
                "1",
                "-vf",
                &scale,
                "-c:v",
                "mjpeg",
                "-q:v",
                JPEG_QUALITY,
                "-f",
                "image2pipe",
                "pipe:1",
            ]
            .into_iter()
            .map(OsString::from),
        );
        CommandSpec {
            program: self.ffmpeg.clone(),
            args,
            env: Vec::new(),
        }
    }
}

impl<R: ProcessRunner> FfmpegThumbnailMaker<R> {
    /// The video thumbnail of the published `picture`, in any format ffmpeg reads.
    ///
    /// # Errors
    ///
    /// Returns [`ThumbnailError::ToolMissing`] without ffmpeg, [`ThumbnailError::Cancelled`]
    /// once `cancellation` is cancelled, [`ThumbnailError::Failed`] when ffmpeg fails, and
    /// [`ThumbnailError::Invalid`] when what it wrote is no valid video thumbnail (too large,
    /// for example).
    pub fn make(
        &self,
        picture: &Path,
        cancellation: &Cancellation,
    ) -> Result<VideoThumbnail, ThumbnailError> {
        let mut jpeg = Vec::new();
        let output = self
            .runner
            .run_streaming(
                &self.command(picture),
                &mut |chunk| {
                    jpeg.extend_from_slice(chunk);
                    if jpeg.len() > VideoThumbnail::MAX_BYTES {
                        ControlFlow::Break(())
                    } else {
                        ControlFlow::Continue(())
                    }
                },
                cancellation,
            )
            .map_err(|error| match error {
                RunError::NotFound => ThumbnailError::ToolMissing,
                RunError::Cancelled => ThumbnailError::Cancelled,
                RunError::Io(error) => {
                    ThumbnailError::Failed(format!("cannot run ffmpeg: {error}"))
                }
            })?;
        if output.exit == ProcessExit::Failed {
            let detail = output
                .stderr
                .lines()
                .map(str::trim)
                .rfind(|line| !line.is_empty())
                .map_or_else(|| "ffmpeg exited with an error".to_owned(), str::to_owned);
            return Err(ThumbnailError::Failed(detail));
        }
        VideoThumbnail::from_jpeg(jpeg).map_err(ThumbnailError::Invalid)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::process::ProcessOutput;

    /// A JPEG image of `width` × `height` pixels as far as its headers tell.
    fn jpeg_of(width: u16, height: u16) -> Vec<u8> {
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0B, 0x08];
        jpeg.extend(height.to_be_bytes());
        jpeg.extend(width.to_be_bytes());
        jpeg.extend([0x01, 0x01, 0x11, 0x00, 0xFF, 0xD9]);
        jpeg
    }

    /// Plays the part of ffmpeg: writes `stdout` in chunks of `chunk` bytes, as long as it is
    /// listened to, then ends as scripted.
    struct FakeFfmpeg {
        stdout: Vec<u8>,
        chunk: usize,
        ending: Result<(ProcessExit, &'static str), fn() -> RunError>,
        commands: RefCell<Vec<CommandSpec>>,
        written: RefCell<usize>,
    }

    impl FakeFfmpeg {
        fn writing(stdout: Vec<u8>) -> Self {
            Self {
                stdout,
                chunk: 7,
                ending: Ok((ProcessExit::Succeeded, "")),
                commands: RefCell::new(Vec::new()),
                written: RefCell::new(0),
            }
        }

        fn ending(mut self, ending: Result<(ProcessExit, &'static str), fn() -> RunError>) -> Self {
            self.ending = ending;
            self
        }
    }

    impl ProcessRunner for FakeFfmpeg {
        fn run_streaming(
            &self,
            command: &CommandSpec,
            on_stdout: &mut dyn FnMut(&[u8]) -> ControlFlow<()>,
            _cancellation: &Cancellation,
        ) -> Result<ProcessOutput, RunError> {
            self.commands.borrow_mut().push(command.clone());
            for chunk in self.stdout.chunks(self.chunk) {
                *self.written.borrow_mut() += chunk.len();
                if on_stdout(chunk).is_break() {
                    return Ok(ProcessOutput {
                        exit: ProcessExit::Stopped,
                        stderr: String::new(),
                    });
                }
            }
            match self.ending {
                Ok((exit, stderr)) => Ok(ProcessOutput {
                    exit,
                    stderr: stderr.to_owned(),
                }),
                Err(error) => Err(error()),
            }
        }
    }

    fn make(fake: FakeFfmpeg) -> (Result<VideoThumbnail, ThumbnailError>, FakeFfmpeg) {
        let maker = FfmpegThumbnailMaker::with_runner("ffmpeg", fake);
        let result = maker.make(
            Path::new("C:/cache/download-1/thumbnail.webp"),
            &Cancellation::new(),
        );
        (result, maker.runner)
    }

    #[test]
    fn makes_a_thumbnail_from_what_ffmpeg_pipes() {
        let (result, _) = make(FakeFfmpeg::writing(jpeg_of(320, 180)));
        let thumbnail = result.unwrap();
        assert_eq!((thumbnail.width(), thumbnail.height()), (320, 180));
        assert_eq!(thumbnail.as_jpeg(), jpeg_of(320, 180));
    }

    #[test]
    fn asks_ffmpeg_for_one_small_jpeg_of_the_local_file_on_its_output() {
        let (_, fake) = make(FakeFfmpeg::writing(jpeg_of(320, 180)));
        let commands = fake.commands.borrow();
        assert_eq!(commands[0].program, PathBuf::from("ffmpeg"));
        let args: Vec<String> = commands[0]
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        let after = |flag: &str| args[args.iter().position(|arg| arg == flag).unwrap() + 1].clone();
        assert_eq!(after("-i"), "file:C:/cache/download-1/thumbnail.webp");
        assert_eq!(after("-frames:v"), "1");
        assert_eq!(
            after("-vf"),
            "scale=320:320:force_original_aspect_ratio=decrease:force_divisible_by=2"
        );
        assert_eq!(after("-c:v"), "mjpeg");
        assert_eq!(args.last().unwrap(), "pipe:1");
    }

    #[test]
    fn stops_ffmpeg_once_it_writes_more_than_a_thumbnail_may_hold() {
        let mut huge = jpeg_of(320, 180);
        huge.resize(3 * VideoThumbnail::MAX_BYTES, 0);
        let mut fake = FakeFfmpeg::writing(huge);
        fake.chunk = 4096;
        let (result, fake) = make(fake);
        assert!(matches!(
            result,
            Err(ThumbnailError::Invalid(
                VideoThumbnailError::TooLarge { .. }
            ))
        ));
        assert!(*fake.written.borrow() < 2 * VideoThumbnail::MAX_BYTES);
    }

    #[test]
    fn refuses_output_that_is_no_jpeg() {
        let (result, _) = make(FakeFfmpeg::writing(b"not a picture".to_vec()));
        assert_eq!(
            result,
            Err(ThumbnailError::Invalid(VideoThumbnailError::NotJpeg))
        );
        let (nothing, _) = make(FakeFfmpeg::writing(Vec::new()));
        assert_eq!(
            nothing,
            Err(ThumbnailError::Invalid(VideoThumbnailError::NotJpeg))
        );
    }

    #[test]
    fn reports_a_picture_ffmpeg_cannot_read_with_its_last_error_line() {
        let fake = FakeFfmpeg::writing(Vec::new()).ending(Ok((
            ProcessExit::Failed,
            "first\nfile:C:/x.webp: Invalid data found when processing input\n\n",
        )));
        let (result, _) = make(fake);
        assert_eq!(
            result,
            Err(ThumbnailError::Failed(
                "file:C:/x.webp: Invalid data found when processing input".into()
            ))
        );
        let silent = FakeFfmpeg::writing(Vec::new()).ending(Ok((ProcessExit::Failed, "")));
        assert_eq!(
            make(silent).0,
            Err(ThumbnailError::Failed("ffmpeg exited with an error".into()))
        );
    }

    #[test]
    fn reports_a_missing_ffmpeg_a_cancellation_and_a_process_that_cannot_start() {
        let missing = FakeFfmpeg::writing(Vec::new()).ending(Err(|| RunError::NotFound));
        assert_eq!(make(missing).0, Err(ThumbnailError::ToolMissing));
        let cancelled = FakeFfmpeg::writing(Vec::new()).ending(Err(|| RunError::Cancelled));
        assert_eq!(make(cancelled).0, Err(ThumbnailError::Cancelled));
        let broken = FakeFfmpeg::writing(Vec::new())
            .ending(Err(|| RunError::Io(std::io::Error::other("access denied"))));
        assert_eq!(
            make(broken).0,
            Err(ThumbnailError::Failed(
                "cannot run ffmpeg: access denied".into()
            ))
        );
    }

    #[test]
    fn explains_each_failure() {
        assert_eq!(
            ThumbnailError::ToolMissing.to_string(),
            "ffmpeg is not installed"
        );
        assert_eq!(
            ThumbnailError::Cancelled.to_string(),
            "making the video thumbnail was cancelled"
        );
        assert_eq!(
            ThumbnailError::Failed("bad input".into()).to_string(),
            "the video thumbnail could not be made: bad input"
        );
        let invalid = ThumbnailError::Invalid(VideoThumbnailError::NotJpeg);
        assert_eq!(
            invalid.to_string(),
            "ffmpeg made no valid video thumbnail: the video thumbnail is not a complete JPEG \
             image"
        );
        assert!(std::error::Error::source(&invalid).is_some());
        assert!(std::error::Error::source(&ThumbnailError::ToolMissing).is_none());
    }
}
