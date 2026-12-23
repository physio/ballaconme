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
    storage/         choreography store (versioned JSON files)
apps/
  desktop/           Tauri app (Rust side + TypeScript UI), planned
docs/
```

Dependencies point inwards: `adapters` → `core`; inside `core`, `session` → `scoring`, `choreography`; `scoring` → `choreography`, `body`.
Internal dependencies are declared only once they are used.

The purity of `crates/core` is enforced by Clippy (`crates/core/clippy.toml`). Using file, network, process
or clock APIs there fails CI. Time is always passed in, never read.

## Choreography extraction and storage

- `ChoreographyExtractor` (application service in `choreography`) probes the reference video, decodes it at the
  sampling rate (10 fps by default), runs the pose estimator on each frame and lets a reference dancer selector
  pick one pose per frame. A frame without the reference dancer becomes a gap. It reports extraction progress
  and stops at the first failure or when cancelled.
- 10 fps gives 5 to 10 pose samples per move (0.5–1 s) and a 100 ms grid, finer than the lag tolerance, while a
  3-minute video costs about 1 800 pose estimations (roughly 1–2 minutes on a CPU-only laptop, see ADR 0002)
  instead of three times as many at the native frame rate.
- `obtain_choreography` (use case) returns the stored choreography of a video source id when there is one with
  the same sampling rate, and otherwise extracts and stores it. Store failures never prevent playing: they are
  reported next to the choreography.
- The `storage` adapter crate writes one JSON file per video source id. It is separate from `media`, which wraps
  external tools and devices, because it only needs the file system and serde, and keeps serde out of the core
  crates: the JSON shape lives in DTOs in the adapter. The file carries a `format_version`; a file with an
  unknown version or that breaks the choreography's invariants is rejected with a clear error, and the use case
  then extracts the choreography again and replaces the file. Files hold pose data only.

## Pose comparison (first approach)

1. Compute joint angles for both poses. Low-confidence keypoints get a low or zero weight.
2. Optionally mirror the reference.
3. Split each dance segment into moves of a fixed move length (beat-based splitting comes later).
4. A player pose at time *t* may match a reference pose at time *r* when *r* ≤ *t* ≤ *r* + lag tolerance. For
   each reference pose of a move, keep the best similarity with the player poses in its window, so that a
   player who is consistently late, within the lag tolerance, loses nothing.
5. Average these over the move's reference poses into the move similarity and map it to a judgement with
   thresholds. A move can be judged once the playback passes its end plus the lag tolerance. The judgement
   updates the player's scorecard: score, streak and best streak.

## Dance segment detection (first approach)

Score only where the reference dancer is visible and moving:

- *visible*: the reference dancer is detected with enough confident keypoints;
- *moving*: keypoint motion energy over a short window is above a threshold;
- smooth the result (minimum segment length, gap filling), and let the teacher adjust the start and end by hand.

Motion is measured in body sizes per second, so it does not depend on how far the dancer stands
from the camera. Short dance pauses are filled in, so that a frozen pose that belongs to the
choreography does not split a segment. The teacher's dance trim overrides detection. The default
settings are a first estimate, to be tuned on real videos. See `docs/domain.md` for the terms.

Before the first dance segment the UI shows a "get ready" countdown instead of scoring.

## Round lifecycle (one player)

`Round` (application layer in `session`) coordinates the round of one player. It is a plain value: it never
reads a clock or a camera, and returns the round events each call causes, which the desktop app forwards to the
UI. Returning events, rather than pushing them into an event sink port, keeps the round free of I/O and lets
tests read the events directly.

```
            countdown over           pause / resume
 Countdown ───────────────► Playing ◄──────────────► Paused
     │                       │   │                    │  │
     │                       │   └────► Finished ◄────┘  │   every move judged or skipped,
     │                       │                           │   or the video ended
     │                       ▼                           │
     └──────── stop ──────► Stopped ◄────────────────────┘   stop

 Playing and Paused also accept a seek, which keeps the phase.
```

- **Inputs.** The caller reports the time elapsed since the countdown began, the playback time owned by the UI,
  and the player's poses, already timestamped on the playback timeline by the live pose pipeline. These reports
  come from independent streams that may race with the teacher's commands, so a report that does not fit the
  round phase is ignored. Commands (pause, resume, seek, end of playback, stop) are checked, and rejected in a
  phase that does not accept them.
- **Judging.** The dance segments are split into moves when the round is set up. A round with no dance segment
  refuses to start: the teacher sets a dance trim instead. Player poses are buffered while their move may still
  be judged; each move is judged once the playback passes the end of its lag-tolerance window, or reaches the end
  of the video, and the judgement is recorded on the scorecard. Poses that can no longer match a move left are
  dropped, so the buffer holds at most a move and its lag window.
- **Seeking.** A seek, explicit or a playback time that goes backwards, judges at once the moves fully played
  before it, skips the moves it jumps over or into, and drops the buffered poses. Moves already judged stay
  judged and are never judged again, even when played again; a skipped move leaves the score and streak as they
  are. A forward jump of the playback time without a seek counts as played.
- **End.** The round finishes, with its results, once every move is judged or skipped, or when the UI reports the
  end of the video. Stopping keeps the scorecard so far, without results.
