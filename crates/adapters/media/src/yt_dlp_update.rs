//! Keeping yt-dlp up to date.
//!
//! Video sites change often, and an outdated yt-dlp then fails to download from them. The copy
//! the installer ships cannot be changed (the installation folder may be read-only, and it is
//! replaced by the next installation), so updates go into a folder of the user's own: each
//! updated copy lives in a folder named after its version, `<folder>/<version>/yt-dlp.exe`.
//!
//! An update copies the yt-dlp in use into `<folder>/staging`, lets that copy update itself
//! (`yt-dlp --update`: it downloads the latest stable release from the official repository
//! and checks it against the release's published SHA-256 checksums), reads its version, and,
//! when it is newer, renames the staging folder to the version folder in one step. Nothing is
//! ever half installed, and older updated copies are deleted afterwards.
//!
//! The update runs at most once per run of the app, and only after a download failed in a way
//! a newer yt-dlp may fix. When it cannot run (offline, or the release server is unreachable),
//! the original failure is reported as it was: the game never waits on it again.

use core::fmt;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};

use choreography::{Cancellation, VideoSourceError};

use crate::process::{CommandSpec, ProcessRunner, RunError, SystemProcessRunner};

/// The name of the folder an update is prepared in, inside the updates folder.
const STAGING: &str = "staging";

/// The version of a yt-dlp release: the date of the release, and the build time of a nightly
/// release, for example `2026.12.12` or `2026.12.12.232245`. Later releases compare greater.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct YtDlpVersion {
    year: u16,
    month: u8,
    day: u8,
    build: u32,
}

/// Why a text is not a yt-dlp version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidYtDlpVersion(pub String);

impl fmt::Display for InvalidYtDlpVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "not a yt-dlp version: {:?}", self.0)
    }
}

impl std::error::Error for InvalidYtDlpVersion {}

impl FromStr for YtDlpVersion {
    type Err = InvalidYtDlpVersion;

    /// Reads `YYYY.MM.DD`, optionally followed by `.BUILD` (nightly releases). Surrounding
    /// spaces are ignored.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let invalid = || InvalidYtDlpVersion(text.to_owned());
        let parts: Vec<&str> = text.trim().split('.').collect();
        if !(3..=4).contains(&parts.len())
            || parts
                .iter()
                .any(|part| part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()))
        {
            return Err(invalid());
        }
        let year: u16 = parts[0].parse().map_err(|_| invalid())?;
        let month: u8 = parts[1].parse().map_err(|_| invalid())?;
        let day: u8 = parts[2].parse().map_err(|_| invalid())?;
        let build: u32 = parts
            .get(3)
            .map_or(Ok(0), |build| build.parse())
            .map_err(|_| invalid())?;
        if parts[0].len() != 4 || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
            return Err(invalid());
        }
        Ok(Self {
            year,
            month,
            day,
            build,
        })
    }
}

impl fmt::Display for YtDlpVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}.{:02}.{:02}", self.year, self.month, self.day)?;
        if self.build > 0 {
            write!(f, ".{}", self.build)?;
        }
        Ok(())
    }
}

/// A copy of yt-dlp updated into the user's folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdatedYtDlp {
    /// Its version.
    pub version: YtDlpVersion,
    /// Its executable.
    pub executable: PathBuf,
}

/// What an update did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum YtDlpUpdate {
    /// A newer yt-dlp was installed into the user's folder.
    Updated(UpdatedYtDlp),
    /// No newer release exists: the yt-dlp in use has this version.
    UpToDate(YtDlpVersion),
}

/// Why yt-dlp could not be updated.
#[derive(Debug)]
pub enum YtDlpUpdateError {
    /// The update was cancelled.
    Cancelled,
    /// The yt-dlp in use could not be copied or run.
    NotRunnable(String),
    /// yt-dlp did not report a version it can be compared by.
    UnknownVersion(String),
    /// yt-dlp could not update itself, for example offline. Holds its explanation.
    Failed(String),
    /// A file of the updates folder could not be written.
    Io {
        /// The file or folder.
        path: PathBuf,
        /// What went wrong.
        source: io::Error,
    },
}

impl fmt::Display for YtDlpUpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => write!(f, "the update of yt-dlp was cancelled"),
            Self::NotRunnable(detail) => write!(f, "cannot run yt-dlp to update it: {detail}"),
            Self::UnknownVersion(detail) => {
                write!(
                    f,
                    "yt-dlp reported no version it can be compared by: {detail}"
                )
            }
            Self::Failed(detail) => write!(f, "yt-dlp could not update itself: {detail}"),
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
        }
    }
}

impl std::error::Error for YtDlpUpdateError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Whether a newer yt-dlp may fix a download that failed with `error`: an unexplained
/// failure (most often yt-dlp no longer understanding the video site's pages) or a refusal
/// (often the video site rejecting an outdated client). A missing tool, an unsupported
/// address, an unavailable video, a network failure and a cancellation are not.
#[must_use]
pub const fn may_be_fixed_by_an_update(error: &VideoSourceError) -> bool {
    matches!(
        error,
        VideoSourceError::Failed(_) | VideoSourceError::Refused(_)
    )
}

/// Updates yt-dlp into a folder of the user's own, and picks the newest copy to run.
#[derive(Debug)]
pub struct YtDlpUpdater<R = SystemProcessRunner> {
    folder: PathBuf,
    runner: R,
    tried: AtomicBool,
}

impl YtDlpUpdater {
    /// An updater keeping its copies in `folder`, running real processes.
    #[must_use]
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self::with_runner(folder, SystemProcessRunner)
    }
}

impl<R: ProcessRunner> YtDlpUpdater<R> {
    /// An updater keeping its copies in `folder`, running processes with `runner`.
    #[must_use]
    pub fn with_runner(folder: impl Into<PathBuf>, runner: R) -> Self {
        Self {
            folder: folder.into(),
            runner,
            tried: AtomicBool::new(false),
        }
    }

    /// The folder of the updated copies.
    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The newest updated copy, when there is one: the highest version folder holding the
    /// executable. Other folders and files are ignored.
    #[must_use]
    pub fn newest(&self) -> Option<UpdatedYtDlp> {
        let file_name = executable_name();
        fs::read_dir(&self.folder)
            .ok()?
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let version: YtDlpVersion = entry.file_name().to_str()?.parse().ok()?;
                let executable = entry.path().join(&file_name);
                executable.is_file().then_some(UpdatedYtDlp {
                    version,
                    executable,
                })
            })
            .max_by_key(|copy| copy.version)
    }

    /// The yt-dlp to run: the newest updated copy, unless `located` (the copy found in the
    /// installation or on the system) is at least as new. `located_version` is the version of
    /// `located` when it is known (the copy the installer ships); an unknown version counts as
    /// older, because an updated copy exists only because it was newer than what was run.
    #[must_use]
    pub fn preferred(&self, located: &Path, located_version: Option<YtDlpVersion>) -> PathBuf {
        match self.newest() {
            Some(updated) if located_version.is_none_or(|version| updated.version > version) => {
                updated.executable
            }
            _ => located.to_path_buf(),
        }
    }

    /// Runs `fetch` with the yt-dlp `current`. When it fails in a way a newer yt-dlp
    /// [may fix](may_be_fixed_by_an_update), and no update was tried yet in this run, updates
    /// yt-dlp and, when a newer one was installed, runs `fetch` once more with it. When the
    /// update finds nothing newer or cannot run (offline), the first failure is returned.
    ///
    /// # Errors
    ///
    /// The error of the last `fetch`, or [`VideoSourceError::Cancelled`] when the update was
    /// cancelled.
    pub fn fetch_updating_once<T>(
        &self,
        current: &Path,
        cancellation: &Cancellation,
        fetch: &mut dyn FnMut(&Path) -> Result<T, VideoSourceError>,
    ) -> Result<T, VideoSourceError> {
        let first = fetch(current);
        let Err(error) = &first else {
            return first;
        };
        if !may_be_fixed_by_an_update(error) || self.tried.swap(true, Ordering::SeqCst) {
            return first;
        }
        match self.update(current, cancellation) {
            Ok(YtDlpUpdate::Updated(updated)) => fetch(&updated.executable),
            Err(YtDlpUpdateError::Cancelled) => {
                // A cancelled update was not really tried: the next failure may try again.
                self.tried.store(false, Ordering::SeqCst);
                Err(VideoSourceError::Cancelled)
            }
            Ok(YtDlpUpdate::UpToDate(_)) | Err(_) => first,
        }
    }

    /// Updates the yt-dlp `current` into the updates folder.
    ///
    /// # Errors
    ///
    /// Returns a [`YtDlpUpdateError`] when `current` cannot be copied or run, the update
    /// fails (offline, for example), or the updates folder cannot be written. Nothing is left
    /// in the staging folder then.
    pub fn update(
        &self,
        current: &Path,
        cancellation: &Cancellation,
    ) -> Result<YtDlpUpdate, YtDlpUpdateError> {
        let staging = self.folder.join(STAGING);
        let result = self.update_in(&staging, current, cancellation);
        // Best effort: an updated copy has already left the staging folder.
        let _ = fs::remove_dir_all(&staging);
        result
    }

    fn update_in(
        &self,
        staging: &Path,
        current: &Path,
        cancellation: &Cancellation,
    ) -> Result<YtDlpUpdate, YtDlpUpdateError> {
        match fs::remove_dir_all(staging) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                return Err(io_error(staging, error));
            }
            _ => {}
        }
        fs::create_dir_all(staging).map_err(|error| io_error(staging, error))?;
        let copy = staging.join(executable_name());
        fs::copy(current, &copy).map_err(|error| {
            YtDlpUpdateError::NotRunnable(format!("{}: {error}", current.display()))
        })?;

        let before = self.version(&copy, cancellation)?;
        let output = self
            .runner
            .run(
                &command(&copy, &["--ignore-config", "--update"]),
                &mut |_| {},
                cancellation,
            )
            .map_err(|error| run_error(&error))?;
        let after = self.version(&copy, cancellation)?;
        if after <= before {
            return if output.succeeded() {
                Ok(YtDlpUpdate::UpToDate(before))
            } else {
                Err(YtDlpUpdateError::Failed(last_line(&output.stderr)))
            };
        }

        let installed = self.folder.join(after.to_string());
        match fs::remove_dir_all(&installed) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                return Err(io_error(&installed, error));
            }
            _ => {}
        }
        fs::rename(staging, &installed).map_err(|error| io_error(&installed, error))?;
        self.tidy(&installed, after);
        Ok(YtDlpUpdate::Updated(UpdatedYtDlp {
            version: after,
            executable: installed.join(executable_name()),
        }))
    }

    /// Deletes, best effort, what the self-update left next to the new executable and the
    /// older updated copies.
    fn tidy(&self, installed: &Path, version: YtDlpVersion) {
        let executable = executable_name();
        if let Ok(entries) = fs::read_dir(installed) {
            for entry in entries.filter_map(Result::ok) {
                if entry.file_name() != executable.as_str() {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
        if let Ok(entries) = fs::read_dir(&self.folder) {
            for entry in entries.filter_map(Result::ok) {
                let older = entry
                    .file_name()
                    .to_str()
                    .and_then(|name| name.parse::<YtDlpVersion>().ok())
                    .is_some_and(|other| other < version);
                if older {
                    let _ = fs::remove_dir_all(entry.path());
                }
            }
        }
    }

    /// The version `executable` reports.
    fn version(
        &self,
        executable: &Path,
        cancellation: &Cancellation,
    ) -> Result<YtDlpVersion, YtDlpUpdateError> {
        let mut first_line = None;
        let output = self
            .runner
            .run(
                &command(executable, &["--ignore-config", "--version"]),
                &mut |line| {
                    if first_line.is_none() && !line.trim().is_empty() {
                        first_line = Some(line.trim().to_owned());
                    }
                },
                cancellation,
            )
            .map_err(|error| run_error(&error))?;
        if !output.succeeded() {
            return Err(YtDlpUpdateError::NotRunnable(last_line(&output.stderr)));
        }
        let line = first_line.unwrap_or_default();
        line.parse()
            .map_err(|_| YtDlpUpdateError::UnknownVersion(line))
    }
}

/// The yt-dlp executable's file name on this operating system.
fn executable_name() -> String {
    format!("yt-dlp{}", std::env::consts::EXE_SUFFIX)
}

fn command(executable: &Path, args: &[&str]) -> CommandSpec {
    CommandSpec {
        program: executable.to_path_buf(),
        args: args.iter().map(OsString::from).collect(),
        env: vec![("PYTHONIOENCODING".into(), "utf-8".into())],
    }
}

fn run_error(error: &RunError) -> YtDlpUpdateError {
    match error {
        RunError::Cancelled => YtDlpUpdateError::Cancelled,
        RunError::NotFound | RunError::Io(_) => YtDlpUpdateError::NotRunnable(error.to_string()),
    }
}

/// The last line of `stderr` that says something, without yt-dlp's `ERROR:` prefix.
fn last_line(stderr: &str) -> String {
    stderr
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .map_or_else(
            || "yt-dlp exited with an error".to_owned(),
            |line| {
                line.strip_prefix("ERROR:")
                    .unwrap_or(line)
                    .trim()
                    .to_owned()
            },
        )
}

fn io_error(path: &Path, source: io::Error) -> YtDlpUpdateError {
    YtDlpUpdateError::Io {
        path: path.to_path_buf(),
        source,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::ops::ControlFlow;
    use std::sync::atomic::AtomicU64;

    use super::*;
    use crate::process::{ProcessExit, ProcessOutput};

    /// A fresh temporary folder, deleted with everything in it when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "ballaconme-test-yt-dlp-update-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// How the fake yt-dlp answers `--update`.
    #[derive(Clone, Copy)]
    enum Release {
        /// The latest release has this version: the executable becomes it.
        Latest(&'static str),
        /// The release server cannot be reached.
        Offline,
        /// The update is cancelled while it runs.
        Cancelled,
    }

    /// Plays yt-dlp: an "executable" is a text file holding its version. `--version` prints
    /// it, and `--update` rewrites it to the latest release, leaving the old one behind as
    /// the real self-update does on Windows.
    struct FakeYtDlp {
        release: Release,
        runs: RefCell<Vec<Vec<String>>>,
    }

    impl FakeYtDlp {
        fn new(release: Release) -> Self {
            Self {
                release,
                runs: RefCell::new(Vec::new()),
            }
        }

        fn updates(&self) -> usize {
            self.runs
                .borrow()
                .iter()
                .filter(|args| args.iter().any(|arg| arg == "--update"))
                .count()
        }
    }

    impl ProcessRunner for FakeYtDlp {
        fn run_streaming(
            &self,
            command: &CommandSpec,
            on_stdout: &mut dyn FnMut(&[u8]) -> ControlFlow<()>,
            _cancellation: &Cancellation,
        ) -> Result<ProcessOutput, RunError> {
            let args: Vec<String> = command
                .args
                .iter()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect();
            self.runs.borrow_mut().push(args.clone());
            let version = fs::read_to_string(&command.program).map_err(|_| RunError::NotFound)?;
            let exit = |succeeded: bool, stderr: &str| ProcessOutput {
                exit: if succeeded {
                    ProcessExit::Succeeded
                } else {
                    ProcessExit::Failed
                },
                stderr: stderr.to_owned(),
            };
            if args.iter().any(|arg| arg == "--version") {
                let _ = on_stdout(format!("{version}\r\n").as_bytes());
                return Ok(exit(true, ""));
            }
            match self.release {
                Release::Latest(latest) => {
                    if latest.parse::<YtDlpVersion>().unwrap()
                        > version.parse::<YtDlpVersion>().unwrap()
                    {
                        let old = command.program.with_extension("exe.old");
                        fs::write(old, &version).unwrap();
                        fs::write(&command.program, latest).unwrap();
                    }
                    Ok(exit(true, ""))
                }
                Release::Offline => Ok(exit(
                    false,
                    "ERROR: Unable to obtain version info (<urlopen error [Errno 11001] getaddrinfo failed>)\n",
                )),
                Release::Cancelled => Err(RunError::Cancelled),
            }
        }
    }

    /// A shipped yt-dlp of `version` in `dir/install`.
    fn shipped(dir: &TempDir, version: &str) -> PathBuf {
        let file = dir.0.join("install").join(executable_name());
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, version).unwrap();
        file
    }

    fn updater(dir: &TempDir, release: Release) -> YtDlpUpdater<FakeYtDlp> {
        YtDlpUpdater::with_runner(dir.0.join("tools"), FakeYtDlp::new(release))
    }

    fn version(text: &str) -> YtDlpVersion {
        text.parse().unwrap()
    }

    fn entries(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder).map_or_else(
            |_| Vec::new(),
            |entries| {
                entries
                    .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                    .collect()
            },
        );
        names.sort();
        names
    }

    #[test]
    fn reads_stable_and_nightly_versions() {
        assert_eq!(version("2026.12.12").to_string(), "2026.12.12");
        assert_eq!(
            version(" 2026.01.05.232245 ").to_string(),
            "2026.01.05.232245"
        );
        assert_eq!(version("2026.1.5").to_string(), "2026.01.05");
    }

    #[test]
    fn orders_versions_by_release_date_then_build() {
        assert!(version("2026.12.12") < version("2026.12.13"));
        assert!(version("2026.11.30") < version("2026.12.01"));
        assert!(version("2025.12.31") < version("2026.01.01"));
        assert!(version("2026.12.12") < version("2026.12.12.1"));
        assert!(version("2026.12.12.000002") > version("2026.12.12.000001"));
    }

    #[test]
    fn rejects_texts_that_are_not_versions() {
        for text in [
            "",
            "2026.12",
            "2026.12.12.1.2",
            "26.12.12",
            "2026.13.01",
            "2026.00.01",
            "2026.12.00",
            "2026.12.32",
            "2026.12.1a",
            "2026..12",
            "-2026.12.12",
            "yt-dlp 2026.12.12",
            "2026.12.12.99999999999",
        ] {
            assert!(
                text.parse::<YtDlpVersion>().is_err(),
                "{text:?} was accepted"
            );
        }
        assert_eq!(
            "nope".parse::<YtDlpVersion>().unwrap_err().to_string(),
            "not a yt-dlp version: \"nope\""
        );
    }

    #[test]
    fn deems_only_unexplained_failures_and_refusals_worth_an_update() {
        assert!(may_be_fixed_by_an_update(&VideoSourceError::Failed(
            "Unable to extract uploader id".into()
        )));
        assert!(may_be_fixed_by_an_update(&VideoSourceError::Refused(
            "HTTP Error 403: Forbidden".into()
        )));
        for error in [
            VideoSourceError::Unsupported,
            VideoSourceError::Unavailable("Private video".into()),
            VideoSourceError::Network("getaddrinfo failed".into()),
            VideoSourceError::ToolMissing,
            VideoSourceError::Cancelled,
        ] {
            assert!(!may_be_fixed_by_an_update(&error), "{error:?}");
        }
    }

    #[test]
    fn installs_a_newer_release_into_its_version_folder() {
        let dir = TempDir::new();
        let current = shipped(&dir, "2026.12.12");
        let updater = updater(&dir, Release::Latest("2027.01.20"));
        let update = updater.update(&current, &Cancellation::new()).unwrap();
        let expected = dir
            .0
            .join("tools")
            .join("2027.01.20")
            .join(executable_name());
        assert_eq!(
            update,
            YtDlpUpdate::Updated(UpdatedYtDlp {
                version: version("2027.01.20"),
                executable: expected.clone(),
            })
        );
        assert_eq!(fs::read_to_string(&expected).unwrap(), "2027.01.20");
        assert_eq!(
            fs::read_to_string(&current).unwrap(),
            "2026.12.12",
            "the shipped copy is untouched"
        );
        assert_eq!(
            entries(&dir.0.join("tools")),
            ["2027.01.20"],
            "no staging folder is left"
        );
        assert_eq!(
            entries(&dir.0.join("tools").join("2027.01.20")),
            [executable_name()],
            "the old executable left by the self-update is deleted"
        );
    }

    #[test]
    fn reports_an_up_to_date_yt_dlp_and_installs_nothing() {
        let dir = TempDir::new();
        let current = shipped(&dir, "2026.12.12");
        let updater = updater(&dir, Release::Latest("2026.12.12"));
        assert_eq!(
            updater.update(&current, &Cancellation::new()).unwrap(),
            YtDlpUpdate::UpToDate(version("2026.12.12"))
        );
        assert_eq!(entries(&dir.0.join("tools")), Vec::<String>::new());
        assert_eq!(updater.newest(), None);
    }

    #[test]
    fn reports_an_update_that_cannot_reach_the_release_server() {
        let dir = TempDir::new();
        let current = shipped(&dir, "2026.12.12");
        let updater = updater(&dir, Release::Offline);
        match updater.update(&current, &Cancellation::new()) {
            Err(YtDlpUpdateError::Failed(detail)) => {
                assert!(
                    detail.starts_with("Unable to obtain version info"),
                    "{detail}"
                );
            }
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(entries(&dir.0.join("tools")), Vec::<String>::new());
    }

    #[test]
    fn reports_a_missing_yt_dlp_as_not_runnable() {
        let dir = TempDir::new();
        let updater = updater(&dir, Release::Latest("2027.01.20"));
        let error = updater
            .update(Path::new("yt-dlp"), &Cancellation::new())
            .unwrap_err();
        assert!(
            matches!(error, YtDlpUpdateError::NotRunnable(_)),
            "{error:?}"
        );
        assert_eq!(updater.runner.updates(), 0);
        assert_eq!(entries(&dir.0.join("tools")), Vec::<String>::new());
    }

    #[test]
    fn reports_a_version_it_cannot_compare() {
        let dir = TempDir::new();
        let current = shipped(&dir, "not a version");
        let updater = updater(&dir, Release::Latest("2027.01.20"));
        let error = updater.update(&current, &Cancellation::new()).unwrap_err();
        assert!(
            matches!(&error, YtDlpUpdateError::UnknownVersion(line) if line == "not a version"),
            "{error:?}"
        );
        assert_eq!(updater.runner.updates(), 0, "nothing is updated blindly");
    }

    #[test]
    fn reports_a_cancelled_update_and_leaves_nothing_behind() {
        let dir = TempDir::new();
        let current = shipped(&dir, "2026.12.12");
        let updater = updater(&dir, Release::Cancelled);
        assert!(matches!(
            updater.update(&current, &Cancellation::new()),
            Err(YtDlpUpdateError::Cancelled)
        ));
        assert_eq!(entries(&dir.0.join("tools")), Vec::<String>::new());
    }

    #[test]
    fn keeps_only_the_newest_updated_copy() {
        let dir = TempDir::new();
        let older = dir.0.join("tools").join("2026.12.20");
        fs::create_dir_all(&older).unwrap();
        fs::write(older.join(executable_name()), "2026.12.20").unwrap();
        let current = shipped(&dir, "2026.12.12");
        let updater = updater(&dir, Release::Latest("2027.01.20"));
        updater.update(&current, &Cancellation::new()).unwrap();
        assert_eq!(entries(&dir.0.join("tools")), ["2027.01.20"]);
    }

    #[test]
    fn finds_the_newest_updated_copy_and_ignores_anything_else() {
        let dir = TempDir::new();
        let tools = dir.0.join("tools");
        for name in ["2026.12.20", "2027.01.20", "2027.01.03.120000"] {
            fs::create_dir_all(tools.join(name)).unwrap();
            fs::write(tools.join(name).join(executable_name()), name).unwrap();
        }
        // A newer version folder without the executable, and folders that are no version.
        fs::create_dir_all(tools.join("2027.02.01")).unwrap();
        fs::create_dir_all(tools.join("staging")).unwrap();
        fs::write(tools.join("staging").join(executable_name()), "2099.01.01").unwrap();
        fs::write(tools.join("2099.01.01"), "a file, not a folder").unwrap();
        let updater = updater(&dir, Release::Offline);
        assert_eq!(
            updater.newest(),
            Some(UpdatedYtDlp {
                version: version("2027.01.20"),
                executable: tools.join("2027.01.20").join(executable_name()),
            })
        );
    }

    #[test]
    fn finds_no_updated_copy_without_an_updates_folder() {
        let dir = TempDir::new();
        assert_eq!(updater(&dir, Release::Offline).newest(), None);
    }

    #[test]
    fn prefers_an_updated_copy_newer_than_the_shipped_one() {
        let dir = TempDir::new();
        let current = shipped(&dir, "2026.12.12");
        let updater = updater(&dir, Release::Latest("2027.01.20"));
        assert_eq!(
            updater.preferred(&current, Some(version("2026.12.12"))),
            current
        );
        updater.update(&current, &Cancellation::new()).unwrap();
        let newer_copy = dir
            .0
            .join("tools")
            .join("2027.01.20")
            .join(executable_name());
        assert_eq!(
            updater.preferred(&current, Some(version("2026.12.12"))),
            newer_copy
        );
        assert_eq!(
            updater.preferred(Path::new("yt-dlp"), None),
            newer_copy,
            "an unknown version counts as older"
        );
    }

    #[test]
    fn prefers_a_shipped_copy_at_least_as_new_as_the_updated_one() {
        let dir = TempDir::new();
        let current = shipped(&dir, "2026.12.12");
        let updater = updater(&dir, Release::Latest("2027.01.20"));
        updater.update(&current, &Cancellation::new()).unwrap();
        // A later installation shipped a newer yt-dlp than the one updated before.
        let reinstalled = shipped(&dir, "2027.03.01");
        assert_eq!(
            updater.preferred(&reinstalled, Some(version("2027.03.01"))),
            reinstalled
        );
        assert_eq!(
            updater.preferred(&reinstalled, Some(version("2027.01.20"))),
            reinstalled
        );
    }

    /// A fetch that fails with `error` when run with a yt-dlp of `failing_version`, and
    /// succeeds otherwise, recording the executables it was run with.
    fn fetch_failing_with<'a>(
        failing_version: &'static str,
        error: fn() -> VideoSourceError,
        runs: &'a RefCell<Vec<PathBuf>>,
    ) -> impl FnMut(&Path) -> Result<String, VideoSourceError> + 'a {
        move |executable| {
            runs.borrow_mut().push(executable.to_path_buf());
            let version = fs::read_to_string(executable).unwrap_or_default();
            if version == failing_version {
                Err(error())
            } else {
                Ok(version)
            }
        }
    }

    #[test]
    fn updates_and_retries_once_when_the_download_fails_like_an_outdated_yt_dlp() {
        let dir = TempDir::new();
        let current = shipped(&dir, "2026.12.12");
        let updater = updater(&dir, Release::Latest("2027.01.20"));
        let runs = RefCell::new(Vec::new());
        let mut fetch = fetch_failing_with(
            "2026.12.12",
            || VideoSourceError::Failed("Unable to extract yt initial data".into()),
            &runs,
        );
        let result = updater.fetch_updating_once(&current, &Cancellation::new(), &mut fetch);
        assert_eq!(result.unwrap(), "2027.01.20");
        assert_eq!(
            *runs.borrow(),
            [
                current,
                dir.0
                    .join("tools")
                    .join("2027.01.20")
                    .join(executable_name())
            ]
        );
    }

    #[test]
    fn does_not_update_after_a_successful_download_or_an_unrelated_failure() {
        let dir = TempDir::new();
        let current = shipped(&dir, "2026.12.12");
        let updater = updater(&dir, Release::Latest("2027.01.20"));
        let runs = RefCell::new(Vec::new());
        let mut succeeds = fetch_failing_with("never", || VideoSourceError::Cancelled, &runs);
        assert!(
            updater
                .fetch_updating_once(&current, &Cancellation::new(), &mut succeeds)
                .is_ok()
        );
        let mut private = fetch_failing_with(
            "2026.12.12",
            || VideoSourceError::Unavailable("Private video".into()),
            &runs,
        );
        assert!(matches!(
            updater.fetch_updating_once(&current, &Cancellation::new(), &mut private),
            Err(VideoSourceError::Unavailable(_))
        ));
        assert_eq!(updater.runner.updates(), 0);
        assert_eq!(runs.borrow().len(), 2);
    }

    #[test]
    fn returns_the_first_failure_when_offline_and_never_tries_again_in_the_run() {
        let dir = TempDir::new();
        let current = shipped(&dir, "2026.12.12");
        let updater = updater(&dir, Release::Offline);
        let runs = RefCell::new(Vec::new());
        let mut fetch = fetch_failing_with(
            "2026.12.12",
            || VideoSourceError::Refused("HTTP Error 403: Forbidden".into()),
            &runs,
        );
        for _ in 0..3 {
            let result = updater.fetch_updating_once(&current, &Cancellation::new(), &mut fetch);
            assert_eq!(
                result.unwrap_err(),
                VideoSourceError::Refused("HTTP Error 403: Forbidden".into())
            );
        }
        assert_eq!(updater.runner.updates(), 1);
        assert_eq!(runs.borrow().len(), 3, "no retry without a newer yt-dlp");
    }

    #[test]
    fn returns_the_first_failure_when_yt_dlp_is_already_the_latest() {
        let dir = TempDir::new();
        let current = shipped(&dir, "2026.12.12");
        let updater = updater(&dir, Release::Latest("2026.12.12"));
        let runs = RefCell::new(Vec::new());
        let mut fetch = fetch_failing_with(
            "2026.12.12",
            || VideoSourceError::Failed("Requested format is not available".into()),
            &runs,
        );
        assert!(matches!(
            updater.fetch_updating_once(&current, &Cancellation::new(), &mut fetch),
            Err(VideoSourceError::Failed(_))
        ));
        assert_eq!(runs.borrow().len(), 1);
    }

    #[test]
    fn reports_a_cancelled_update_as_a_cancelled_download_and_may_try_again_later() {
        let dir = TempDir::new();
        let current = shipped(&dir, "2026.12.12");
        let updater = updater(&dir, Release::Cancelled);
        let runs = RefCell::new(Vec::new());
        let mut fetch = fetch_failing_with(
            "2026.12.12",
            || VideoSourceError::Failed("Unable to extract".into()),
            &runs,
        );
        for _ in 0..2 {
            assert_eq!(
                updater
                    .fetch_updating_once(&current, &Cancellation::new(), &mut fetch)
                    .unwrap_err(),
                VideoSourceError::Cancelled
            );
        }
        assert_eq!(updater.runner.updates(), 2);
    }

    #[test]
    fn explains_each_update_failure() {
        use std::error::Error as _;
        assert_eq!(
            YtDlpUpdateError::Failed("offline".into()).to_string(),
            "yt-dlp could not update itself: offline"
        );
        assert_eq!(
            YtDlpUpdateError::Cancelled.to_string(),
            "the update of yt-dlp was cancelled"
        );
        assert!(
            YtDlpUpdateError::NotRunnable("x".into())
                .to_string()
                .contains('x')
        );
        assert!(
            YtDlpUpdateError::UnknownVersion("x".into())
                .to_string()
                .contains('x')
        );
        let io = YtDlpUpdateError::Io {
            path: PathBuf::from("tools"),
            source: io::Error::other("denied"),
        };
        assert_eq!(io.to_string(), "tools: denied");
        assert!(io.source().is_some());
        assert!(YtDlpUpdateError::Cancelled.source().is_none());
    }

    #[test]
    fn takes_the_last_line_of_the_error_output_without_its_prefix() {
        assert_eq!(last_line("WARNING: a\nERROR: b \n\n"), "b");
        assert_eq!(last_line(""), "yt-dlp exited with an error");
        assert_eq!(last_line("plain"), "plain");
    }

    #[test]
    fn runs_yt_dlp_ignoring_the_user_configuration() {
        let dir = TempDir::new();
        let current = shipped(&dir, "2026.12.12");
        let updater = updater(&dir, Release::Latest("2027.01.20"));
        updater.update(&current, &Cancellation::new()).unwrap();
        let runs = updater.runner.runs.borrow();
        assert!(
            runs.iter()
                .all(|args| args.first().map(String::as_str) == Some("--ignore-config"))
        );
        assert_eq!(runs.len(), 3, "version, update, version");
    }
}
