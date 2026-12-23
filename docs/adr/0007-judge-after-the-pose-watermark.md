# ADR 0007 — Judge a move after the pose watermark, within a bounded judging delay

- **Status:** Accepted
- **Date:** 2026-12-23

## Context

Poses are stamped with the playback timestamp of their capture instant, but they reach the round
only after the live pose pipeline has estimated them: the capture-to-pose latency. A move was
judged as soon as a `timeUpdate` report passed the end of its lag-tolerance window, so the poses
captured inside the window that were still in the pipeline were dropped, and the move could be
judged MISS unfairly. In a release build the latency is 20–50 ms and the loss was rare; in an
unoptimized development build it reached hundreds of milliseconds (#63). The same loss happened
at the end of the video, whose `ended` report judged every move left at once and stopped the
playback clock, so that the last frames lost their timestamps, and at a pause, which made the
round ignore the poses captured just before it.

Two ways to wait for the poses in flight:

1. **A judging delay derived from the measured latency**: judge at the reported playback time
   minus the latency, bounded.
2. **A watermark**: judge once the round has received a frame captured after the window's end,
   with a bounded fallback.

## Decision

1. **Pose watermark.** The round session moves the round's pose watermark to the timestamp of
   every camera frame whose live poses reach it, after adding the players' poses, whether anyone
   is in view or not (`Round::advance_pose_watermark`). The pipeline delivers frames in capture
   order (one estimation thread, newest frame only, capture instants that never go back), so no
   pose captured before the watermark can still come.
2. **A move is judged** once the playback, as the UI reports it, **and** the pose watermark have
   both passed the end of its lag-tolerance window (or the end of the video). It is judged as soon
   as the second of the two happens: a `timeUpdate` report or a frame. Requiring the reported
   playback too keeps a playback clock that runs ahead of a stalled `<video>` from judging moves
   that were not played.
3. **Bounded fallback.** When no frame comes (a stalled or failed camera), a move is judged once
   the reported playback has passed its window by `Round::MAX_JUDGING_DELAY` (1 s). Judgements
   come at most 1 s of playback late, whatever the camera does.
4. **Pauses.** A paused round still takes the poses captured before the pause and moves its
   watermark, so a move whose last poses come out during the pause is judged then.
5. **End of the video.** The round session no longer ends the round's playback on the `ended`
   report: it ends the playback span of the clock there (frames captured before keep their
   timestamp) and calls `Round::end_playback` once a frame captured after the end comes out, after
   `MAX_JUDGING_DELAY` of monotonic time (the round runner ticks it), or at once when the camera
   is stalled or failed. Playback reports are ignored meanwhile.
6. **Seeks** still judge at once the moves fully played before them and reset the watermark: the
   frames captured before a seek have no timestamp, and a seek is a deliberate jump by the
   teacher.
7. The core stays pure: the round only sees timestamps; monotonic time is read by the desktop
   app's round session, through the shared playback clock.

## Alternatives considered

- **A judging delay from the measured latency.** It needs a latency estimate in the core and
  still guesses: a frame slower than the estimate is lost, and a generous margin delays every
  judgement for nothing. The watermark is exact and waits only as long as needed.
- **A fixed judging delay** (about 50 ms, as `architecture.md` suggested). Enough for release
  builds, not for slower machines or development builds.
- **Judge on the watermark alone.** Judgements would come up to one `timeupdate` interval
  (about 250 ms) earlier, but a playback clock running ahead of a stalled video could judge
  moves that were never played.

## Consequences

- No pose captured inside a move's window is lost to the pipeline's latency, up to 1 s of it.
  Judgements come as soon as the last pose is in, typically a frame interval after the window
  ends.
- With a stalled camera, judgements come 1 s of playback later than before, and `finished` up to
  1 s after the end of the video.
- `moveJudged` may now arrive while the round is paused, and `finished` after the `ended` report
  is answered.
- Frames that the pipeline drops on purpose (frame dropping) never hold judging back: a later
  frame moves the watermark past them.
