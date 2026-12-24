//! The ffmpeg snapshot taker: reads the frame size of a local reference video with ffprobe, and
//! cuts the picture of a candidate snapshot from one of its frames with ffmpeg.

use std::collections::HashMap;
use std::ffi::OsString;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use choreography::{
    Cancellation, FrameSize, SNAPSHOT_PICTURE_HEIGHT, SnapshotCrop, SnapshotError, SnapshotPicture,
    SnapshotTaker, Timestamp,
};

use crate::ffmpeg::{UNREADABLE, file_input};
use crate::process::{CommandSpec, ProcessExit, ProcessRunner, RunError, SystemProcessRunner};

/// The JPEG quality scale of ffmpeg, from 2 (best) to 31 (smallest): 5 keeps a picture 240
/// pixels tall sharp at a few KiB to about 15 KiB.
const JPEG_QUALITY: &str = "5";

/// Takes candidate snapshots with the ffprobe and ffmpeg executables. ffmpeg seeks to the
/// snapshot moment, crops the frame, scales it to [`SNAPSHOT_PICTURE_HEIGHT`] pixels tall and
/// pipes it as a JPEG: the picture never touches the disk. At most
/// [`SnapshotPicture::MAX_BYTES`] are read.
///
/// The frames are those the frame decoder decodes: ffmpeg turns a video recorded on its side
/// upright, so its frame size has the sides of the upright picture.
#[derive(Debug, Clone)]
pub struct FfmpegSnapshotTaker<R = SystemProcessRunner> {
    ffmpeg: PathBuf,
    ffprobe: PathBuf,
    runner: R,
}

impl FfmpegSnapshotTaker {
    /// A taker that runs the `ffmpeg` and `ffprobe` executables (paths, or names looked up on
    /// the `PATH`).
    #[must_use]
    pub fn new(ffmpeg: impl Into<PathBuf>, ffprobe: impl Into<PathBuf>) -> Self {
        Self::with_runner(ffmpeg, ffprobe, SystemProcessRunner)
    }
}

impl<R> FfmpegSnapshotTaker<R> {
    /// Like [`FfmpegSnapshotTaker::new`], with a custom process runner.
    #[must_use]
    pub fn with_runner(ffmpeg: impl Into<PathBuf>, ffprobe: impl Into<PathBuf>, runner: R) -> Self {
        Self {
            ffmpeg: ffmpeg.into(),
            ffprobe: ffprobe.into(),
            runner,
        }
    }

    /// The ffprobe command line that tells the size and the rotation of the first video stream
    /// of `video`.
    fn probe_command(&self, video: &Path) -> CommandSpec {
        let mut args: Vec<OsString> = [
            "-hide_banner",
            "-loglevel",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height:stream_side_data=rotation",
            "-of",
            "flat",
            "-i",
        ]
        .into_iter()
        .map(OsString::from)
        .collect();
        args.push(file_input(video));
        CommandSpec {
            program: self.ffprobe.clone(),
            args,
            env: Vec::new(),
        }
    }

    /// The ffmpeg command line that pipes the frame of `video` at `at`, cut to `crop`, as a
    /// small JPEG.
    fn take_command(&self, video: &Path, at: Timestamp, crop: SnapshotCrop) -> CommandSpec {
        // Seeking before the input decodes from the key frame before `at` and drops the frames
        // before it: quick and exact. The position counts from the start of the file, as the
        // timeline of the frame decoder does.
        let mut args: Vec<OsString> = [
            "-hide_banner",
            "-nostdin",
            "-loglevel",
            "error",
            "-ss",
            &format!("{:.3}", at.as_secs_f64()),
            "-i",
        ]
        .into_iter()
        .map(OsString::from)
        .collect();
        args.push(file_input(video));
        let filter = format!(
            "crop={}:{}:{}:{},scale=-2:{SNAPSHOT_PICTURE_HEIGHT}",
            crop.width(),
            crop.height(),
            crop.left(),
            crop.top()
        );
        args.extend(
            [
                "-map",
                "0:v:0",
                "-frames:v",
                "1",
                "-vf",
                &filter,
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

impl<R: ProcessRunner> SnapshotTaker for FfmpegSnapshotTaker<R> {
    type Video = Path;

    fn frame_size(
        &self,
        video: &Path,
        cancellation: &Cancellation,
    ) -> Result<FrameSize, SnapshotError> {
        let mut lines = Vec::new();
        let output = self
            .runner
            .run(
                &self.probe_command(video),
                &mut |line| lines.push(line.to_owned()),
                cancellation,
            )
            .map_err(|error| run_error("ffprobe", error))?;
        if !output.succeeded() {
            return Err(classify_failure("ffprobe", &output.stderr));
        }
        parse_frame_size(&lines)
    }

    fn take(
        &self,
        video: &Path,
        at: Timestamp,
        crop: SnapshotCrop,
        cancellation: &Cancellation,
    ) -> Result<SnapshotPicture, SnapshotError> {
        let mut jpeg = Vec::new();
        let output = self
            .runner
            .run_streaming(
                &self.take_command(video, at, crop),
                &mut |chunk| {
                    jpeg.extend_from_slice(chunk);
                    if jpeg.len() > SnapshotPicture::MAX_BYTES {
                        ControlFlow::Break(())
                    } else {
                        ControlFlow::Continue(())
                    }
                },
                cancellation,
            )
            .map_err(|error| run_error("ffmpeg", error))?;
        if output.exit == ProcessExit::Failed {
            return Err(classify_failure("ffmpeg", &output.stderr));
        }
        SnapshotPicture::from_jpeg(jpeg).map_err(SnapshotError::Invalid)
    }
}

/// Reads the `flat` output of ffprobe: the width and height of the first video stream, their
/// sides swapped when the stream is displayed turned by a quarter turn.
fn parse_frame_size(lines: &[String]) -> Result<FrameSize, SnapshotError> {
    let entries: HashMap<&str, &str> = lines
        .iter()
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim(), value.trim().trim_matches('"')))
        .collect();
    let side = |key: &str| entries.get(key).and_then(|value| value.parse::<u32>().ok());
    let (Some(width), Some(height)) = (
        side("streams.stream.0.width"),
        side("streams.stream.0.height"),
    ) else {
        return Err(SnapshotError::Unreadable(
            "the file has no video stream of known size".into(),
        ));
    };
    let quarter_turn = entries
        .iter()
        .filter(|(key, _)| {
            key.starts_with("streams.stream.0.side_data_list.") && key.ends_with(".rotation")
        })
        .filter_map(|(_, value)| value.parse::<f64>().ok())
        .any(|degrees| (degrees.abs() % 180.0 - 90.0).abs() < 1.0);
    let (width, height) = if quarter_turn {
        (height, width)
    } else {
        (width, height)
    };
    FrameSize::new(width, height).map_err(|error| SnapshotError::Unreadable(error.to_string()))
}

/// Turns a failure to run `tool` into a domain error.
fn run_error(tool: &str, error: RunError) -> SnapshotError {
    match error {
        RunError::NotFound => SnapshotError::ToolMissing,
        RunError::Cancelled => SnapshotError::Cancelled,
        RunError::Io(error) => SnapshotError::Failed(format!("cannot run {tool}: {error}")),
    }
}

/// Turns what `tool` wrote to standard error when it failed into a domain error: its last line.
fn classify_failure(tool: &str, stderr: &str) -> SnapshotError {
    let detail = stderr
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .map_or_else(|| format!("{tool} exited with an error"), str::to_owned);
    let lower = stderr.to_lowercase();
    if UNREADABLE.iter().any(|phrase| lower.contains(phrase)) {
        SnapshotError::Unreadable(detail)
    } else {
        SnapshotError::Failed(detail)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use choreography::SnapshotPictureError;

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

    /// Plays the part of ffprobe and ffmpeg: writes `stdout` in chunks of `chunk` bytes, as
    /// long as it is listened to, then ends as scripted.
    struct FakeTool {
        stdout: Vec<u8>,
        chunk: usize,
        ending: Result<(ProcessExit, &'static str), fn() -> RunError>,
        commands: RefCell<Vec<CommandSpec>>,
        written: RefCell<usize>,
    }

    impl FakeTool {
        fn writing(stdout: impl Into<Vec<u8>>) -> Self {
            Self {
                stdout: stdout.into(),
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

    impl ProcessRunner for FakeTool {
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

    fn taker(fake: FakeTool) -> FfmpegSnapshotTaker<FakeTool> {
        FfmpegSnapshotTaker::with_runner("ffmpeg", "ffprobe", fake)
    }

    fn video() -> &'static Path {
        Path::new("C:/cache/download-1/video.mp4")
    }

    fn frame_size(fake: FakeTool) -> Result<FrameSize, SnapshotError> {
        taker(fake).frame_size(video(), &Cancellation::new())
    }

    fn crop() -> SnapshotCrop {
        SnapshotCrop::new(FrameSize::new(1280, 720).unwrap(), 444, 94, 408, 544).unwrap()
    }

    fn take(fake: FakeTool) -> (Result<SnapshotPicture, SnapshotError>, FakeTool) {
        let taker = taker(fake);
        let result = taker.take(
            video(),
            Timestamp::from_millis(12_345),
            crop(),
            &Cancellation::new(),
        );
        (result, taker.runner)
    }

    fn args(command: &CommandSpec) -> Vec<String> {
        command
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn reads_the_frame_size_of_the_first_video_stream() {
        let fake = FakeTool::writing("streams.stream.0.width=1280\nstreams.stream.0.height=720\n");
        let taker = taker(fake);
        let size = taker.frame_size(video(), &Cancellation::new()).unwrap();
        assert_eq!((size.width(), size.height()), (1280, 720));
        let commands = taker.runner.commands.borrow();
        assert_eq!(commands[0].program, PathBuf::from("ffprobe"));
        let args = args(&commands[0]);
        assert_eq!(args.last().unwrap(), "file:C:/cache/download-1/video.mp4");
        assert!(args.contains(&"stream=width,height:stream_side_data=rotation".to_owned()));
    }

    #[test]
    fn swaps_the_sides_of_a_video_recorded_on_its_side() {
        for rotation in ["90", "-90", "270", "\"-270\""] {
            let fake = FakeTool::writing(format!(
                "streams.stream.0.width=1920\nstreams.stream.0.height=1080\n\
                 streams.stream.0.side_data_list.side_data.0.rotation={rotation}\n"
            ));
            let size = frame_size(fake).unwrap();
            assert_eq!((size.width(), size.height()), (1080, 1920), "{rotation}");
        }
        let upside_down = FakeTool::writing(
            "streams.stream.0.width=1920\nstreams.stream.0.height=1080\n\
             streams.stream.0.side_data_list.side_data.0.rotation=180\n",
        );
        let size = frame_size(upside_down).unwrap();
        assert_eq!((size.width(), size.height()), (1920, 1080));
    }

    #[test]
    fn reports_a_file_without_a_video_stream_of_known_size_as_unreadable() {
        for stdout in [
            "",
            "streams.stream.0.width=1280\n",
            "streams.stream.0.width=N/A\nstreams.stream.0.height=720\n",
            "streams.stream.0.width=0\nstreams.stream.0.height=720\n",
        ] {
            assert!(
                matches!(
                    frame_size(FakeTool::writing(stdout)),
                    Err(SnapshotError::Unreadable(_))
                ),
                "{stdout}"
            );
        }
    }

    #[test]
    fn reports_a_missing_or_damaged_video_with_the_last_error_line() {
        let missing = FakeTool::writing("").ending(Ok((
            ProcessExit::Failed,
            "file:C:/gone.mp4: No such file or directory\n",
        )));
        assert_eq!(
            frame_size(missing),
            Err(SnapshotError::Unreadable(
                "file:C:/gone.mp4: No such file or directory".into()
            ))
        );
        let other = FakeTool::writing("").ending(Ok((ProcessExit::Failed, "")));
        assert_eq!(
            frame_size(other),
            Err(SnapshotError::Failed("ffprobe exited with an error".into()))
        );
    }

    #[test]
    fn asks_ffmpeg_for_one_cropped_frame_at_the_moment_as_a_small_jpeg_on_its_output() {
        let (result, fake) = take(FakeTool::writing(jpeg_of(180, 240)));
        let picture = result.unwrap();
        assert_eq!((picture.width(), picture.height()), (180, 240));
        let commands = fake.commands.borrow();
        assert_eq!(commands[0].program, PathBuf::from("ffmpeg"));
        let args = args(&commands[0]);
        let after = |flag: &str| args[args.iter().position(|arg| arg == flag).unwrap() + 1].clone();
        let position = |flag: &str| args.iter().position(|arg| arg == flag).unwrap();
        assert_eq!(after("-ss"), "12.345");
        assert!(position("-ss") < position("-i"), "seeks before decoding");
        assert_eq!(after("-i"), "file:C:/cache/download-1/video.mp4");
        assert_eq!(after("-frames:v"), "1");
        assert_eq!(after("-vf"), "crop=408:544:444:94,scale=-2:240");
        assert_eq!(after("-c:v"), "mjpeg");
        assert_eq!(args.last().unwrap(), "pipe:1");
        assert!(
            !args
                .iter()
                .any(|arg| arg == "-y" || arg.to_ascii_lowercase().ends_with(".jpg")),
            "never writes a file"
        );
    }

    #[test]
    fn stops_ffmpeg_once_it_writes_more_than_a_snapshot_may_hold() {
        let mut huge = jpeg_of(180, 240);
        huge.resize(3 * SnapshotPicture::MAX_BYTES, 0);
        let mut fake = FakeTool::writing(huge);
        fake.chunk = 4096;
        let (result, fake) = take(fake);
        assert!(matches!(
            result,
            Err(SnapshotError::Invalid(
                SnapshotPictureError::TooLarge { .. }
            ))
        ));
        assert!(*fake.written.borrow() < 2 * SnapshotPicture::MAX_BYTES);
    }

    #[test]
    fn refuses_output_that_is_no_jpeg_or_nothing_at_all() {
        let (garbage, _) = take(FakeTool::writing(b"not a picture".to_vec()));
        assert_eq!(
            garbage,
            Err(SnapshotError::Invalid(SnapshotPictureError::NotJpeg))
        );
        // Seeking past the last frame: ffmpeg succeeds without writing anything.
        let (nothing, _) = take(FakeTool::writing(Vec::new()));
        assert_eq!(
            nothing,
            Err(SnapshotError::Invalid(SnapshotPictureError::NotJpeg))
        );
    }

    #[test]
    fn reports_a_frame_that_cannot_be_decoded() {
        let broken = FakeTool::writing(Vec::new()).ending(Ok((
            ProcessExit::Failed,
            "[h264] Invalid NAL unit size\nError while decoding stream #0:0\n",
        )));
        assert_eq!(
            take(broken).0,
            Err(SnapshotError::Unreadable(
                "Error while decoding stream #0:0".into()
            ))
        );
    }

    #[test]
    fn reports_a_missing_tool_a_cancellation_and_a_process_that_cannot_start() {
        let missing = FakeTool::writing(Vec::new()).ending(Err(|| RunError::NotFound));
        assert_eq!(take(missing).0, Err(SnapshotError::ToolMissing));
        let missing_probe = FakeTool::writing(Vec::new()).ending(Err(|| RunError::NotFound));
        assert_eq!(frame_size(missing_probe), Err(SnapshotError::ToolMissing));
        let cancelled = FakeTool::writing(Vec::new()).ending(Err(|| RunError::Cancelled));
        assert_eq!(take(cancelled).0, Err(SnapshotError::Cancelled));
        let broken = FakeTool::writing(Vec::new())
            .ending(Err(|| RunError::Io(std::io::Error::other("access denied"))));
        assert_eq!(
            take(broken).0,
            Err(SnapshotError::Failed(
                "cannot run ffmpeg: access denied".into()
            ))
        );
    }
}
