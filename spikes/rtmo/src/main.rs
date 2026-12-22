//! Spike for issue #3: pose estimation through ONNX Runtime on real target videos and on
//! the live webcam. Two pipelines are compared:
//!
//! - `rtmo`: one-stage multi-person RTMO (fixed 640×640 input).
//! - `topdown`: YOLOX person detector + RTMPose on each person crop (batched).
//!
//! Frames come from ffmpeg as raw BGR. Webcam frames are processed in memory only and
//! never written anywhere.

mod analysis;
mod decode;
mod draw;
mod geometry;
mod topdown;

use analysis::{mean, motion_energy, percentile, pick_primary};
use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use decode::{KEYPOINTS, Person, decode};
use geometry::Letterbox;
use ort::environment::Environment;
use ort::ep;
use ort::session::Session;
use ort::session::builder::{GraphOptimizationLevel, SessionBuilder};
use ort::value::Tensor;
use serde::Serialize;
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Instant;
use topdown::{Frame, POSE_H, POSE_W};

const RTMO_INPUT: u32 = 640;
const RTMO_THRESHOLD: f32 = 0.3;

#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
    #[arg(long, global = true, value_enum, default_value_t = PipelineKind::Rtmo)]
    pipeline: PipelineKind,
    /// RTMO model (rtmo pipeline)
    #[arg(
        long,
        global = true,
        default_value = "cache/models/rtmo-s/end2end.onnx"
    )]
    model: PathBuf,
    /// Person detector model (topdown pipeline)
    #[arg(
        long,
        global = true,
        default_value = "cache/models/yolox-nano/end2end.onnx"
    )]
    det_model: PathBuf,
    /// Pose model (topdown pipeline)
    #[arg(
        long,
        global = true,
        default_value = "cache/models/rtmpose-s/end2end.onnx"
    )]
    pose_model: PathBuf,
    /// Detector input size (topdown pipeline)
    #[arg(long, global = true, default_value_t = 416)]
    det_size: usize,
    /// Minimum detector score for a person (topdown pipeline)
    #[arg(long, global = true, default_value_t = 0.5)]
    det_threshold: f32,
    /// Maximum people per frame (topdown pipeline)
    #[arg(long, global = true, default_value_t = 8)]
    max_people: usize,
    #[arg(long, global = true, value_enum, default_value_t = Provider::Cpu)]
    provider: Provider,
    /// CPU intra-op threads (default: ONNX Runtime's choice)
    #[arg(long, global = true)]
    threads: Option<usize>,
    /// ffmpeg executable
    #[arg(long, global = true, default_value = "ffmpeg")]
    ffmpeg: PathBuf,
}

#[derive(Subcommand)]
enum Cmd {
    /// Run over a video file
    Video {
        video: PathBuf,
        #[arg(long)]
        width: u32,
        #[arg(long)]
        height: u32,
        /// Sampling rate in frames per second
        #[arg(long, default_value_t = 10.0)]
        fps: f64,
        /// Stop after this many seconds of video
        #[arg(long)]
        max_seconds: Option<f64>,
        /// Output directory (local, gitignored)
        #[arg(long, default_value = "cache/spike")]
        out: PathBuf,
        /// Save an annotated snapshot every N seconds (0 = never)
        #[arg(long, default_value_t = 10.0)]
        snapshot_every: f64,
        /// Timeline bucket size in seconds
        #[arg(long, default_value_t = 5.0)]
        bucket: f64,
    },
    /// Run on the live webcam (nothing is saved)
    Camera {
        #[arg(long, default_value = "Integrated Webcam")]
        device: String,
        #[arg(long, default_value_t = 20.0)]
        seconds: f64,
        #[arg(long, default_value_t = 30.0)]
        fps: f64,
    },
}

#[derive(Clone, Copy, ValueEnum, Debug)]
enum Provider {
    Cpu,
    Directml,
}

#[derive(Clone, Copy, ValueEnum, Debug, PartialEq)]
enum PipelineKind {
    Rtmo,
    Topdown,
}

type BuilderResult = std::result::Result<SessionBuilder, ort::Error<SessionBuilder>>;

/// Builder errors carry the builder and are not Send/Sync: convert them.
fn b(r: BuilderResult) -> ort::Result<SessionBuilder> {
    r.map_err(ort::Error::<()>::from)
}

fn build_session(
    env: &Environment,
    model: &Path,
    provider: Provider,
    threads: Option<usize>,
) -> Result<Session> {
    let builder =
        b(Session::builder(env)?.with_optimization_level(GraphOptimizationLevel::Level3))?;
    let mut builder = match provider {
        Provider::Cpu => {
            let builder = match threads {
                Some(n) => b(builder.with_intra_threads(n))?,
                None => builder,
            };
            b(builder.with_execution_providers([ep::CPU::default().build()]))?
        }
        Provider::Directml => {
            let builder = b(builder.with_parallel_execution(false))?;
            let builder = b(builder.with_memory_pattern(false))?;
            b(builder
                .with_execution_providers([ep::DirectML::default().build().error_on_failure()]))?
        }
    };
    builder
        .commit_from_file(model)
        .with_context(|| format!("loading {}", model.display()))
}

fn first_input(session: &Session) -> Result<String> {
    Ok(session
        .inputs()
        .first()
        .context("model has no inputs")?
        .name()
        .to_string())
}

/// ffmpeg filter fitting the frame into the RTMO input like its BottomupResize.
fn letterbox_filter(fps: f64, size: u32) -> String {
    format!(
        "fps={fps},scale={size}:{size}:force_original_aspect_ratio=decrease,pad={size}:{size}:0:0:color=0x727272"
    )
}

fn spawn_ffmpeg(ffmpeg: &Path, input_args: &[&str], filter: &str) -> Result<Child> {
    Command::new(ffmpeg)
        .args(["-hide_banner", "-loglevel", "error"])
        .args(input_args)
        .args(["-vf", filter, "-f", "rawvideo", "-pix_fmt", "bgr24", "-"])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .context("spawning ffmpeg")
}

/// Converts an HWC BGR u8 frame to a CHW f32 tensor buffer (no normalization).
fn to_chw(frame: &[u8], out: &mut [f32], size: u32) {
    let plane = (size * size) as usize;
    for (i, px) in frame.as_chunks::<3>().0.iter().enumerate() {
        out[i] = f32::from(px[0]);
        out[plane + i] = f32::from(px[1]);
        out[2 * plane + i] = f32::from(px[2]);
    }
}

/// Per-frame timing in milliseconds.
#[derive(Debug, Default, Clone, Copy)]
struct Timing {
    total: f64,
    detector: f64,
    pose: f64,
}

struct RtmoEstimator {
    session: Session,
    input: String,
    letterbox: Letterbox,
    chw: Vec<f32>,
}

impl RtmoEstimator {
    fn estimate(&mut self, frame: &[u8]) -> Result<(Vec<Person>, Timing)> {
        to_chw(frame, &mut self.chw, RTMO_INPUT);
        let s = RTMO_INPUT as usize;
        let tensor = Tensor::from_array(([1usize, 3, s, s], self.chw.clone()))?;
        let t0 = Instant::now();
        let outputs = self
            .session
            .run(ort::inputs![self.input.as_str() => tensor])?;
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        let (mut dets, mut kps) = (None, None);
        for (_, value) in outputs.iter() {
            let (shape, data) = value.try_extract_tensor::<f32>()?;
            let shape: Vec<i64> = shape.iter().copied().collect();
            match shape.len() {
                3 => dets = Some((shape, data.to_vec())),
                4 => kps = Some((shape, data.to_vec())),
                _ => {}
            }
        }
        let ((ds, d), (ks, k)) = (
            dets.context("no dets output")?,
            kps.context("no keypoints output")?,
        );
        let people = decode(&ds, &d, &ks, &k, &self.letterbox, RTMO_THRESHOLD)?;
        Ok((
            people,
            Timing {
                total: ms,
                detector: ms,
                pose: 0.0,
            },
        ))
    }
}

struct TopDownEstimator {
    det: Session,
    det_input: String,
    pose: Session,
    pose_input: String,
    det_size: usize,
    det_threshold: f32,
    max_people: usize,
    width: usize,
    height: usize,
    det_buf: Vec<f32>,
}

impl TopDownEstimator {
    fn estimate(&mut self, data: &[u8]) -> Result<(Vec<Person>, Timing)> {
        let frame = Frame {
            data,
            width: self.width,
            height: self.height,
        };
        let t0 = Instant::now();
        let scale = topdown::detector_input(frame, self.det_size, &mut self.det_buf);
        let s = self.det_size;
        let tensor = Tensor::from_array(([1usize, 3, s, s], self.det_buf.clone()))?;
        let outputs = self
            .det
            .run(ort::inputs![self.det_input.as_str() => tensor])?;
        let (_, dets) = outputs["dets"].try_extract_tensor::<f32>()?;
        let labels: Vec<i64> = match outputs["labels"].try_extract_tensor::<i64>() {
            Ok((_, l)) => l.to_vec(),
            Err(_) => outputs["labels"]
                .try_extract_tensor::<i32>()?
                .1
                .iter()
                .map(|&x| i64::from(x))
                .collect(),
        };
        let boxes =
            topdown::select_people(dets, &labels, scale, self.det_threshold, self.max_people);
        drop(outputs);
        let detector = t0.elapsed().as_secs_f64() * 1000.0;

        let t1 = Instant::now();
        let mut people = Vec::with_capacity(boxes.len());
        if !boxes.is_empty() {
            let n = boxes.len();
            let per = 3 * POSE_W * POSE_H;
            let mut batch = vec![0.0f32; n * per];
            let crops: Vec<_> = boxes
                .iter()
                .map(|(bb, _)| topdown::crop_for_bbox(*bb))
                .collect();
            for (i, crop) in crops.iter().enumerate() {
                topdown::pose_input(frame, *crop, &mut batch[i * per..(i + 1) * per]);
            }
            let tensor = Tensor::from_array(([n, 3, POSE_H, POSE_W], batch))?;
            let outputs = self
                .pose
                .run(ort::inputs![self.pose_input.as_str() => tensor])?;
            let (_, sx) = outputs["simcc_x"].try_extract_tensor::<f32>()?;
            let (_, sy) = outputs["simcc_y"].try_extract_tensor::<f32>()?;
            let (bx, by) = (sx.len() / n, sy.len() / n);
            let (fw, fh) = (self.width as f32, self.height as f32);
            for (i, ((bbox, score), crop)) in boxes.iter().zip(&crops).enumerate() {
                let kps = topdown::decode_simcc(
                    &sx[i * bx..(i + 1) * bx],
                    &sy[i * by..(i + 1) * by],
                    *crop,
                    fw,
                    fh,
                );
                debug_assert_eq!(kps.len(), KEYPOINTS);
                people.push(topdown::person(*bbox, *score, kps, fw, fh));
            }
        }
        let pose = t1.elapsed().as_secs_f64() * 1000.0;
        Ok((
            people,
            Timing {
                total: detector + pose,
                detector,
                pose,
            },
        ))
    }
}

enum Estimator {
    Rtmo(RtmoEstimator),
    TopDown(TopDownEstimator),
}

impl Estimator {
    fn new(cli: &Cli, width: u32, height: u32) -> Result<(Self, Environment)> {
        let t0 = Instant::now();
        let env = ort::init().with_name("pose-spike").build()?;
        let est = match cli.pipeline {
            PipelineKind::Rtmo => {
                let session = build_session(&env, &cli.model, cli.provider, cli.threads)?;
                Self::Rtmo(RtmoEstimator {
                    input: first_input(&session)?,
                    session,
                    letterbox: Letterbox::new(width, height, RTMO_INPUT)?,
                    chw: vec![0.0; (3 * RTMO_INPUT * RTMO_INPUT) as usize],
                })
            }
            PipelineKind::Topdown => {
                let det = build_session(&env, &cli.det_model, cli.provider, cli.threads)?;
                let pose = build_session(&env, &cli.pose_model, cli.provider, cli.threads)?;
                Self::TopDown(TopDownEstimator {
                    det_input: first_input(&det)?,
                    det,
                    pose_input: first_input(&pose)?,
                    pose,
                    det_size: cli.det_size,
                    det_threshold: cli.det_threshold,
                    max_people: cli.max_people,
                    width: width as usize,
                    height: height as usize,
                    det_buf: vec![0.0; 3 * cli.det_size * cli.det_size],
                })
            }
        };
        eprintln!(
            "sessions ready in {:.1}s ({:?}, {:?})",
            t0.elapsed().as_secs_f64(),
            cli.pipeline,
            cli.provider
        );
        Ok((est, env))
    }

    /// ffmpeg filter producing the frames this estimator consumes.
    fn filter(&self, fps: f64) -> String {
        match self {
            Self::Rtmo(_) => letterbox_filter(fps, RTMO_INPUT),
            Self::TopDown(_) => format!("fps={fps}"),
        }
    }

    fn frame_len(&self) -> usize {
        match self {
            Self::Rtmo(_) => (RTMO_INPUT * RTMO_INPUT * 3) as usize,
            Self::TopDown(t) => t.width * t.height * 3,
        }
    }

    fn estimate(&mut self, frame: &[u8]) -> Result<(Vec<Person>, Timing)> {
        match self {
            Self::Rtmo(r) => r.estimate(frame),
            Self::TopDown(t) => t.estimate(frame),
        }
    }

    /// (stride, visible width, visible height) of the frames, for snapshots.
    fn frame_layout(&self) -> (u32, u32, u32) {
        match self {
            Self::Rtmo(r) => {
                let (w, h) = r.letterbox.scaled_dims();
                (RTMO_INPUT, w, h)
            }
            Self::TopDown(t) => (t.width as u32, t.width as u32, t.height as u32),
        }
    }

    fn label(&self, cli: &Cli) -> String {
        let name = |p: &Path| {
            p.parent()
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .unwrap_or("model")
                .to_string()
        };
        match self {
            Self::Rtmo(_) => name(&cli.model),
            Self::TopDown(_) => format!("{}+{}", name(&cli.det_model), name(&cli.pose_model)),
        }
    }
}

#[derive(Serialize)]
struct FrameRecord<'a> {
    t: f64,
    people: &'a [Person],
}

#[derive(Default)]
struct Bucket {
    frames: usize,
    people_sum: usize,
    people_max: usize,
    primary_conf: Vec<f64>,
    motion: Vec<f64>,
}

#[derive(Default)]
struct Timings {
    total: Vec<f64>,
    detector: Vec<f64>,
    pose: Vec<f64>,
}

impl Timings {
    fn push(&mut self, t: Timing) {
        self.total.push(t.total);
        self.detector.push(t.detector);
        self.pose.push(t.pose);
    }

    fn print(&self, pipeline: PipelineKind) {
        print_timing("inference ms", &self.total);
        if pipeline == PipelineKind::Topdown {
            print_timing("  detector ms", &self.detector);
            print_timing("  pose ms    ", &self.pose);
        }
    }
}

fn run_video(cli: &Cli, args: &Cmd) -> Result<()> {
    let Cmd::Video {
        video,
        width,
        height,
        fps,
        max_seconds,
        out,
        snapshot_every,
        bucket,
    } = args
    else {
        unreachable!()
    };
    let (mut est, _env) = Estimator::new(cli, *width, *height)?;
    let stem = video
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("video")
        .to_string();
    let label = est.label(cli);
    let run_dir = out.join(
        format!("{stem}-{label}-{:?}", cli.provider)
            .to_lowercase()
            .replace('+', "_"),
    );
    std::fs::create_dir_all(&run_dir)?;

    let video_str = video.to_str().context("non-UTF-8 path")?;
    let limit = max_seconds.map(|m| format!("{m}"));
    let mut input_args = Vec::new();
    if let Some(l) = &limit {
        input_args.extend(["-t", l.as_str()]);
    }
    input_args.extend(["-i", video_str]);
    let mut child = spawn_ffmpeg(&cli.ffmpeg, &input_args, &est.filter(*fps))?;
    let mut stdout = child.stdout.take().context("no ffmpeg stdout")?;
    let mut frame = vec![0u8; est.frame_len()];
    let mut jsonl = BufWriter::new(std::fs::File::create(run_dir.join("frames.jsonl"))?);
    let (stride, sw, sh) = est.frame_layout();

    let mut timings = Timings::default();
    let mut buckets: Vec<Bucket> = Vec::new();
    let mut prev_primary: Option<Person> = None;
    let mut next_snapshot = 0.0;
    let wall = Instant::now();
    let mut n = 0usize;
    while read_frame(&mut stdout, &mut frame)? {
        let t = n as f64 / fps;
        let (people, timing) = est.estimate(&frame)?;
        if n > 0 {
            timings.push(timing); // first frame is warm-up
        }
        serde_json::to_writer(&mut jsonl, &FrameRecord { t, people: &people })?;
        jsonl.write_all(b"\n")?;

        let bi = (t / bucket) as usize;
        if buckets.len() <= bi {
            buckets.resize_with(bi + 1, Bucket::default);
        }
        let bk = &mut buckets[bi];
        bk.frames += 1;
        bk.people_sum += people.len();
        bk.people_max = bk.people_max.max(people.len());
        let primary = pick_primary(&people, prev_primary.as_ref().map(Person::center)).cloned();
        if let Some(p) = &primary {
            bk.primary_conf.push(f64::from(p.mean_keypoint_score()));
            if let Some(e) = prev_primary.as_ref().and_then(|q| motion_energy(q, p)) {
                bk.motion.push(f64::from(e));
            }
        }
        prev_primary = primary;

        if *snapshot_every > 0.0 && t >= next_snapshot {
            next_snapshot += snapshot_every;
            save_snapshot(
                &frame,
                stride,
                sw,
                sh,
                &people,
                &run_dir.join(format!("t{t:05.1}.png")),
            )?;
        }
        n += 1;
    }
    jsonl.flush()?;
    let status = child.wait()?;
    if !status.success() {
        bail!("ffmpeg failed: {status}");
    }
    let wall_s = wall.elapsed().as_secs_f64();

    println!("\n== {stem} | {label} | {:?} ==", cli.provider);
    println!(
        "frames {n} ({:.1}s of video at {fps} fps) in {wall_s:.1}s wall -> {:.1} frames/s",
        n as f64 / fps,
        n as f64 / wall_s
    );
    timings.print(cli.pipeline);
    println!(
        "timeline (bucket {bucket}s): t | frames | avg people | max people | primary kp conf | motion"
    );
    for (i, bk) in buckets.iter().enumerate() {
        println!(
            "{:6.0}s | {:3} | {:4.1} | {:2} | {} | {}",
            i as f64 * bucket,
            bk.frames,
            bk.people_sum as f64 / bk.frames.max(1) as f64,
            bk.people_max,
            fmt_opt(mean(&bk.primary_conf)),
            fmt_opt(mean(&bk.motion)),
        );
    }
    println!("details: {}", run_dir.display());
    Ok(())
}

fn run_camera(cli: &Cli, args: &Cmd) -> Result<()> {
    let Cmd::Camera {
        device,
        seconds,
        fps,
    } = args
    else {
        unreachable!()
    };
    let (mut est, _env) = Estimator::new(cli, 1280, 720)?;
    let dev = format!("video={device}");
    let dur = format!("{seconds}");
    let input_args = [
        "-f",
        "dshow",
        "-rtbufsize",
        "64M",
        "-video_size",
        "1280x720",
        "-t",
        &dur,
        "-i",
        &dev,
    ];
    let mut child = spawn_ffmpeg(&cli.ffmpeg, &input_args, &est.filter(*fps))?;
    let mut stdout = child.stdout.take().context("no ffmpeg stdout")?;
    let mut frame = vec![0u8; est.frame_len()];
    let mut timings = Timings::default();
    let mut people_counts = Vec::new();
    let mut confs = Vec::new();
    let mut first: Option<Instant> = None;
    let mut n = 0usize;
    while read_frame(&mut stdout, &mut frame)? {
        first.get_or_insert_with(Instant::now);
        let (people, timing) = est.estimate(&frame)?; // the frame stays in memory only
        if n > 0 {
            timings.push(timing);
            people_counts.push(people.len() as f64);
            confs.extend(people.iter().map(|p| f64::from(p.mean_keypoint_score())));
        }
        n += 1;
    }
    let _ = child.wait()?;
    let elapsed = first.map_or(0.0, |f| f.elapsed().as_secs_f64());
    println!("\n== camera | {} | {:?} ==", est.label(cli), cli.provider);
    println!(
        "frames {n} in {elapsed:.1}s -> {:.1} frames/s processed",
        n as f64 / elapsed.max(1e-9)
    );
    timings.print(cli.pipeline);
    println!(
        "people per frame: mean {}, max {} | mean kp conf {}",
        fmt_opt(mean(&people_counts)),
        fmt_opt(percentile(&people_counts, 100.0)),
        fmt_opt(mean(&confs))
    );
    Ok(())
}

fn read_frame(r: &mut impl Read, buf: &mut [u8]) -> Result<bool> {
    let mut filled = 0;
    while filled < buf.len() {
        let k = r.read(&mut buf[filled..])?;
        if k == 0 {
            if filled == 0 {
                return Ok(false);
            }
            bail!("truncated frame ({filled} of {} bytes)", buf.len());
        }
        filled += k;
    }
    Ok(true)
}

/// Saves the visible `sw`×`sh` region of a BGR frame with row stride `stride`, with skeletons.
fn save_snapshot(
    frame: &[u8],
    stride: u32,
    sw: u32,
    sh: u32,
    people: &[Person],
    path: &Path,
) -> Result<()> {
    let mut img = image::RgbImage::new(sw, sh);
    for y in 0..sh {
        for x in 0..sw {
            let i = ((y * stride + x) * 3) as usize;
            img.put_pixel(x, y, image::Rgb([frame[i + 2], frame[i + 1], frame[i]]));
        }
    }
    draw::draw_people(&mut img, people, 0.3);
    img.save(path)?;
    Ok(())
}

fn print_timing(label: &str, ms: &[f64]) {
    println!(
        "{label}: mean {} | p50 {} | p95 {} | max {}",
        fmt_opt(mean(ms)),
        fmt_opt(percentile(ms, 50.0)),
        fmt_opt(percentile(ms, 95.0)),
        fmt_opt(percentile(ms, 100.0))
    );
}

fn fmt_opt(v: Option<f64>) -> String {
    v.map_or_else(|| "  -  ".to_string(), |x| format!("{x:5.2}"))
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match &cli.cmd {
        c @ Cmd::Video { .. } => run_video(&cli, c),
        c @ Cmd::Camera { .. } => run_camera(&cli, c),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chw_conversion_splits_bgr_planes() {
        let size = 640;
        let mut frame = vec![0u8; (size * size * 3) as usize];
        frame[0..3].copy_from_slice(&[10, 20, 30]);
        let last = frame.len() - 3;
        frame[last..].copy_from_slice(&[1, 2, 3]);
        let mut out = vec![0.0; frame.len()];
        to_chw(&frame, &mut out, size);
        let plane = (size * size) as usize;
        assert_eq!((out[0], out[plane], out[2 * plane]), (10.0, 20.0, 30.0));
        assert_eq!(
            (out[plane - 1], out[2 * plane - 1], out[3 * plane - 1]),
            (1.0, 2.0, 3.0)
        );
    }

    #[test]
    fn chw_conversion_of_a_tiny_frame() {
        let frame = [1u8, 2, 3];
        let mut out = [0.0; 3];
        to_chw(&frame, &mut out, 1);
        assert_eq!(out, [1.0, 2.0, 3.0]);
    }

    #[test]
    fn read_frame_reads_exact_frames_then_reports_end() {
        let mut r = std::io::Cursor::new(vec![7u8; 8]);
        let mut buf = [0u8; 4];
        assert!(read_frame(&mut r, &mut buf).unwrap());
        assert!(read_frame(&mut r, &mut buf).unwrap());
        assert!(!read_frame(&mut r, &mut buf).unwrap());
    }

    #[test]
    fn read_frame_rejects_truncated_frame() {
        let mut r = std::io::Cursor::new(vec![1u8; 6]);
        let mut buf = [0u8; 4];
        assert!(read_frame(&mut r, &mut buf).unwrap());
        assert!(read_frame(&mut r, &mut buf).is_err());
    }

    #[test]
    fn letterbox_filter_matches_model_preprocessing() {
        let f = letterbox_filter(10.0, 640);
        assert!(f.starts_with("fps=10,"));
        assert!(f.contains("pad=640:640:0:0:color=0x727272"));
        assert!(f.contains("force_original_aspect_ratio=decrease"));
    }

    #[test]
    fn letterbox_filter_uses_requested_input_size() {
        let f = letterbox_filter(30.0, 320);
        assert!(f.contains("scale=320:320") && f.contains("pad=320:320:0:0"));
    }

    #[test]
    fn fmt_opt_handles_missing_values() {
        assert_eq!(fmt_opt(None).trim(), "-");
        assert_eq!(fmt_opt(Some(1.234)), " 1.23");
    }

    #[test]
    fn timings_collect_all_components() {
        let mut t = Timings::default();
        t.push(Timing {
            total: 3.0,
            detector: 1.0,
            pose: 2.0,
        });
        assert_eq!((t.total[0], t.detector[0], t.pose[0]), (3.0, 1.0, 2.0));
    }
}
