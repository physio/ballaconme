# Domain model

This document defines the **ubiquitous language** and the **bounded contexts** of Ballaconme.
Code, issues and discussions use these terms. Add a term here before using it in code.

## Ubiquitous language

| Term | Meaning |
|---|---|
| **Landmark** | One of the 17 COCO body points: nose, eyes, ears, shoulders, elbows, wrists, hips, knees and ankles. Left and right are the person's own sides, not the image's. |
| **Keypoint** | A landmark's 2D position in normalized image coordinates, with a confidence in [0, 1]. Normalized image coordinates divide *both* axes by the frame height, with the origin at the top-left and y pointing down, so that angles are not distorted. A keypoint may lie slightly outside the frame. |
| **Confidence threshold** | The minimum confidence for a keypoint to be **reliable**. It belongs to the pose model (see ADR 0002). A keypoint with zero confidence is never reliable. |
| **Pose** | The keypoints of all 17 landmarks of one person at one instant. |
| **Joint angle** | The angle at a joint (shoulder, elbow, hip, knee) between the two body segments that meet there, in [0°, 180°]. 180° is a straight limb. |
| **Torso axis** | The direction from the midpoint of the shoulders to the midpoint of the hips. |
| **Limb orientation** | The signed angle of a limb segment (upper arm, forearm, thigh, shin) relative to the torso axis, in (−180°, 180°], positive clockwise as seen in the image. A limb hanging along the torso is at 0°. |
| **Joint angles** | All joint angles and limb orientations of a pose. They do not depend on body size, distance or position in the frame. |
| **Unknown angle** | A joint angle or limb orientation that cannot be measured, because a keypoint it needs is not reliable or a segment has zero length. It is never guessed. |
| **Mirroring** | Swapping left and right, and flipping horizontally about the pose's own vertical centre line, so that the mirrored pose stays where it was in the frame. Joint angles keep their values but change sides, and limb orientations change sides and sign. Mirroring twice gives back the original. It is applied to a reference when players are expected to copy it like a mirror. |
| **Reference video** | The video the teacher provides. It is identified by its source (URL or local recording). The app never keeps it once processing is done. |
| **Video URL** | The web address (http or https) the teacher pastes to identify a reference video. |
| **Video source** | Where the app gets a local, temporary copy of a reference video from a video URL. The copy is deleted once processing is done, or at the end of the round when the teacher keeps the video to play it. |
| **Download progress** | How many bytes of the current file a video source has received, and the total when it is known. A video may arrive as several files (picture and sound), so the progress can start again from zero. |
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
│ Camera, PoseEstimator (ONNX Runtime, YOLOX + RTMPose)   │
└─────────────────────────────────────────────────────────┘
```

- **body** is a shared kernel: small, stable and pure. Changing it affects every context.
- **choreography** turns a reference video into a choreography. It depends on the `VideoSource`, `FrameDecoder` and `PoseEstimator` ports.
- **scoring** is pure domain logic. It knows nothing about cameras or videos.
- **session** coordinates a round: it feeds live poses and the playback time into scoring and emits events to the UI.
- **media** holds the adapters that implement the ports. Only this layer talks to ONNX Runtime, ffmpeg, yt-dlp and the camera.

## Invariants (initial list)

- Keypoint coordinates are finite, and confidence lies in [0, 1].
- A pose has exactly one keypoint per landmark.
- Angles are finite and lie in (−180°, 180°].
- A choreography's timestamps strictly increase.
- Dance segments do not overlap and lie inside the video duration.
- A move belongs to exactly one dance segment.
- A player is judged at most once per move.
- A round has 1 to 4 players, and their player slots are distinct.
