# ADR 0013 — Candidates are shown by a snapshot cut on demand from the prepared video, held in memory only

- **Status:** Accepted
- **Date:** 2026-12-24

## Context

When the reference video shows several people, the ready screen asks the teacher whom the
players follow. Each candidate was an animated skeleton drawn from a few of their poses. In a
hands-on test the teacher could not tell who was who: skeletons all look alike, and what
identifies a person is their clothes, their hair and where they stand. The picker should show a
picture of each person.

Constraints:

- The app keeps **pose data only**, never the video (ADR 0004, ADR 0008): no frame of the video
  may be stored, next to the cast or anywhere else.
- The local copy of the video exists only while it is prepared: it is downloaded again for each
  preparation, and deleted when discarded or when another video is prepared.
- The production CSP allows images from the app and `data:` URLs only, and the asset protocol
  serves only the video cache, which must hold nothing but videos (ADR 0011).
- The cast knows only its candidates (at most 6): other people in the frame are not tracked.
- A school laptop decodes video slowly; the ready screen must stay responsive.
- Brief candidates (ADR 0012) are hidden until the teacher asks to show everyone; the picture must
  not depend on which candidates are shown.

## Decision

1. **A candidate snapshot is cut from the prepared video on demand.** A new command,
   `load_candidate_snapshot({ videoSourceId, trackId })`, cuts the picture when the UI asks for it
   and answers it as a `data:image/jpeg;base64,…` URL with an optional highlight. The engine keeps
   nothing: no cache, no file, no log of the picture. The UI asks for the candidates one at a
   time, the offered ones first (best ranked first) and the brief ones last, only while the
   ready screen shows and only when there are several candidates, and holds the answers in
   memory for the prepared video: kept across rounds of the
   same video, forgotten when another video is prepared or the video is discarded. Leaving the
   ready screen stops the loading; coming back loads what is missing.
2. **The rule is pure and lives in the `choreography` crate.** `SnapshotMoment` chooses, among
   the candidate's poses with at least 10 reliable keypoints and a body box with an area, the one
   that is (in order of preference) clear of the other candidates (none covers more than a tenth
   of its body box at that timestamp), inside the candidate's own dance segments, at least 0.02
   frame heights from every edge of the frame, with the most reliable keypoints, the least
   covered, the largest, and the earliest. The dance segments are those of the choreography the
   candidate would have as the reference dancer (`Cast::choreography_of`), so that a candidate's
   snapshot does not change when the teacher picks someone else. `SnapshotCrop` is a 3:4 portrait
   box centred on the body box, 1.3 times its height or width (whichever needs more), at least a
   quarter of the frame tall, no larger than the frame, and moved inside the frame, never shrunk,
   so that a person partly off screen stays in the picture at its edge. `SnapshotHighlight` is
   the body box (grown by 0.08 of its height) in shares of the picture, given only when another
   candidate's body box reaches into the crop.
3. **ffmpeg cuts it behind a port.** The `SnapshotTaker` port (`choreography`) reads the frame size
   and takes the picture at a timestamp and crop; `take_candidate_snapshot` orchestrates it. The
   media adapter `FfmpegSnapshotTaker` reads the size with ffprobe (swapping the sides of a video
   recorded on its side, as ffmpeg turns it upright), then runs ffmpeg with `-ss` before the
   input (a quick, exact seek counting from the start of the file, like the frame decoder),
   `crop=…,scale=-2:240`, one frame, MJPEG to `pipe:1`. It never writes a file. `SnapshotPicture`
   checks the output like a video thumbnail (the JPEG header reading is shared): a complete JPEG
   of at most 480 pixels a side and 48 KiB; ffmpeg is stopped past that.
4. **The video outlives the snapshots cut from it, which are cancelled when it goes.** The
   prepared video is held in an `Arc`, shared with a snapshot being cut, so that discarding it
   never deletes the file under ffmpeg: it is deleted when the last holder lets go. Discarding,
   preparing another video, deleting the prepared one from the library, starting a round and
   shutting down cancel the snapshots in flight, which then answer none. No snapshot is cut while a
   preparation or a round runs.
5. **The skeleton stays the fallback.** The card shows the animated skeleton while the snapshot
   loads, and keeps it when there is none (no video, no snapshot moment, ffmpeg missing or
   failing, a picture the web view cannot show). The picker stays usable throughout. With a
   highlight, the UI frames the candidate and dims the rest of the picture with CSS, placing the
   frame through the CSSOM (the CSP forbids inline style attributes).

## Consequences

- The teacher recognises each person by their look. A snapshot is a crop of a frame of a
  third-party video the teacher already downloaded: it exists only in the app's memory while the
  video is prepared, and is never committed, stored or sent anywhere.
- Opening the ready screen costs one ffprobe and one ffmpeg run per candidate, one at a time:
  about 0.1–0.4 s each on the development laptop, a few KiB of memory each.
- People who are not candidates (the audience, a poster dropped by the ranking) are unknown to the
  rule: a snapshot may show them, and they never trigger the highlight.
- The moment comes from the sampled timeline (10 fps), and ffmpeg seeks to the nearest frame at or
  after it, so the crop may be a frame off a fast-moving person; the margin absorbs it.
- A video without a readable frame at the moment, or a build without ffprobe, falls back to the
  skeletons.
