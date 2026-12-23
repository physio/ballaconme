//! Checks of the webcam adapter and the live pose pipeline with the real webcam.
//!
//! They only build with the `real-webcam` feature, on Windows, and are not run in CI. Run them
//! by hand, in release mode for realistic timings, with:
//!
//! ```sh
//! BALLACONME_MODELS_DIR=<models folder> cargo test -p media --release --features real-webcam --test live_webcam -- --nocapture --test-threads=1
//! ```
//!
//! The webcam may film people, who may be minors. Frames stay in memory and are dropped at
//! once: the tests check and print only sizes, counts and timings, never what a frame shows.

#![cfg(all(windows, feature = "real-webcam"))]
#![allow(missing_docs, clippy::cast_precision_loss)] // Timings are small.

use std::env;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use body::Frame;
use choreography::Timestamp;
use media::{
    LiveEvent, LivePosePipeline, LiveSettings, ModelStore, OnnxPoseEstimator, PoseEstimatorConfig,
    SharedPlaybackClock, Webcam,
};
use session::Camera;

fn models_dir() -> PathBuf {
    env::var_os("BALLACONME_MODELS_DIR")
        .expect("set BALLACONME_MODELS_DIR to the models folder")
        .into()
}

#[test]
fn names_every_camera() {
    let names = Webcam::names().unwrap();
    assert_eq!(names.len(), Webcam::count().unwrap());
    assert!(names.iter().all(|name| !name.trim().is_empty()));
    eprintln!("{} camera(s)", names.len());
}

#[test]
fn films_frames_at_the_chosen_format() {
    assert!(Webcam::count().unwrap() > 0, "no webcam is connected");
    let opened = Instant::now();
    let mut webcam = Webcam::open(0).unwrap();
    let format = webcam.format();
    eprintln!("webcam opened in {:?} at {format}", opened.elapsed());

    // The first frames may come slowly while the camera adjusts its exposure.
    for _ in 0..5 {
        drop(webcam.next_frame().unwrap());
    }
    let frames = 60;
    let started = Instant::now();
    for _ in 0..frames {
        let frame: Frame = webcam.next_frame().unwrap();
        assert_eq!(
            (frame.width(), frame.height()),
            (format.width(), format.height())
        );
        assert_eq!(
            frame.pixels().len(),
            (format.width() * format.height()) as usize * Frame::BYTES_PER_PIXEL
        );
    }
    let fps = f64::from(frames) / started.elapsed().as_secs_f64();
    eprintln!("captured {frames} frames at {fps:.1} fps");
    assert!(fps > 5.0, "the webcam is too slow: {fps:.1} fps");
}

#[test]
fn estimates_live_poses_from_the_webcam_without_queueing_frames() {
    let estimator =
        OnnxPoseEstimator::load(&ModelStore::new(models_dir()), PoseEstimatorConfig::live())
            .unwrap();
    let clock = SharedPlaybackClock::system();
    let pipeline = LivePosePipeline::start(
        || Webcam::open(0),
        estimator,
        clock.clone(),
        LiveSettings::default(),
    )
    .unwrap();
    clock.play(Timestamp::ZERO);

    let run = Duration::from_secs(8);
    let warm_up = Duration::from_secs(2);
    let started = Instant::now();
    let mut latencies = Vec::new();
    let mut last_timestamp = None;
    while started.elapsed() < run {
        match pipeline.events().recv_timeout(Duration::from_secs(5)) {
            Ok(LiveEvent::Poses(poses)) => {
                let latency = clock
                    .now()
                    .checked_duration_since(poses.captured_at())
                    .unwrap();
                let timestamp = poses.timestamp();
                assert!(
                    timestamp > last_timestamp || timestamp.is_none(),
                    "timestamps go forwards"
                );
                last_timestamp = timestamp.or(last_timestamp);
                if started.elapsed() > warm_up {
                    latencies.push(latency);
                }
            }
            Ok(LiveEvent::CameraStalled) => eprintln!("camera stalled"),
            Ok(LiveEvent::Stopped(error)) => panic!("the pipeline stopped: {error}"),
            Err(error) => panic!("no event: {error}"),
        }
    }
    let stats = pipeline.stats();
    pipeline.stop();

    assert!(!latencies.is_empty(), "no poses after the warm-up");
    let measured = run.checked_sub(warm_up).unwrap();
    let fps = latencies.len() as f64 / measured.as_secs_f64();
    let mean = latencies.iter().sum::<Duration>() / u32::try_from(latencies.len()).unwrap();
    let worst = latencies.iter().max().unwrap();
    eprintln!(
        "estimated {fps:.1} fps; latency from capture to poses: mean {mean:?}, worst {worst:?} \
         (the pipeline's own measure: last {:?}, worst {:?}); frames captured {}, estimated {}, \
         dropped {}",
        stats.latest_latency(),
        stats.worst_latency(),
        stats.captured(),
        stats.estimated(),
        stats.dropped()
    );
    assert!(stats.worst_latency().is_some());
    assert!(last_timestamp.is_some(), "no pose was timestamped");
    // Every frame was estimated or dropped, but for one still waiting when the pipeline stopped.
    assert!(stats.captured() - (stats.estimated() + stats.dropped()) <= 1);
    // Frames are dropped, never queued: the latency stays near one estimation.
    assert!(
        *worst < Duration::from_millis(500),
        "latency grew to {worst:?}"
    );
}

#[test]
fn finds_no_camera_at_an_index_past_the_last_one() {
    let count = u32::try_from(Webcam::count().unwrap()).unwrap();
    assert_eq!(
        Webcam::open(count).unwrap_err(),
        session::CameraError::NotFound
    );
}
