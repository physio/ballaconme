/**
 * The resting players a round would have: players whose dancer does not dance in it, so that they
 * rest for the whole round, with no move outcome. The ready screen warns the teacher about them
 * before the round starts.
 *
 * It follows the engine's rule (`PlayerParts::trimmed`, ADR 0017): a player's part keeps their
 * dancer's dance segments inside the dance trim; a player whose dancer has none there rests,
 * unless no player's dancer has any, and then everyone dances the whole trim. The engine says
 * which players rest once the round has started (`RoundStarted.restingPlayers`): this only
 * foresees it from the candidates' own dance segments.
 *
 * A player whose dancer enters after the trim's start, or leaves before its end, rests only for
 * a while (#123): their part starts when their dancer enters and ends when they leave, like any
 * other stretch where their dancer is off stage. They are no resting player, and the ready screen
 * does not warn about them.
 */

import type { DanceSegment, PreparedChoreography, StartRoundRequest } from "../ipc/contract";

/** What the check needs of the prepared choreography. */
export type RestingCheckPrepared = Pick<
  PreparedChoreography,
  "candidates" | "referenceDancer" | "durationSecs"
>;

/** Whether one of `segments` lies inside the trim from `startSecs` to `endSecs`, even partly. */
function dancesInside(segments: readonly DanceSegment[], startSecs: number, endSecs: number): boolean {
  return segments.some((segment) => segment.endSecs > startSecs && segment.startSecs < endSecs);
}

/**
 * The indices, from 0 and in increasing order, of the players of `request` who would rest for the
 * whole round of `prepared`: their dancer (theirs in `request.dancers`, or the reference dancer)
 * has no dance segment inside the dance trim (or none at all without a trim), while another
 * player's dancer has one.
 *
 * None when every player's dancer dances, when none does (with a trim everyone then dances the
 * whole trim; without one the round cannot start, which the ready screen already says), when the
 * trim does not fit the video, or when a dancer is no candidate: the engine refuses those rounds
 * with an error of its own.
 */
export function restingPlayers(prepared: RestingCheckPrepared, request: StartRoundRequest): number[] {
  const players = request.players ?? 1;
  const startSecs = request.trim?.startSecs ?? 0;
  const endSecs = request.trim?.endSecs ?? prepared.durationSecs;
  if (
    !Number.isFinite(startSecs) ||
    !Number.isFinite(endSecs) ||
    startSecs < 0 ||
    endSecs <= startSecs ||
    startSecs >= prepared.durationSecs ||
    endSecs > prepared.durationSecs
  ) {
    return [];
  }
  const dancing: boolean[] = [];
  for (let index = 0; index < players; index += 1) {
    const dancer = request.dancers?.[index] ?? prepared.referenceDancer;
    const candidate = prepared.candidates.find((c) => c.trackId === dancer);
    if (candidate === undefined) {
      return [];
    }
    dancing.push(dancesInside(candidate.danceSegments, startSecs, endSecs));
  }
  if (!dancing.some(Boolean)) {
    return [];
  }
  return dancing.flatMap((dances, index) => (dances ? [] : [index]));
}
