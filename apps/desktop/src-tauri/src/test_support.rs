//! Helpers shared by the unit tests of this crate.

use core::time::Duration;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use session::{MonotonicClock, MonotonicInstant};

/// Distinguishes the temporary folders of the tests of this process.
static NEXT_FOLDER: AtomicU64 = AtomicU64::new(0);

/// An empty temporary folder, deleted with everything in it when dropped.
#[derive(Debug)]
pub struct TempFolder {
    path: PathBuf,
}

impl TempFolder {
    /// Creates a new, empty folder.
    pub fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "ballaconme-desktop-test-{}-{}",
            std::process::id(),
            NEXT_FOLDER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    /// Where the folder is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Every file in the folder and its subfolders, folders left out, in no given order.
    pub fn files(&self) -> Vec<PathBuf> {
        fn walk(folder: &Path, files: &mut Vec<PathBuf>) {
            let Ok(entries) = fs::read_dir(folder) else {
                return;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, files);
                } else {
                    files.push(path);
                }
            }
        }
        let mut files = Vec::new();
        walk(&self.path, &mut files);
        files
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// A monotonic clock moved by hand.
#[derive(Debug, Default)]
pub struct ManualClock(AtomicU64);

impl ManualClock {
    /// Moves the clock to `millis` milliseconds after its start.
    pub fn set_millis(&self, millis: u64) {
        self.0.store(millis, Ordering::SeqCst);
    }
}

impl MonotonicClock for ManualClock {
    fn now(&self) -> MonotonicInstant {
        MonotonicInstant::from_millis(self.0.load(Ordering::SeqCst))
    }
}

/// Waits until `condition` holds, for at most `timeout`, and tells whether it held.
pub fn eventually(timeout: Duration, mut condition: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if condition() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// One answer of a [`TestServer`]: the path it answers, the HTTP status and the body.
pub struct Route {
    pub path: String,
    pub status: u16,
    pub body: Vec<u8>,
}

/// A tiny HTTP server on the loopback interface, answering fixed routes (404 otherwise), for as
/// long as the test process runs.
pub struct TestServer {
    address: std::net::SocketAddr,
}

impl TestServer {
    /// Starts serving `routes` on a free port.
    pub fn start(routes: Vec<Route>) -> Self {
        Self::serve(
            std::net::TcpListener::bind("127.0.0.1:0").unwrap(),
            routes,
            None,
        )
    }

    /// Serves `routes` on `listener`; the route at `stall`, if any, sends its headers and a
    /// first byte, then never the rest.
    pub fn serve(
        listener: std::net::TcpListener,
        routes: Vec<Route>,
        stall: Option<&'static str>,
    ) -> Self {
        let address = listener.local_addr().unwrap();
        let routes = std::sync::Arc::new(routes);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let routes = std::sync::Arc::clone(&routes);
                std::thread::spawn(move || answer(stream, &routes, stall));
            }
        });
        Self { address }
    }

    /// The address of `path` on the server.
    pub fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.address)
    }
}

/// Answers one request on `stream` from `routes`.
fn answer(mut stream: std::net::TcpStream, routes: &[Route], stall: Option<&str>) {
    use std::io::{BufRead, BufReader, Write};

    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).is_err() {
        return;
    }
    // Skip the headers.
    let mut line = String::new();
    while reader.read_line(&mut line).is_ok_and(|read| read > 2) {
        line.clear();
    }
    let path = request_line.split_whitespace().nth(1).unwrap_or("/");
    let (status, body) = routes
        .iter()
        .find(|route| route.path == path)
        .map_or((404, &b"not found"[..]), |route| {
            (route.status, route.body.as_slice())
        });
    let head = format!(
        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    if stall == Some(path) {
        let _ = stream.write_all(&body[..1]);
        let _ = stream.flush();
        std::thread::sleep(Duration::from_secs(60));
        return;
    }
    let _ = stream.write_all(body);
}
