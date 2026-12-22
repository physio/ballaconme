# ADR 0001 — Language and technology stack

- **Status:** Accepted. The pose model and execution provider choices are superseded by [ADR 0002](0002-pose-estimation-pipeline.md)
- **Date:** 2026-12-22

## Context

Ballaconme has to:

1. download a video from a URL and decode it;
2. run human pose estimation over the whole reference video (offline, a few minutes at most);
3. run pose estimation on a live webcam feed for 2 (up to 4) players with low latency;
4. compare poses and score moves;
5. show the video full screen with animated overlays (scores, PERFECT/GOOD/OK/MISS);
6. ship to Windows school laptops, often without a dedicated GPU and with limited install rights.

Where the time goes: neural network inference dominates the per-frame cost, by orders of magnitude.
Pose comparison for 4 players × 17 keypoints is negligible in any language.
In every candidate language the network itself runs in the same native runtime (ONNX Runtime, C++).
So the language mostly affects:

- the latency and jitter of the glue code: capture, pre-processing, post-processing, tracking;
- whether the GPU can be used through a solid runtime (DirectML on integrated Intel and AMD GPUs);
- distribution: one small executable versus a bundled interpreter;
- how well the type system supports an explicit domain model (DDD).

## Options considered

| Option | Pose estimation ecosystem | Distribution on Windows | Notes |
|---|---|---|---|
| **Python** | Best: rtmlib, MediaPipe, Ultralytics, MMPose | Hard. PyInstaller bundles are large and fragile, and antivirus false positives are common | Fastest to prototype. GIL and GC pauses in the live loop |
| **Rust** | Good: `ort` (ONNX Runtime bindings with a DirectML provider) and `usls` (ready RTMO/RTMPose/YOLO-pose pipelines) | Excellent: a single native exe. Tauri gives a small installer that uses the WebView2 already in Windows | Steeper learning curve, but a strong type system for value objects and invariants |
| **Go** | Weak: `onnxruntime_go` (Windows support only in forks), GoCV needs a native OpenCV install, no ready pose pipelines | Good: single binary, Wails for the UI | We would write all pre- and post-processing ourselves |
| **TypeScript only** (MediaPipe in the browser) | Good for a single person and GPU-accelerated, but weaker for multi-person and less accurate than RTMO | Excellent | Offline processing of downloaded videos is awkward. Less accurate on fast dance moves |
| **C++** | Good: ONNX Runtime and OpenCV natively | Good | Slow to develop and harder to test and maintain for a small team |

## Decision

- **Rust** for the domain, the application layer and the infrastructure, in a Cargo workspace.
- **ONNX Runtime** through `ort`, with `usls` as a possible shortcut for model pipelines. Use the CPU provider by default
  and the **DirectML** provider when it is available. *Superseded by ADR 0002: CPU only for now.*
- The pose model is **RTMO** (one-stage, multi-person, 17 COCO keypoints, Apache-2.0). RTMPose is the fallback if
  accuracy requires a top-down approach. *Superseded by ADR 0002: top-down YOLOX + RTMPose.*
- **ffmpeg** and **yt-dlp** run as sidecar executables. We spawn processes instead of linking native libraries.
- **Tauri v2** for the desktop app. The UI is TypeScript/HTML/CSS: `<video>` keeps audio and video in sync
  and HTML/CSS makes the overlays easy. The engine sends the UI small events only (poses, judgements, scores).
- Python is not used in the product. It may appear only in throwaway research notebooks, outside the main build.

## Consequences

- Positive: one small native app, predictable latency, GPU use on integrated graphics through DirectML,
  and a type system that makes the domain model explicit and testable.
- Negative: slower early prototyping than Python, and fewer ready-made examples. We must validate
  `ort`/`usls` with RTMO on Windows early (see the pose estimation spike issue).
- Risk: `ort` 2.x is still published as release candidates. We pin exact versions.
- The development machine needs the Rust toolchain with MSVC build tools, Node.js (for the Tauri UI), ffmpeg and yt-dlp.

## References

- ort: https://github.com/pykeio/ort
- usls: https://github.com/jamjamjon/usls
- RTMO / RTMPose (MMPose): https://github.com/open-mmlab/mmpose
- Tauri: https://tauri.app
