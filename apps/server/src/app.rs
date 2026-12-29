//! The composition root: the data folder, the adapters, and serving the API until shutdown.

use core::fmt;
use core::future::Future;
use core::time::Duration;
use std::io;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tokio::net::TcpListener;

use crate::admin::Admin;
use crate::file_store::FileAnalysisStore;
use crate::http::{Api, ApiTimings};
use crate::ports::Clock;
use crate::service::AnalysisService;
use crate::sqlite_index::SqliteIndex;

/// Why the server cannot start.
#[derive(Debug)]
pub enum StartError {
    /// The index cannot be opened.
    Index(crate::ports::IndexError),
    /// The data folder or the address cannot be used.
    Io(io::Error),
    /// The start-up recovery failed.
    Recovery(crate::service::ServiceError),
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Index(error) => error.fmt(f),
            Self::Io(error) => write!(f, "the data folder or the address failed: {error}"),
            Self::Recovery(error) => write!(f, "the start-up clean-up failed: {error}"),
        }
    }
}

impl std::error::Error for StartError {}

impl From<io::Error> for StartError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// The data folder: `index.sqlite3` and `analyses/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataDir(PathBuf);

impl DataDir {
    /// The data folder `path`.
    #[must_use]
    pub fn new(path: &Path) -> Self {
        Self(path.to_owned())
    }

    /// The index file.
    #[must_use]
    pub fn index(&self) -> PathBuf {
        self.0.join("index.sqlite3")
    }

    /// The folder of the analysis files.
    #[must_use]
    pub fn analyses(&self) -> PathBuf {
        self.0.join("analyses")
    }
}

/// The adapters over one data folder, for the server and the admin command.
#[derive(Clone)]
pub struct Storage {
    /// The index.
    pub index: Arc<SqliteIndex>,
    /// The analysis files.
    pub files: Arc<FileAnalysisStore>,
}

impl fmt::Debug for Storage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Storage").finish_non_exhaustive()
    }
}

impl Storage {
    /// Opens the data folder `data`, making it when missing.
    ///
    /// # Errors
    ///
    /// Returns a [`StartError`] when the folder or the index cannot be opened.
    pub fn open(data: &DataDir) -> Result<Self, StartError> {
        std::fs::create_dir_all(&data.0)?;
        Ok(Self {
            index: Arc::new(SqliteIndex::open(&data.index()).map_err(StartError::Index)?),
            files: Arc::new(FileAnalysisStore::open(&data.analyses())?),
        })
    }

    /// The use cases of the API over this storage.
    #[must_use]
    pub fn service(&self, clock: Arc<dyn Clock>, quota_bytes: u64) -> AnalysisService {
        AnalysisService::new(self.index.clone(), self.files.clone(), clock, quota_bytes)
    }

    /// The admin command over this storage.
    #[must_use]
    pub fn admin(&self, clock: Arc<dyn Clock>, quota_bytes: u64) -> Admin {
        Admin::new(self.index.clone(), self.files.clone(), clock, quota_bytes)
    }
}

/// Recovers `service`'s storage, logging only counts.
///
/// # Errors
///
/// Returns [`StartError::Recovery`] when the recovery fails.
pub fn recover(service: &AnalysisService) -> Result<(), StartError> {
    let recovery = service.recover().map_err(StartError::Recovery)?;
    tracing::info!(
        rows_without_file = recovery.rows_without_file,
        temporary_files = recovery.files.temporaries,
        unknown_files = recovery.files.orphans,
        "start-up clean-up done"
    );
    Ok(())
}

/// Serves `api` on `listener` until `shutdown` completes, then lets the requests in flight
/// finish. Every minute it forgets the addresses of failed authentications that no longer
/// count.
///
/// # Errors
///
/// Returns the I/O error of the listener.
pub async fn serve(
    listener: TcpListener,
    api: Api,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    let sweeper = {
        let api = api.clone();
        tokio::spawn(async move {
            let mut every_minute = tokio::time::interval(Duration::from_secs(60));
            loop {
                every_minute.tick().await;
                api.forget_old_addresses();
            }
        })
    };
    let served = axum::serve(
        listener,
        api.router()
            .into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown)
    .await;
    sweeper.abort();
    served
}

/// Completes on Ctrl+C, or on `SIGTERM` (what `docker stop` sends).
pub async fn shutdown_signal() {
    let interrupt = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => core::future::pending().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = core::future::pending::<()>();
    tokio::select! {
        () = interrupt => {},
        () = terminate => {},
    }
    tracing::info!("shutting down");
}

/// Builds the API of `service` with the default timings.
#[must_use]
pub fn api(service: AnalysisService) -> Api {
    Api::new(Arc::new(service), ApiTimings::default())
}
