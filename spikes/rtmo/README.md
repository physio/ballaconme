# Pose estimation spike (issue #3)

Throwaway benchmark tool, outside the main workspace and not built in CI.
Results are in [docs/research/0001-pose-estimation-spike.md](../../docs/research/0001-pose-estimation-spike.md).

It compares two pipelines through ONNX Runtime (`ort`), on the CPU or on DirectML:

- `rtmo`: one-stage multi-person RTMO, with a fixed 640×640 input.
- `topdown`: a YOLOX person detector plus RTMPose on each person crop, batched.

## Setup (local only, nothing is committed)

Download the models from the [MMPose ONNX SDK releases](https://github.com/open-mmlab/mmpose/tree/main/projects/rtmo)
into `cache/models/<name>/end2end.onnx`, e.g. `rtmo-s`, `yolox-nano`, `yolox-tiny`, `rtmpose-s`, `rtmpose-m`.
Download sample videos with yt-dlp into `cache/videos/`.

## Usage

```sh
cargo build --release
# Video: timeline, timings, snapshots with skeletons in cache/spike/...
rtmo-spike --ffmpeg <ffmpeg.exe> --provider directml video cache/videos/<id>.mp4 --width 1280 --height 720
rtmo-spike --pipeline topdown --det-model cache/models/yolox-tiny/end2end.onnx video ...
# Webcam: timings only, frames are never stored
rtmo-spike --pipeline topdown --provider directml camera --seconds 15
```
