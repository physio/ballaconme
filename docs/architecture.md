# Architecture

See [ADR 0001](adr/0001-language-and-stack.md) for the stack, [ADR 0002](adr/0002-pose-estimation-pipeline.md)
for the pose estimation pipeline and [domain.md](domain.md) for the domain model.

## Overview

```
┌────────────────────────────── Rust engine ──────────────────────────────┐
│                                                                          │
│  URL ──► yt-dlp ──► local video (temporary cache)                        │
│                          │                                               │
│                          ▼  ffmpeg (raw frames)                          │
│      PoseEstimator (YOLOX + RTMPose) ──► Choreography (+ dance segments) │
│                                              │  persisted as JSON        │
│                                              ▼                           │
│  Camera ──► PoseEstimator (YOLOX + RTMPose) ──► player slots ──► scoring │
│                                                          │               │
└──────────────────────────────────────────────────────────┼───────────────┘
                                                           │ events (Tauri IPC)
                                                           ▼
┌──────────────────────── UI (TypeScript, WebView2) ───────────────────────┐
│ <video> full screen + overlays: judgements, scores, streaks,             │
│ player skeletons (no camera image), progress, results screen             │
└──────────────────────────────────────────────────────────────────────────┘
```

- **Time sync:** the UI owns playback. It reports `currentTime` to the engine, and the engine compares each
  live pose with the choreography around that time, within the lag tolerance.
- **Privacy:** camera frames never leave the engine's memory. The UI shows only skeletons drawn from keypoints.

## Workspace layout

```
crates/
  core/              pure crates: domain and application layers
    clippy.toml      purity rules: no I/O, no processes, no clock, no stdout
    body/            shared kernel
    choreography/    domain + application services (ports as traits)
    scoring/         domain
    session/         application layer (round lifecycle, ports)
  adapters/          infrastructure
    media/           yt-dlp, ffmpeg, camera, ONNX Runtime pose estimator
apps/
  desktop/           Tauri app (Rust side + TypeScript UI), planned
docs/
```

Dependencies point inwards: `adapters` → `core`; inside `core`, `session` → `choreography`, `scoring` → `body`.
Internal dependencies are declared only once they are used.

The purity of `crates/core` is enforced by Clippy (`crates/core/clippy.toml`). Using file, network, process
or clock APIs there fails CI. Time is always passed in, never read.

## Pose comparison (first approach)

1. Compute joint angles for both poses. Low-confidence keypoints get a low or zero weight.
2. Optionally mirror the reference.
3. For each player sample at time *t*, look at the reference samples in [*t* − lag tolerance, *t*] and
   keep the best similarity.
4. Aggregate the per-sample similarities over a move and map the result to a judgement with thresholds.

## Dance segment detection (first approach)

Score only where the reference dancer is visible and moving:

- *visible*: the reference dancer is detected with enough confident keypoints;
- *moving*: keypoint motion energy over a short window is above a threshold;
- smooth the result (minimum segment length, gap filling), and let the teacher adjust the start and end by hand.

Before the first dance segment the UI shows a "get ready" countdown instead of scoring.
