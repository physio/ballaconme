//! The server started in-process on `127.0.0.1` with a port the system picks, for the tests of
//! the app's HTTP adapter: `server` as a dev-dependency, and
//!
//! ```no_run
//! let folder = std::env::temp_dir().join("colleagues-server-test");
//! let server = server::LocalServer::start(&folder).unwrap();
//! let invitation = server.invite("MG – Liceo X").unwrap();
//! // Send requests to `server.base_url()` with `invitation.key.written()` as the bearer token.
//! ```
//!
//! It runs on its own thread with its own runtime, so a blocking client can call it. Dropping
//! it shuts it down and waits for it.

use core::fmt;
use std::io;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::thread::JoinHandle;

use tokio::sync::oneshot;

use crate::admin::{Admin, AdminError, Invitation, PublicHost};
use crate::app::{DataDir, StartError, Storage, serve};
use crate::http::{Api, ApiTimings};
use crate::ports::{KeyLabel, SystemClock};
use crate::service::DEFAULT_QUOTA_BYTES;

/// A colleagues' server running in this process.
pub struct LocalServer {
    address: SocketAddr,
    admin: Admin,
    shutdown: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<io::Result<()>>>,
}

impl fmt::Debug for LocalServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LocalServer")
            .field("address", &self.address)
            .finish_non_exhaustive()
    }
}

impl LocalServer {
    /// Starts a server keeping its data in `data_dir`, with the default quota.
    ///
    /// # Errors
    ///
    /// Returns a [`StartError`] when the folder, the index or the port cannot be used.
    pub fn start(data_dir: &Path) -> Result<Self, StartError> {
        Self::start_with_quota(data_dir, DEFAULT_QUOTA_BYTES)
    }

    /// Starts a server keeping its data in `data_dir`, with at most `quota_bytes` of analyses.
    ///
    /// # Errors
    ///
    /// Returns a [`StartError`] when the folder, the index or the port cannot be used.
    pub fn start_with_quota(data_dir: &Path, quota_bytes: u64) -> Result<Self, StartError> {
        let storage = Storage::open(&DataDir::new(data_dir))?;
        let service = storage.service(Arc::new(SystemClock), quota_bytes);
        service.recover().map_err(StartError::Recovery)?;
        let api = Api::new(Arc::new(service), ApiTimings::default());
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        let (stop, stopped) = oneshot::channel::<()>();
        let thread = std::thread::Builder::new()
            .name("colleagues-server".into())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()?;
                runtime.block_on(async move {
                    let listener = tokio::net::TcpListener::from_std(listener)?;
                    serve(listener, api, async {
                        let _ = stopped.await;
                    })
                    .await
                })
            })?;
        Ok(Self {
            address,
            admin: storage.admin(Arc::new(SystemClock), quota_bytes),
            shutdown: Some(stop),
            thread: Some(thread),
        })
    }

    /// The address it listens on.
    #[must_use]
    pub const fn address(&self) -> SocketAddr {
        self.address
    }

    /// Its base address, such as `http://127.0.0.1:50123`, without a final slash.
    #[must_use]
    pub fn base_url(&self) -> String {
        format!("http://{}", self.address)
    }

    /// Makes an access key labelled `label`. The invitation line names this server's address,
    /// with `https://` as every invitation does.
    ///
    /// # Errors
    ///
    /// Returns an [`AdminError`] when the label is not valid or the index fails.
    pub fn invite(&self, label: &str) -> Result<Invitation, AdminError> {
        let label = KeyLabel::new(label).map_err(AdminError::InvalidLabel)?;
        let host = PublicHost::new(&self.address.to_string()).map_err(AdminError::InvalidHost)?;
        self.admin.create_key(&label, &host)
    }

    /// The admin command over this server's data: to revoke keys, hide or delete analyses.
    #[must_use]
    pub const fn admin(&self) -> &Admin {
        &self.admin
    }
}

impl Drop for LocalServer {
    fn drop(&mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpStream;

    use super::*;
    use crate::test_support::analysis_gzip;

    /// Sends `head` and `body` over a fresh connection: the whole answer as text, the body
    /// lossily.
    fn exchange(server: &LocalServer, head: &str, body: &[u8]) -> String {
        let mut stream = TcpStream::connect(server.address()).unwrap();
        stream.write_all(head.as_bytes()).unwrap();
        stream.write_all(body).unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).unwrap();
        String::from_utf8_lossy(&answer).into_owned()
    }

    fn request(method: &str, path: &str, key: &str, extra: &str) -> String {
        format!(
            "{method} {path} HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {key}\r\n\
             Connection: close\r\n{extra}\r\n"
        )
    }

    #[test]
    fn serves_over_tcp_from_the_invitation_to_the_download() {
        let folder = tempfile::tempdir().unwrap();
        let server = LocalServer::start(folder.path()).unwrap();
        assert!(server.base_url().starts_with("http://127.0.0.1:"));
        let invitation = server.invite("MG – Liceo X").unwrap();
        assert!(
            invitation
                .line
                .starts_with(&format!("https://{}/#BCM", server.address()))
        );
        let key = invitation.key.written();

        let status = exchange(&server, &request("GET", "/v1/status", &key, ""), b"");
        assert!(status.starts_with("HTTP/1.1 200 OK"), "{status}");
        assert!(status.contains("\"label\":\"MG – Liceo X\""));

        let (analysis, gzip) = analysis_gzip();
        let path = format!("/v1/analyses/{analysis}");
        let missing = exchange(&server, &request("HEAD", &path, &key, ""), b"");
        assert!(missing.starts_with("HTTP/1.1 404"), "{missing}");

        let headers = format!(
            "Content-Type: application/vnd.ballaconme.analysis+json\r\n\
             Content-Encoding: gzip\r\nContent-Length: {}\r\nIf-None-Match: *\r\n",
            gzip.len()
        );
        let stored = exchange(&server, &request("PUT", &path, &key, &headers), &gzip);
        assert!(stored.starts_with("HTTP/1.1 201"), "{stored}");

        let head = exchange(&server, &request("HEAD", &path, &key, ""), b"");
        assert!(head.starts_with("HTTP/1.1 200"), "{head}");
        assert!(
            head.to_ascii_lowercase()
                .contains(&format!("content-length: {}", gzip.len())),
            "{head}"
        );
        let download = exchange(&server, &request("GET", &path, &key, ""), b"");
        assert!(download.starts_with("HTTP/1.1 200"), "{download}");

        server.admin().revoke_key(invitation.id, false).unwrap();
        let refused = exchange(&server, &request("GET", "/v1/status", &key, ""), b"");
        assert!(refused.starts_with("HTTP/1.1 401"), "{refused}");
    }

    #[test]
    fn refuses_connections_once_dropped_and_keeps_its_data_for_the_next_start() {
        let folder = tempfile::tempdir().unwrap();
        let (address, key) = {
            let server = LocalServer::start(folder.path()).unwrap();
            let key = server.invite("A").unwrap().key.written();
            (server.address(), key)
        };
        assert!(TcpStream::connect(address).is_err());
        let server = LocalServer::start(folder.path()).unwrap();
        let status = exchange(&server, &request("GET", "/v1/status", &key, ""), b"");
        assert!(status.starts_with("HTTP/1.1 200 OK"), "{status}");
    }

    #[test]
    fn cleans_up_partial_files_when_it_starts() {
        let folder = tempfile::tempdir().unwrap();
        let partial = folder.path().join("analyses").join("ab");
        std::fs::create_dir_all(&partial).unwrap();
        let temporary = partial.join(format!("{}.json.gz.1-0.tmp", "ab".repeat(32)));
        std::fs::write(&temporary, b"half").unwrap();
        let _server = LocalServer::start(folder.path()).unwrap();
        assert!(!temporary.exists());
    }

    #[test]
    fn refuses_an_invitation_without_a_label() {
        let folder = tempfile::tempdir().unwrap();
        let server = LocalServer::start(folder.path()).unwrap();
        assert!(matches!(
            server.invite("  "),
            Err(AdminError::InvalidLabel(_))
        ));
    }
}
