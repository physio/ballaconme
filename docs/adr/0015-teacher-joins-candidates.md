# ADR 0015 — Let the teacher join candidates that are the same person

- **Status:** Accepted
- **Date:** 2026-12-24

## Context

Track stitching (ADR 0009, ADR 0014) joins the tracks one person is split into when the hand-over
between them is plausible: close in time, place and size. It cannot join what a camera cut splits:
a dancer filmed from far and then from close by, or from another angle, jumps in place and size, and
two people dancing in sync look like the same jump. Stitching more boldly would join different
people, which is worse than splitting one, so the picker can still show the same person on two or
three cards. The teacher sees it at once, from the clothes in the candidate snapshots (ADR 0013).

## Decision

1. **A candidate join** (`CandidateJoin`, in `choreography`) is the teacher saying that two or more
   candidates are one person. Its **parts** are the candidates as they were (validated: at least
   two, distinct track ids, kept in track id order). The **joined candidate** takes their place in
   the cast: it has the smallest track id of its parts and all their poses.
2. **Overlapping parts.** Where two parts both have a pose at a timestamp (rare after a camera cut,
   but possible with a dancer in an inset), the joined candidate keeps the better pose by the rule
   track stitching already uses for duplicate poses: the more reliable keypoints, then the higher
   total confidence, then the part with the smaller track id. A timestamp counts once, so the
   joined candidate's screen time is the parts' screen time added up, minus the overlap.
3. **Ranked again.** Joining and separating (`CandidateJoining`) rank every candidate again with the
   candidate ranking, none dropped (`CandidateRanking::order`): a joined candidate on screen for
   longer may become the proposed candidate, and stop being brief, since brief candidates and the
   snapshot moment are computed from the cast as it is. A reference dancer among the parts makes
   the joined candidate the reference dancer. Joining a joined candidate joins all its parts.
4. **Undo is exact.** The cast keeps each join with its parts as they were, not only the result:
   separating puts the parts back as they were, and the reference dancer stays on the part with the
   joined candidate's track id. The cast checks that the candidate with a join's id is its parts
   taken together, and that no part is another candidate or the part of another join.
5. **Stored with the cast.** The cast file gets an optional `joins` field (each join with its parts'
   tracks, encoded as candidates are), written only when there is a join, so the format version
   stays 2 and older files read as joining nothing. The joined candidate is stored among the
   candidates too: its poses are written twice, but the adapter needs no confidence threshold to
   read it back, and the cast still checks the two agree. A file whose joins break the cast's
   invariants is corrupted and replaced, as any other.
6. **Stitching first, then the teacher's joins.** A stored cast is stitched again on load (ADR
   0009); it is stitched on its separated tracks (the joined candidates replaced by their parts),
   then the joins are made again, each part followed into the track it was stitched into. Stitching
   its own result changes nothing, so a cast that is loaded again stays as the teacher left it. The
   library entry counts the candidates joined, as preparing the video would show them.
7. **IPC.** Two commands, `join_candidates({ videoSourceId, trackIds })` and
   `separate_candidate({ videoSourceId, trackId })`, answer `CandidatesChanged`: the candidates
   ranked again, the reference dancer and its dance segments, and the store problems. They are
   refused with `busy` during a preparation or a round, `noChoreography` for another video, and
   `invalidRequest` for what cannot be joined or separated. Each candidate carries `parts`
   (additive, empty unless joined). The snapshots being cut are cancelled, and the UI loads again
   those of the candidates that changed.
8. **UI.** Under the cards of the picker, "Same person" turns the cards into big check boxes: the
   teacher taps the cards of one person and presses "Join (N)", enabled from two cards, or
   "Cancel". A joined card says how many parts it joins and has a "Separate" button under it.
   Brief candidates can be joined once everyone is shown. Nothing can be clicked while the engine
   joins or separates, and the round cannot start until it has.

## Alternatives considered

- **Stitch across camera cuts automatically**, by appearance (clothes colour) or by the music:
  appearance needs the frames, which the cast does not keep, and would mistake dancers dressed
  alike (a dance group in uniform) for one person. The teacher's eye is better, and quick.
- **Replace the parts by the joined track for good:** simpler, but undo would need the video
  processed again, and a wrong tap would cost the teacher minutes.
- **Store only the parts and rebuild the joined candidate on load:** smaller files, but the storage
  adapter would need the pose model's confidence threshold to pick the better pose of overlapping
  parts, and the rule would live in two places.
- **Join only two candidates at a time:** the screenshot that motivated this showed three cards of
  one person; joining several at once is the same rule with one tap less.

## Consequences

- A video split by camera cuts can be danced as one person after a few taps, once: the join is
  remembered with the cast and shown by the library.
- Cast files with joins are larger (the joined candidate's poses are written twice), at most the
  size of a few candidates more.
- A join made before a change to track stitching may find its parts already stitched together; it
  is then made with what is left, or not at all when fewer than two parts are left.
