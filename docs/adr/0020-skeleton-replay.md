# ADR 0020 — Replay each player's best moment as skeletons on the results

- **Status:** Accepted
- **Date:** 2026-12-25

## Context

The results screen shows scores, streaks and a fun title. The students would rather see what they
did: their best move, next to the dancer they copied. But the players are minors: no image of them
may be kept, stored or shown later. The app already computes their poses during the round, and the
projector already shows them as skeletons; a replay can be made of those poses alone.

Choosing "the best move" needs the move similarity behind each judgement (two PERFECT moves are not
equally good) and the reference poses of the move, for the player's own dancer (ADR 0017), compared
with the round's reference mirroring (ADR 0005). The UI has neither: it receives judgements, not
similarities, and only a few candidate poses for thumbnails. The engine has all of them at the
moment it judges.

## Decision

1. **The best moment is chosen in the domain** (`session::BestMoments`, `BestMoment`), when the
   round judges a move: `MoveJudge::assess` (in `scoring`) returns the move outcome with the move
   similarity it came from (`MoveAssessment`), and a judged move becomes the player's best moment
   when its similarity is strictly higher than their current one. Since the judgement thresholds
   map a higher similarity to the same or a better judgement, this is "the PERFECT with the highest
   similarity, else the best judged move"; the earlier of two equal moves stays, so ties are
   deterministic. A streak milestone was considered as a criterion, but it rewards the moves around
   it, not one move, and the highest similarity is simpler to explain.
2. **A bounded buffer, in memory, per player.** A best moment holds the player's poses in the move
   window, already buffered by the round for judging, and the reference poses of their part in the
   move, at most 90 of each (the **replay pose limit**: thinned out evenly, keeping the first and the
   last), with the judgement and the reference mirroring. A better move replaces it, poses and all,
   so the round never holds more than one move window per player. Nothing is copied when a move does
   not improve on the best.
3. **Handed over with the results, then forgotten.** `RoundEvent::Finished` carries the best
   moments (the round event is no longer `Copy`), and the round keeps none; a stopped round drops
   them. The IPC change is additive: `finished` gains `bestMoments`, each with the move, the
   judgement, the mirroring and the two lists of `{ timestampSecs, keypoints }`. A best moment
   without poses of both kinds is left out. The results screen holds them in its own state and its
   replay view forgets them when the screen goes away: a new round, the settings, a new video, or
   closing the app. Nothing is written to disk, logged or sent anywhere.
4. **The replay, in the UI** (`src/replay/`): each player's skeleton, in their colour (their bib's
   with bibs) with their name and a happy emoji as the face (by the judgement of their best moment;
   never the playful miss emoji), next to their dancer's skeleton in white, under "Ecco la mossa
   migliore di Anna!". One player at a time, each clip played twice at 0.75× speed with a short hold
   on its last pose, then the next, looping. Each skeleton is fitted into its own small canvas
   (re-using `overlay/skeleton.ts` and `overlay/thumbnail.ts`), framed by all its poses so that it
   keeps its place while it moves; the canvas is redrawn only on animation frames, and the only CSS
   animation fades the section in with opacity and transform.
5. **Mirroring as judged.** The player's poses are shown the way they were compared: like a mirror
   (the players' view) with the "like a mirror" reference mirroring, as the camera saw them "as is".
   A well danced move then looks like the dancer's; the dancer is shown as the video shows them.
6. **Less motion.** With `prefers-reduced-motion`, the replay shows still frames instead: every
   player at once, the dancer in the middle of the move and the player's first pose from then on
   (imitation comes a little late). Nothing is animated or redrawn.
7. **Skippable, never in the way.** The replay sits between the cards and the buttons, which stay
   where they are and work at any time; "Salta il replay" hides it, stops it, forgets its poses and
   puts the focus on "Balla ancora".
8. **No "most creative move" award.** The issue suggested a light-hearted award for the move most
   different from the dancer. Whatever its name, it would single out the player's worst match, on
   the projector, in front of the class: a MISS in disguise that a child can recognise. It cannot be
   made never to embarrass, so it is not offered. The fun titles already praise something each
   player did.

## Alternatives considered

- **Choose the best moment in the UI** from the live poses and the judgements it receives. It has
  no move similarity (ties between PERFECT moves would be arbitrary) and no reference poses for the
  move; a new command would have to send the reference poses, and the UI would have to buffer every
  live pose of the round in case it becomes the best. Keeping the choice where the judging happens
  is simpler and keeps the buffer to one move window.
- **A separate event before `finished`.** It would break the rule that `finished` is the round's
  results, and add an ordering guarantee to the contract. A field of `finished` keeps them together.
- **Replay every player at once, side by side.** With four players that is eight small skeletons:
  unreadable from the back of a gym. One player at a time, large, with their name, reads well; the
  still frames for less motion are the exception, since they do not move.
- **Align the player with the dancer by the best match of each reference pose.** It shows the
  player at their best instant for each pose, but their motion jumps back and forth in time. The
  replay keeps the player's own timing on the move's clock instead: a little late, as imitation is.

## Consequences

- The engine sends up to 2 × 90 poses per player once per round (a few hundred kilobytes for four
  players at most); live rounds are unchanged, and the round holds one move window of extra poses
  per player.
- `RoundEvent` is `Clone` but no longer `Copy` or `Eq`.
- A player whose only judged moves are MISS still gets a replay of their best try, with a kind face:
  it is their best, and the caption says so.
- The replay is new UI that only a real round shows. The demo engine (`?demo`) sends best moments
  made of its waving skeleton, to try the screen in a browser.
