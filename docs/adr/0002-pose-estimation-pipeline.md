# ADR 0002 — Pose estimation pipeline: top-down YOLOX + RTMPose on the CPU

- **Status:** Accepted. Item 6 (models downloaded on first run) is superseded by [ADR 0029](0029-windows-installer.md): the installer ships them, and the download is the fallback
- **Date:** 2026-12-23
- **Supersedes:** the pose model and execution provider choices of [ADR 0001](0001-language-and-stack.md)

## Context

ADR 0001 chose **RTMO** (one-stage, multi-person) as the pose model and the **DirectML** execution provider when
available, with RTMPose as the fallback. The pose estimation spike ([research 0001](../research/0001-pose-estimation-spike.md),
issue #3) measured both options on the target hardware (i7-1185G7, Intel Iris Xe, no dedicated GPU) and on the
videos the students actually use.

The key findings:

| Pipeline | Provider | 1–2 people | 7 people | Live webcam |
|---|---|---|---|---|
| RTMO-s (fixed 640×640 input) | CPU | 125 ms | 142 ms | not tested |
| RTMO-s | DirectML | 84 ms | 85 ms | 11 fps, growing backlog |
| YOLOX-nano + RTMPose-s | **CPU** | **31 ms** | 72 ms | **23 fps** |
| YOLOX-nano + RTMPose-s | DirectML | 72 ms, stalls up to 3.8 s | 187 ms | not tested |

- RTMO's only available ONNX export has a **fixed 640×640 input**, so it cannot be made cheaper without re-exporting it.
- DirectML **recompiles** the pose model every time the number of people changes, which causes multi-second stalls.
- Keypoint confidence is **not comparable across models**: RTMO reports about 0.8 and RTMPose 0.6–0.8 on the same dancers.
  Joint angles from two different models also differ systematically.
- Both pipelines give clean skeletons on real dancers. YOLOX-nano misses small or partly occluded people, which matters
  for the reference video (a small game coach in an inset, a group of 7), not for players standing in front of the camera.

## Decision

1. **Top-down pipeline** for all pose estimation: a **YOLOX** person detector, then **RTMPose** (SimCC head,
   17 COCO keypoints) on every person crop. All crops of a frame are batched into one pose call.
2. **The same pose model for the reference and the players** (RTMPose-s to start with), so that systematic model
   differences cancel out when poses are compared. Confidence thresholds belong to that model and are configured
   together with it.
3. **The detector differs by use**, because speed matters only live:
   - *live players*: YOLOX-nano, and later the detector runs only every few frames while each player's crop follows
     their previous keypoints;
   - *reference video*: YOLOX-tiny with a lower detection threshold, to find small and partly occluded dancers.
4. **CPU execution provider by default.** DirectML is not shipped for now. It may be revisited (with a fixed batch
   size, or OpenVINO instead) if a target laptop proves too slow.
5. **RTMO is not used.** The `PoseEstimator` port does not change: it still returns the poses found in a frame,
   so the pipeline stays an adapter detail.
6. Models come from the MMPose / MMDetection ONNX exports (Apache-2.0). They are downloaded on first run and
   never committed.

## Consequences

- Positive: live tracking reaches about 25 fps with 1–2 players on a CPU-only school laptop, with headroom for 4.
  No `DirectML.dll` to ship and no recompilation stalls.
- Positive: comparing poses from a single model makes pose similarity and confidence thresholds meaningful.
- Negative: two models to download and manage instead of one, and the pose cost grows with the number of people.
  For the reference video this only lengthens offline processing (a group of 7 costs about 72 ms per frame).
- Negative: we write the top-down pre- and post-processing ourselves (crop, affine warp, SimCC decoding).
  The spike already has a working version to start from.
- Risk: a weaker school laptop may not reach real time with 4 players. Mitigations, in order: run the detector less
  often, sample the camera at a lower rate, then revisit GPU providers.
- Issue #8 (pose estimator adapter) implements this pipeline instead of RTMO.

## References

- Research 0001: [pose estimation spike](../research/0001-pose-estimation-spike.md)
- RTMPose: https://github.com/open-mmlab/mmpose/tree/main/projects/rtmpose
- YOLOX: https://github.com/Megvii-BaseDetection/YOLOX
