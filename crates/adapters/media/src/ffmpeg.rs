//! The ffmpeg frame decoder: reads a local copy of a reference video with ffprobe and ffmpeg.

use std::collections::HashMap;
use std::ffi::OsString;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::time::Duration;

use choreography::{
    Cancellation, DecodedFrame, FrameDecoder, FrameDecoderError, FrameRate, Timestamp, VideoInfo,
};

use crate::ppm::{PpmError, PpmStream};
use crate::process::{CommandSpec, ProcessExit, ProcessRunner, RunError, SystemProcessRunner};

/// Decodes reference videos by running the ffprobe and ffmpeg executables as sidecars.
///
/// ffprobe reads the duration and the native frame rate. ffmpeg decodes the first video
/// stream, resamples it to the sampling rate and pipes the frames as RGB pixels, which never
/// touch the disk.
///
/// The timeline starts at the start of the file, as a video player shows it. Frame `i` sits
/// at `i / sampling rate`. When the picture starts later than the file, for example after a
/// sound-only lead-in, its first frame is repeated from the start of the timeline.
#[derive(Debug, Clone)]
pub struct FfmpegFrameDecoder<R = SystemProcessRunner> {
    ffmpeg: PathBuf,
    ffprobe: PathBuf,
    runner: R,
}

impl FfmpegFrameDecoder {
    /// A decoder that runs the `ffmpeg` and `ffprobe` executables (paths, or names looked up
    /// on the `PATH`).
    #[must_use]
    pub fn new(ffmpeg: impl Into<PathBuf>, ffprobe: impl Into<PathBuf>) -> Self {
        Self::with_runner(ffmpeg, ffprobe, SystemProcessRunner)
    }
}

impl<R> FfmpegFrameDecoder<R> {
    /// Like [`FfmpegFrameDecoder::new`], with a custom process runner.
    #[must_use]
    pub fn with_runner(ffmpeg: impl Into<PathBuf>, ffprobe: impl Into<PathBuf>, runner: R) -> Self {
        Self {
            ffmpeg: ffmpeg.into(),
            ffprobe: ffprobe.into(),
            runner,
        }
    }

    /// The ffprobe command line that describes the first video stream of `video`.
    fn probe_command(&self, video: &Path) -> CommandSpec {
        let mut args: Vec<OsString> = [
            "-hide_banner",
            "-loglevel",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "format=duration:stream=avg_frame_rate,r_frame_rate,duration",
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

    /// The ffmpeg command line that pipes the frames of `video` at the `sampling` rate.
    fn decode_command(&self, video: &Path, sampling: FrameRate) -> CommandSpec {
        let mut args: Vec<OsString> = ["-hide_banner", "-nostdin", "-loglevel", "error", "-i"]
            .into_iter()
            .map(OsString::from)
            .collect();
        args.push(file_input(video));
        // `start_time=0` puts output frame i at i / rate on the timeline of the file, which
        // ffmpeg starts at zero, even when the picture starts later. `passthrough` keeps
        // ffmpeg from adding or dropping frames after the filter.
        let filter = format!("fps={}:start_time=0", sampling.frames_per_second());
        args.extend(
            [
                "-map",
                "0:v:0",
                "-vf",
                &filter,
                "-fps_mode",
                "passthrough",
                "-pix_fmt",
                "rgb24",
                "-c:v",
                "ppm",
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

impl<R: ProcessRunner> FrameDecoder for FfmpegFrameDecoder<R> {
    type Video = Path;

    fn probe(&self, video: &Path) -> Result<VideoInfo, FrameDecoderError> {
        let mut lines = Vec::new();
        let output = self
            .runner
            .run(
                &self.probe_command(video),
                &mut |line| lines.push(line.to_owned()),
                &Cancellation::new(),
            )
            .map_err(|error| run_error("ffprobe", error))?;
        if !output.succeeded() {
            return Err(classify_failure("ffprobe", &output.stderr));
        }
        parse_probe(&lines)
    }

    fn decode(
        &self,
        video: &Path,
        sampling: FrameRate,
        on_frame: &mut dyn FnMut(DecodedFrame) -> ControlFlow<()>,
        cancellation: &Cancellation,
    ) -> Result<(), FrameDecoderError> {
        if cancellation.is_cancelled() {
            return Err(FrameDecoderError::Cancelled);
        }
        let info = self.probe(video)?;
        if info.duration().is_zero() {
            return Ok(());
        }

        let mut stream = PpmStream::default();
        let mut timeline = SampledTimeline::new(sampling, info.duration());
        let mut invalid = None;
        let mut cancelled = false;
        let mut place = |frame| {
            if cancellation.is_cancelled() {
                cancelled = true;
                return ControlFlow::Break(());
            }
            match timeline.next() {
                Placement::Keep(timestamp) => on_frame(DecodedFrame::new(timestamp, frame)),
                Placement::Skip => ControlFlow::Continue(()),
                Placement::PastTheEnd => ControlFlow::Break(()),
            }
        };
        let output = self
            .runner
            .run_streaming(
                &self.decode_command(video, sampling),
                &mut |chunk| {
                    stream.push(chunk, &mut place).unwrap_or_else(|error| {
                        invalid = Some(error);
                        ControlFlow::Break(())
                    })
                },
                cancellation,
            )
            .map_err(|error| run_error("ffmpeg", error))?;
        if cancelled {
            return Err(FrameDecoderError::Cancelled);
        }
        if let Some(error) = invalid {
            return Err(ppm_failure(&error));
        }
        match output.exit {
            ProcessExit::Stopped => Ok(()),
            ProcessExit::Failed => Err(classify_failure("ffmpeg", &output.stderr)),
            ProcessExit::Succeeded => stream.finish().map_err(|error| ppm_failure(&error)),
        }
    }
}

/// `video` as an ffmpeg input that is always read as a local file, never as a URL or another
/// protocol, whatever its name.
pub(crate) fn file_input(video: &Path) -> OsString {
    let mut input = OsString::from("file:");
    input.push(video.as_os_str());
    input
}

/// Gives each decoded frame its timestamp, and keeps the stream within the contract of the
/// port: timestamps strictly increase and stay before the end of the video.
#[derive(Debug)]
struct SampledTimeline {
    sampling: FrameRate,
    duration: Duration,
    next_index: u64,
    last: Option<Timestamp>,
}

/// What to do with the next decoded frame.
#[derive(Debug, PartialEq, Eq)]
enum Placement {
    /// Hand the frame over at this timestamp.
    Keep(Timestamp),
    /// Drop the frame: its timestamp would not be after the previous one. Happens only at
    /// sampling rates far beyond the timestamp resolution.
    Skip,
    /// The frame lies at or after the end of the video, and so do all the next ones.
    PastTheEnd,
}

impl SampledTimeline {
    fn new(sampling: FrameRate, duration: Duration) -> Self {
        Self {
            sampling,
            duration,
            next_index: 0,
            last: None,
        }
    }

    fn next(&mut self) -> Placement {
        let timestamp = self.sampling.timestamp_of(self.next_index);
        self.next_index = self.next_index.saturating_add(1);
        if timestamp.offset() >= self.duration {
            Placement::PastTheEnd
        } else if self.last.is_some_and(|last| timestamp <= last) {
            Placement::Skip
        } else {
            self.last = Some(timestamp);
            Placement::Keep(timestamp)
        }
    }
}

/// Reads the `flat` output of ffprobe, one `key="value"` line per entry.
fn parse_probe(lines: &[String]) -> Result<VideoInfo, FrameDecoderError> {
    let entries: HashMap<&str, &str> = lines
        .iter()
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim(), value.trim().trim_matches('"')))
        .collect();
    if !entries
        .keys()
        .any(|key| key.starts_with("streams.stream.0."))
    {
        return Err(FrameDecoderError::Unreadable(
            "the file has no video stream".into(),
        ));
    }
    let native_frame_rate = [
        "streams.stream.0.avg_frame_rate",
        "streams.stream.0.r_frame_rate",
    ]
    .iter()
    .find_map(|key| entries.get(key).and_then(|value| parse_frame_rate(value)))
    .ok_or_else(|| FrameDecoderError::Unreadable("the frame rate is unknown".into()))?;
    let duration = ["format.duration", "streams.stream.0.duration"]
        .iter()
        .find_map(|key| entries.get(key).and_then(|value| parse_duration(value)))
        .ok_or_else(|| FrameDecoderError::Unreadable("the duration is unknown".into()))?;
    Ok(VideoInfo::new(duration, native_frame_rate))
}

/// Reads a frame rate as ffprobe prints it: a fraction such as `30000/1001`, or a number.
/// `0/0` and anything else that is not a positive rate give `None`.
fn parse_frame_rate(text: &str) -> Option<FrameRate> {
    match text.split_once('/') {
        Some((numerator, denominator)) => {
            FrameRate::from_ratio(numerator.parse().ok()?, denominator.parse().ok()?).ok()
        }
        None => FrameRate::new(text.parse().ok()?).ok(),
    }
}

/// Reads a duration in seconds as ffprobe prints it. `N/A` and anything else that is not a
/// finite, non-negative number give `None`.
fn parse_duration(text: &str) -> Option<Duration> {
    Duration::try_from_secs_f64(text.parse().ok()?).ok()
}

/// Turns a failure to run `tool` into a domain error.
fn run_error(tool: &str, error: RunError) -> FrameDecoderError {
    match error {
        RunError::NotFound => FrameDecoderError::ToolMissing,
        RunError::Cancelled => FrameDecoderError::Cancelled,
        RunError::Io(error) => FrameDecoderError::Failed(format!("cannot run {tool}: {error}")),
    }
}

/// Turns a malformed frame stream into a domain error.
fn ppm_failure(error: &PpmError) -> FrameDecoderError {
    FrameDecoderError::Failed(format!("ffmpeg wrote unexpected output: {error}"))
}

/// Phrases in ffmpeg and ffprobe errors that mean the file is not a readable video.
pub(crate) const UNREADABLE: &[&str] = &[
    "invalid data found",
    "moov atom not found",
    "no such file or directory",
    "end of file",
    "could not find codec parameters",
    "does not contain any stream",
    "matches no streams",
    "invalid nal unit",
    "error while decoding",
];

/// Turns what `tool` wrote to standard error when it failed into a domain error.
fn classify_failure(tool: &str, stderr: &str) -> FrameDecoderError {
    let detail = stderr
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .map_or_else(|| format!("{tool} exited with an error"), str::to_owned);
    let lower = stderr.to_lowercase();
    if UNREADABLE.iter().any(|phrase| lower.contains(phrase)) {
        FrameDecoderError::Unreadable(detail)
    } else {
        FrameDecoderError::Failed(detail)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::ProcessOutput;
    use body::Frame;
    use std::cell::RefCell;

    fn rate(frames_per_second: f64) -> FrameRate {
        FrameRate::new(frames_per_second).unwrap()
    }

    /// The `flat` output of ffprobe for a video of `duration` seconds at 25 fps.
    fn probe_lines(duration: &str) -> Vec<String> {
        vec![
            r#"streams.stream.0.r_frame_rate="25/1""#.into(),
            r#"streams.stream.0.avg_frame_rate="25/1""#.into(),
            r#"streams.stream.0.duration="2.000000""#.into(),
            format!(r#"format.duration="{duration}""#),
        ]
    }

    /// `count` PPM frames of 2 × 1 pixels, the first pixel holding the frame number.
    fn ppm_frames(count: u8) -> Vec<u8> {
        let mut bytes = Vec::new();
        for number in 0..count {
            bytes.extend_from_slice(b"P6\n2 1\n255\n");
            bytes.extend_from_slice(&[number, 0, 0, 9, 9, 9]);
        }
        bytes
    }

    /// How a fake process ends.
    #[derive(Clone)]
    enum Ending {
        Exits(ProcessExit, &'static str),
        Fails(fn() -> RunError),
    }

    /// Plays the part of ffprobe and ffmpeg: prints scripted output and ends as scripted.
    /// ffmpeg output is delivered in chunks of `chunk_size` bytes. Records the commands it
    /// was asked to run.
    struct FakeFfmpeg {
        probe: Vec<String>,
        probe_ending: Ending,
        frames: Vec<u8>,
        chunk_size: usize,
        decode_ending: Ending,
        /// Cancels this request after the given number of chunks.
        cancel_after: Option<(usize, Cancellation)>,
        commands: RefCell<Vec<CommandSpec>>,
    }

    impl FakeFfmpeg {
        /// A two-second video at 25 fps that decodes into `frames`.
        fn new(frames: Vec<u8>) -> Self {
            Self {
                probe: probe_lines("2.000000"),
                probe_ending: Ending::Exits(ProcessExit::Succeeded, ""),
                frames,
                chunk_size: 5,
                decode_ending: Ending::Exits(ProcessExit::Succeeded, ""),
                cancel_after: None,
                commands: RefCell::new(Vec::new()),
            }
        }

        fn args_of(&self, program: &str) -> Vec<String> {
            self.commands
                .borrow()
                .iter()
                .find(|command| command.program == Path::new(program))
                .unwrap_or_else(|| panic!("{program} was not run"))
                .args
                .iter()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect()
        }

        fn ran(&self, program: &str) -> bool {
            self.commands
                .borrow()
                .iter()
                .any(|command| command.program == Path::new(program))
        }
    }

    fn end(ending: &Ending) -> Result<ProcessOutput, RunError> {
        match ending {
            Ending::Exits(exit, stderr) => Ok(ProcessOutput {
                exit: *exit,
                stderr: (*stderr).to_owned(),
            }),
            Ending::Fails(error) => Err(error()),
        }
    }

    impl ProcessRunner for FakeFfmpeg {
        fn run_streaming(
            &self,
            command: &CommandSpec,
            on_stdout: &mut dyn FnMut(&[u8]) -> ControlFlow<()>,
            cancellation: &Cancellation,
        ) -> Result<ProcessOutput, RunError> {
            self.commands.borrow_mut().push(command.clone());
            if command.program == Path::new("ffprobe") {
                for line in &self.probe {
                    let _ = on_stdout(format!("{line}\r\n").as_bytes());
                }
                return end(&self.probe_ending);
            }
            for (sent, chunk) in self.frames.chunks(self.chunk_size).enumerate() {
                if let Some((after, request)) = &self.cancel_after
                    && sent == *after
                {
                    request.cancel();
                }
                if cancellation.is_cancelled() {
                    return Err(RunError::Cancelled);
                }
                if on_stdout(chunk).is_break() {
                    return Ok(ProcessOutput {
                        exit: ProcessExit::Stopped,
                        stderr: String::new(),
                    });
                }
            }
            end(&self.decode_ending)
        }
    }

    fn decoder(fake: FakeFfmpeg) -> FfmpegFrameDecoder<FakeFfmpeg> {
        FfmpegFrameDecoder::with_runner("ffmpeg", "ffprobe", fake)
    }

    /// Decodes at `sampling` fps, stopping after `stop_after` frames.
    fn decode_with(
        decoder: &FfmpegFrameDecoder<FakeFfmpeg>,
        sampling: f64,
        stop_after: usize,
        cancellation: &Cancellation,
    ) -> (Vec<DecodedFrame>, Result<(), FrameDecoderError>) {
        let mut frames = Vec::new();
        let result = decoder.decode(
            Path::new("video.mp4"),
            rate(sampling),
            &mut |decoded| {
                frames.push(decoded);
                if frames.len() == stop_after {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            },
            cancellation,
        );
        (frames, result)
    }

    fn decode(fake: FakeFfmpeg) -> (Vec<DecodedFrame>, Result<(), FrameDecoderError>) {
        decode_with(&decoder(fake), 4.0, usize::MAX, &Cancellation::new())
    }

    fn millis(frames: &[DecodedFrame]) -> Vec<u128> {
        frames
            .iter()
            .map(|decoded| decoded.timestamp().offset().as_millis())
            .collect()
    }

    #[test]
    fn probes_the_duration_and_the_native_frame_rate() {
        let fake = FakeFfmpeg::new(Vec::new());
        let decoder = decoder(fake);
        let info = decoder.probe(Path::new("video.mp4")).unwrap();
        assert_eq!(info.duration(), Duration::from_secs(2));
        assert_eq!(info.native_frame_rate(), rate(25.0));
    }

    #[test]
    fn runs_ffprobe_on_the_first_video_stream_of_a_local_file() {
        let decoder = decoder(FakeFfmpeg::new(Vec::new()));
        decoder.probe(Path::new("-video.mp4")).unwrap();
        let args = decoder.runner.args_of("ffprobe");
        assert!(
            args.windows(2)
                .any(|pair| pair == ["-select_streams", "v:0"])
        );
        assert!(args.windows(2).any(|pair| pair == ["-of", "flat"]));
        assert_eq!(args[args.len() - 2..], ["-i", "file:-video.mp4"]);
    }

    #[test]
    fn decodes_every_frame_with_its_timestamp() {
        let (frames, result) = decode(FakeFfmpeg::new(ppm_frames(8)));
        assert_eq!(result, Ok(()));
        assert_eq!(millis(&frames), [0, 250, 500, 750, 1000, 1250, 1500, 1750]);
        for (number, decoded) in frames.iter().enumerate() {
            let frame: &Frame = decoded.frame();
            assert_eq!((frame.width(), frame.height()), (2, 1));
            assert_eq!(
                frame.pixel(0, 0),
                Some([u8::try_from(number).unwrap(), 0, 0])
            );
            assert_eq!(frame.pixel(1, 0), Some([9, 9, 9]));
        }
    }

    #[test]
    fn runs_ffmpeg_at_the_sampling_rate_from_the_start_of_the_file() {
        let decoder = decoder(FakeFfmpeg::new(ppm_frames(1)));
        let (_, result) = decode_with(&decoder, 29.97, usize::MAX, &Cancellation::new());
        assert_eq!(result, Ok(()));
        let args = decoder.runner.args_of("ffmpeg");
        let pairs = [
            ["-i", "file:video.mp4"],
            ["-map", "0:v:0"],
            ["-vf", "fps=29.97:start_time=0"],
            ["-fps_mode", "passthrough"],
            ["-pix_fmt", "rgb24"],
            ["-c:v", "ppm"],
            ["-f", "image2pipe"],
        ];
        for pair in pairs {
            assert!(args.windows(2).any(|window| window == pair), "{pair:?}");
        }
        assert_eq!(args.last().map(String::as_str), Some("pipe:1"));
    }

    #[test]
    fn reassembles_frames_whatever_the_chunk_size() {
        for chunk_size in [1, 7, 17, 1000] {
            let mut fake = FakeFfmpeg::new(ppm_frames(3));
            fake.chunk_size = chunk_size;
            let (frames, result) = decode(fake);
            assert_eq!(result, Ok(()));
            assert_eq!(millis(&frames), [0, 250, 500], "chunks of {chunk_size}");
        }
    }

    #[test]
    fn stops_at_the_end_of_the_video() {
        // ffmpeg may round the end up and write a frame at 2 s, the very end.
        let fake = FakeFfmpeg::new(ppm_frames(10));
        let (frames, result) = decode(fake);
        assert_eq!(result, Ok(()));
        assert_eq!(frames.len(), 8);
        assert_eq!(millis(&frames).last(), Some(&1750));
    }

    #[test]
    fn stops_without_an_error_when_the_consumer_breaks() {
        let decoder = decoder(FakeFfmpeg::new(ppm_frames(8)));
        let (frames, result) = decode_with(&decoder, 4.0, 3, &Cancellation::new());
        assert_eq!(result, Ok(()));
        assert_eq!(millis(&frames), [0, 250, 500]);
    }

    #[test]
    fn reports_cancellation_during_decoding() {
        let cancellation = Cancellation::new();
        let mut fake = FakeFfmpeg::new(ppm_frames(8));
        fake.cancel_after = Some((10, cancellation.clone()));
        let (frames, result) = decode_with(&decoder(fake), 4.0, usize::MAX, &cancellation);
        assert_eq!(result, Err(FrameDecoderError::Cancelled));
        assert!(frames.len() < 8, "{} frames", frames.len());
    }

    #[test]
    fn hands_over_no_frame_once_cancelled() {
        // All eight frames arrive in one chunk: the cancellation is noticed between frames.
        let mut fake = FakeFfmpeg::new(ppm_frames(8));
        fake.chunk_size = 1000;
        let cancellation = Cancellation::new();
        let mut frames = 0;
        let result = decoder(fake).decode(
            Path::new("video.mp4"),
            rate(4.0),
            &mut |_| {
                frames += 1;
                cancellation.cancel();
                ControlFlow::Continue(())
            },
            &cancellation,
        );
        assert_eq!(result, Err(FrameDecoderError::Cancelled));
        assert_eq!(frames, 1);
    }

    #[test]
    fn starts_nothing_when_already_cancelled() {
        let cancellation = Cancellation::new();
        cancellation.cancel();
        let decoder = decoder(FakeFfmpeg::new(ppm_frames(8)));
        let (frames, result) = decode_with(&decoder, 4.0, usize::MAX, &cancellation);
        assert_eq!(result, Err(FrameDecoderError::Cancelled));
        assert_eq!(frames.len(), 0);
        assert!(!decoder.runner.ran("ffprobe"));
    }

    #[test]
    fn decodes_nothing_from_a_zero_length_video() {
        let mut fake = FakeFfmpeg::new(ppm_frames(1));
        fake.probe = probe_lines("0.000000");
        let decoder = decoder(fake);
        let (frames, result) = decode_with(&decoder, 4.0, usize::MAX, &Cancellation::new());
        assert_eq!(result, Ok(()));
        assert_eq!(frames.len(), 0);
        assert!(!decoder.runner.ran("ffmpeg"));
    }

    #[test]
    fn succeeds_when_ffmpeg_writes_no_frame() {
        let (frames, result) = decode(FakeFfmpeg::new(Vec::new()));
        assert_eq!(result, Ok(()));
        assert_eq!(frames.len(), 0);
    }

    #[test]
    fn reports_a_truncated_final_frame() {
        let mut bytes = ppm_frames(2);
        bytes.pop();
        let (frames, result) = decode(FakeFfmpeg::new(bytes));
        assert_eq!(frames.len(), 1);
        assert_eq!(
            result,
            Err(FrameDecoderError::Failed(
                "ffmpeg wrote unexpected output: the stream ended in the middle of a frame".into()
            ))
        );
    }

    #[test]
    fn reports_output_that_is_not_a_frame() {
        let (frames, result) = decode(FakeFfmpeg::new(b"Input #0, mov".to_vec()));
        assert_eq!(frames.len(), 0);
        let Err(FrameDecoderError::Failed(detail)) = &result else {
            panic!("{result:?}");
        };
        assert!(detail.contains("invalid frame header"), "{detail}");
    }

    #[test]
    fn reports_a_corrupted_file_found_while_probing() {
        let mut fake = FakeFfmpeg::new(Vec::new());
        fake.probe = Vec::new();
        fake.probe_ending = Ending::Exits(
            ProcessExit::Failed,
            "[mov,mp4 @ 0000] moov atom not found\n\
             file:video.mp4: Invalid data found when processing input\n",
        );
        let decoder = decoder(fake);
        let (_, result) = decode_with(&decoder, 4.0, usize::MAX, &Cancellation::new());
        assert_eq!(
            result,
            Err(FrameDecoderError::Unreadable(
                "file:video.mp4: Invalid data found when processing input".into()
            ))
        );
        assert!(!decoder.runner.ran("ffmpeg"));
    }

    #[test]
    fn reports_a_file_without_a_video_stream() {
        let mut fake = FakeFfmpeg::new(Vec::new());
        fake.probe = vec![r#"format.duration="3.000000""#.into()];
        let (_, result) = decode(fake);
        assert_eq!(
            result,
            Err(FrameDecoderError::Unreadable(
                "the file has no video stream".into()
            ))
        );
    }

    #[test]
    fn reports_a_decoding_failure_of_a_damaged_file_as_unreadable() {
        let mut fake = FakeFfmpeg::new(ppm_frames(2));
        fake.decode_ending = Ending::Exits(
            ProcessExit::Failed,
            "[h264 @ 0000] Invalid NAL unit size\nError while decoding stream #0:0\n",
        );
        let (frames, result) = decode(fake);
        assert_eq!(frames.len(), 2);
        assert_eq!(
            result,
            Err(FrameDecoderError::Unreadable(
                "Error while decoding stream #0:0".into()
            ))
        );
    }

    #[test]
    fn reports_any_other_ffmpeg_failure_as_failed() {
        let mut fake = FakeFfmpeg::new(Vec::new());
        fake.decode_ending = Ending::Exits(ProcessExit::Failed, "Out of memory\n");
        assert_eq!(
            decode(fake).1,
            Err(FrameDecoderError::Failed("Out of memory".into()))
        );
    }

    #[test]
    fn explains_a_silent_failure() {
        let mut fake = FakeFfmpeg::new(Vec::new());
        fake.decode_ending = Ending::Exits(ProcessExit::Failed, " \n");
        assert_eq!(
            decode(fake).1,
            Err(FrameDecoderError::Failed(
                "ffmpeg exited with an error".into()
            ))
        );
    }

    #[test]
    fn reports_a_missing_ffprobe() {
        let mut fake = FakeFfmpeg::new(Vec::new());
        fake.probe_ending = Ending::Fails(|| RunError::NotFound);
        assert_eq!(decode(fake).1, Err(FrameDecoderError::ToolMissing));
    }

    #[test]
    fn reports_a_missing_ffmpeg() {
        let mut fake = FakeFfmpeg::new(Vec::new());
        fake.decode_ending = Ending::Fails(|| RunError::NotFound);
        assert_eq!(decode(fake).1, Err(FrameDecoderError::ToolMissing));
    }

    #[test]
    fn reports_a_process_that_cannot_be_run() {
        let mut fake = FakeFfmpeg::new(Vec::new());
        fake.decode_ending = Ending::Fails(|| RunError::Io(std::io::Error::other("access denied")));
        assert_eq!(
            decode(fake).1,
            Err(FrameDecoderError::Failed(
                "cannot run ffmpeg: access denied".into()
            ))
        );
    }

    #[test]
    fn reads_the_native_frame_rate_of_ntsc_video() {
        let lines = [
            r#"streams.stream.0.avg_frame_rate="30000/1001""#.to_owned(),
            r#"format.duration="10.5""#.to_owned(),
        ];
        let info = parse_probe(&lines).unwrap();
        assert!((info.native_frame_rate().frames_per_second() - 29.97).abs() < 0.001);
        assert_eq!(info.duration(), Duration::from_millis(10_500));
    }

    #[test]
    fn falls_back_to_the_real_frame_rate_when_the_average_is_unknown() {
        let lines = [
            r#"streams.stream.0.avg_frame_rate="0/0""#.to_owned(),
            r#"streams.stream.0.r_frame_rate="24/1""#.to_owned(),
            r#"format.duration="1.0""#.to_owned(),
        ];
        assert_eq!(parse_probe(&lines).unwrap().native_frame_rate(), rate(24.0));
    }

    #[test]
    fn falls_back_to_the_stream_duration_when_the_file_has_none() {
        let lines = [
            r#"streams.stream.0.avg_frame_rate="25/1""#.to_owned(),
            r#"streams.stream.0.duration="4.000000""#.to_owned(),
            r#"format.duration="N/A""#.to_owned(),
        ];
        assert_eq!(
            parse_probe(&lines).unwrap().duration(),
            Duration::from_secs(4)
        );
    }

    #[test]
    fn reports_an_unknown_frame_rate_or_duration() {
        let no_rate = [
            r#"streams.stream.0.avg_frame_rate="0/0""#.to_owned(),
            r#"streams.stream.0.r_frame_rate="0/0""#.to_owned(),
            r#"format.duration="1.0""#.to_owned(),
        ];
        assert_eq!(
            parse_probe(&no_rate),
            Err(FrameDecoderError::Unreadable(
                "the frame rate is unknown".into()
            ))
        );
        let no_duration = [
            r#"streams.stream.0.avg_frame_rate="25/1""#.to_owned(),
            r#"streams.stream.0.duration="N/A""#.to_owned(),
            r#"format.duration="-1""#.to_owned(),
        ];
        assert_eq!(
            parse_probe(&no_duration),
            Err(FrameDecoderError::Unreadable(
                "the duration is unknown".into()
            ))
        );
    }

    #[test]
    fn ignores_lines_that_are_not_entries() {
        let mut lines = probe_lines("2.0");
        lines.insert(0, "garbage".into());
        lines.push(String::new());
        assert_eq!(
            parse_probe(&lines).unwrap().duration(),
            Duration::from_secs(2)
        );
    }

    #[test]
    fn reads_frame_rates_as_ffprobe_prints_them() {
        assert_eq!(parse_frame_rate("25/1"), Some(rate(25.0)));
        assert_eq!(parse_frame_rate("12.5"), Some(rate(12.5)));
        for invalid in [
            "0/0", "25/0", "0/1", "-25/1", "x/1", "", "N/A", "0", "-1", "NaN",
        ] {
            assert_eq!(parse_frame_rate(invalid), None, "{invalid:?}");
        }
    }

    #[test]
    fn reads_durations_as_ffprobe_prints_them() {
        assert_eq!(parse_duration("2.000000"), Some(Duration::from_secs(2)));
        assert_eq!(parse_duration("0"), Some(Duration::ZERO));
        for invalid in ["N/A", "", "-0.5", "inf", "NaN"] {
            assert_eq!(parse_duration(invalid), None, "{invalid:?}");
        }
    }

    #[test]
    fn places_frames_on_the_sampling_grid() {
        let mut timeline = SampledTimeline::new(rate(2.0), Duration::from_millis(1200));
        assert_eq!(timeline.next(), Placement::Keep(Timestamp::ZERO));
        assert_eq!(
            timeline.next(),
            Placement::Keep(Timestamp::from_millis(500))
        );
        assert_eq!(
            timeline.next(),
            Placement::Keep(Timestamp::from_millis(1000))
        );
        assert_eq!(timeline.next(), Placement::PastTheEnd);
    }

    #[test]
    fn places_no_frame_at_the_very_end_of_the_video() {
        let mut timeline = SampledTimeline::new(rate(2.0), Duration::from_millis(500));
        assert_eq!(timeline.next(), Placement::Keep(Timestamp::ZERO));
        assert_eq!(timeline.next(), Placement::PastTheEnd);
    }

    #[test]
    fn skips_frames_closer_than_the_timestamp_resolution() {
        // At 10^10 fps, frames are a tenth of a nanosecond apart.
        let mut timeline = SampledTimeline::new(rate(1e10), Duration::from_secs(1));
        assert_eq!(timeline.next(), Placement::Keep(Timestamp::ZERO));
        assert_eq!(timeline.next(), Placement::Skip);
    }

    #[test]
    fn reads_every_file_as_a_local_file() {
        assert_eq!(
            file_input(Path::new("C:/videos/a b.mp4")),
            "file:C:/videos/a b.mp4"
        );
        assert_eq!(
            file_input(Path::new("https://example.com/v.mp4")),
            "file:https://example.com/v.mp4"
        );
        assert_eq!(file_input(Path::new("")), "file:");
    }

    #[test]
    fn classifies_failures_by_what_the_tool_said() {
        assert_eq!(
            classify_failure("ffprobe", "file:x.mp4: No such file or directory\n"),
            FrameDecoderError::Unreadable("file:x.mp4: No such file or directory".into())
        );
        assert_eq!(
            classify_failure("ffmpeg", "Stream map '0:v:0' matches no streams.\n"),
            FrameDecoderError::Unreadable("Stream map '0:v:0' matches no streams.".into())
        );
        assert_eq!(
            classify_failure("ffmpeg", "Permission denied\n"),
            FrameDecoderError::Failed("Permission denied".into())
        );
        assert_eq!(
            classify_failure("ffprobe", ""),
            FrameDecoderError::Failed("ffprobe exited with an error".into())
        );
    }
}
