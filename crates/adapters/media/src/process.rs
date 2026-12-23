//! Running sidecar executables such as yt-dlp and ffmpeg.
//!
//! [`ProcessRunner`] hides the operating system behind a trait so that adapters can be tested
//! with a fake runner. Standard output is streamed as bytes, for programs that write binary
//! data such as ffmpeg, or line by line, for programs that write text such as yt-dlp.

use std::ffi::OsString;
use std::fmt;
use std::io::{self, Read};
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use choreography::Cancellation;

/// How often a running process is checked for cancellation and for new output.
const POLL_INTERVAL: Duration = Duration::from_millis(50);

/// The most bytes of standard output read at once.
const CHUNK_SIZE: usize = 64 * 1024;

/// The most chunks of standard output read ahead of the consumer. It bounds memory when the
/// consumer is slower than the process: the process then waits on a full pipe.
const CHUNKS_AHEAD: usize = 16;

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

/// How a process that was run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessOutput {
    /// Whether the process exited on its own, and how, or was stopped.
    pub exit: ProcessExit,
    /// Everything the process wrote to its standard error, decoded leniently as UTF-8. It is
    /// empty when the process was [stopped](ProcessExit::Stopped).
    pub stderr: String,
}

impl ProcessOutput {
    /// Whether the process exited on its own with a success status.
    #[must_use]
    pub fn succeeded(&self) -> bool {
        self.exit == ProcessExit::Succeeded
    }
}

/// How a process ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessExit {
    /// The process exited with a success status.
    Succeeded,
    /// The process exited with a failure status.
    Failed,
    /// The consumer of its standard output asked to stop, so the process was stopped before
    /// it exited.
    Stopped,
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

/// Runs a program to completion, streaming its standard output.
pub trait ProcessRunner {
    /// Runs `command`, hands its standard output to `on_stdout` in chunks as they arrive, and
    /// collects standard error. Chunks are never empty, and they follow no record boundary:
    /// the consumer reassembles what it needs.
    ///
    /// When `on_stdout` returns [`ControlFlow::Break`], the process is stopped and the run
    /// ends with [`ProcessExit::Stopped`].
    ///
    /// # Errors
    ///
    /// Returns [`RunError::Cancelled`] when `cancellation` is cancelled before or while the
    /// process runs, [`RunError::NotFound`] when the executable does not exist, and
    /// [`RunError::Io`] for other operating system failures. A process that exits with a
    /// failure status is not an error: see [`ProcessOutput::exit`].
    fn run_streaming(
        &self,
        command: &CommandSpec,
        on_stdout: &mut dyn FnMut(&[u8]) -> ControlFlow<()>,
        cancellation: &Cancellation,
    ) -> Result<ProcessOutput, RunError>;

    /// Runs `command` like [`ProcessRunner::run_streaming`], but calls `on_stdout_line` for
    /// each line of standard output, decoded leniently as UTF-8, without its line break. A
    /// last line without a line break is passed too.
    ///
    /// # Errors
    ///
    /// The same as [`ProcessRunner::run_streaming`].
    fn run(
        &self,
        command: &CommandSpec,
        on_stdout_line: &mut dyn FnMut(&str),
        cancellation: &Cancellation,
    ) -> Result<ProcessOutput, RunError> {
        let mut lines = LineSplitter::default();
        let output = self.run_streaming(
            command,
            &mut |chunk| {
                lines.push(chunk, on_stdout_line);
                ControlFlow::Continue(())
            },
            cancellation,
        )?;
        lines.finish(on_stdout_line);
        Ok(output)
    }
}

/// Cuts a byte stream into lines, whatever the chunks it arrives in.
#[derive(Debug, Default)]
struct LineSplitter {
    /// The bytes of the line being received.
    pending: Vec<u8>,
}

impl LineSplitter {
    /// Takes the next chunk of the stream, and passes each line it completes to `on_line`.
    fn push(&mut self, chunk: &[u8], on_line: &mut dyn FnMut(&str)) {
        let mut rest = chunk;
        while let Some(end) = rest.iter().position(|&byte| byte == b'\n') {
            self.pending.extend_from_slice(&rest[..end]);
            Self::emit(&self.pending, on_line);
            self.pending.clear();
            rest = &rest[end + 1..];
        }
        self.pending.extend_from_slice(rest);
    }

    /// Ends the stream, passing its last line to `on_line` when it has no line break.
    fn finish(self, on_line: &mut dyn FnMut(&str)) {
        if !self.pending.is_empty() {
            Self::emit(&self.pending, on_line);
        }
    }

    fn emit(bytes: &[u8], on_line: &mut dyn FnMut(&str)) {
        on_line(String::from_utf8_lossy(bytes).trim_end_matches('\r'));
    }
}

/// Runs real processes. Their console window is hidden on Windows, and cancelling stops the
/// whole process tree.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemProcessRunner;

impl ProcessRunner for SystemProcessRunner {
    fn run_streaming(
        &self,
        spec: &CommandSpec,
        on_stdout: &mut dyn FnMut(&[u8]) -> ControlFlow<()>,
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
        let (Some(mut stdout), Some(mut stderr)) = (child.stdout.take(), child.stderr.take())
        else {
            terminate(&mut child);
            return Err(RunError::Io(io::Error::other(
                "the output pipes are missing",
            )));
        };

        let (chunks, received) = mpsc::sync_channel::<Vec<u8>>(CHUNKS_AHEAD);
        thread::spawn(move || {
            let mut buffer = vec![0; CHUNK_SIZE];
            loop {
                match stdout.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(read) => {
                        // Fails once the consumer has stopped listening.
                        if chunks.send(buffer[..read].to_vec()).is_err() {
                            break;
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
        });
        let stderr_reader = thread::spawn(move || {
            let mut bytes = Vec::new();
            // A read error only shortens the collected text.
            let _ = stderr.read_to_end(&mut bytes);
            String::from_utf8_lossy(&bytes).into_owned()
        });

        // The reader threads are not joined when cancelling or stopping: a grandchild process
        // that survived could keep the pipes open and block the join.
        loop {
            if cancellation.is_cancelled() {
                terminate(&mut child);
                return Err(RunError::Cancelled);
            }
            match received.recv_timeout(POLL_INTERVAL) {
                Ok(chunk) => {
                    if on_stdout(&chunk).is_break() {
                        terminate(&mut child);
                        return Ok(ProcessOutput {
                            exit: ProcessExit::Stopped,
                            stderr: String::new(),
                        });
                    }
                }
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
            exit: if status.success() {
                ProcessExit::Succeeded
            } else {
                ProcessExit::Failed
            },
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
/// ffmpeg itself is stopped this way when the consumer of its frames has seen enough.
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
        assert!(result.unwrap().succeeded());
        assert_eq!(lines, ["one", "two"]);
    }

    #[test]
    fn collects_stderr_and_reports_a_failure_status() {
        let (result, lines) = run(&shell("echo oops 1>&2& exit /B 3", "echo oops >&2; exit 3"));
        let output = result.unwrap();
        assert!(!output.succeeded());
        assert_eq!(output.exit, ProcessExit::Failed);
        assert!(output.stderr.contains("oops"), "{:?}", output.stderr);
        assert_eq!(lines, Vec::<String>::new());
    }

    #[test]
    fn succeeds_with_no_output_at_all() {
        let (result, lines) = run(&shell("exit /B 0", "exit 0"));
        let output = result.unwrap();
        assert!(output.succeeded());
        assert_eq!(output.stderr, "");
        assert_eq!(lines, Vec::<String>::new());
    }

    #[test]
    fn passes_extra_environment_variables() {
        let mut spec = shell("echo %BALLACONME_TEST%", "echo $BALLACONME_TEST");
        spec.env.push(("BALLACONME_TEST".into(), "hello".into()));
        let (result, lines) = run(&spec);
        assert!(result.unwrap().succeeded());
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

    /// Runs `spec` and collects its standard output as bytes, stopping after `stop_after`
    /// chunks.
    fn run_bytes(
        spec: &CommandSpec,
        stop_after: usize,
    ) -> (Result<ProcessOutput, RunError>, Vec<u8>, usize) {
        let mut bytes = Vec::new();
        let mut chunks = 0;
        let result = SystemProcessRunner.run_streaming(
            spec,
            &mut |chunk| {
                assert!(!chunk.is_empty(), "chunks are never empty");
                bytes.extend_from_slice(chunk);
                chunks += 1;
                if chunks == stop_after {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            },
            &Cancellation::new(),
        );
        (result, bytes, chunks)
    }

    #[test]
    fn streams_stdout_bytes_unchanged() {
        let (result, bytes, _) = run_bytes(&shell("echo one&echo two", "echo one; echo two"), 0);
        assert_eq!(result.unwrap().exit, ProcessExit::Succeeded);
        let expected: &[u8] = if cfg!(windows) {
            b"one\r\ntwo\r\n"
        } else {
            b"one\ntwo\n"
        };
        assert_eq!(bytes, expected);
    }

    #[test]
    fn streams_large_binary_output_completely() {
        // About 1 MB, many times the chunk size and the pipe buffer.
        let (result, bytes, chunks) = run_bytes(
            &shell(
                "for /L %i in (1,1,20000) do @echo 012345678901234567890123456789012345678901234567",
                "i=0; while [ $i -lt 20000 ]; do echo 0123456789012345678901234567890123456789012345678; i=$((i+1)); done",
            ),
            0,
        );
        assert_eq!(result.unwrap().exit, ProcessExit::Succeeded);
        assert_eq!(bytes.len(), 20_000 * 50);
        assert!(chunks > 1, "{chunks} chunks");
    }

    #[test]
    fn stops_the_process_when_the_consumer_breaks() {
        let spec = shell(
            "echo started&ping -n 30 127.0.0.1 >NUL",
            "echo started; sleep 30",
        );
        let started = Instant::now();
        let (result, bytes, chunks) = run_bytes(&spec, 1);
        let output = result.unwrap();
        assert_eq!(output.exit, ProcessExit::Stopped);
        assert!(!output.succeeded());
        assert_eq!(output.stderr, "");
        assert_eq!(chunks, 1);
        assert!(bytes.starts_with(b"started"));
        assert!(
            started.elapsed() < Duration::from_secs(15),
            "took {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn passes_no_chunk_when_there_is_no_output() {
        let (result, bytes, chunks) = run_bytes(&shell("exit /B 0", "exit 0"), 0);
        assert!(result.unwrap().succeeded());
        assert_eq!(bytes, Vec::<u8>::new());
        assert_eq!(chunks, 0);
    }

    /// Feeds `chunks` through a line splitter and collects the lines.
    fn split(chunks: &[&[u8]]) -> Vec<String> {
        let mut lines = Vec::new();
        let mut splitter = LineSplitter::default();
        for chunk in chunks {
            splitter.push(chunk, &mut |line| lines.push(line.to_owned()));
        }
        splitter.finish(&mut |line| lines.push(line.to_owned()));
        lines
    }

    #[test]
    fn splits_lines_inside_one_chunk() {
        assert_eq!(split(&[b"one\ntwo\n"]), ["one", "two"]);
    }

    #[test]
    fn joins_lines_cut_across_chunks() {
        assert_eq!(
            split(&[b"on", b"e\nt", b"w", b"o\r", b"\nthree\n"]),
            ["one", "two", "three"]
        );
    }

    #[test]
    fn passes_a_last_line_without_a_line_break() {
        assert_eq!(split(&[b"one\ntwo"]), ["one", "two"]);
    }

    #[test]
    fn keeps_empty_lines_and_drops_carriage_returns() {
        assert_eq!(split(&[b"\r\n\none\r\r\n"]), ["", "", "one"]);
    }

    #[test]
    fn passes_no_line_for_an_empty_stream() {
        assert_eq!(split(&[]), Vec::<String>::new());
        assert_eq!(split(&[b""]), Vec::<String>::new());
    }

    #[test]
    fn decodes_invalid_utf8_leniently() {
        assert_eq!(split(&[b"caf\xe9\n"]), ["caf\u{fffd}"]);
    }

    #[test]
    fn tells_whether_the_process_succeeded() {
        let output = |exit| ProcessOutput {
            exit,
            stderr: String::new(),
        };
        assert!(output(ProcessExit::Succeeded).succeeded());
        assert!(!output(ProcessExit::Failed).succeeded());
        assert!(!output(ProcessExit::Stopped).succeeded());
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
