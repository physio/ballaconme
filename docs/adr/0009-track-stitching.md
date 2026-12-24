# ADR 0009 — Suppress duplicate poses and stitch the tracks of one person

- **Status:** Accepted
- **Date:** 2026-12-23

## Context

ADR 0004 tracks everyone in a reference video and lets the teacher pick the reference dancer
among the candidates. In a hands-on test with a video of a single dancer (178 s), the ready
screen offered five candidates. The stored cast showed five tracks of the same person: same
place, same size, almost never at the same time. The proposed track missed the first 27.5 s, so
the choreography had gaps there and those moves were never scored.

What the stored poses tell (pose data only):

- Wherever two of those tracks have a pose in the same frame, the two poses are the **same
  person found twice**: their body boxes are 0.002–0.018 body sizes apart. The pose estimator
  sometimes reports a person twice; the extra pose starts a track of its own, and from then on
  the two tracks take turns, each one catching the dancer in some frames.
- The hand-overs between them are close: 0.02–0.1 body sizes, 0.1 s apart.
- Turns and spins swap left and right in the image. Matching compares same-named keypoints, so
  a spin adds about 0.25 body sizes to the match distance: within the gate of a lone dancer, but
  enough to lose them to a nearer track.

We also want the same mechanism to serve camera cuts later (#22), where one person reappears
elsewhere in the frame.

## Decision

1. **Duplicate poses are suppressed before tracking** (`DuplicatePoses`, pure). Two poses of a
   frame are duplicates when at least half of the landmarks reliable in both (at least 3) lie
   within 0.1 body sizes of each other, as they are or with left and right swapped; with fewer
   shared landmarks, when their body boxes overlap with an IoU of at least 0.7. Only the better
   pose is tracked: more reliable keypoints, then a higher total confidence. A keypoint-level
   test rather than a box IoU tells a dancer from a partial copy of them, and keeps two people
   side by side or one behind the other apart.
2. **Matching is mirror-tolerant.** The pose distance takes the smaller of the mean keypoint
   distance as is and with left and right swapped. The tracker keeps its gate and memory.
3. **Track stitching after tracking** (`TrackStitching`, pure), before candidate ranking. Two
   tracks are the same person when every frame where both have a pose holds duplicate poses,
   and every **hand-over** (a pose of one followed by a pose of the other, nothing between) lies
   within the **stitching limits** (`StitchingLimits`, a validated value object):
   - stitching gap: at most 3 s between the two poses;
   - stitching shift: a pose distance of at most 0.3 body sizes, plus 0.5 per second of the gap;
   - stitching size ratio: body sizes at most 2 times apart.

   Pairs are joined greedily, the one whose farthest hand-over is the nearest (relative to its
   allowance) first, until no pair is left; this is a fixed point, so stitching a stitched result
   changes nothing. The joined track keeps the smaller track id (the part seen first) and, where
   both parts have a pose, the better one. Checking every hand-over, not only the ends, matters:
   two people side by side whom the detector finds in turns would otherwise look like one
   person who keeps stepping aside.
4. **Fragments.** Candidate ranking already drops tracks shorter than the minimum screen time
   (2 s). Stitching runs before ranking, so a fragment of the dancer adds its poses to the
   dancer's track instead of being dropped, and the fragments left are other people. The
   picker offers only what ranking keeps; no new rule is needed.
5. **Stored casts are stitched again when loaded**, with no new format version. Stitching works
   on stored person tracks, and the cast keeps the candidates (every track of at least 2 s), which
   is where the duplicates of the hands-on test are. `obtain_cast` passes a stored cast through
   `TrackStitching::stitch_cast`: when candidates are joined, they are ranked again, the
   reference dancer becomes the joined track they are part of (the proposed candidate if that
   is no longer a candidate, which ranking cannot cause today), the reference mirroring, the
   title and the extraction time are kept, and the cast is saved again, once. A cast with
   nothing to join is returned as it is and not saved. The choreography library summarises each
   cast the same way, without saving, so its candidate count matches what preparing it gives.
   The teacher never has to analyse a video again for this fix.

## Alternatives considered

- **Bump the format version and extract again.** Simple, but it costs every stored video one to
  two minutes of processing again, and the stored tracks already hold what stitching needs. The
  tracks shorter than 2 s that ranking dropped are lost in old casts, but they were not
  candidates anyway.
- **A longer track memory or a wider gate.** It would bridge short losses, but not duplicates:
  the extra track would still start, and a wider gate makes two people who cross more likely to
  swap tracks.
- **Joining only tracks that never overlap.** The real tracks share frames as duplicates, so this
  would not have fixed the hands-on case; allowing a "brief" overlap of any poses would join two
  people who meet. Requiring every shared frame to be a duplicate is both stricter and more
  useful.
- **Appearance features (re-identification).** Out of scope for the same reasons as in ADR 0004:
  another model, image features, and we keep pose data only.

## Consequences

- On the hands-on cast: 5 candidates become 1, and the reference dancer covers 98.5 % of the
  sampled frames instead of 82.3 % (from 0.3 s instead of 27.5 s). A stored group video (six
  dancers side by side) is left unchanged.
- Stitching costs little: candidate pairs far apart in time are rejected at once, and only the
  pairs involving a joined track are measured again after each join.
- A person who leaves and another who takes their place within 3 s, close by and of a similar
  size, may be joined. Without appearance features they cannot be told apart; the gap and shift
  limits keep this rare.
- Camera cuts (#22) can reuse `TrackStitching` with their own `StitchingLimits` (a hand-over at
  a cut, with a wider shift and size ratio), once cuts are detected.
