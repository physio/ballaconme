# Domain model

This document defines the **ubiquitous language** and the **bounded contexts** of Ballaconme.
Code, issues and discussions use these terms. Add a term here before using it in code.

## Ubiquitous language

| Term | Meaning |
|---|---|
| **Keypoint** | A body landmark (e.g. left wrist) with a 2D position in normalized image coordinates and a confidence in [0, 1]. We use the 17 COCO keypoints. |
| **Pose** | The set of keypoints of one person at one instant. |
| **Joint angle** | The angle at a joint (elbow, shoulder, hip, knee) or a limb's orientation relative to the torso. It does not depend on body size, distance or position in the frame. |
| **Mirroring** | Swapping left and right, and flipping horizontally. It is applied to a reference when players are expected to copy it like a mirror. |
| **Reference video** | The video the teacher provides. It is identified by its source (URL or local recording). The app never keeps it once processing is done. |
| **Reference dancer** | The person in the reference video whom the players copy. The teacher chooses one when several people appear. |
| **Choreography** | The time-ordered sequence of poses of a reference dancer, with timestamps on the video timeline. It is the persisted result of processing a reference video. |
| **Dance segment** | A time interval of the choreography in which the reference dancer is visible and dancing. Intros, outros, title cards and pauses fall outside dance segments and are never scored. |
| **Move** | A short scoring unit inside a dance segment, about one beat or 0.5–1 s long. Each move is judged once per player. |
| **Player** | A student taking part in a round. |
| **Player slot** | How a player is identified in the camera frame: a zone (left or right) or a bib colour. |
| **Lag tolerance** | The time window during which a player's pose may still match the reference, because imitating always comes slightly late. |
| **Pose similarity** | A score in [0, 1] comparing a player's joint angles with the reference ones. Each joint is weighted by importance and confidence. |
| **Judgement** | The verdict on one move for one player: PERFECT, GOOD, OK or MISS. |
| **Score** | The points a player has accumulated in a round. |
| **Streak** | The number of consecutive moves judged GOOD or better. |
| **Round** | One play-through of a choreography by a set of players, from countdown to results. |

## Bounded contexts

```
                 ┌──────────────────────┐
                 │  body (shared kernel)│  Keypoint, Pose, JointAngles, Mirroring
                 └──────────┬───────────┘
          ┌─────────────────┼──────────────────┐
          ▼                 ▼                  ▼
┌──────────────────┐ ┌──────────────┐ ┌──────────────────┐
│  choreography    │ │   scoring    │ │     session      │
│ ReferenceVideo   │ │ PoseSimilar. │ │ Round, Player,   │
│ ReferenceDancer  │ │ LagTolerance │ │ PlayerSlot,      │
│ Choreography     │ │ Judgement    │ │ lifecycle        │
│ DanceSegment,Move│ │ Score,Streak │ │                  │
└────────┬─────────┘ └──────────────┘ └────────┬─────────┘
         │ ports                                │ ports
         ▼                                      ▼
┌─────────────────────────────────────────────────────────┐
│ media (infrastructure adapters)                         │
│ VideoSource (yt-dlp), FrameDecoder (ffmpeg),            │
│ Camera, PoseEstimator (ONNX Runtime / RTMO)             │
└─────────────────────────────────────────────────────────┘
```

- **body** is a shared kernel: small, stable and pure. Changing it affects every context.
- **choreography** turns a reference video into a choreography. It depends on the `PoseEstimator` and `FrameDecoder` ports.
- **scoring** is pure domain logic. It knows nothing about cameras or videos.
- **session** coordinates a round: it feeds live poses and the playback time into scoring and emits events to the UI.
- **media** holds the adapters that implement the ports. Only this layer talks to ONNX Runtime, ffmpeg, yt-dlp and the camera.

## Invariants (initial list)

- Keypoint coordinates are finite, and confidence lies in [0, 1].
- A choreography's timestamps strictly increase.
- Dance segments do not overlap and lie inside the video duration.
- A move belongs to exactly one dance segment.
- A player is judged at most once per move.
- A round has 1 to 4 players, and their player slots are distinct.
