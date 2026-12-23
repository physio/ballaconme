//! The live pose pipeline: camera capture and pose estimation on worker threads.
//!
//! A capture thread reads the camera as fast as it delivers frames, stamps each frame with its
//! capture instant and leaves it in a one-slot mailbox, replacing the frame still waiting there
//! (frame dropping). An estimation thread takes the newest frame, runs the pose estimator on it,
//! looks up the playback timestamp of its capture instant and sends the live poses out. With
//! player identification by bib colour, it also samples each person's torso colour from the
//! frame. Frames stay in memory and are dropped as soon as their poses and torso colours are
//! known: only those leave the estimation thread.

mod clock;
mod mailbox;

use core::fmt;
use core::time::Duration;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use body::{Confidence, Frame, PoseEstimator, PoseEstimatorError};
use session::{Camera, CameraError, LivePoses, MonotonicInstant, TorsoColour};

pub use clock::{SharedPlaybackClock, SystemMonotonicClock};
use mailbox::{Mailbox, Put, Taken};

/// How long [`LivePosePipeline::stop`] waits for a camera blocked on a frame before leaving
/// its thread behind. The thread still ends, and releases the camera, after its next frame.
const CAPTURE_STOP_GRACE: Duration = Duration::from_millis(500);

/// The settings of the live pose pipeline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LiveSettings {
    stall_timeout: Duration,
    /// The confidence threshold of the torso keypoints when torso colours are sampled.
    torso_colours: Option<Confidence>,
}

impl LiveSettings {
    /// The default stall timeout: a camera that sends no frame for 1 s is stalled.
    pub const DEFAULT_STALL_TIMEOUT: Duration = Duration::from_secs(1);

    /// Settings that report a camera stall after `stall_timeout` without a frame.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidStallTimeout`] when `stall_timeout` is zero.
    pub const fn new(stall_timeout: Duration) -> Result<Self, InvalidStallTimeout> {
        if stall_timeout.is_zero() {
            return Err(InvalidStallTimeout);
        }
        Ok(Self {
            stall_timeout,
            torso_colours: None,
        })
    }

    /// The same settings, also sampling each person's torso colour from the frame, from the
    /// torso keypoints reliable under `threshold`: for player identification by bib colour.
    #[must_use]
    pub const fn sampling_torso_colours(self, threshold: Confidence) -> Self {
        Self {
            torso_colours: Some(threshold),
            ..self
        }
    }

    /// The confidence threshold torso colours are sampled with, or `None` when they are not.
    #[must_use]
    pub const fn torso_colours(&self) -> Option<Confidence> {
        self.torso_colours
    }

    /// How long the camera may send no frame before it is stalled.
    #[must_use]
    pub const fn stall_timeout(&self) -> Duration {
        self.stall_timeout
    }
}

impl Default for LiveSettings {
    fn default() -> Self {
        Self {
            stall_timeout: Self::DEFAULT_STALL_TIMEOUT,
            torso_colours: None,
        }
    }
}

/// A stall timeout must be positive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidStallTimeout;

impl fmt::Display for InvalidStallTimeout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the stall timeout must be positive")
    }
}

impl std::error::Error for InvalidStallTimeout {}

/// Why the live pose pipeline stopped on its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveError {
    /// The camera failed or was disconnected.
    Camera(CameraError),
    /// The pose estimator failed.
    Estimator(PoseEstimatorError),
}

impl fmt::Display for LiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Camera(error) => error.fmt(f),
            Self::Estimator(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for LiveError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Camera(error) => Some(error),
            Self::Estimator(error) => Some(error),
        }
    }
}

/// What the live pose pipeline reports.
#[derive(Debug, Clone, PartialEq)]
pub enum LiveEvent {
    /// The poses found in the newest camera frame.
    Poses(LivePoses),
    /// The camera sent no frame for longer than the stall timeout. Reported once per stall:
    /// poses arriving again mean that the camera recovered.
    CameraStalled,
    /// The pipeline stopped because of a failure. No event follows.
    Stopped(LiveError),
}

/// How many camera frames the live pose pipeline has handled so far, and how long their poses
/// took.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LiveStats {
    captured: u64,
    estimated: u64,
    dropped: u64,
    latest_latency: Option<Duration>,
    worst_latency: Option<Duration>,
}

impl LiveStats {
    /// The frames received from the camera.
    #[must_use]
    pub const fn captured(&self) -> u64 {
        self.captured
    }

    /// The frames whose poses were estimated.
    #[must_use]
    pub const fn estimated(&self) -> u64 {
        self.estimated
    }

    /// The frames dropped because a newer one arrived while the pose estimator was busy.
    #[must_use]
    pub const fn dropped(&self) -> u64 {
        self.dropped
    }

    /// The capture-to-pose latency of the last frame estimated: from its capture instant to
    /// its poses. `None` before the first frame is estimated.
    #[must_use]
    pub const fn latest_latency(&self) -> Option<Duration> {
        self.latest_latency
    }

    /// The longest capture-to-pose latency of a frame estimated so far. `None` before the
    /// first frame is estimated.
    #[must_use]
    pub const fn worst_latency(&self) -> Option<Duration> {
        self.worst_latency
    }
}

#[derive(Debug, Default)]
struct Counters {
    captured: AtomicU64,
    estimated: AtomicU64,
    dropped: AtomicU64,
    /// Nanoseconds, meaningful once a frame is estimated.
    latest_latency: AtomicU64,
    /// Nanoseconds, meaningful once a frame is estimated.
    worst_latency: AtomicU64,
}

impl Counters {
    /// Counts a frame estimated `latency` after its capture.
    fn estimated_after(&self, latency: Duration) {
        let nanos = u64::try_from(latency.as_nanos()).unwrap_or(u64::MAX);
        self.latest_latency.store(nanos, Ordering::Relaxed);
        self.worst_latency.fetch_max(nanos, Ordering::Relaxed);
        // Publishes the latencies with the count, so a snapshot never shows an estimated
        // frame without them.
        self.estimated.fetch_add(1, Ordering::Release);
    }

    fn snapshot(&self) -> LiveStats {
        let estimated = self.estimated.load(Ordering::Acquire);
        let latency = |nanos: &AtomicU64| {
            (estimated > 0).then(|| Duration::from_nanos(nanos.load(Ordering::Relaxed)))
        };
        LiveStats {
            captured: self.captured.load(Ordering::Relaxed),
            estimated,
            dropped: self.dropped.load(Ordering::Relaxed),
            latest_latency: latency(&self.latest_latency),
            worst_latency: latency(&self.worst_latency),
        }
    }
}

/// A camera frame with its capture instant.
struct CapturedFrame {
    frame: Frame,
    captured_at: MonotonicInstant,
}

/// What both worker threads share.
struct Shared {
    mailbox: Mailbox<CapturedFrame>,
    counters: Counters,
    stopping: AtomicBool,
}

impl Shared {
    /// Asks both threads to end.
    fn stop(&self) {
        self.stopping.store(true, Ordering::SeqCst);
        self.mailbox.close(None);
    }

    fn is_stopping(&self) -> bool {
        self.stopping.load(Ordering::SeqCst)
    }
}

/// Runs camera capture and pose estimation on two worker threads, always estimating the newest
/// frame and dropping the frames the pose estimator has no time for.
///
/// Its [events](Self::events) are live poses, camera stalls, and the failure that stopped it,
/// if any. The poses carry the timestamp the shared playback clock gives their capture instant.
/// Dropping the pipeline stops it.
///
/// Camera frames show minors: they stay in memory, are never written, logged or sent, and are
/// dropped as soon as their poses, and torso colours when sampled, are known.
pub struct LivePosePipeline {
    shared: Arc<Shared>,
    events: Receiver<LiveEvent>,
    capture: Option<JoinHandle<()>>,
    estimation: Option<JoinHandle<()>>,
}

impl LivePosePipeline {
    /// Opens the camera with `open_camera` on the capture thread, then starts capturing and
    /// estimating poses with `estimator`.
    ///
    /// The camera is opened on the thread that reads it, because some camera APIs are bound to
    /// the thread that opened them. Frames are stamped with `clock`'s monotonic clock, and
    /// their timestamps come from its playback clock.
    ///
    /// # Errors
    ///
    /// Returns the error of `open_camera` when the camera cannot be opened, and
    /// [`CameraError::Failed`] when a worker thread cannot be started.
    pub fn start<C, O, E>(
        open_camera: O,
        estimator: E,
        clock: SharedPlaybackClock,
        settings: LiveSettings,
    ) -> Result<Self, CameraError>
    where
        C: Camera,
        O: FnOnce() -> Result<C, CameraError> + Send + 'static,
        E: PoseEstimator + Send + 'static,
    {
        let shared = Arc::new(Shared {
            mailbox: Mailbox::new(),
            counters: Counters::default(),
            stopping: AtomicBool::new(false),
        });
        let (opened_tx, opened_rx) = mpsc::sync_channel(1);
        let capture = {
            let shared = Arc::clone(&shared);
            let clock = clock.clone();
            spawn("camera capture", move || {
                let camera = match open_camera() {
                    Ok(camera) => {
                        let _ = opened_tx.send(Ok(()));
                        camera
                    }
                    Err(error) => {
                        let _ = opened_tx.send(Err(error));
                        return;
                    }
                };
                capture(camera, &shared, &clock);
            })?
        };
        match opened_rx.recv() {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                let _ = capture.join();
                return Err(error);
            }
            Err(_) => {
                let _ = capture.join();
                return Err(CameraError::Failed(
                    "the camera capture thread ended while opening the camera".into(),
                ));
            }
        }
        let (events_tx, events) = mpsc::channel();
        let estimation = {
            let shared = Arc::clone(&shared);
            spawn("pose estimation", move || {
                estimate(estimator, &shared, &clock, &events_tx, settings);
            })
        };
        let estimation = match estimation {
            Ok(handle) => handle,
            Err(error) => {
                shared.stop();
                join_within(capture, CAPTURE_STOP_GRACE);
                return Err(error);
            }
        };
        Ok(Self {
            shared,
            events,
            capture: Some(capture),
            estimation: Some(estimation),
        })
    }

    /// The events of the pipeline, in the order they happened. The channel ends once the
    /// pipeline has stopped.
    #[must_use]
    pub const fn events(&self) -> &Receiver<LiveEvent> {
        &self.events
    }

    /// How many frames were captured, estimated and dropped so far, and how long their poses
    /// took.
    #[must_use]
    pub fn stats(&self) -> LiveStats {
        self.shared.counters.snapshot()
    }

    /// Stops capturing and estimating, and releases the camera and the pose estimator.
    ///
    /// It waits for the pose estimator to finish the frame it is working on. A camera blocked
    /// on a frame is given a short grace period; if it is still blocked, its thread is left to
    /// end on its own, which it does after the camera's next frame or failure.
    pub fn stop(self) {
        drop(self);
    }
}

impl fmt::Debug for LivePosePipeline {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LivePosePipeline")
            .field("stats", &self.stats())
            .finish_non_exhaustive()
    }
}

impl Drop for LivePosePipeline {
    fn drop(&mut self) {
        self.shared.stop();
        if let Some(estimation) = self.estimation.take() {
            let _ = estimation.join();
        }
        if let Some(capture) = self.capture.take() {
            join_within(capture, CAPTURE_STOP_GRACE);
        }
    }
}

/// Starts a named worker thread.
fn spawn(name: &str, work: impl FnOnce() + Send + 'static) -> Result<JoinHandle<()>, CameraError> {
    thread::Builder::new()
        .name(name.into())
        .spawn(work)
        .map_err(|error| CameraError::Failed(format!("cannot start the {name} thread: {error}")))
}

/// Joins `handle` if its thread ends within `grace`, and otherwise leaves it running.
fn join_within(handle: JoinHandle<()>, grace: Duration) {
    let deadline = Instant::now() + grace;
    while !handle.is_finished() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }
    if handle.is_finished() {
        let _ = handle.join();
    }
}

/// The capture thread: reads frames until the camera fails or the pipeline stops, leaving the
/// newest one in the mailbox.
fn capture<C: Camera>(mut camera: C, shared: &Shared, clock: &SharedPlaybackClock) {
    while !shared.is_stopping() {
        match camera.next_frame() {
            Ok(frame) => {
                let captured_at = clock.now();
                shared.counters.captured.fetch_add(1, Ordering::Relaxed);
                match shared.mailbox.put(CapturedFrame { frame, captured_at }) {
                    Put::Delivered => {}
                    Put::Replaced => {
                        shared.counters.dropped.fetch_add(1, Ordering::Relaxed);
                    }
                    Put::Closed => return,
                }
            }
            // The camera gave up waiting for a frame but may recover: the estimation thread
            // reports the stall from its own timeout.
            Err(CameraError::Stalled) => {}
            Err(error) => {
                shared.mailbox.close(Some(error));
                return;
            }
        }
    }
}

/// The estimation thread: estimates the poses of the newest frame, again and again, and
/// reports them with their playback timestamp.
fn estimate<E: PoseEstimator>(
    mut estimator: E,
    shared: &Shared,
    clock: &SharedPlaybackClock,
    events: &Sender<LiveEvent>,
    settings: LiveSettings,
) {
    let mut stalled = false;
    loop {
        let event = match shared.mailbox.take(settings.stall_timeout()) {
            Taken::Item(CapturedFrame { frame, captured_at }) => {
                stalled = false;
                let estimated = estimator.estimate(&frame);
                match estimated {
                    Ok(poses) => {
                        let latency = clock
                            .now()
                            .checked_duration_since(captured_at)
                            .unwrap_or_default();
                        shared.counters.estimated_after(latency);
                        let timestamp = clock.timestamp_at(captured_at);
                        let mut live = LivePoses::new(captured_at, timestamp, poses);
                        if let Some(threshold) = settings.torso_colours() {
                            live = live.with_torso_colours(|pose| {
                                TorsoColour::sample(&frame, pose, threshold)
                            });
                        }
                        drop(frame);
                        LiveEvent::Poses(live)
                    }
                    Err(error) => {
                        shared.stop();
                        let _ = events.send(LiveEvent::Stopped(LiveError::Estimator(error)));
                        return;
                    }
                }
            }
            Taken::TimedOut if stalled => continue,
            Taken::TimedOut => {
                stalled = true;
                LiveEvent::CameraStalled
            }
            Taken::Closed(None) => return,
            Taken::Closed(Some(error)) => {
                shared.stop();
                let _ = events.send(LiveEvent::Stopped(LiveError::Camera(error)));
                return;
            }
        };
        if events.send(event).is_err() {
            shared.stop();
            return;
        }
    }
}

#[cfg(test)]
mod tests;
