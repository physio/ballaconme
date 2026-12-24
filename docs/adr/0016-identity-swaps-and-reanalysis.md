# ADR 0016 — Hold identities through merged stretches, repair swaps, and analyse again

- **Status:** Accepted
- **Date:** 2026-12-24

## Context

ADR 0014 keeps each dancer's track when two dancers come close for a frame or two. In a stored
cast of a video of two dancers it was not enough: twice (around 70–71 s and 129–130 s) the pose
estimator found the two only as one pose spread over both for about a second. During that
stretch one track followed the merged pose and the other coasted or was lost; when the two were
found apart again, nearest-first matching gave each track the other dancer. The two candidates
then swapped sides at 71.1 s and at 129.8 s: following "the dancer on the left" meant following
both dancers in turn, and loading the cast again (track stitching, ADR 0009) did not help, since
stitching joins split tracks but never splits or exchanges them.

Three things were needed: the tracker should not cause the swap, stored casts should have their
swaps undone, and the teacher should be able to extract a stored video again with the current
tracker without losing the choices made for it.

## Decision

Every new limit is a validated value object with a documented default (`docs/domain.md`).

1. **Hold tracks through ambiguous poses** (`HoldLimit`, 1.5 s by default, at most the track
   memory). An **ambiguous pose** lies between two tracks seen apart within the hold limit: its
   body box holds both tracks' expected centres (last centre moved on at the track's velocity),
   and it is a worse pose than the last pose of each. It could be either person or both, so
   neither track takes it: both coast and are **held**. A merged pose (ADR 0014) must be twice as
   wide as the people; an ambiguous pose need not be, which covers two dancers so close that the
   estimator finds them as one pose of ordinary width.
2. **Optimal assignment** in person tracking. The matches of a frame are made at once by the
   Hungarian algorithm: as many matches as possible, then the smallest total pose distance.
   After a hold, nearest-first matching lets the first track take whichever dancer is nearest to
   its prediction, leaving the other track the wrong one; the optimal assignment gives both
   their dancers back by position. The claim ratio and the match distance still forbid pairs
   before the assignment.
3. **Swap repair** (`SwapRepair`, `SwapLimits`), run by track stitching before joining, so it
   fixes stored casts on load like ADR 0009 and 0014 do. Two tracks seen apart at two consecutive
   moments (**swap anchors**) no more than the **swap window** (1.5 s, at most 3 s) apart, with a
   pose in between spread over both people, made an **identity swap** when:
   - each track's pose before, moved on at its velocity (measured over the half second before),
     is nearer to the other track's pose after than to its own;
   - both swapped hand-overs lie within the stitching limits (distance and size);
   - the swapped distances, summed and multiplied by the **swap evidence ratio** (3), are at most
     the tracked ones summed.
   The two tracks then exchange their poses from the sampled frame where the poses in between fit
   best the people before and after; track ids stay. Repairing its own result changes nothing.
4. **Re-analysis** (`reanalyse_choreography`, `reanalyse_cast`, `ChoiceCarryOver`). From the
   library, after an in-app confirmation that says it takes about as long as the video, the
   video is downloaded and extracted again; only a successful extraction replaces the stored
   cast, so a refused download (`downloadRefused`), a failed extraction or a cancellation leaves
   it as it was. The teacher's choices are carried over by person, not by track id, since the
   fresh tracks are numbered and cut anew: a stored track goes to the fresh candidate whose body
   boxes overlap its poses (IoU ≥ the **carry-over overlap**, 0.5) at the most timestamps, when
   that is at least the **carry-over share** (0.5) of its poses. The reference dancer and the
   candidate joins follow; a join whose parts land on one candidate is no longer needed; a join
   with fewer than two parts found is dropped. The mirroring is kept. The answer says what was
   not carried over, and the ready screen tells the teacher.

## Limits, on purpose

- A swap is undone only on clear evidence. Two dancers who really cross and change sides keep
  their tracks: their motion carries each to the other side, so the tracked continuation is the
  nearer one. A swap over a stretch longer than the swap window, without a merged pose between
  the anchors, or whose hand-overs are implausible in distance or size is left as tracked.
- Velocity is extrapolated over the whole stretch (unlike the tracker's 0.5 s prediction cap):
  over a short window it is what tells a crossing from a swap; the window keeps it short.
- Holding and repairing concern pairs of people. Three dancers merging at once are handled pair
  by pair, which may leave a swap a re-analysis does not fix either.
- Carry-over maps people by where they are on screen. A stored reference track that mixed two
  people (the very bug being fixed) may have no fresh counterpart in half of its poses; then the
  proposed candidate becomes the reference dancer and the teacher is told to check.

## Measurements

On the stored casts available (pose data only; a solo, two dancers, a filmed performance with a
camera cut, a group of three and two groups of six), with an offline replay of the stored
poses through the tracker:

- **Two dancers**, loaded: before, 2 candidates (96.0 % and 95.5 % of the frames) whose sides
  flip at 71.1 s and 129.8 s; after, 2 candidates (96.4 % and 95.1 %), each on its own side
  throughout, two swaps repaired; loading again changes nothing. Replayed through the tracker:
  before, a flip at 71.1 s; after, 2 candidates (96.0 % and 94.8 %) without flips.
- **The other casts**, loaded: unchanged. Swap repair finds no swap in them, the camera cut
  included.
- **Replayed through the tracker**, only one group of six changes, through the optimal
  assignment: persistent side flips between pairs of tracks go from 26 to 16 (21 with the hold
  limit at zero). Its best candidate covers 66–68 % of the frames instead of 87 %: the tracks
  are cut differently, and at the moment inspected (82 s) the old tracker had swapped two
  children where the new one keeps them. This is not ground truth.
- **Carry-over**, from each stored cast to its replay: the reference dancer is found again in
  every cast but that group of six, whose stored reference track mixes two children and is
  found in less than half of its poses: it is dropped and the teacher is told. No stored cast
  has candidate joins.

## Alternatives considered

- **Only repairing after the fact.** It would fix stored casts but leave the tracker making the
  swaps, and every repair is a guess made after information was lost; holding avoids most of
  them, and repair catches the rest.
- **Re-identification by appearance** (clothes colour, as the live bib reading does). The cast
  keeps pose data only, never frames, so stored casts could not use it, and extraction would
  need to read colours for every person of every frame. Left for later if pose-only proves
  insufficient.
- **Mapping choices by track id on re-analysis.** Track ids are assigned in order of
  appearance and differ as soon as tracking changes; mapping by on-screen overlap is what the
  teacher means by "the same person".
- **Repairing with a looser evidence ratio.** At 2, swaps without clear evidence would be
  repaired as well (the synthetic ambiguous case in the tests); 3 keeps repair conservative.

## Consequences

- New extractions avoid most swaps; stored casts have their clear swaps undone on their next
  load and are saved again, with the teacher's reference dancer following the repaired track.
- The teacher has a way out for anything else: analyse the entry again, at the cost of a new
  download and about the video's length of processing.
- The IPC contract gains `reanalyse_choreography` and `PreparedChoreography.carriedOver` (null
  after `prepare_choreography`); both additive.
