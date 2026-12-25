# ADR 0018 — Split tracks at camera cuts and re-link them by clothing

- **Status:** Accepted
- **Date:** 2026-12-24

## Context

Filmed performances and music videos cut between cameras: a wide shot of three people, a
close-up of one, the wide shot again. Person tracking follows people by where they stand, so a
cut did two kinds of damage. A track could carry on across the cut into whoever stood near the
same place in the new shot, which mixed two people in one candidate. And the same person, after
a cut, started a new track, so one dancer came out as many short candidates. On a children's
music video with three people (a presenter and two children, plus two mascots) the picker
offered six candidates, none of them one person from start to end.

Track stitching (ADR 0009) joins split tracks by where a person was and where they are found
again. That evidence means nothing across a cut. The teacher can join candidates (ADR 0015), but
not dozens of fragments.

## Decision

Every new limit is a validated value object with a documented default (`docs/domain.md`).

1. **Frame histograms and clothing samples behind a port.** The choreography context defines an
   `AppearanceSampler` port. The media adapter `FrameAppearance` implements it: while a decoded
   frame is in memory it reads a **frame histogram** (64 RGB bins, every 4th pixel across and
   down) and, for each pose, a **clothing sample**: the median YCbCr colour of the torso (the
   torso sample area of bib colours) and of the thighs. Only these few numbers leave the
   adapter. No pixel and no picture is kept, so the domain stays pure and the privacy rule holds.
   Only reference video frames are sampled, never camera frames.
2. **Extraction observes first and assembles after.** Choreography extraction now keeps an
   **observed frame** per sampled frame (poses, clothing samples, histogram) and runs **cast
   assembly** once decoding ends: cut detection, person tracking, track stitching, clothing
   signatures, re-linking and candidate ranking. Cut detection needs the frames after a change
   to tell a cut from a flash, so a single pass in decoding order would not do. The observed
   frames are a few kilobytes per frame and are dropped with the extraction.
3. **Cut detection** (`CutDetection`, `CutLimits`). The **picture change** of two frames is the
   total variation distance of their histograms. A **hard cut** is a change of at least 0.3 that
   lasts (the frame after still differs that much from the frame before, so a flash is no cut).
   A run of changes of at least 0.12 each, at most 2 s long, whose ends differ by at least 0.3,
   is a **soft transition** (a dissolve or a graphic wipe): it gives two cuts, at its first and
   last changed frame. A longer run is camera or dancer motion, and only its hard cuts count. On
   the calibration videos, dancing changes the picture by 0.004 to 0.06 between frames 0.1 s
   apart (99th percentile), and a cut by 0.4 or more.
4. **No track crosses a cut.** Person tracking ends every track at a cut (`PersonTracker::cut`),
   and track stitching refuses any hand-over across one, also on load (`stitch_cast` uses the
   cuts stored with the cast).
5. **Clothing signatures and re-linking** (`ClothingSignature`, `TrackRelinking`,
   `RelinkLimits`). A track's signature is the median of its clothing samples for the torso and
   the legs, with how many samples each. Two signatures are compared on the parts both saw in at
   least 5 samples, and their distance is the largest clothing distance of those parts (luma
   counting half, since cameras expose the same clothes differently), so two children in white
   shirts and different trousers differ. After stitching, groups of tracks that share no shot
   are joined, nearest first, when their distance is at most 0.1 and the match is clear: no
   other group on screen at the same time as one side lies within 0.05 of that distance from the
   other side. People dressed alike are left apart. No join is better than a wrong one, because
   a wrong join scores a player against two people, while a missing one only shows the teacher
   one more card.
6. **Automatic joins are candidate joins with an origin.** Re-linking makes `CandidateJoin`s
   marked `automatic`. The teacher sees them as joined cards ("joined automatically") and can
   separate them like their own. Separating an automatic join records its parts as **kept
   apart**. Separating the teacher's own join is an undo and records nothing. Joining tracks
   forgets that they were kept apart. Re-linking runs only during extraction, so loading a cast
   never changes what the teacher decided.
7. **Storage stays version 2.** The cast file gains optional fields, each left out when empty:
   `camera_cuts` (timeline indices), `clothing` (per track, colour and sample count of torso and
   legs), `kept_apart` (pairs of track ids) and `automatic` on a join. Old files load unchanged,
   with no cuts, no signatures and no automatic joins, and behave exactly as before.
8. **Re-analysis** brings old casts the benefit. Choice carry-over carries over only the
   teacher's joins (the fresh cast is re-linked anew), and honours tracks kept apart: when two of
   them are carried over to parts of one fresh automatic join, that join is separated.
9. **IPC:** `Candidate` gains `automaticJoin`, so the picker can tell an automatic join from the
   teacher's.

## Results

Measured on the user's laptop (i7-1185G7, CPU inference, the reference-video estimator), 10 fps
sampling:

| Video | Frames | Pose estimation | Histogram and clothing samples | Before | After |
| --- | --- | --- | --- | --- | --- |
| Music video, 3 people and 2 mascots, many cuts and graphic transitions | 1611 | 97.8 ms/frame | 0.32 ms/frame (0.3 %) | 6 candidates, mixed across cuts | 122 cuts; presenter 109 s in one candidate (47 parts), each child about 40 s, the mouse mascot 40 s, one presenter close-up kept apart |
| One dancer, intro and outro transitions | 1779 | 78.8 ms/frame | 0.26 ms/frame (0.3 %) | 1 candidate | 1 candidate; cuts only in the intro and outro |
| Two dancers, one continuous shot | 2202 | 116.1 ms/frame | 0.39 ms/frame (0.3 %) | 2 candidates | 2 candidates; no cut |

Cast assembly takes well under a second for a three-minute video. The cost of this feature is
negligible next to pose estimation.

## Consequences

- One person split by cuts becomes one candidate, and a track never mixes two people across a
  cut.
- Re-linking is conservative. A close-up whose lighting makes the clothes look different, or a
  third person dressed similarly on screen at the same time, leaves a fragment unjoined for the
  teacher to join by hand. A smaller ambiguity margin joins more, with more risk.
- A fast-cut music video can have a hundred cuts, and every short shot is a short track. Tracks
  under 2 s are still dropped by candidate ranking unless re-linking joins them first.
- Clothing changes between shots (a costume change) are not re-linked. That is the safe outcome.
- Stored casts do not gain cuts or signatures on load. Only a re-analysis adds them.
