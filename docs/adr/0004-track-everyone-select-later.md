# ADR 0004 — Track everyone, select the reference dancer later

- **Status:** Accepted
- **Date:** 2026-12-23

## Context

The reference videos the students dance to rarely show a single person. The sample videos show,
among others, a real dancer next to a dance-game coach in split screen, two dancers on stage with
the coach on a big screen and posters behind them, and a group of seven kids dancing in sync.
Until now the extractor kept, in every frame, the pose of the **most prominent person** (the
largest body box). That person changes from frame to frame: the choreography could jump between
the dancer and a poster, and the teacher had no say.

What we need:

- one person followed through the whole video, the **reference dancer**, even when they are
  hidden for a moment or cross another dancer;
- a good guess, so that the teacher usually just presses start;
- a way for the teacher to pick someone else, without waiting for the extraction again (one to two
  minutes on a school laptop);
- nothing that shows the video's people as pictures in the app's data or in the IPC: only pose
  data.

## Decision

**Track everyone during extraction, rank them, and select the reference dancer afterwards.**

1. **Person tracking** (`choreography::PersonTracker`, pure). Every pose of every sampled frame is
   linked to a **person track**. Matching is greedy, nearest first, on the mean keypoint distance in
   body sizes against a constant-velocity prediction of where the person should be, with the body
   box centre as a fallback when the two poses share fewer than 3 keypoints. A gate that widens with
   the time since the track was last seen (0.5 body size + 1.5 per second), a body-size ratio of at
   most 3, and a **track memory** of 2 s make tracks survive short disappearances and crossings.
   Track ids are numbered in order of appearance.
2. **Candidate ranking** (`choreography::CandidateRanking`, pure). Tracks on screen for at least
   2 s, with a median body size of at least 0.08, become candidates (the best track is kept when
   none qualifies). The candidate score is screen time × median body size × activity; activity grows
   with the **pose variety**, the spread of the keypoints around the body centre in body sizes,
   which is insensitive to walking and zoom. Posters and a still audience have almost no pose
   variety and rank low. The best 6 are kept; the first is the **proposed candidate**.
3. **Cast** (`choreography::Cast`, an aggregate). The timeline of sampled frames, the ranked
   candidates and the reference dancer. The choreography is derived from the cast: the reference
   dancer's pose at each sampled frame, a gap elsewhere. Choosing another candidate only derives
   the choreography and the dance segments again.
4. **Persistence.** The choreography store keeps the cast, not the choreography (JSON format
   version 2). The teacher's choice is part of the cast, so the store key stays the video source id
   and the sampling rate, and the next preparation of the video starts with that choice. Files of
   version 1 are treated as missing: the video is extracted again and the file replaced.
5. **IPC and UI.** `PreparedChoreography` lists the candidates (track id, screen time, whether
   proposed, and up to 8 poses spread over the video) and the reference dancer;
   `select_reference_dancer` makes another candidate the reference dancer and answers with its dance
   segments. When there is more than one candidate, the ready screen shows each as an animated
   skeleton thumbnail drawn from those poses, with the reference dancer highlighted.

`MostProminentPerson` moves to the `body` shared kernel next to the new `BodyBox`: it still assigns
the live players, but no longer picks the reference dancer.

## Alternatives considered

- **Select first, then extract.** Show the people in the first frames and extract only the chosen
  one. The teacher would wait for a decision before the long extraction, people who appear later
  (after an intro or a title card) could not be chosen, and changing one's mind would mean
  extracting again.
- **Keep the most prominent person per frame.** No tracking needed, but the choreography jumps
  between people, and the largest person is often the coach on a big screen or a poster.
- **Appearance-based tracking (re-identification).** More robust through camera cuts, but it needs
  another model and image features, and we want to keep pose data only.
- **Hungarian matching.** Optimal assignment instead of greedy nearest-first. With 1–10 people a
  frame and a tight gate, greedy matching almost always gives the same result, and it is simpler.

## Consequences

- Extraction costs the same (one pose estimation per frame); tracking and ranking take
  milliseconds. Changing the reference dancer is instant.
- The store files grow with the number of people: every track's poses are kept, about half a kilobyte per
  pose. A crowded 3-minute video can reach a few megabytes; still pose data only.
- **Camera cuts** split a person into several tracks, and none of them may cover the whole dance.
  Joining tracks across cuts, or letting the teacher pick a consensus of a group in sync, is left
  for later.
- The ranking weights are a first guess, to be tuned on real videos as they come.
