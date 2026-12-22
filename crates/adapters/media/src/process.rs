//! Running sidecar executables such as yt-dlp and ffmpeg.
//!
//! [`ProcessRunner`] hides the operating system behind a trait so that adapters can be tested
//! with a fake runner.

use std::ffi::OsString;
use std::fmt;
use std::io::{self, BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use choreography::Cancellation;

/// How often a running process is checked for cancellation and for new output.
const POLL_INTERVAL: Duration = Duration::from_millis(50);

/// A program to run, with its arguments and extra environment variables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    /// The executable: a path, or a name looked up on the `PATH`.
    pub program: PathBuf,
    /// The arguments, passed as they are, never through a shell.
    pub args: Vec<OsString>,
    /// Environment variables added to the inherited environment.
    pub env: Vec<(OsString, OsString)>,
}

/// How a process that ran to completion ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessOutput {
    /// Whether the process exited with a success status.
    pub succeeded: bool,
    /// Everything the process wrote to its standard error, decoded leniently as UTF-8.
    pub stderr: String,
}

/// Why a process did not run to completion.
#[derive(Debug)]
pub enum RunError {
    /// The executable does not exist.
    NotFound,
    /// The run was cancelled, and the process was stopped.
    Cancelled,
    /// The operating system failed to start or watch the process.
    Io(io::Error),
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => write!(f, "the executable was not found"),
            Self::Cancelled => write!(f, "the process was cancelled"),
            Self::Io(error) => write!(f, "the process could not be run: {error}"),
        }
    }
}

impl std::error::Error for RunError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::NotFound | Self::Cancelled => None,
        }
    }
}

/// Runs a program to completion, streaming its standard output line by line.
pub trait ProcessRunner {
    /// Runs `command`, calls `on_stdout_line` for each line of standard output (without the
    /// line break), and collects standard error.
    ///
    /// # Errors
    ///
    /// Returns [`RunError::Cancelled`] when `cancellation` is cancelled before or while the
    /// process runs, [`RunError::NotFound`] when the executable does not exist, and
    /// [`RunError::Io`] for other operating system failures. A process that exits with a
    /// failure status is not an error: see [`ProcessOutput::succeeded`].
    fn run(
        &self,
        command: &CommandSpec,
        on_stdout_line: &mut dyn FnMut(&str),
        cancellation: &Cancellation,
    ) -> Result<ProcessOutput, RunError>;
}

/// Runs real processes. Their console window is hidden on Windows, and cancelling stops the
/// whole process tree.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemProcessRunner;

impl ProcessRunner for SystemProcessRunner {
    fn run(
        &self,
        spec: &CommandSpec,
        on_stdout_line: &mut dyn FnMut(&str),
        cancellation: &Cancellation,
    ) -> Result<ProcessOutput, RunError> {
        if cancellation.is_cancelled() {
            return Err(RunError::Cancelled);
        }
        let mut command = Command::new(&spec.program);
        command
            .args(&spec.args)
            .envs(spec.env.iter().map(|(key, value)| (key, value)))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        hide_console_window(&mut command);
        let mut child = command.spawn().map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => RunError::NotFound,
            _ => RunError::Io(error),
        })?;
        let (Some(stdout), Some(mut stderr)) = (child.stdout.take(), child.stderr.take()) else {
            terminate(&mut child);
            return Err(RunError::Io(io::Error::other(
                "the output pipes are missing",
            )));
        };

        let (lines, received) = mpsc::channel::<String>();
        thread::spawn(move || {
            for line in BufReader::new(stdout).split(b'\n') {
                let Ok(bytes) = line else { break };
                let text = String::from_utf8_lossy(&bytes);
                if lines.send(text.trim_end_matches('\r').to_owned()).is_err() {
                    break;
                }
            }
        });
        let stderr_reader = thread::spawn(move || {
            let mut bytes = Vec::new();
            // A read error only shortens the collected text.
            let _ = stderr.read_to_end(&mut bytes);
            String::from_utf8_lossy(&bytes).into_owned()
        });

        // The reader threads are not joined when cancelling: a grandchild process that
        // survived could keep the pipes open and block the join.
        loop {
            if cancellation.is_cancelled() {
                terminate(&mut child);
                return Err(RunError::Cancelled);
            }
            match received.recv_timeout(POLL_INTERVAL) {
                Ok(line) => on_stdout_line(&line),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        let status = loop {
            if cancellation.is_cancelled() {
                terminate(&mut child);
                return Err(RunError::Cancelled);
            }
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => thread::sleep(POLL_INTERVAL),
                Err(error) => {
                    terminate(&mut child);
                    return Err(RunError::Io(error));
                }
            }
        };
        let stderr = stderr_reader.join().unwrap_or_default();
        Ok(ProcessOutput {
            succeeded: status.success(),
            stderr,
        })
    }
}

/// Keeps a console window from flashing up when the desktop app starts a process.
#[cfg(windows)]
fn hide_console_window(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console_window(_command: &mut Command) {}

/// Stops a process and the processes it started, then reaps it.
///
/// yt-dlp on Windows is a launcher that starts the real program as a child, and it starts
/// ffmpeg to merge picture and sound. Killing only the launcher would leave them running.
fn terminate(child: &mut Child) {
    #[cfg(windows)]
    {
        let taskkill = std::env::var_os("SystemRoot").map_or_else(
            || PathBuf::from("taskkill.exe"),
            |root| PathBuf::from(root).join("System32").join("taskkill.exe"),
        );
        let mut command = Command::new(taskkill);
        command
            .args(["/PID", &child.id().to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        hide_console_window(&mut command);
        // Falls back to killing the process alone below.
        let _ = command.status();
    }
    // The process may already have exited: both calls are best effort.
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// A shell command line: `cmd /C` on Windows, `sh -c` elsewhere.
    fn shell(windows: &str, unix: &str) -> CommandSpec {
        let (program, flag, script) = if cfg!(windows) {
            ("cmd", "/C", windows)
        } else {
            ("sh", "-c", unix)
        };
        CommandSpec {
            program: PathBuf::from(program),
            args: vec![flag.into(), script.into()],
            env: Vec::new(),
        }
    }

    fn run(spec: &CommandSpec) -> (Result<ProcessOutput, RunError>, Vec<String>) {
        let mut lines = Vec::new();
        let result = SystemProcessRunner.run(
            spec,
            &mut |line| lines.push(line.to_owned()),
            &Cancellation::new(),
        );
        (result, lines)
    }

    #[test]
    fn streams_each_stdout_line_without_line_breaks() {
        let (result, lines) = run(&shell("echo one&echo two", "echo one; echo two"));
        assert!(result.unwrap().succeeded);
        assert_eq!(lines, ["one", "two"]);
    }

    #[test]
    fn collects_stderr_and_reports_a_failure_status() {
        let (result, lines) = run(&shell("echo oops 1>&2& exit /B 3", "echo oops >&2; exit 3"));
        let output = result.unwrap();
        assert!(!output.succeeded);
        assert!(output.stderr.contains("oops"), "{:?}", output.stderr);
        assert_eq!(lines, Vec::<String>::new());
    }

    #[test]
    fn succeeds_with_no_output_at_all() {
        let (result, lines) = run(&shell("exit /B 0", "exit 0"));
        let output = result.unwrap();
        assert!(output.succeeded);
        assert_eq!(output.stderr, "");
        assert_eq!(lines, Vec::<String>::new());
    }

    #[test]
    fn passes_extra_environment_variables() {
        let mut spec = shell("echo %BALLACONME_TEST%", "echo $BALLACONME_TEST");
        spec.env.push(("BALLACONME_TEST".into(), "hello".into()));
        let (result, lines) = run(&spec);
        assert!(result.unwrap().succeeded);
        assert_eq!(lines, ["hello"]);
    }

    #[test]
    fn reports_a_missing_executable() {
        let spec = CommandSpec {
            program: PathBuf::from("ballaconme-no-such-program"),
            args: Vec::new(),
            env: Vec::new(),
        };
        assert!(matches!(run(&spec).0, Err(RunError::NotFound)));
    }

    #[test]
    fn does_not_start_anything_when_already_cancelled() {
        // A missing program proves nothing was started: it would report NotFound.
        let spec = CommandSpec {
            program: PathBuf::from("ballaconme-no-such-program"),
            args: Vec::new(),
            env: Vec::new(),
        };
        let cancellation = Cancellation::new();
        cancellation.cancel();
        let result = SystemProcessRunner.run(&spec, &mut |_| {}, &cancellation);
        assert!(matches!(result, Err(RunError::Cancelled)));
    }

    #[test]
    fn stops_a_running_process_when_cancelled() {
        let spec = shell(
            "echo started&ping -n 30 127.0.0.1 >NUL",
            "echo started; sleep 30",
        );
        let cancellation = Cancellation::new();
        let started = Instant::now();
        let result = SystemProcessRunner.run(
            &spec,
            &mut |line| {
                if line == "started" {
                    cancellation.cancel();
                }
            },
            &cancellation,
        );
        assert!(matches!(result, Err(RunError::Cancelled)));
        assert!(
            started.elapsed() < Duration::from_secs(15),
            "took {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn explains_each_failure() {
        assert_eq!(
            RunError::NotFound.to_string(),
            "the executable was not found"
        );
        assert_eq!(RunError::Cancelled.to_string(), "the process was cancelled");
        let io = RunError::Io(io::Error::other("boom"));
        assert_eq!(io.to_string(), "the process could not be run: boom");
        assert!(std::error::Error::source(&io).is_some());
        assert!(std::error::Error::source(&RunError::NotFound).is_none());
    }
}
