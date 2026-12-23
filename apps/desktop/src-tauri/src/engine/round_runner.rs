//! The worker thread that runs a round: it times the countdown and feeds the live pose
//! pipeline's events to the round session, until the round is over or stopped.

use core::time::Duration;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

use media::{LivePosePipeline, SharedPlaybackClock};

use super::round_session::RoundSession;
use crate::ipc::IpcError;

/// A round session shared by the round runner and the commands.
pub type SharedSession = Arc<Mutex<RoundSession>>;

/// Locks `session`, even when a thread panicked while holding it: the session then still
/// stops cleanly.
pub fn lock(session: &SharedSession) -> MutexGuard<'_, RoundSession> {
    session.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs a round on its own thread. Dropping it stops the thread and releases the camera.
#[derive(Debug)]
pub struct RoundRunner {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl RoundRunner {
    /// Starts the thread that runs `session`: it times the countdown from now on `clock`, and
    /// feeds the events of `pipeline` and the passing time to the session, waking at least
    /// once per `tick`. It
    /// ends once the round is over or the runner is stopped, and then stops the pipeline,
    /// which releases the camera.
    ///
    /// # Errors
    ///
    /// Returns `internal` when the thread cannot be started; the pipeline is stopped then.
    pub fn start(
        session: SharedSession,
        pipeline: LivePosePipeline,
        clock: SharedPlaybackClock,
        tick: Duration,
    ) -> Result<Self, IpcError> {
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = Arc::clone(&stop);
        let thread = thread::Builder::new()
            .name("round".into())
            .spawn(move || run(&session, pipeline, &clock, tick, &stopping))
            .map_err(|error| IpcError::internal(format!("cannot start the round: {error}")))?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }

    /// Stops the thread and waits for it, and so for the camera to be released.
    pub fn stop(self) {
        drop(self);
    }
}

impl Drop for RoundRunner {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
}

/// The round thread.
fn run(
    session: &SharedSession,
    pipeline: LivePosePipeline,
    clock: &SharedPlaybackClock,
    tick: Duration,
    stop: &AtomicBool,
) {
    let countdown_start = clock.now();
    let mut pipeline = Some(pipeline);
    while !stop.load(Ordering::SeqCst) {
        {
            let mut session = lock(session);
            if session.is_over() {
                break;
            }
            let elapsed = clock
                .now()
                .checked_duration_since(countdown_start)
                .unwrap_or_default();
            session.advance_countdown(elapsed);
            session.tick();
        }
        let Some(live) = &pipeline else {
            // The pipeline stopped after a failure: only the countdown and a stop are left.
            thread::park_timeout(tick);
            continue;
        };
        match live.events().recv_timeout(tick) {
            Ok(event) => lock(session).live_event(event),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => pipeline = None,
        }
    }
    // Stops capturing and estimating, and releases the camera.
    drop(pipeline);
}
