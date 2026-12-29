//! The colleagues' server as the app uses it: the server access of this computer, the shared
//! analyses port over HTTPS, the cool-down after a failure, and the sharing queue sent in the
//! background.

use core::fmt;
use core::time::Duration;
use std::io;
use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Instant, SystemTime};

use choreography::{
    AnalysisKey, AnalysisProfile, Cancellation, CommunityPage, CommunityQuery, Shared,
    SharedAnalyses, SharedAnalysesError, SharedAnalysis,
};
use storage::{AnalysisDocumentError, decode_analysis, encode_analysis};

use crate::http::{ServerApi, StatusError, Timeouts};
use crate::invitation::ServerInvitation;
use crate::queue::SharingQueue;
use crate::server_access::{AccessFileError, AccessStore, ServerAccess};

/// How long the server is left alone after a failure, for this run: a gym behind a captive
/// portal pays the wait once (ADR 0033, section 3).
pub const COOL_DOWN: Duration = Duration::from_mins(10);

/// How often a download waiting for the server looks at its cancellation.
const CANCEL_POLL: Duration = Duration::from_millis(50);

/// The clocks the client needs: a monotonic one for the cool-down, the wall clock to date the
/// sharing queue's entries.
pub trait Clock: Send + Sync {
    /// A monotonic instant.
    fn instant(&self) -> Instant;
    /// The wall-clock time.
    fn wall(&self) -> SystemTime;
}

/// The system's clocks.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn instant(&self) -> Instant {
        Instant::now()
    }

    fn wall(&self) -> SystemTime {
        SystemTime::now()
    }
}

/// How the server fared lately, as the dialog says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerHealth {
    /// Nothing failed lately.
    Ready,
    /// The server failed in the last 10 minutes: it is left alone until then.
    Unreachable,
    /// The server refused the access key: a new invitation is needed.
    KeyRefused,
}

/// The colleagues' server of this computer, as the dialog shows it. Never the access key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connection {
    /// The server's host, with its port when it has one.
    pub host: String,
    /// The label of the access key.
    pub label: String,
    /// Whether analysis sharing is on.
    pub sharing: bool,
    /// How the server fared lately.
    pub health: ServerHealth,
}

/// Why connecting to a colleagues' server failed. Nothing changed then.
#[derive(Debug)]
pub enum ConnectError {
    /// The server could not be reached. Holds why.
    Unreachable(String),
    /// The server does not know the access key.
    KeyRefused,
    /// Something answered that is no colleagues' server of this version. Holds why.
    NotAServer(String),
    /// The access could not be kept on this computer.
    NotSaved(io::Error),
}

impl fmt::Display for ConnectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreachable(why) => write!(f, "the colleagues' server cannot be reached: {why}"),
            Self::KeyRefused => write!(f, "the colleagues' server does not know this access key"),
            Self::NotAServer(why) => write!(f, "this address is no colleagues' server: {why}"),
            Self::NotSaved(error) => write!(f, "the colleagues' server cannot be kept: {error}"),
        }
    }
}

impl std::error::Error for ConnectError {}

/// Why the sharing switch did not change.
#[derive(Debug)]
pub enum SwitchError {
    /// This computer has no colleagues' server.
    NotConnected,
    /// The switch could not be kept on this computer.
    NotSaved(io::Error),
}

impl fmt::Display for SwitchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotConnected => write!(f, "this computer has no colleagues' server"),
            Self::NotSaved(error) => write!(f, "the sharing switch cannot be kept: {error}"),
        }
    }
}

impl std::error::Error for SwitchError {}

/// Why an analysis was not queued.
#[derive(Debug)]
pub enum QueueError {
    /// The analysis cannot be written as a document within the limits.
    Document(AnalysisDocumentError),
    /// The queue cannot be written.
    Unwritable(io::Error),
}

impl fmt::Display for QueueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Document(error) => error.fmt(f),
            Self::Unwritable(error) => write!(f, "the sharing queue cannot be written: {error}"),
        }
    }
}

impl std::error::Error for QueueError {}

/// What sending the sharing queue did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct QueueReport {
    /// The analyses the server stored or already had: they left the queue.
    pub sent: usize,
    /// The analyses the server refused for good, or that could not be read: they left the queue.
    pub dropped: usize,
    /// The analyses left for a later try.
    pub left: usize,
}

/// What the client keeps about the server's health.
#[derive(Debug, Default)]
struct Health {
    /// When the server last failed, for the cool-down.
    failed_at: Option<Instant>,
    /// Whether the server's last answer refused the key.
    key_refused: bool,
}

struct Inner {
    store: AccessStore,
    queue: SharingQueue,
    api: ServerApi,
    clock: Arc<dyn Clock>,
    access: Mutex<Option<ServerAccess>>,
    health: Mutex<Health>,
    /// Held while the queue is sent: one sender at a time.
    sending: Mutex<()>,
}

/// The **colleagues' server** of this computer (ADR 0033): its server access, kept in the access
/// file, the shared analyses port over HTTPS and the sharing queue. A cheap handle: clones share
/// everything.
///
/// It never makes the game wait: every request has short timeouts, and after any failure the
/// server is left alone for [`COOL_DOWN`]. Uploads only happen in the background, from the queue.
#[derive(Clone)]
pub struct ColleaguesClient {
    inner: Arc<Inner>,
}

impl fmt::Debug for ColleaguesClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ColleaguesClient")
            .field("access_file", &self.inner.store.path())
            .field("queue", &self.inner.queue.folder())
            .finish_non_exhaustive()
    }
}

impl ColleaguesClient {
    /// The client keeping its files in `folder`, the app's local data folder: the access file
    /// `colleagues-server.json` and the queue in `sharing/queue`, with the decision's timeouts
    /// and the system's clocks. Returns the access file's failure too, if it could not be read:
    /// the client then has no server.
    #[must_use]
    pub fn open(folder: &Path) -> (Self, Option<AccessFileError>) {
        Self::with(folder, Timeouts::default(), Arc::new(SystemClock))
    }

    /// The same, with `timeouts` and `clock`.
    #[must_use]
    pub fn with(
        folder: &Path,
        timeouts: Timeouts,
        clock: Arc<dyn Clock>,
    ) -> (Self, Option<AccessFileError>) {
        let store = AccessStore::in_folder(folder);
        let (access, problem) = match store.load() {
            Ok(access) => (access, None),
            Err(problem) => (None, Some(problem)),
        };
        let client = Self {
            inner: Arc::new(Inner {
                store,
                queue: SharingQueue::new(folder.join("sharing").join("queue")),
                api: ServerApi::new(timeouts),
                clock,
                access: Mutex::new(access),
                health: Mutex::new(Health::default()),
                sending: Mutex::new(()),
            }),
        };
        (client, problem)
    }

    /// The sharing queue.
    #[must_use]
    pub fn queue(&self) -> &SharingQueue {
        &self.inner.queue
    }

    /// The colleagues' server of this computer, or `None` without one.
    #[must_use]
    pub fn connection(&self) -> Option<Connection> {
        let access = self.access()?;
        let health = {
            let health = lock(&self.inner.health);
            if health.key_refused {
                ServerHealth::KeyRefused
            } else if self.cooling(&health) {
                ServerHealth::Unreachable
            } else {
                ServerHealth::Ready
            }
        };
        Some(Connection {
            host: access.server().host().to_owned(),
            label: access.label().as_str().to_owned(),
            sharing: access.sharing(),
            health,
        })
    }

    /// Whether the server may be asked now: this computer has an access key, and the server did
    /// not fail in the last [`COOL_DOWN`].
    #[must_use]
    pub fn available(&self) -> bool {
        self.access().is_some() && !self.cooling(&lock(&self.inner.health))
    }

    /// Whether analysis sharing is on: this computer has an access key and the switch is on.
    #[must_use]
    pub fn shares(&self) -> bool {
        self.access().is_some_and(|access| access.sharing())
    }

    /// Connects to the server of `invitation`: asks `GET /v1/status`, which tells the key's
    /// label, then keeps the access, replacing any other. The sharing switch stays as it was,
    /// and is on for a first server. The cool-down does not apply: the teacher asked.
    ///
    /// # Errors
    ///
    /// Returns a [`ConnectError`] and changes nothing when the server cannot be reached, refuses
    /// the key, is no colleagues' server, or the access cannot be kept.
    pub fn connect(&self, invitation: ServerInvitation) -> Result<Connection, ConnectError> {
        let status = self
            .inner
            .api
            .status(invitation.server(), invitation.key())
            .map_err(|error| match error {
                StatusError::Unreachable(why) => ConnectError::Unreachable(why),
                StatusError::KeyRefused => ConnectError::KeyRefused,
                StatusError::NotAServer(why) => ConnectError::NotAServer(why),
            })?;
        let mut current = lock(&self.inner.access);
        let sharing = current.as_ref().is_none_or(ServerAccess::sharing);
        let access = ServerAccess::new(invitation, status.label).with_sharing(sharing);
        self.inner
            .store
            .save(&access)
            .map_err(ConnectError::NotSaved)?;
        *current = Some(access);
        drop(current);
        *lock(&self.inner.health) = Health::default();
        self.connection()
            .ok_or_else(|| ConnectError::NotAServer("the access vanished".into()))
    }

    /// Forgets the server: deletes the access file and empties the sharing queue.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the access file cannot be deleted; the server
    /// is forgotten for this run anyway.
    pub fn disconnect(&self) -> io::Result<()> {
        *lock(&self.inner.access) = None;
        *lock(&self.inner.health) = Health::default();
        let queue = self.inner.queue.clear();
        self.inner.store.delete()?;
        queue
    }

    /// Turns analysis sharing on or off. Turning it off empties the sharing queue: nothing
    /// queued leaves the computer afterwards.
    ///
    /// # Errors
    ///
    /// Returns [`SwitchError::NotConnected`] without a server, and [`SwitchError::NotSaved`] when
    /// the switch cannot be kept; nothing changes then.
    pub fn set_sharing(&self, sharing: bool) -> Result<Connection, SwitchError> {
        let mut current = lock(&self.inner.access);
        let access = current
            .clone()
            .ok_or(SwitchError::NotConnected)?
            .with_sharing(sharing);
        self.inner
            .store
            .save(&access)
            .map_err(SwitchError::NotSaved)?;
        *current = Some(access);
        drop(current);
        if !sharing {
            let _ = self.inner.queue.clear();
        }
        self.connection().ok_or(SwitchError::NotConnected)
    }

    /// Looks the analysis `key` up as [`SharedAnalyses::find`] does, telling `on_download` how
    /// many bytes came and the total when the server tells it. The download runs on its own
    /// thread, so that a cancellation stops waiting at once.
    ///
    /// # Errors
    ///
    /// As [`SharedAnalyses::find`]; a cancelled lookup is `Unreachable`, and puts no cool-down.
    pub fn find_reporting(
        &self,
        key: &AnalysisKey,
        cancellation: &Cancellation,
        on_download: &dyn Fn(u64, Option<u64>),
    ) -> Result<Option<SharedAnalysis>, SharedAnalysesError> {
        let access = self.usable_access()?;
        if cancellation.is_cancelled() {
            return Err(cancelled());
        }
        let downloaded = self.download(&access, *key, cancellation, on_download);
        if cancellation.is_cancelled() {
            return Err(cancelled());
        }
        let found = downloaded.and_then(|bytes| {
            bytes
                .map(|gzip| {
                    let analysis = decode_analysis(&gzip)
                        .map_err(|error| SharedAnalysesError::Invalid(error.to_string()))?;
                    if analysis.key() == *key {
                        Ok(analysis)
                    } else {
                        Err(SharedAnalysesError::Invalid(
                            "the server sent the analysis of another key".into(),
                        ))
                    }
                })
                .transpose()
        });
        self.record(found.as_ref().err());
        found
    }

    /// One page of the community library, as [`SharedAnalyses::browse`] gives it, asking the
    /// server even during the cool-down: the teacher asked again ("Riprova"). A success ends the
    /// cool-down, a failure starts it again.
    ///
    /// # Errors
    ///
    /// As [`SharedAnalyses::browse`]; `Unreachable` without a server.
    pub fn browse_now(
        &self,
        profile: &AnalysisProfile,
        query: &CommunityQuery,
    ) -> Result<CommunityPage, SharedAnalysesError> {
        let access = self.access().ok_or_else(|| {
            SharedAnalysesError::Unreachable("this computer has no colleagues' server".into())
        })?;
        let page = self
            .inner
            .api
            .list(access.server(), access.key(), profile, query);
        self.record(page.as_ref().err());
        page
    }

    /// Queues `analysis` for the server, when sharing is on: written as a compressed document
    /// into the sharing queue. Returns whether it was queued.
    ///
    /// # Errors
    ///
    /// Returns a [`QueueError`] when the document is beyond the limits or the queue cannot be
    /// written.
    pub fn queue_analysis(&self, analysis: &SharedAnalysis) -> Result<bool, QueueError> {
        if !self.shares() {
            return Ok(false);
        }
        let gzip = encode_analysis(analysis).map_err(QueueError::Document)?;
        self.inner
            .queue
            .push(analysis.key(), &gzip, self.inner.clock.wall())
            .map_err(QueueError::Unwritable)?;
        Ok(true)
    }

    /// Sends the sharing queue, the oldest first, when sharing is on and the server may be asked:
    /// an analysis leaves the queue once the server stores it or already has it, or refuses it
    /// for good; the first failure of the server (no answer, `429`, `5xx`, the key refused)
    /// stops, the rest staying for a later try. Waits for another sending to end first.
    pub fn send_queue(&self) -> QueueReport {
        let _sending = lock(&self.inner.sending);
        let mut report = QueueReport::default();
        let entries = self.inner.queue.entries(self.inner.clock.wall());
        let mut pending = entries.iter();
        for entry in pending.by_ref() {
            let Some(access) = self.access().filter(ServerAccess::sharing) else {
                report.left += 1;
                break;
            };
            if self.cooling(&lock(&self.inner.health)) {
                report.left += 1;
                break;
            }
            let Ok(gzip) = entry.read() else {
                self.inner.queue.remove(entry.key());
                report.dropped += 1;
                continue;
            };
            match self
                .inner
                .api
                .upload(access.server(), access.key(), entry.key(), &gzip)
            {
                Ok(Shared::Stored | Shared::AlreadyThere) => {
                    self.record(None);
                    self.inner.queue.remove(entry.key());
                    report.sent += 1;
                }
                Err(SharedAnalysesError::Refused(_)) => {
                    // The server answered: it is well, the analysis will never do.
                    self.record(None);
                    self.inner.queue.remove(entry.key());
                    report.dropped += 1;
                }
                Err(failure) => {
                    self.record(Some(&failure));
                    report.left += 1;
                    break;
                }
            }
        }
        report.left += pending.count();
        report
    }

    /// Queues `analysis` and sends the queue, on a thread of their own: never during a
    /// preparation or a round's work. Failures are left for the next try.
    pub fn offer_in_background(&self, analysis: SharedAnalysis) {
        let client = self.clone();
        spawn("colleagues-share", move || {
            if let Err(problem) = client.queue_analysis(&analysis) {
                eprintln!("an analysis could not be queued for the colleagues' server: {problem}");
            }
            client.send_queue();
        });
    }

    /// Sends the sharing queue on a thread of its own, if sharing is on.
    pub fn send_queue_in_background(&self) {
        if !self.shares() {
            return;
        }
        let client = self.clone();
        spawn("colleagues-queue", move || {
            client.send_queue();
        });
    }

    fn access(&self) -> Option<ServerAccess> {
        lock(&self.inner.access).clone()
    }

    /// Whether the server failed less than [`COOL_DOWN`] ago.
    fn cooling(&self, health: &Health) -> bool {
        let now = self.inner.clock.instant();
        health
            .failed_at
            .is_some_and(|failed| now.saturating_duration_since(failed) < COOL_DOWN)
    }

    /// The access, when the server may be asked now.
    fn usable_access(&self) -> Result<ServerAccess, SharedAnalysesError> {
        let access = self.access().ok_or_else(|| {
            SharedAnalysesError::Unreachable("this computer has no colleagues' server".into())
        })?;
        if self.cooling(&lock(&self.inner.health)) {
            return Err(SharedAnalysesError::Unreachable(
                "the server failed a moment ago: it is left alone for a while".into(),
            ));
        }
        Ok(access)
    }

    /// Remembers how the server fared: well (`None`), or the failure that puts it in the
    /// cool-down. A refusal of the analysis alone is the server being well.
    fn record(&self, failure: Option<&SharedAnalysesError>) {
        let mut health = lock(&self.inner.health);
        match failure {
            None | Some(SharedAnalysesError::Refused(_)) => *health = Health::default(),
            Some(failure) => {
                health.failed_at = Some(self.inner.clock.instant());
                health.key_refused = matches!(failure, SharedAnalysesError::KeyRefused);
            }
        }
    }

    /// Downloads the analysis `key` on a thread of its own, relaying its progress to
    /// `on_download` on this one, and gives up waiting as soon as `cancellation` is cancelled.
    fn download(
        &self,
        access: &ServerAccess,
        key: AnalysisKey,
        cancellation: &Cancellation,
        on_download: &dyn Fn(u64, Option<u64>),
    ) -> Result<Option<Vec<u8>>, SharedAnalysesError> {
        enum Message {
            Progress(u64, Option<u64>),
            Done(Result<Option<Vec<u8>>, SharedAnalysesError>),
        }
        let (sender, receiver) = mpsc::channel();
        let api = self.inner.api.clone();
        let server = access.server().clone();
        let access_key = access.key().clone();
        let stop = cancellation.clone();
        let started = thread::Builder::new()
            .name("colleagues-download".into())
            .spawn(move || {
                let progress = sender.clone();
                let fetched = api.fetch(
                    &server,
                    &access_key,
                    key,
                    &mut |bytes, total| {
                        let _ = progress.send(Message::Progress(bytes, total));
                    },
                    &|| stop.is_cancelled(),
                );
                let _ = sender.send(Message::Done(fetched));
            });
        if let Err(error) = started {
            return Err(SharedAnalysesError::Unreachable(format!(
                "the download could not start: {error}"
            )));
        }
        loop {
            match receiver.recv_timeout(CANCEL_POLL) {
                Ok(Message::Progress(bytes, total)) => on_download(bytes, total),
                Ok(Message::Done(fetched)) => return fetched,
                Err(RecvTimeoutError::Timeout) if cancellation.is_cancelled() => {
                    return Err(cancelled());
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(SharedAnalysesError::Unreachable(
                        "the download stopped unexpectedly".into(),
                    ));
                }
            }
        }
    }
}

impl SharedAnalyses for ColleaguesClient {
    fn find(
        &self,
        key: &AnalysisKey,
        cancellation: &Cancellation,
    ) -> Result<Option<SharedAnalysis>, SharedAnalysesError> {
        self.find_reporting(key, cancellation, &|_, _| {})
    }

    fn share(&self, analysis: &SharedAnalysis) -> Result<Shared, SharedAnalysesError> {
        let access = self.usable_access()?;
        let gzip = encode_analysis(analysis)
            .map_err(|error| SharedAnalysesError::Refused(error.code().to_owned()))?;
        let shared = self
            .inner
            .api
            .upload(access.server(), access.key(), analysis.key(), &gzip);
        self.record(shared.as_ref().err());
        shared
    }

    fn browse(
        &self,
        profile: &AnalysisProfile,
        query: &CommunityQuery,
    ) -> Result<CommunityPage, SharedAnalysesError> {
        let access = self.usable_access()?;
        let page = self
            .inner
            .api
            .list(access.server(), access.key(), profile, query);
        self.record(page.as_ref().err());
        page
    }
}

/// The failure of a lookup the teacher cancelled.
fn cancelled() -> SharedAnalysesError {
    SharedAnalysesError::Unreachable("the lookup was cancelled".into())
}

/// Runs `work` on a thread named `name`, or here when no thread can start.
fn spawn(name: &str, work: impl FnOnce() + Send + 'static) {
    let work = Arc::new(Mutex::new(Some(work)));
    let run = {
        let work = Arc::clone(&work);
        move || {
            if let Some(work) = lock(&work).take() {
                work();
            }
        }
    };
    if thread::Builder::new().name(name.into()).spawn(run).is_err()
        && let Some(work) = lock(&work).take()
    {
        work();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
