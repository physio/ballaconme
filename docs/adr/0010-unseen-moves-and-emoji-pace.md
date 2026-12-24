# ADR 0010 — Do not judge players nobody sees, and keep emoji for notable moments

- **Status:** Accepted
- **Date:** 2026-12-24

## Context

A hands-on test (#74) started a round of four players with one student in front of the camera.
The three empty player slots kept getting emoji on every move: a MISS emoji each time, and the 💩
after every three misses. The student's own lane got an emoji on every move too. With so many
emoji, none of them meant anything any more, and the 💩 for nobody felt negative.

Two problems, then:

1. **A player nobody sees was judged MISS.** The round judged each move for every player from
   their pose buffer, and an empty buffer gave a move similarity of 0. The domain could not tell
   "danced badly" from "nobody there".
2. **One emoji per move per player** is too many: up to four emoji a second, all at once.

## Decision

1. **Unseen moves.** A move whose whole move window (from its start to the end of the
   lag-tolerance window of its end) holds no pose of a player is *unseen* for that player: a
   move outcome of its own, next to the judgements (`MoveOutcome::Unseen`). It is not judged: no
   points, no MISS, and the streak is kept, as for a skipped move. The scorecard counts judged and
   unseen moves. The round sends `moveUnseen` instead of `moveJudged` (an additive IPC change).
2. **The move window is the grace period.** One pose anywhere in the window is enough to be
   judged, so a detector that loses a player for a moment (a turn, a crouch, an arm across the
   face) changes nothing; only 1.5 s without any pose (with the default settings) makes a move
   unseen. The zones and bibs keep their own hysteresis for who is who.
3. **Absent players are not ranked.** A player with no judged move and some unseen ones did not
   play: the results show them as "not played", after the ranking and without a place, and a
   winner is announced only between two players who played or more. A player who played part of
   the round is ranked by score, and the results say how many moves the camera saw them in.
4. **Player presence lives in the UI.** A lane is *waiting* (dimmed, "👀 Ti aspetto!") from the
   start of the round until a camera frame assigns the player a person, and again after an
   unseen move, until they are seen again. Showing them back as soon as they appear is a matter
   of display, not of scoring, so the core does not track presence.
5. **Emoji for notable moments only, at an emoji pace** (`feedback/emoji-policy.ts`): a streak
   milestone, a comeback (GOOD or better after two misses or more), a completed miss run (the
   💩, once per run, never for an absent player) and a PERFECT. A player gets an emoji at most
   every 3 s of playback (streak milestones excepted), and at most half the players, rounded up,
   get one on the same move. Every judged move still flashes the player's HUD in the colour of
   its judgement: the judgement cue.

## Alternatives considered

- **Ask the teacher to confirm the number of players.** It does not help when a student walks
  away during the round, and the teacher has no time for it in a PE lesson.
- **Judge an empty slot MISS but hide its emoji.** The empty slot would still collect misses, a
  score of 0 and the last place of the ranking, for nobody.
- **Track presence in the core** (with its own grace period in camera time). More state in the
  round for something only the screen needs; the unseen moves already tell scoring everything.
- **A presence threshold** (seen in a share of the window, rather than once). A player seen in
  part of a move is better judged on what they did: their missed reference poses count as 0
  anyway.
- **Rate-limit in time of day** rather than playback time. The UI's reducer is pure and the
  playback time is already on every move; it also stops during a pause.

## Consequences

- A student who leaves the camera's view for a while scores nothing meanwhile and keeps their
  streak: leaving is never worse than missing, and could be used to protect a streak. In a PE
  class that is acceptable; the results show how many moves each player was seen in.
- A failed or stalled camera now gives unseen moves rather than misses.
- With the default 1 s moves a player sees an emoji at most every three moves, plus milestones.
  The constants are named and tested, ready to be tuned after the next test in a gym.
