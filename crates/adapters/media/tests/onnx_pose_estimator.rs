//! Checks of the top-down pose estimator against the real YOLOX and RTMPose models.
//!
//! They only build with the `real-models` feature and are not run in CI. Run them by hand with:
//!
//! ```sh
//! BALLACONME_MODELS_DIR=<models folder> cargo test -p media --features real-models --test onnx_pose_estimator
//! ```
//!
//! Models missing from the folder are downloaded into it first. The frames are drawn by the
//! tests: no image of a real person is involved.

#![cfg(feature = "real-models")]
#![allow(missing_docs, clippy::cast_precision_loss)] // Drawing coordinates are small.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;
use std::{env, fs};

use body::{Confidence, Frame, Landmark, Pose, PoseEstimator};
use media::{ModelArchive, ModelStore, OnnxPoseEstimator, PoseEstimatorConfig};

const WIDTH: u32 = 640;
const HEIGHT: u32 = 480;
const BACKGROUND: [u8; 3] = [205, 205, 200];
const SKIN: [u8; 3] = [224, 172, 125];
const SHIRT: [u8; 3] = [40, 80, 200];
const TROUSERS: [u8; 3] = [35, 35, 45];

fn models_dir() -> PathBuf {
    env::var_os("BALLACONME_MODELS_DIR")
        .expect("set BALLACONME_MODELS_DIR to the models folder")
        .into()
}

fn estimator(config: PoseEstimatorConfig) -> OnnxPoseEstimator {
    let started = Instant::now();
    let estimator = OnnxPoseEstimator::load(&ModelStore::new(models_dir()), config).unwrap();
    eprintln!("{config:?} loaded in {:?}", started.elapsed());
    estimator
}

/// A frame filled with `rgb`, drawn on with [`Canvas`].
struct Canvas {
    pixels: Vec<u8>,
}

impl Canvas {
    fn new(rgb: [u8; 3]) -> Self {
        Self {
            pixels: rgb.repeat((WIDTH * HEIGHT) as usize),
        }
    }

    /// Paints every pixel closer than `radius` to the segment from `a` to `b`.
    fn limb(&mut self, a: (f32, f32), b: (f32, f32), radius: f32, rgb: [u8; 3]) {
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let (px, py) = (x as f32, y as f32);
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let length = dx * dx + dy * dy;
                let t = if length > 0.0 {
                    (((px - a.0) * dx + (py - a.1) * dy) / length).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let (cx, cy) = (a.0 + t * dx, a.1 + t * dy);
                if (px - cx).powi(2) + (py - cy).powi(2) <= radius * radius {
                    let at = ((y * WIDTH + x) * 3) as usize;
                    self.pixels[at..at + 3].copy_from_slice(&rgb);
                }
            }
        }
    }

    fn frame(self) -> Frame {
        Frame::new(WIDTH, HEIGHT, self.pixels).unwrap()
    }
}

/// A plain drawing of a person standing with the arms slightly apart, about 400 pixels tall,
/// in the middle of the frame (x = 320).
fn drawn_person() -> Frame {
    let mut canvas = Canvas::new(BACKGROUND);
    // Legs, then torso, arms and head, so that the upper body covers the hips.
    canvas.limb((300.0, 260.0), (294.0, 350.0), 17.0, TROUSERS);
    canvas.limb((294.0, 350.0), (290.0, 440.0), 15.0, TROUSERS);
    canvas.limb((340.0, 260.0), (346.0, 350.0), 17.0, TROUSERS);
    canvas.limb((346.0, 350.0), (350.0, 440.0), 15.0, TROUSERS);
    canvas.limb((320.0, 150.0), (320.0, 250.0), 42.0, SHIRT);
    canvas.limb((282.0, 140.0), (262.0, 205.0), 12.0, SHIRT);
    canvas.limb((358.0, 140.0), (378.0, 205.0), 12.0, SHIRT);
    canvas.limb((262.0, 205.0), (252.0, 265.0), 10.0, SKIN);
    canvas.limb((378.0, 205.0), (388.0, 265.0), 10.0, SKIN);
    canvas.limb((320.0, 110.0), (320.0, 130.0), 10.0, SKIN);
    canvas.limb((320.0, 85.0), (320.0, 85.0), 30.0, SKIN);
    canvas.frame()
}

fn y_of(pose: &Pose, landmark: Landmark) -> f32 {
    pose.keypoint(landmark).position().y()
}

#[test]
fn finds_nobody_in_an_empty_room() {
    let frame = Canvas::new(BACKGROUND).frame();
    for config in [
        PoseEstimatorConfig::live(),
        PoseEstimatorConfig::reference_video(),
    ] {
        assert_eq!(estimator(config).estimate(&frame).unwrap(), Vec::new());
    }
}

#[test]
fn estimates_the_pose_of_a_drawn_person() {
    let frame = drawn_person();
    for config in [
        PoseEstimatorConfig::live(),
        PoseEstimatorConfig::reference_video(),
    ] {
        let mut estimator = estimator(config);
        estimator.estimate(&frame).unwrap();
        let started = Instant::now();
        let poses = estimator.estimate(&frame).unwrap();
        eprintln!("{} pose(s) in {:?}", poses.len(), started.elapsed());
        assert_eq!(poses.len(), 1, "{config:?}");
        let pose = &poses[0];
        for (landmark, keypoint) in pose.keypoints() {
            eprintln!(
                "{landmark:?}: ({:.3}, {:.3}) {:.2}",
                keypoint.position().x(),
                keypoint.position().y(),
                keypoint.confidence().value()
            );
        }
        let threshold = Confidence::new(0.3).unwrap();
        let reliable = pose
            .keypoints()
            .filter(|(_, keypoint)| keypoint.is_reliable(threshold))
            .count();
        assert!(reliable >= 10, "only {reliable} reliable keypoints");
        // Normalized by the frame height: the figure stands around x = 320 / 480.
        let nose = pose.keypoint(Landmark::Nose).position();
        assert!((nose.x() - 320.0 / 480.0).abs() < 0.05, "nose at {nose:?}");
        assert!(y_of(pose, Landmark::Nose) < y_of(pose, Landmark::LeftShoulder));
        assert!(y_of(pose, Landmark::LeftShoulder) < y_of(pose, Landmark::LeftHip));
        assert!(y_of(pose, Landmark::LeftHip) < y_of(pose, Landmark::LeftKnee));
        assert!(y_of(pose, Landmark::LeftKnee) < y_of(pose, Landmark::LeftAnkle));
        assert!(y_of(pose, Landmark::RightAnkle) <= 1.0);
    }
}

#[test]
fn downloads_a_missing_model_into_an_empty_store() {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let root = env::temp_dir().join(format!(
        "ballaconme-live-models-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let store = ModelStore::new(&root);
    let result = store.ensure(ModelArchive::YOLOX_NANO);
    let size = result
        .as_ref()
        .map(|file| fs::metadata(file).unwrap().len());
    let _ = fs::remove_dir_all(&root);
    assert_eq!(size.unwrap(), 3_722_395);
}
