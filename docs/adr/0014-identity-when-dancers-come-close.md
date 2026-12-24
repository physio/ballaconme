# ADR 0014 — Keep each dancer's track when two dancers come close

- **Status:** Accepted
- **Date:** 2026-12-24

## Context

In a hands-on test with a video of two dancers (220 s, prepared with track stitching, ADR 0009),
the picker offered three candidates. The stored cast (pose data only) told what happened when the
two dancers came close, around 207 s:

1. For 2–3 frames the pose estimator returned a single, unsure pose spread over both dancers
   (its body box from x 0.54 to 1.26, 10 reliable keypoints, confidence 0.32), most of its
   keypoints on the dancer on the left. It went to her track.
2. The dancer on the right was not found in those frames, and her track jumped about half the
   frame to a weak copy of the dancer on the left (fewer reliable keypoints, 0.11–0.14 body sizes
   from her: just beyond the duplicate radius of 0.1).
3. The dancer on the right, found well again, started a new track.
4. The old track kept the weak copy for 0.5 s more, at the same time as the new track. Track
   stitching rightly never joins two tracks seen at the same time with poses that are not
   duplicates, so the dancer on the right stayed split, and her last 13 s were a third candidate.

Coordinates are normalised by the frame height, so x runs to about 1.78 in a 16:9 video; every
limit below is in body sizes or relative to the people involved, never in frame widths.

Stored casts keep the tracker's output, so a tracker change only helps new extractions: stored
casts must be fixed where they are already fixed for ADR 0009, in track stitching on load.

## Decision

Four rules, each with explicit, validated limits and documented defaults (`docs/domain.md`).

1. **Claim ratio** (`ClaimRatio`, 2 by default), in person tracking. A person within the match
   distance of a track is claimed by it when they are at least twice as near to it as to another
   track; only the claiming track may take them, even when it takes someone else in that frame.
   This is the tracker gate the issue asked for, relative to body sizes: a track never jumps to a
   pose that lies by another person, even when that pose is the only one left. Two people who
   cross are about as near to both tracks, and keep their own; a dancer found again beside
   someone is still nearer to her own track.
2. **Merged poses** (`MergedPoses`, `MergedPoseLimits`), in person tracking. A pose is a merged
   pose of two people found in the same frame or seen within the **merge window** (0.5 s) before
   it when its body box holds both their centres and is at least the **merge width ratio** (2)
   times as wide as the wider of theirs, neither of their boxes holds the other's centre, and it
   is a worse pose than either. A merged pose is dropped: it never moves a track onto the place
   between two people. Being worse than both is what keeps a real dancer in front of two others
   from being dropped.
3. **Weak duplicates** (`WeakDuplicateLimits`), part of the duplicate pose rule, so person
   tracking suppresses them and stitching accepts them where two tracks share a frame. A pose
   with fewer reliable keypoints than another, at least 90 % of its body box inside the other's,
   and at least half of the shared landmarks within 0.2 body sizes is the same person found
   twice. Two people shoulder to shoulder are as near, but their body boxes stick out of each
   other and they are found about as well. On the stored casts the rule finds the copy above in
   its 5 frames, and one frame of a 6-dancer group video where a track jumps onto a weak copy in
   the same way; no other pair of poses.
4. **Ghost parts**, in track stitching (`StitchingLimits::max_ghost`, the **ghost limit**, 1 s).
   A **track jump** is two consecutive poses of a track farther apart than a hand-over may be.
   The poses after a track's last jump (ghost tail) or before its first one (ghost head) are a
   ghost part when they span at most the ghost limit and each has fewer reliable keypoints than
   the pose across the jump. Before joining, a ghost part that keeps its track from being joined
   to another is split off as a track of its own, with a new track id after all others; ranking
   then drops it, or stitching joins it to the person it copied. It is never trimmed when its
   track could be joined to another track with it but not without it. Splitting at every jump
   would cut real tracks: dancers make track jumps in fast moves (0.4–0.6 body sizes in 0.1 s in
   the stored casts), so only the weak, short ends that block a join are split off. Two tracks
   still join only if, without their ghost parts, they are never on screen at the same time
   except as duplicates.

Stored casts need nothing new: `obtain_cast` and the library already pass them through
`TrackStitching::stitch_cast`, which now trims blocking ghost parts, so a cast is fixed, ranked
again and saved once on its next load, with the teacher's reference dancer mapped to the joined
track.

## Alternatives considered

- **A fixed cap on the match distance.** The jump was 0.6–0.7 body sizes after a 0.2 s gap,
  within the ordinary gate; dancers move that far in fast moves too. A cap low enough to stop it
  splits real tracks.
- **Scaling the duplicate radius with the confidence difference.** The copy and the dancer were
  both unsure in those frames (mean confidence about 0.35 against 0.44); the difference is small
  and noisy. The body box containment and the number of reliable keypoints tell them apart better.
- **Tracking stored casts again from their poses.** It would apply the new tracker to old casts,
  but renumber every track, lose the short tracks ranking dropped, and could change casts that
  are fine; stitching changes only what it joins.
- **Removing merged poses from stored tracks in stitching.** The merged poses of a stored track
  were measured against people whose own boxes were already stretched by earlier merges, so the
  rule finds them unreliably there; they cost the dancer on the left 3 wrong poses, not a
  candidate, and new extractions drop them in the tracker.

## Consequences

- On the stored cast of the hands-on test: 3 candidates become 2, the dancer on the right covers
  96.0 % of the sampled frames (5.3–220.1 s, was 90.3 % and 5.9 %), the one on the left 95.5 %
  as before, and the teacher's choice (the late track) maps to the joined one. Stitching the
  result again changes nothing. The single-dancer cast of ADR 0009 stays 1 candidate at 98.5 %;
  two stored group casts (6 candidates each) are unchanged.
- Replaying the stored poses through the new tracker, the same video gives 2 tracks and 2
  candidates (96.3 % and 95.0 %) with no stitching needed, where the old tracker gave 3; the
  replay also keeps the dancers' identities at 130 s, where the old tracker swapped them.
- The tracker still swaps the two dancers once around 71 s: for almost a second the estimator
  finds only merged poses there, and the first one is not twice as wide as the dancer on the
  right, whose own box was stretched by her arm. The stored casts keep the swaps their tracker
  made. This needs appearance or a longer view of the motion, not a tighter limit.
- A person found only as a weak copy inside someone else's body box is suppressed; such a person
  is mostly hidden anyway.
- The defaults are tuned on few videos and are a first guess, as in ADR 0009 and ADR 0012.
