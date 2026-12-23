# ADR 0006 — Tell players apart by bib colour, with a zone fallback

- **Status:** Accepted
- **Date:** 2026-12-23

## Context

With zones (#17), each player must stay in their own column of the frame. That suits a dance
game played on the spot, but many choreographies move around, and players swap places. PE classes
already own coloured bibs (red, orange, yellow, green, blue), which students put on in seconds.
We want players to keep their identity when they move, without a model per student and without
ever keeping or sending an image of them: the players are minors.

Constraints:

- the frames exist only on the pose estimation thread of the live pipeline, and are dropped as
  soon as their poses are known;
- gym light varies (windows, fluorescent tubes, auto-exposure), and arms often cross the torso;
- one student may forget their bib, a classmate in another bib may walk into view, and two
  players may cross;
- the domain crates are pure: no I/O, no clock.

## Decision

1. **Player slots are a domain concept with two kinds.** `PlayerSlots` is either the zones of a
   player count or the `BibColours` of the players (1 to 4 colours, all different by
   construction); a round uses one kind for every player. `PlayerSlot` is a `Zone` or a
   `BibColour`. `PlayerIdentification` assigns the people of each frame accordingly.
2. **Sample the torso colour in memory, on the estimation thread.** When the round is by bib
   colour, `LivePosePipeline` samples each person's `TorsoColour` from the frame right after pose
   estimation and before dropping the frame: the median hue and saturation of the colourful pixels
   of the shrunken shoulder–hip quadrilateral. Only those two numbers per person join the live
   poses. Sampling is a pure function in `session`, tested on synthetic frames.
3. **Work in hue, reject untrustworthy pixels, take medians.** Hue does not change with
   brightness; too dark, washed-out and nearly grey pixels are rejected; medians ignore an arm or
   a logo. A torso with too few colourful pixels has no colour at all, which is different from a
   wrong colour.
4. **Match to the round's colours with a confidence, then accumulate evidence on live tracks.**
   A bib reading names the nearest colour of the round, with a confidence that falls with the
   distance to it and with the closeness of the next colour. Readings feed the colour evidence of
   a lightweight live track per person (nearest body centre, moved on at the track's velocity,
   with a penalty for contradicting the track's player). A track recognises a player with
   hysteresis (gain at 0.5 with a 0.2 lead, lose below 0.25), so a misread frame never swaps
   players.
5. **Fall back to zones when unsure.** A player whose bib no live track recognises is assigned
   by zone, among the people whose track recognises no bib. A player whose recognised track is
   briefly out of sight gets no fallback until the track is forgotten (1 s), so that a bystander
   does not take their place.
6. **IPC stays additive.** `start_round` takes optional `bibs`, `RoundStarted` answers with
   `bibs` (or `null`). No colour or pixel crosses the boundary; the UI colours each player's lane
   and skeleton with their bib colour.

## Alternatives considered

- **Person re-identification models** (appearance embeddings): heavier, a second network on
  every person, opaque behaviour, and embeddings of minors' appearance are more sensitive than
  one hue per bib.
- **Matching in RGB or with a colour histogram per player**: RGB changes with every lighting
  change; a histogram needs a calibration step with each student, which a PE lesson has no time
  for.
- **Colour alone, frame by frame**: one misread frame (a shadow, a turn) would swap players and
  their scores. Tracking with hysteresis costs little and removes it.
- **Reusing the offline `PersonTracker`** of reference videos: it keeps whole tracks for ranking
  candidates, which grows without bound during a live round. The live track keeps only its last
  position, velocity and evidence, with the same matching idea.

## Consequences

- Teachers choose "by column" or "by bib" on the ready screen, and a bib colour per player. A
  student without a bib still plays, in their column.
- Red and orange are the closest pair (30° apart by default): readings between them are less
  confident and may fall back to zones. The palette hues are values (`BibPalette`), ready for a
  calibration step if real gyms need one.
- The thresholds were chosen on synthetic frames. They must be checked with real bibs, webcams
  and gym light before being relied on; the live pipeline's latency grows by the sampling, which
  reads 144 pixels per person.
