//! Tests of the live pose pipeline with a scripted camera and a fake pose estimator.
//!
//! Frames are 1×1 images whose pixel encodes a sequence number, so that the tests can tell
//! which frames were estimated. No real image is involved.

use std::sync::mpsc::{SyncSender, TryRecvError};
use std::sync::{Mutex, PoisonError};

use body::{Confidence, Keypoint, Landmark, Pose, Position};
use choreography::Timestamp;

use super::clock::tests::ManualClock;
use super::*;

/// Long enough for any event to arrive on a busy CI machine.
const PATIENCE: Duration = Duration::from_secs(10);

/// A 1×1 frame whose pixel encodes `sequence`.
fn frame(sequence: u32) -> Frame {
    let [low, middle, high, _] = sequence.to_le_bytes();
    Frame::new(1, 1, vec![low, middle, high]).unwrap()
}

/// The sequence number of a frame made by [`frame`].
fn sequence(frame: &Frame) -> u32 {
    let [low, middle, high] = frame.pixel(0, 0).unwrap();
    u32::from_le_bytes([low, middle, high, 0])
}

fn pose() -> Pose {
    let keypoint = Keypoint::new(Position::new(0.5, 0.5).unwrap(), Confidence::FULL);
    Pose::from_fn(|_| keypoint)
}

/// A camera that delivers what the test sends it, and is disconnected when the test drops
/// the sender.
struct ScriptedCamera {
    script: Receiver<Result<Frame, CameraError>>,
}

impl Camera for ScriptedCamera {
    fn next_frame(&mut self) -> Result<Frame, CameraError> {
        self.script.recv().unwrap_or(Err(CameraError::Disconnected))
    }
}

/// A pose estimator that sees one person in every frame and records the frames it saw.
#[derive(Default)]
struct FakeEstimator {
    seen: Arc<Mutex<Vec<u32>>>,
    /// How long each estimation takes.
    delay: Duration,
    /// Each estimation waits for a message here first, when set.
    gate: Option<Receiver<()>>,
    /// The frame on which the estimator fails, if any.
    fail_on: Option<u32>,
    /// The poses it finds instead of [`pose`], when set.
    poses: Option<Vec<Pose>>,
}

impl PoseEstimator for FakeEstimator {
    fn estimate(&mut self, frame: &Frame) -> Result<Vec<Pose>, PoseEstimatorError> {
        if let Some(gate) = &self.gate {
            gate.recv().unwrap();
        }
        thread::sleep(self.delay);
        let sequence = sequence(frame);
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(sequence);
        if self.fail_on == Some(sequence) {
            return Err(PoseEstimatorError::Failed("broken model".into()));
        }
        Ok(self.poses.clone().unwrap_or_else(|| vec![pose()]))
    }
}

/// A test bench: a pipeline on a scripted camera and a manual clock.
struct Bench {
    camera: Option<SyncSender<Result<Frame, CameraError>>>,
    clock: Arc<ManualClock>,
    playback: SharedPlaybackClock,
    seen: Arc<Mutex<Vec<u32>>>,
    pipeline: LivePosePipeline,
}

impl Bench {
    fn start(estimator: FakeEstimator, settings: LiveSettings) -> Self {
        let (camera, script) = mpsc::sync_channel(1_000);
        let clock = Arc::new(ManualClock::default());
        let playback = SharedPlaybackClock::new(Arc::clone(&clock) as _);
        let seen = Arc::clone(&estimator.seen);
        let pipeline = LivePosePipeline::start(
            move || Ok(ScriptedCamera { script }),
            estimator,
            playback.clone(),
            settings,
        )
        .unwrap();
        Self {
            camera: Some(camera),
            clock,
            playback,
            seen,
            pipeline,
        }
    }

    fn with_estimator(estimator: FakeEstimator) -> Self {
        Self::start(estimator, LiveSettings::default())
    }

    /// The camera delivers `frame`.
    fn send(&self, frame: Frame) {
        self.camera.as_ref().unwrap().send(Ok(frame)).unwrap();
    }

    /// The camera delivers `frame`, and the test waits until it is stamped with its capture
    /// instant, so that the clock can be moved on.
    fn capture(&self, frame: Frame) {
        let captured = self.pipeline.stats().captured();
        self.send(frame);
        let deadline = Instant::now() + PATIENCE;
        while self.pipeline.stats().captured() == captured {
            assert!(Instant::now() < deadline, "the frame was never captured");
            thread::sleep(Duration::from_millis(1));
        }
    }

    /// The camera fails with `error`.
    fn fail(&self, error: CameraError) {
        self.camera.as_ref().unwrap().send(Err(error)).unwrap();
    }

    /// The camera is unplugged.
    fn unplug(&mut self) {
        self.camera = None;
    }

    fn next_event(&self) -> LiveEvent {
        self.pipeline
            .events()
            .recv_timeout(PATIENCE)
            .expect("an event in time")
    }

    fn next_poses(&self) -> LivePoses {
        match self.next_event() {
            LiveEvent::Poses(poses) => poses,
            other => panic!("expected poses, got {other:?}"),
        }
    }

    /// Every event until the pipeline stops on its own.
    fn events_until_stopped(&self) -> Vec<LiveEvent> {
        let mut events = Vec::new();
        while let Ok(event) = self.pipeline.events().recv_timeout(PATIENCE) {
            events.push(event);
        }
        events
    }

    fn seen(&self) -> Vec<u32> {
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

#[test]
fn estimates_every_frame_of_a_steady_stream() {
    let bench = Bench::with_estimator(FakeEstimator::default());
    for sequence in 0..5 {
        bench.send(frame(sequence));
        assert_eq!(bench.next_poses().poses(), [pose()]);
    }
    assert_eq!(bench.seen(), [0, 1, 2, 3, 4]);
    let stats = bench.pipeline.stats();
    assert_eq!(
        (stats.captured(), stats.estimated(), stats.dropped()),
        (5, 5, 0)
    );
}

#[test]
fn drops_waiting_frames_and_always_estimates_the_newest_under_a_slow_estimator() {
    let mut bench = Bench::with_estimator(FakeEstimator {
        delay: Duration::from_millis(10),
        ..FakeEstimator::default()
    });
    for sequence in 0..50 {
        bench.send(frame(sequence));
    }
    bench.unplug();
    let events = bench.events_until_stopped();

    assert_eq!(
        events.last(),
        Some(&LiveEvent::Stopped(LiveError::Camera(
            CameraError::Disconnected
        )))
    );
    let seen = bench.seen();
    assert!(seen.len() < 50, "nothing was dropped: {seen:?}");
    assert!(seen.is_sorted_by(|a, b| a < b), "out of order: {seen:?}");
    assert_eq!(seen.last(), Some(&49), "the newest frame was not estimated");
    let stats = bench.pipeline.stats();
    assert_eq!(stats.captured(), 50);
    assert_eq!(stats.estimated(), seen.len() as u64);
    assert_eq!(stats.estimated() + stats.dropped(), stats.captured());
}

#[test]
fn measures_the_capture_to_pose_latency_of_each_frame() {
    let (open_gate, gate) = mpsc::channel();
    let bench = Bench::with_estimator(FakeEstimator {
        gate: Some(gate),
        ..FakeEstimator::default()
    });
    assert_eq!(bench.pipeline.stats().latest_latency(), None);
    assert_eq!(bench.pipeline.stats().worst_latency(), None);

    // The first frame takes 30 ms from its capture to its poses, the second 10 ms.
    for (sequence, captured_at, estimated_at) in [(0, 1_000, 1_030), (1, 1_100, 1_110)] {
        bench.clock.set_millis(captured_at);
        bench.capture(frame(sequence));
        bench.clock.set_millis(estimated_at);
        open_gate.send(()).unwrap();
        bench.next_poses();
    }
    let stats = bench.pipeline.stats();
    assert_eq!(stats.latest_latency(), Some(Duration::from_millis(10)));
    assert_eq!(stats.worst_latency(), Some(Duration::from_millis(30)));
}

#[test]
fn measures_no_latency_when_the_clock_seems_to_go_back() {
    let (open_gate, gate) = mpsc::channel();
    let bench = Bench::with_estimator(FakeEstimator {
        gate: Some(gate),
        ..FakeEstimator::default()
    });
    bench.clock.set_millis(2_000);
    bench.capture(frame(0));
    bench.clock.set_millis(1_000);
    open_gate.send(()).unwrap();
    bench.next_poses();
    assert_eq!(
        bench.pipeline.stats().latest_latency(),
        Some(Duration::ZERO)
    );
}

#[test]
fn reports_a_stalled_camera_once_and_recovers() {
    let settings = LiveSettings::new(Duration::from_millis(50)).unwrap();
    let bench = Bench::start(FakeEstimator::default(), settings);
    bench.send(frame(0));
    bench.next_poses();

    assert_eq!(bench.next_event(), LiveEvent::CameraStalled);
    thread::sleep(Duration::from_millis(200));
    assert_eq!(
        bench.pipeline.events().try_recv(),
        Err(TryRecvError::Empty),
        "a stall is reported once"
    );

    bench.send(frame(1));
    bench.next_poses();
    assert_eq!(bench.next_event(), LiveEvent::CameraStalled);
    assert_eq!(bench.seen(), [0, 1]);
}

#[test]
fn reports_a_camera_that_never_sends_a_frame_as_stalled() {
    let settings = LiveSettings::new(Duration::from_millis(30)).unwrap();
    let bench = Bench::start(FakeEstimator::default(), settings);
    assert_eq!(bench.next_event(), LiveEvent::CameraStalled);
    assert_eq!(bench.pipeline.stats(), LiveStats::default());
}

#[test]
fn keeps_running_when_the_camera_itself_reports_a_stall() {
    let bench = Bench::with_estimator(FakeEstimator::default());
    bench.fail(CameraError::Stalled);
    bench.send(frame(0));
    assert_eq!(bench.next_poses().poses().len(), 1);
}

#[test]
fn stops_when_the_device_is_disconnected_after_estimating_the_last_frame() {
    let bench = Bench::with_estimator(FakeEstimator::default());
    bench.send(frame(0));
    bench.fail(CameraError::Disconnected);
    let events = bench.events_until_stopped();
    assert_eq!(events.len(), 2, "{events:?}");
    assert!(matches!(events[0], LiveEvent::Poses(_)));
    assert_eq!(
        events[1],
        LiveEvent::Stopped(LiveError::Camera(CameraError::Disconnected))
    );
    assert_eq!(bench.seen(), [0]);
}

#[test]
fn stops_with_any_other_camera_failure() {
    let bench = Bench::with_estimator(FakeEstimator::default());
    bench.fail(CameraError::Failed("driver crashed".into()));
    assert_eq!(
        bench.events_until_stopped(),
        [LiveEvent::Stopped(LiveError::Camera(CameraError::Failed(
            "driver crashed".into()
        )))]
    );
}

#[test]
fn stops_and_releases_the_camera_when_the_estimator_fails() {
    let bench = Bench::with_estimator(FakeEstimator {
        fail_on: Some(1),
        ..FakeEstimator::default()
    });
    bench.send(frame(0));
    bench.next_poses();
    bench.send(frame(1));
    assert_eq!(
        bench.events_until_stopped(),
        [LiveEvent::Stopped(LiveError::Estimator(
            PoseEstimatorError::Failed("broken model".into())
        ))]
    );
    // The capture thread ends after the camera's next frame, and drops the camera.
    let camera = bench.camera.as_ref().unwrap();
    let deadline = Instant::now() + PATIENCE;
    while camera.send(Ok(frame(2))).is_ok() {
        assert!(Instant::now() < deadline, "the camera was never released");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn fails_to_start_when_there_is_no_camera() {
    let started = LivePosePipeline::start(
        || Err::<ScriptedCamera, _>(CameraError::NotFound),
        FakeEstimator::default(),
        SharedPlaybackClock::system(),
        LiveSettings::default(),
    );
    assert_eq!(started.unwrap_err(), CameraError::NotFound);
}

#[test]
fn fails_to_start_when_opening_the_camera_panics() {
    let started = LivePosePipeline::start(
        || -> Result<ScriptedCamera, CameraError> { panic!("driver bug") },
        FakeEstimator::default(),
        SharedPlaybackClock::system(),
        LiveSettings::default(),
    );
    assert!(matches!(started.unwrap_err(), CameraError::Failed(_)));
}

#[test]
fn stamps_poses_with_the_playback_timestamp_of_their_capture_instant() {
    let bench = Bench::with_estimator(FakeEstimator::default());
    bench.clock.set_millis(1_000);
    bench.playback.play(Timestamp::from_millis(5_000));

    bench.clock.set_millis(1_040);
    bench.send(frame(0));
    let poses = bench.next_poses();
    assert_eq!(poses.captured_at(), MonotonicInstant::from_millis(1_040));
    assert_eq!(poses.timestamp(), Some(Timestamp::from_millis(5_040)));

    bench.clock.set_millis(2_000);
    bench.playback.resync(Timestamp::from_millis(5_980));
    bench.clock.set_millis(2_100);
    bench.send(frame(1));
    assert_eq!(
        bench.next_poses().timestamp(),
        Some(Timestamp::from_millis(6_080))
    );
}

#[test]
fn gives_no_timestamp_before_playback_or_while_paused() {
    let bench = Bench::with_estimator(FakeEstimator::default());
    bench.clock.set_millis(500);
    bench.send(frame(0));
    let poses = bench.next_poses();
    assert_eq!(poses.timestamp(), None);
    assert_eq!(poses.poses().len(), 1, "poses are still drawn");

    bench.playback.play(Timestamp::ZERO);
    bench.clock.set_millis(1_500);
    bench.playback.pause(Timestamp::from_millis(1_000));
    bench.clock.set_millis(1_600);
    bench.send(frame(1));
    assert_eq!(bench.next_poses().timestamp(), None);
}

#[test]
fn drops_the_timestamp_of_a_frame_captured_before_a_seek() {
    let (open_gate, gate) = mpsc::channel();
    let bench = Bench::with_estimator(FakeEstimator {
        gate: Some(gate),
        ..FakeEstimator::default()
    });
    bench.clock.set_millis(1_000);
    bench.playback.play(Timestamp::ZERO);

    // Frame 0 is captured at 0.04 s of the video, then the teacher seeks while it is estimated.
    bench.clock.set_millis(1_040);
    bench.capture(frame(0));
    bench.clock.set_millis(1_100);
    bench.playback.seek(Timestamp::from_millis(30_000));
    open_gate.send(()).unwrap();
    let poses = bench.next_poses();
    assert_eq!(poses.captured_at(), MonotonicInstant::from_millis(1_040));
    assert_eq!(poses.timestamp(), None);

    bench.clock.set_millis(1_200);
    bench.send(frame(1));
    open_gate.send(()).unwrap();
    assert_eq!(
        bench.next_poses().timestamp(),
        Some(Timestamp::from_millis(30_100))
    );
}

#[test]
fn stops_promptly_even_when_the_camera_is_blocked() {
    let bench = Bench::with_estimator(FakeEstimator::default());
    bench.send(frame(0));
    bench.next_poses();
    // The camera stays plugged in but sends nothing: its thread is blocked on a frame.
    let Bench {
        camera, pipeline, ..
    } = bench;
    let started = Instant::now();
    pipeline.stop();
    assert!(started.elapsed() < Duration::from_secs(5));
    drop(camera);
}

#[test]
fn stops_while_frames_keep_coming() {
    let bench = Bench::with_estimator(FakeEstimator::default());
    for sequence in 0..10 {
        bench.send(frame(sequence));
    }
    let Bench {
        camera, pipeline, ..
    } = bench;
    pipeline.stop();
    drop(camera);
}

#[test]
fn defaults_to_a_one_second_stall_timeout() {
    assert_eq!(
        LiveSettings::default().stall_timeout(),
        Duration::from_secs(1)
    );
    assert_eq!(
        LiveSettings::new(Duration::from_nanos(1))
            .unwrap()
            .stall_timeout(),
        Duration::from_nanos(1)
    );
}

#[test]
fn rejects_a_zero_stall_timeout() {
    assert_eq!(LiveSettings::new(Duration::ZERO), Err(InvalidStallTimeout));
    assert_eq!(
        InvalidStallTimeout.to_string(),
        "the stall timeout must be positive"
    );
}

#[test]
fn explains_why_it_stopped() {
    use std::error::Error as _;
    let camera = LiveError::Camera(CameraError::Disconnected);
    assert_eq!(camera.to_string(), "the camera was disconnected");
    assert!(camera.source().is_some());
    let estimator = LiveError::Estimator(PoseEstimatorError::Failed("x".into()));
    assert_eq!(estimator.to_string(), "pose estimation failed: x");
    assert!(estimator.source().is_some());
}

#[test]
fn shows_only_its_counters_when_debugged() {
    let bench = Bench::with_estimator(FakeEstimator::default());
    assert!(format!("{:?}", bench.pipeline).starts_with("LivePosePipeline { stats: "));
}

/// A 40×40 frame of one colour.
fn plain(rgb: [u8; 3]) -> Frame {
    Frame::new(40, 40, rgb.repeat(40 * 40)).unwrap()
}

/// A person whose shoulders and hips span the middle of a square frame.
fn torso_pose() -> Pose {
    Pose::from_fn(|landmark| {
        let (x, y) = match landmark {
            Landmark::RightShoulder => (0.2, 0.2),
            Landmark::LeftShoulder => (0.8, 0.2),
            Landmark::RightHip => (0.2, 0.8),
            Landmark::LeftHip => (0.8, 0.8),
            _ => (0.5, 0.9),
        };
        Keypoint::from_raw(x, y, 0.9).unwrap()
    })
}

fn torso_estimator() -> FakeEstimator {
    FakeEstimator {
        poses: Some(vec![torso_pose(), pose()]),
        ..FakeEstimator::default()
    }
}

#[test]
fn samples_each_persons_torso_colour_when_asked() {
    let threshold = Confidence::new(0.3).unwrap();
    let settings = LiveSettings::default().sampling_torso_colours(threshold);
    assert_eq!(settings.torso_colours(), Some(threshold));
    let bench = Bench::start(torso_estimator(), settings);
    bench.send(plain([30, 70, 190]));
    let live = bench.next_poses();
    let colour = live.torso_colour(0).expect("a blue torso");
    assert!((colour.hue().degrees() - 225.0).abs() < 0.5);
    // The second person has no torso to sample: all their keypoints are at one point.
    assert_eq!(live.torso_colour(1), None);
}

#[test]
fn samples_no_torso_colour_by_default() {
    assert_eq!(LiveSettings::default().torso_colours(), None);
    let bench = Bench::start(torso_estimator(), LiveSettings::default());
    bench.send(plain([30, 70, 190]));
    let live = bench.next_poses();
    assert_eq!(live.poses().len(), 2);
    assert_eq!(live.torso_colour(0), None);
}
