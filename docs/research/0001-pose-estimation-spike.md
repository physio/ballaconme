# Research 0001: Pose estimation spike

- **Issue:** #3
- **Date:** 2026-12-22
- **Tool:** [`spikes/rtmo`](../../spikes/rtmo) (throwaway, not part of the product)

## Question

Is pose estimation through ONNX Runtime (Rust, `ort`) accurate and fast enough, on a laptop without a dedicated GPU, for:

1. extracting the choreography from the videos students actually use (offline), and
2. tracking 2–4 players from the webcam in real time?

## Setup

- **Machine:** Intel i7-1185G7 (4 cores / 8 threads), Intel Iris Xe (integrated), Windows 11. Similar to a school laptop.
- **Runtime:** `ort` 2.0.0-rc.15 (ONNX Runtime 1.31). Providers tested: CPU and DirectML on the Iris Xe.
- **Frames:** an ffmpeg sidecar decodes the video and pipes raw BGR frames, sampled at 10 fps for videos.
  For RTMO, ffmpeg also letterboxes the frames.
- **Pipelines compared:**
  - **RTMO** (`rtmo-s`, one-stage multi-person, 17 COCO keypoints). The available ONNX export has a **fixed 640×640 input**:
    "dynamic shape" applies to the batch only, so a smaller input is not possible without re-exporting the model.
  - **Top-down:** a YOLOX person detector (`nano` or `tiny`, 416×416) plus RTMPose (`s` or `m`, 256×192) on every
    person crop. All crops of a frame are batched into one pose call.
- **Videos** (kept locally, never committed):

| Id | Content |
|---|---|
| `tF8CtVyh--w` | Dance-game gameplay: a real dancer, sometimes in split screen with the game coach, sometimes with the game in a small inset. 5 min |
| `aEOgKkd-4mM` | Filmed competition final: 2 dancers on stage, the coach on a giant screen, posters of people, audience, camera cuts. 4 min |
| `cK-nxKOJUY8` | Dance school: 7 kids dancing in sync facing the camera, including floor work. 1 min |

## Results

### Speed (ms per frame, mean, after warm-up)

10-second clips. *Rasputin* has 1–2 people in frame (like a 2-player round), *Winx* has 7.

| Pipeline | Provider | Rasputin (1–2 people) | Winx (7 people) |
|---|---|---|---|
| RTMO-s | CPU | 125 | 142 |
| RTMO-s | DirectML | 84 | 85 |
| YOLOX-nano + RTMPose-s | **CPU** | **31** (detector 20 + pose 11) | 72 (23 + 50) |
| YOLOX-nano + RTMPose-s | DirectML | 72 (p50 30, stalls up to 3.8 s) | 187 (stalls up to 3.5 s) |
| YOLOX-tiny + RTMPose-s | DirectML | 47 | 95 |
| YOLOX-tiny + RTMPose-m | DirectML | 100 (stalls up to 3.7 s) | 265 (stalls up to 4.1 s) |

The DirectML stalls happen whenever the number of people changes. DirectML recompiles the pose model for every new
batch size. It could be avoided with a fixed batch size, but on the CPU the problem does not exist.

**Live webcam** (1280×720, 15 s, one person in front of the laptop):

| Pipeline | Provider | Inference | Frames processed |
|---|---|---|---|
| YOLOX-nano + RTMPose-s | CPU | 40 ms (p95 52) | **23 fps** |
| RTMO-s | DirectML | 87 ms (p95 100) | 11 fps. ffmpeg's camera buffer kept filling up, so latency grows |

**Full videos, offline** (RTMO-s, DirectML, 10 fps sampling):

| Video | Length | Processing time |
|---|---|---|
| Dance school | 65 s | 71 s |
| Competition | 235 s | 218 s |
| Gameplay | 298 s | 416 s |

Session start-up takes about 0.5 s for each model.

### Accuracy (visual inspection of snapshots every 10 s)

- **Real dancers facing the camera:** both pipelines give clean skeletons, including during fast moves.
- **Stylised game coach:** RTMO detects the coach and gives a plausible skeleton even in the small inset.
  YOLOX-nano misses the coach when it is small.
- **A group of 7 kids:** RTMO finds all of them. YOLOX-nano finds 4–6 at threshold 0.5 and misses dancers who are
  partly occluded or at the edge. During floor work with overlapping dancers, both pipelines mix up limbs.
- **False and duplicate detections:**
  - RTMO often reports the same person twice: up to 18 detections for 7 dancers.
  - Both pipelines detect people on **posters**, on the **giant screen** and in the **audience**.
    The wide shots of the competition reach 21 detections.
- **Keypoint confidence** is not comparable across models. RTMO reports about 0.8 and RTMPose 0.6–0.8 on the same dancers.

### Intros, outros and pauses

Motion energy separates dancing from not dancing clearly. Motion energy is the mean displacement of confident
keypoints between samples, normalized by body height, averaged over 5 s.

| Video | Not dancing | Dancing |
|---|---|---|
| Gameplay | 0.01 (intro 5–15 s, talking outro 260–298 s) | 0.04–0.07 |
| Competition | 0.01–0.02 (presentation 0–35 s) | 0.04–0.07 |

Dance segment detection (#10) based on motion energy looks feasible. Frozen poses inside a choreography still need
care: minimum gap length and smoothing.

## Conclusions

1. **Feasible on target hardware: yes.** A school-class laptop can do both jobs.
2. **Live tracking: use top-down (YOLOX-nano + RTMPose-s) on the CPU.** It reaches about 25 fps with 1–2 players,
   with headroom. RTMO is a **no-go for live**: 11 fps on the integrated GPU, a growing backlog, and its fixed
   640 input cannot be reduced.
3. **Choreography extraction:** both pipelines work. We should use **the same pose model for the reference and the
   players**, so that systematic model differences cancel out in the comparison. That points to RTMPose everywhere,
   with a stronger detector (YOLOX-tiny, lower threshold) for references, because there speed matters less.
4. **DirectML is not needed for now.** The CPU is fast enough for the top-down pipeline, and staying on the CPU
   avoids shipping `DirectML.dll` and the recompilation stalls. We can revisit it with a fixed batch size or OpenVINO if needed.
5. **Further speed-up for live:** run the detector only every few frames and derive each player's crop from their
   previous keypoints, as MediaPipe does. Then most frames only need about 2 × 6 ms of pose estimation.
6. **Reference dancer selection is essential (#11).** Posters, screens, audience and duplicates appear in real videos.
   We need tracking, static-detection filtering (posters do not move) and a choice by the teacher.
7. **Video categories:**
   - *easy*: a single dancer or a group facing a fixed camera;
   - *medium*: gameplay with a split screen or inset, handled by selecting the reference dancer;
   - *hard*: filmed competitions with camera cuts and audience, to be handled later (#22).

## Technical notes

- **ort 2.0.0-rc.15:** sessions need an explicit `Environment` (`ort::init().build()`), and execution providers live
  in `ort::ep`. Builder errors carry the builder and must be converted (`ort::Error::<()>::from`).
- **Models** come from the MMPose ONNX SDK, from download.openmmlab.com. RTMO and YOLOX expect BGR input with
  padding 114 and no normalization. RTMPose expects RGB normalized with the ImageNet mean and std, and its SimCC
  output is decoded at split ratio 2.0.
- **ffmpeg** as a sidecar process that pipes raw frames worked well for both files and the webcam (dshow).
  For live capture we must read faster than the camera delivers, or drop frames ourselves.
- **yt-dlp** warns that YouTube extraction needs a JavaScript runtime (Deno). This matters for packaging (#6, #28).
