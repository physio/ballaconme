//! The yt-dlp video source: downloads a reference video into a download folder of the playback
//! cache.

use std::ffi::OsString;
use std::path::PathBuf;

use choreography::{
    Cancellation, DownloadProgress, VideoSource, VideoSourceError, VideoTitle, VideoUrl,
};

use crate::cache::{DownloadedVideo, PlaybackCache};
use crate::process::{CommandSpec, ProcessRunner, RunError, SystemProcessRunner};

/// The highest resolution downloaded. More is not needed for pose estimation, and it keeps
/// downloads and decoding fast on a school laptop.
pub const MAX_HEIGHT: u32 = 720;

/// The name of the video file inside its download folder, without the extension.
const FILE_STEM: &str = "video";
/// The name of the published thumbnail inside the download folder, without the extension.
const THUMBNAIL_STEM: &str = "thumbnail";
/// The extensions of the pictures video sites publish as thumbnails, in lower case.
const THUMBNAIL_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp"];
/// Marks the progress lines printed by yt-dlp for this adapter.
const PROGRESS_MARKER: &str = "ballaconme-progress";
/// Marks the line that gives the extension of the final file.
const FILE_MARKER: &str = "ballaconme-file";
/// Marks the line that gives the title of the video.
const TITLE_MARKER: &str = "ballaconme-title";

/// Downloads reference videos with the yt-dlp executable, at most [`MAX_HEIGHT`] pixels high,
/// with their title and the picture the video site publishes for them (their thumbnail), as it
/// is published. A thumbnail that cannot be downloaded is left out: yt-dlp only warns.
///
/// Every download goes into its own folder of the [`PlaybackCache`], which is deleted when the
/// download fails or is cancelled, or when the returned [`DownloadedVideo`] is dropped, unless
/// the playback cache keeps it ([`PlaybackCache::keep`]).
#[derive(Debug, Clone)]
pub struct YtDlpVideoSource<R = SystemProcessRunner> {
    executable: PathBuf,
    ffmpeg_location: Option<PathBuf>,
    cache: PlaybackCache,
    runner: R,
}

impl YtDlpVideoSource {
    /// A source that runs the yt-dlp `executable` (a path, or a name looked up on the
    /// `PATH`) and downloads into `cache`.
    #[must_use]
    pub fn new(executable: impl Into<PathBuf>, cache: PlaybackCache) -> Self {
        Self::with_runner(executable, cache, SystemProcessRunner)
    }
}

impl<R> YtDlpVideoSource<R> {
    /// Like [`YtDlpVideoSource::new`], with a custom process runner.
    #[must_use]
    pub fn with_runner(executable: impl Into<PathBuf>, cache: PlaybackCache, runner: R) -> Self {
        Self {
            executable: executable.into(),
            ffmpeg_location: None,
            cache,
            runner,
        }
    }

    /// Tells yt-dlp where ffmpeg is (its executable or the folder that holds it), which it
    /// needs to merge picture and sound. Without it, yt-dlp looks for ffmpeg on the `PATH`.
    #[must_use]
    pub fn with_ffmpeg_location(mut self, location: impl Into<PathBuf>) -> Self {
        self.ffmpeg_location = Some(location.into());
        self
    }

    /// The yt-dlp command line that downloads `url` into `folder`.
    fn command(&self, url: &VideoUrl, folder: &std::path::Path) -> CommandSpec {
        let format = format!(
            "bv*[height<={MAX_HEIGHT}][ext=mp4]+ba[ext=m4a]/b[height<={MAX_HEIGHT}][ext=mp4]/b[height<={MAX_HEIGHT}]"
        );
        let mut args: Vec<OsString> = [
            "--ignore-config",
            "--no-playlist",
            "--quiet",
            "--no-warnings",
            "--progress",
            "--newline",
            "--no-mtime",
            "--progress-template",
            &format!(
                "download:{PROGRESS_MARKER} %(progress.downloaded_bytes)s \
                 %(progress.total_bytes,progress.total_bytes_estimate)s"
            ),
            "--print",
            &format!("after_move:{FILE_MARKER} %(ext)s"),
            "--print",
            &format!("after_move:{TITLE_MARKER} %(title)s"),
            "--format",
            &format,
            "--merge-output-format",
            "mp4",
            "--write-thumbnail",
        ]
        .into_iter()
        .map(OsString::from)
        .collect();
        if let Some(location) = &self.ffmpeg_location {
            args.push("--ffmpeg-location".into());
            args.push(location.into());
        }
        args.push("--paths".into());
        args.push(folder.into());
        args.push("--output".into());
        args.push(format!("{FILE_STEM}.%(ext)s").into());
        args.push("--output".into());
        args.push(format!("thumbnail:{THUMBNAIL_STEM}.%(ext)s").into());
        // Everything after `--` is a URL, never an option.
        args.push("--".into());
        args.push(url.as_str().into());
        CommandSpec {
            program: self.executable.clone(),
            args,
            env: vec![("PYTHONIOENCODING".into(), "utf-8".into())],
        }
    }
}

impl<R: ProcessRunner> VideoSource for YtDlpVideoSource<R> {
    type Video = DownloadedVideo;

    fn fetch(
        &self,
        url: &VideoUrl,
        on_progress: &mut dyn FnMut(DownloadProgress),
        cancellation: &Cancellation,
    ) -> Result<DownloadedVideo, VideoSourceError> {
        if cancellation.is_cancelled() {
            return Err(VideoSourceError::Cancelled);
        }
        let folder = self.cache.new_download_folder().map_err(|error| {
            VideoSourceError::Failed(format!("cannot create the download folder: {error}"))
        })?;
        let command = self.command(url, folder.path());

        let mut extension = None;
        let mut title = None;
        let output = self
            .runner
            .run(
                &command,
                &mut |line| match parse_line(line) {
                    Some(Line::Progress(progress)) => on_progress(progress),
                    Some(Line::File(ext)) => extension = Some(ext),
                    Some(Line::Title(reported)) => title = Some(reported),
                    None => {}
                },
                cancellation,
            )
            .map_err(|error| match error {
                RunError::NotFound => VideoSourceError::ToolMissing,
                RunError::Cancelled => VideoSourceError::Cancelled,
                RunError::Io(error) => {
                    VideoSourceError::Failed(format!("cannot run yt-dlp: {error}"))
                }
            })?;
        if !output.succeeded() {
            return Err(classify_failure(&output.stderr));
        }

        let extension = extension.ok_or_else(|| {
            VideoSourceError::Failed("yt-dlp did not report the downloaded file".into())
        })?;
        let thumbnail = find_thumbnail(folder.path());
        let video = DownloadedVideo::new(folder, &format!("{FILE_STEM}.{extension}"))
            .with_title(title)
            .with_thumbnail_file(thumbnail.as_deref());
        if !video.path().is_file() {
            return Err(VideoSourceError::Failed(format!(
                "yt-dlp reported a file that does not exist: {}",
                video.path().display()
            )));
        }
        Ok(video)
    }
}

/// The name of the thumbnail yt-dlp wrote into `folder`, when there is one: a file named
/// [`THUMBNAIL_STEM`] with the extension of a picture.
fn find_thumbnail(folder: &std::path::Path) -> Option<String> {
    THUMBNAIL_EXTENSIONS.iter().find_map(|extension| {
        let name = format!("{THUMBNAIL_STEM}.{extension}");
        folder.join(&name).is_file().then_some(name)
    })
}

/// A line of yt-dlp output meant for this adapter.
#[derive(Debug, PartialEq, Eq)]
enum Line {
    Progress(DownloadProgress),
    /// The extension of the final file.
    File(String),
    /// The title of the video.
    Title(VideoTitle),
}

/// Reads one line printed through the progress and print templates. Any other line is
/// ignored.
fn parse_line(line: &str) -> Option<Line> {
    if let Some(rest) = line.strip_prefix(TITLE_MARKER) {
        // yt-dlp prints `NA` for a field it does not know.
        let text = rest.strip_prefix(' ')?;
        return (text.trim() != "NA")
            .then(|| VideoTitle::new(text).ok())
            .flatten()
            .map(Line::Title);
    }
    let mut words = line.split_whitespace();
    let marker = words.next()?;
    let line = match marker {
        PROGRESS_MARKER => {
            let downloaded = parse_byte_count(words.next()?)?;
            let total = words.next().and_then(parse_byte_count);
            Line::Progress(DownloadProgress::new(downloaded, total))
        }
        FILE_MARKER => {
            let extension = words.next()?;
            // Only a plain extension: never a path that could leave the download folder.
            let plain = !extension.is_empty()
                && extension.len() <= 10
                && extension.chars().all(|c| c.is_ascii_alphanumeric());
            if !plain {
                return None;
            }
            Line::File(extension.to_owned())
        }
        _ => return None,
    };
    words.next().is_none().then_some(line)
}

/// Reads a byte count printed by yt-dlp: a whole number, or a decimal estimate. `NA` and
/// anything else that is not a non-negative number give `None`.
fn parse_byte_count(text: &str) -> Option<u64> {
    if let Ok(count) = text.parse::<u64>() {
        return Some(count);
    }
    let estimate = text.parse::<f64>().ok()?;
    if !estimate.is_finite() || estimate < 0.0 {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the estimate is finite and non-negative, and saturates at u64::MAX"
    )]
    Some(estimate.round() as u64)
}

/// Phrases in yt-dlp errors that mean the address is not a video yt-dlp can handle.
const UNSUPPORTED: &[&str] = &["unsupported url", "is not a valid url"];

/// Phrases in yt-dlp errors that mean the network failed.
const NETWORK: &[&str] = &[
    "failed to resolve",
    "getaddrinfo",
    "name resolution",
    "name or service not known",
    "timed out",
    "connection refused",
    "connection reset",
    "connection aborted",
    "network is unreachable",
    "unable to connect",
    "transporterror",
    "urlopen error",
];

/// Phrases in yt-dlp errors that mean the video site refused the download for now: the
/// biggest video site answers 403 to repeated downloads of the same video, and asks to prove
/// the client is not a bot.
const REFUSED: &[&str] = &[
    "http error 403",
    "403: forbidden",
    "http error 429",
    "too many requests",
    "confirm you're not a bot",
    "confirm you\u{2019}re not a bot",
    "rate-limited",
    "rate limited",
];

/// Phrases in yt-dlp errors that mean the video exists but cannot be obtained.
const UNAVAILABLE: &[&str] = &[
    "video unavailable",
    "video is unavailable",
    "private video",
    "has been removed",
    "not available in your country",
    "sign in to confirm your age",
    "members-only",
    "join this channel",
    "live event will begin",
    "http error 404",
    "http error 410",
];

/// Turns what yt-dlp wrote to standard error when it failed into a domain error.
fn classify_failure(stderr: &str) -> VideoSourceError {
    let lines: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let detail = lines
        .iter()
        .rev()
        .find_map(|line| line.strip_prefix("ERROR:"))
        .or_else(|| lines.last().copied())
        .map_or_else(
            || "yt-dlp exited with an error".to_owned(),
            |line| line.trim().to_owned(),
        );
    let lower = detail.to_lowercase();
    let mentions = |phrases: &[&str]| phrases.iter().any(|phrase| lower.contains(phrase));
    if mentions(UNSUPPORTED) {
        VideoSourceError::Unsupported
    } else if mentions(NETWORK) {
        VideoSourceError::Network(detail)
    } else if mentions(REFUSED) {
        VideoSourceError::Refused(detail)
    } else if mentions(UNAVAILABLE) {
        VideoSourceError::Unavailable(detail)
    } else {
        VideoSourceError::Failed(detail)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::test_support::TestCache;
    use crate::process::{ProcessExit, ProcessOutput};
    use std::cell::RefCell;
    use std::fs;
    use std::ops::ControlFlow;
    use std::path::Path;

    /// How the fake yt-dlp process ends.
    enum Ending {
        Exits {
            succeeded: bool,
            stderr: &'static str,
        },
        Fails(fn() -> RunError),
    }

    /// Plays the part of yt-dlp: writes files into the download folder, prints lines and
    /// ends as scripted. Records the commands it was asked to run.
    struct FakeYtDlp {
        files: Vec<&'static str>,
        lines: Vec<&'static str>,
        ending: Ending,
        commands: RefCell<Vec<CommandSpec>>,
    }

    impl FakeYtDlp {
        fn new(files: &[&'static str], lines: &[&'static str], ending: Ending) -> Self {
            Self {
                files: files.to_vec(),
                lines: lines.to_vec(),
                ending,
                commands: RefCell::new(Vec::new()),
            }
        }

        /// A successful download of `video.mp4`, picture then sound.
        fn success() -> Self {
            Self::new(
                &["video.mp4"],
                &[
                    "ballaconme-progress 0 1000",
                    "ballaconme-progress 1000 1000",
                    "ballaconme-progress 100 NA",
                    "ballaconme-file mp4",
                    "ballaconme-title Kids  group dance (official)",
                ],
                Ending::Exits {
                    succeeded: true,
                    stderr: "",
                },
            )
        }

        fn failure(stderr: &'static str) -> Self {
            Self::new(
                &["video.mp4.part"],
                &["ballaconme-progress 10 1000"],
                Ending::Exits {
                    succeeded: false,
                    stderr,
                },
            )
        }

        fn last_args(&self) -> Vec<String> {
            let commands = self.commands.borrow();
            let command = commands.last().expect("yt-dlp was run");
            command
                .args
                .iter()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect()
        }
    }

    impl ProcessRunner for FakeYtDlp {
        fn run_streaming(
            &self,
            command: &CommandSpec,
            on_stdout: &mut dyn FnMut(&[u8]) -> ControlFlow<()>,
            _cancellation: &Cancellation,
        ) -> Result<ProcessOutput, RunError> {
            self.commands.borrow_mut().push(command.clone());
            let paths = command
                .args
                .iter()
                .position(|arg| arg == "--paths")
                .unwrap();
            let folder = Path::new(&command.args[paths + 1]);
            for file in &self.files {
                fs::write(folder.join(file), b"data").unwrap();
            }
            for line in &self.lines {
                let _ = on_stdout(format!("{line}\n").as_bytes());
            }
            match &self.ending {
                Ending::Exits { succeeded, stderr } => Ok(ProcessOutput {
                    exit: if *succeeded {
                        ProcessExit::Succeeded
                    } else {
                        ProcessExit::Failed
                    },
                    stderr: (*stderr).to_owned(),
                }),
                Ending::Fails(error) => Err(error()),
            }
        }
    }

    fn url() -> VideoUrl {
        VideoUrl::parse("https://www.youtube.com/watch?v=cK-nxKOJUY8").unwrap()
    }

    fn fetch(
        test: &TestCache,
        fake: FakeYtDlp,
    ) -> (
        Result<DownloadedVideo, VideoSourceError>,
        Vec<DownloadProgress>,
        YtDlpVideoSource<FakeYtDlp>,
    ) {
        let source = YtDlpVideoSource::with_runner("yt-dlp", test.cache.clone(), fake);
        let mut progress = Vec::new();
        let result = source.fetch(&url(), &mut |p| progress.push(p), &Cancellation::new());
        (result, progress, source)
    }

    #[test]
    fn downloads_the_video_into_its_own_cache_folder() {
        let test = TestCache::new();
        let (result, _, _) = fetch(&test, FakeYtDlp::success());
        let video = result.unwrap();
        assert!(video.path().is_file());
        assert!(video.path().starts_with(test.cache.root()));
        assert_eq!(video.path().file_name().unwrap(), "video.mp4");
    }

    #[test]
    fn keeps_the_title_yt_dlp_reports_with_the_video() {
        let test = TestCache::new();
        let (result, _, source) = fetch(&test, FakeYtDlp::success());
        let video = result.unwrap();
        assert_eq!(
            video.title().map(VideoTitle::as_str),
            Some("Kids group dance (official)")
        );
        let args = source.runner.last_args();
        assert!(
            args.iter()
                .any(|arg| arg == "after_move:ballaconme-title %(title)s"),
            "{args:?}"
        );
    }

    #[test]
    fn keeps_the_published_thumbnail_with_the_video() {
        let test = TestCache::new();
        let fake = FakeYtDlp::new(
            &["video.mp4", "thumbnail.webp"],
            &["ballaconme-file mp4"],
            Ending::Exits {
                succeeded: true,
                stderr: "",
            },
        );
        let (result, _, source) = fetch(&test, fake);
        let video = result.unwrap();
        let thumbnail = video.thumbnail_file().unwrap().to_owned();
        assert_eq!(thumbnail, video.folder().join("thumbnail.webp"));
        let args = source.runner.last_args();
        assert!(
            args.iter().any(|arg| arg == "--write-thumbnail"),
            "{args:?}"
        );
        let outputs: Vec<&String> = args
            .iter()
            .enumerate()
            .filter(|(index, _)| *index > 0 && args[index - 1] == "--output")
            .map(|(_, arg)| arg)
            .collect();
        assert_eq!(outputs, ["video.%(ext)s", "thumbnail:thumbnail.%(ext)s"]);
        drop(video);
        assert!(!thumbnail.exists(), "deleted with the video");
    }

    #[test]
    fn keeps_a_thumbnail_in_any_picture_format() {
        for name in ["thumbnail.jpg", "thumbnail.jpeg", "thumbnail.png"] {
            let test = TestCache::new();
            let fake = FakeYtDlp::new(
                &["video.mp4", name],
                &["ballaconme-file mp4"],
                Ending::Exits {
                    succeeded: true,
                    stderr: "",
                },
            );
            let (result, _, _) = fetch(&test, fake);
            let video = result.unwrap();
            assert_eq!(
                video.thumbnail_file().and_then(Path::file_name),
                Some(std::ffi::OsStr::new(name))
            );
        }
    }

    #[test]
    fn downloads_a_video_without_a_thumbnail() {
        // None published, or the download of the picture failed (yt-dlp only warns), or what
        // is left is not a picture.
        for files in [
            &["video.mp4"][..],
            &["video.mp4", "thumbnail.webp.part"],
            &["video.mp4", "thumbnail.html"],
            &["video.mp4", "other.jpg"],
        ] {
            let test = TestCache::new();
            let fake = FakeYtDlp::new(
                files,
                &["ballaconme-file mp4"],
                Ending::Exits {
                    succeeded: true,
                    stderr: "",
                },
            );
            let (result, _, _) = fetch(&test, fake);
            assert_eq!(result.unwrap().thumbnail_file(), None, "{files:?}");
        }
    }

    #[test]
    fn downloads_a_video_without_a_title() {
        let test = TestCache::new();
        for lines in [
            &["ballaconme-file mp4"][..],
            &["ballaconme-file mp4", "ballaconme-title NA"],
            &["ballaconme-file mp4", "ballaconme-title   "],
        ] {
            let fake = FakeYtDlp::new(
                &["video.mp4"],
                lines,
                Ending::Exits {
                    succeeded: true,
                    stderr: "",
                },
            );
            let (result, _, _) = fetch(&test, fake);
            assert_eq!(result.unwrap().title(), None, "{lines:?}");
        }
    }

    #[test]
    fn reports_progress_for_each_file_received() {
        let test = TestCache::new();
        let (_, progress, _) = fetch(&test, FakeYtDlp::success());
        assert_eq!(
            progress,
            [
                DownloadProgress::new(0, Some(1000)),
                DownloadProgress::new(1000, Some(1000)),
                DownloadProgress::new(100, None),
            ]
        );
    }

    #[test]
    fn deletes_the_video_when_it_is_dropped() {
        let test = TestCache::new();
        let (result, _, _) = fetch(&test, FakeYtDlp::success());
        drop(result.unwrap());
        test.assert_empty();
    }

    #[test]
    fn keeps_the_extension_yt_dlp_reports() {
        let test = TestCache::new();
        let fake = FakeYtDlp::new(
            &["video.webm"],
            &["ballaconme-file webm"],
            Ending::Exits {
                succeeded: true,
                stderr: "",
            },
        );
        let (result, _, _) = fetch(&test, fake);
        assert_eq!(result.unwrap().path().file_name().unwrap(), "video.webm");
    }

    #[test]
    fn runs_the_configured_executable_with_utf8_output() {
        let test = TestCache::new();
        let (_, _, source) = fetch(&test, FakeYtDlp::success());
        let commands = source.runner.commands.borrow();
        assert_eq!(commands[0].program, PathBuf::from("yt-dlp"));
        assert_eq!(
            commands[0].env,
            [(OsString::from("PYTHONIOENCODING"), OsString::from("utf-8"))]
        );
    }

    #[test]
    fn passes_the_url_last_after_the_end_of_options() {
        let test = TestCache::new();
        let (_, _, source) = fetch(&test, FakeYtDlp::success());
        let args = source.runner.last_args();
        assert_eq!(
            args[args.len() - 2..],
            ["--", "https://www.youtube.com/watch?v=cK-nxKOJUY8"]
        );
    }

    #[test]
    fn asks_for_a_single_video_of_at_most_720p_ignoring_user_configuration() {
        let test = TestCache::new();
        let (_, _, source) = fetch(&test, FakeYtDlp::success());
        let args = source.runner.last_args();
        for flag in ["--ignore-config", "--no-playlist", "--newline"] {
            assert!(args.iter().any(|arg| arg == flag), "missing {flag}");
        }
        let format = &args[args.iter().position(|arg| arg == "--format").unwrap() + 1];
        assert_eq!(format.matches("[height<=720]").count(), 3, "{format}");
    }

    #[test]
    fn tells_yt_dlp_where_ffmpeg_is_when_configured() {
        let test = TestCache::new();
        let source =
            YtDlpVideoSource::with_runner("yt-dlp", test.cache.clone(), FakeYtDlp::success())
                .with_ffmpeg_location("C:/tools/ffmpeg/bin");
        source
            .fetch(&url(), &mut |_| {}, &Cancellation::new())
            .unwrap();
        let args = source.runner.last_args();
        let flag = args
            .iter()
            .position(|arg| arg == "--ffmpeg-location")
            .unwrap();
        assert_eq!(args[flag + 1], "C:/tools/ffmpeg/bin");
    }

    #[test]
    fn lets_yt_dlp_find_ffmpeg_on_the_path_by_default() {
        let test = TestCache::new();
        let (_, _, source) = fetch(&test, FakeYtDlp::success());
        assert!(
            !source
                .runner
                .last_args()
                .iter()
                .any(|arg| arg == "--ffmpeg-location")
        );
    }

    #[test]
    fn reports_a_missing_yt_dlp_and_leaves_nothing_behind() {
        let test = TestCache::new();
        let fake = FakeYtDlp::new(&[], &[], Ending::Fails(|| RunError::NotFound));
        let (result, _, _) = fetch(&test, fake);
        assert_eq!(result.unwrap_err(), VideoSourceError::ToolMissing);
        test.assert_empty();
    }

    #[test]
    fn reports_a_process_that_cannot_be_started() {
        let test = TestCache::new();
        let fake = FakeYtDlp::new(
            &[],
            &[],
            Ending::Fails(|| RunError::Io(std::io::Error::other("access denied"))),
        );
        let (result, _, _) = fetch(&test, fake);
        assert_eq!(
            result.unwrap_err(),
            VideoSourceError::Failed("cannot run yt-dlp: access denied".into())
        );
    }

    #[test]
    fn reports_an_unavailable_video_and_deletes_partial_files() {
        let test = TestCache::new();
        let (result, progress, _) = fetch(
            &test,
            FakeYtDlp::failure("ERROR: [youtube] xxxxxxxxxxx: This video is unavailable\n"),
        );
        assert_eq!(
            result.unwrap_err(),
            VideoSourceError::Unavailable(
                "[youtube] xxxxxxxxxxx: This video is unavailable".into()
            )
        );
        assert_eq!(progress.len(), 1);
        test.assert_empty();
    }

    #[test]
    fn reports_an_unsupported_address() {
        let test = TestCache::new();
        let (result, _, _) = fetch(
            &test,
            FakeYtDlp::failure("ERROR: Unsupported URL: https://example.com/\n"),
        );
        assert_eq!(result.unwrap_err(), VideoSourceError::Unsupported);
    }

    #[test]
    fn reports_a_network_failure() {
        let test = TestCache::new();
        let (result, _, _) = fetch(
            &test,
            FakeYtDlp::failure(
                "ERROR: [generic] v: Unable to download webpage: Failed to resolve 'x.invalid' \
                 ([Errno 11001] getaddrinfo failed)\n",
            ),
        );
        assert!(matches!(
            result.unwrap_err(),
            VideoSourceError::Network(detail) if detail.contains("getaddrinfo")
        ));
    }

    #[test]
    fn reports_other_failures_with_the_last_error_line() {
        let test = TestCache::new();
        let (result, _, _) = fetch(
            &test,
            FakeYtDlp::failure(
                "ERROR: first problem\nERROR: Postprocessing: ffmpeg not found\nmore text\n",
            ),
        );
        assert_eq!(
            result.unwrap_err(),
            VideoSourceError::Failed("Postprocessing: ffmpeg not found".into())
        );
    }

    #[test]
    fn stops_when_cancelled_before_starting() {
        let test = TestCache::new();
        let source =
            YtDlpVideoSource::with_runner("yt-dlp", test.cache.clone(), FakeYtDlp::success());
        let cancellation = Cancellation::new();
        cancellation.cancel();
        let result = source.fetch(&url(), &mut |_| {}, &cancellation);
        assert_eq!(result.unwrap_err(), VideoSourceError::Cancelled);
        assert_eq!(*source.runner.commands.borrow(), Vec::<CommandSpec>::new());
        test.assert_empty();
    }

    #[test]
    fn reports_a_cancelled_download_and_deletes_partial_files() {
        let test = TestCache::new();
        let fake = FakeYtDlp::new(
            &["video.f137.mp4.part"],
            &["ballaconme-progress 10 1000"],
            Ending::Fails(|| RunError::Cancelled),
        );
        let (result, progress, _) = fetch(&test, fake);
        assert_eq!(result.unwrap_err(), VideoSourceError::Cancelled);
        assert_eq!(progress.len(), 1);
        test.assert_empty();
    }

    #[test]
    fn fails_when_yt_dlp_does_not_report_the_file() {
        let test = TestCache::new();
        let fake = FakeYtDlp::new(
            &["video.mp4"],
            &["ballaconme-progress 1000 1000"],
            Ending::Exits {
                succeeded: true,
                stderr: "",
            },
        );
        let (result, _, _) = fetch(&test, fake);
        assert_eq!(
            result.unwrap_err(),
            VideoSourceError::Failed("yt-dlp did not report the downloaded file".into())
        );
        test.assert_empty();
    }

    #[test]
    fn fails_when_the_reported_file_does_not_exist() {
        let test = TestCache::new();
        let fake = FakeYtDlp::new(
            &[],
            &["ballaconme-file mp4"],
            Ending::Exits {
                succeeded: true,
                stderr: "",
            },
        );
        let (result, _, _) = fetch(&test, fake);
        assert!(matches!(
            result.unwrap_err(),
            VideoSourceError::Failed(detail) if detail.starts_with("yt-dlp reported a file that does not exist")
        ));
        test.assert_empty();
    }

    #[test]
    fn reports_a_cache_that_cannot_be_created() {
        let test = TestCache::new();
        fs::create_dir_all(test.cache.root()).unwrap();
        let blocked = PlaybackCache::new(test.cache.root().join("file"));
        fs::write(blocked.root(), b"not a folder").unwrap();
        let source = YtDlpVideoSource::with_runner("yt-dlp", blocked, FakeYtDlp::success());
        let result = source.fetch(&url(), &mut |_| {}, &Cancellation::new());
        assert!(matches!(
            result.unwrap_err(),
            VideoSourceError::Failed(detail) if detail.starts_with("cannot create the download folder")
        ));
        assert_eq!(*source.runner.commands.borrow(), Vec::<CommandSpec>::new());
    }

    #[test]
    fn parses_progress_with_a_known_total() {
        assert_eq!(
            parse_line("ballaconme-progress 1024 9176268"),
            Some(Line::Progress(DownloadProgress::new(1024, Some(9_176_268))))
        );
    }

    #[test]
    fn parses_progress_with_an_unknown_or_estimated_total() {
        assert_eq!(
            parse_line("ballaconme-progress 1024 NA"),
            Some(Line::Progress(DownloadProgress::new(1024, None)))
        );
        assert_eq!(
            parse_line("ballaconme-progress 1024 2048.6"),
            Some(Line::Progress(DownloadProgress::new(1024, Some(2049))))
        );
        assert_eq!(
            parse_line("ballaconme-progress 1024"),
            Some(Line::Progress(DownloadProgress::new(1024, None)))
        );
    }

    #[test]
    fn ignores_progress_without_a_received_byte_count() {
        assert_eq!(parse_line("ballaconme-progress NA 2048"), None);
        assert_eq!(parse_line("ballaconme-progress"), None);
        assert_eq!(parse_line("ballaconme-progress -5 2048"), None);
    }

    #[test]
    fn treats_a_negative_or_infinite_total_as_unknown() {
        assert_eq!(
            parse_line("ballaconme-progress 5 -1"),
            Some(Line::Progress(DownloadProgress::new(5, None)))
        );
        assert_eq!(
            parse_line("ballaconme-progress 5 inf"),
            Some(Line::Progress(DownloadProgress::new(5, None)))
        );
    }

    #[test]
    fn parses_the_final_file_extension() {
        assert_eq!(
            parse_line("ballaconme-file mp4"),
            Some(Line::File("mp4".into()))
        );
        assert_eq!(
            parse_line("ballaconme-file mp4\r"),
            Some(Line::File("mp4".into()))
        );
    }

    #[test]
    fn parses_the_title_with_everything_after_the_marker() {
        assert_eq!(
            parse_line("ballaconme-title Ballo di gruppo: \"Waka Waka\" 100% ✨"),
            Some(Line::Title(
                VideoTitle::new("Ballo di gruppo: \"Waka Waka\" 100% ✨").unwrap()
            ))
        );
        assert_eq!(
            parse_line("ballaconme-title ballaconme-file mp4"),
            Some(Line::Title(VideoTitle::new("ballaconme-file mp4").unwrap()))
        );
    }

    #[test]
    fn ignores_a_missing_or_empty_title() {
        for line in [
            "ballaconme-title",
            "ballaconme-title ",
            "ballaconme-title NA",
            "ballaconme-titleX",
        ] {
            assert_eq!(parse_line(line), None, "{line:?}");
        }
    }

    #[test]
    fn rejects_an_extension_that_is_not_a_plain_word() {
        for line in [
            "ballaconme-file",
            "ballaconme-file ../../evil",
            "ballaconme-file mp4 extra",
            "ballaconme-file m.p4",
            "ballaconme-file averyveryverylongextension",
        ] {
            assert_eq!(parse_line(line), None, "{line}");
        }
    }

    #[test]
    fn ignores_unrelated_lines() {
        for line in ["", "   ", "[download] 10% of 9MiB", "ballaconme-other 1 2"] {
            assert_eq!(parse_line(line), None, "{line:?}");
        }
    }

    #[test]
    fn parses_whole_and_decimal_byte_counts() {
        assert_eq!(parse_byte_count("0"), Some(0));
        assert_eq!(parse_byte_count("18446744073709551615"), Some(u64::MAX));
        assert_eq!(parse_byte_count("1e3"), Some(1000));
        assert_eq!(parse_byte_count("1e30"), Some(u64::MAX));
        for text in ["NA", "", "NaN", "-1", "-0.5", "inf", "12abc"] {
            assert_eq!(parse_byte_count(text), None, "{text}");
        }
    }

    #[test]
    fn classifies_unsupported_addresses() {
        assert_eq!(
            classify_failure("ERROR: [generic] 'notaurl' is not a valid URL"),
            VideoSourceError::Unsupported
        );
        assert_eq!(
            classify_failure("ERROR: Unsupported URL: https://example.com/"),
            VideoSourceError::Unsupported
        );
    }

    #[test]
    fn classifies_unavailable_videos() {
        for message in [
            "ERROR: [youtube] x: Private video. Sign in if you've been granted access",
            "ERROR: [youtube] x: Video unavailable. This video has been removed by the uploader",
            "ERROR: [youtube] x: Sign in to confirm your age",
            "ERROR: [generic] x: HTTP Error 404: Not Found",
        ] {
            assert!(
                matches!(classify_failure(message), VideoSourceError::Unavailable(_)),
                "{message}"
            );
        }
    }

    #[test]
    fn classifies_refused_downloads() {
        for message in [
            "ERROR: unable to download video data: HTTP Error 403: Forbidden",
            "ERROR: [download] Got error: HTTP Error 429: Too Many Requests",
            "ERROR: [youtube] x: Sign in to confirm you're not a bot. Use --cookies",
            "ERROR: [youtube] x: Sign in to confirm you\u{2019}re not a bot",
        ] {
            assert!(
                matches!(classify_failure(message), VideoSourceError::Refused(_)),
                "{message}"
            );
        }
        assert_eq!(
            classify_failure("ERROR: unable to download video data: HTTP Error 403: Forbidden"),
            VideoSourceError::Refused(
                "unable to download video data: HTTP Error 403: Forbidden".into()
            )
        );
    }

    #[test]
    fn tells_an_age_restricted_video_from_a_refused_download() {
        assert!(matches!(
            classify_failure("ERROR: [youtube] x: Sign in to confirm your age"),
            VideoSourceError::Unavailable(_)
        ));
    }

    #[test]
    fn reports_a_refused_download_and_deletes_partial_files() {
        let test = TestCache::new();
        let (result, _, _) = fetch(
            &test,
            FakeYtDlp::failure("ERROR: unable to download video data: HTTP Error 403: Forbidden\n"),
        );
        assert!(matches!(result.unwrap_err(), VideoSourceError::Refused(_)));
        test.assert_empty();
    }

    #[test]
    fn classifies_network_failures_before_unavailable_videos() {
        assert!(matches!(
            classify_failure(
                "ERROR: [youtube] x: Unable to download webpage: The read operation timed out (video unavailable)"
            ),
            VideoSourceError::Network(_)
        ));
    }

    #[test]
    fn uses_the_last_line_when_there_is_no_error_line() {
        assert_eq!(
            classify_failure("Traceback (most recent call last):\n  KeyError: 'x'\n\n"),
            VideoSourceError::Failed("KeyError: 'x'".into())
        );
    }

    #[test]
    fn explains_a_failure_without_any_message() {
        for stderr in ["", "\n  \r\n"] {
            assert_eq!(
                classify_failure(stderr),
                VideoSourceError::Failed("yt-dlp exited with an error".into())
            );
        }
    }

    #[test]
    fn handles_windows_line_breaks_in_errors() {
        assert_eq!(
            classify_failure("WARNING: slow\r\nERROR: something odd\r\n"),
            VideoSourceError::Failed("something odd".into())
        );
    }
}
