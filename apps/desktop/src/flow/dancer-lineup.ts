/**
 * The dancer line-up of the ready screen: which candidate each player follows when the reference
 * video shows several dancers with different parts. Each player follows their own dancer by
 * default, as proposed, whenever the video shows several dancers and several players dance; the
 * teacher may let everyone follow the same dancer instead. The engine keeps the line-up of the
 * last round started, which tells those apart from a video never danced; the line-up proposal is
 * made here, from the candidates' stage positions. It knows nothing about the DOM.
 */

import type { Candidate, Mirroring } from "../ipc/contract";
import { playerCount, type DancerChoice } from "./round-choice";

/**
 * The line-up proposal for `players` players: the reference dancer and the next offered
 * candidates in ranking order, as many as there are players, ordered by stage position (those
 * without one last). Like a mirror, player 1 (on the players' left) follows the dancer on the
 * left of the video; as is, the order of the dancers with a stage position is reversed. With
 * fewer dancers than players, neighbours share a dancer: of `n` players and `k` dancers, player
 * `i` follows dancer `⌊i·k/n⌋`.
 */
export function proposeLineup(
  candidates: readonly Candidate[],
  referenceDancer: number,
  players: number,
  mirroring: Mirroring,
): number[] {
  const count = playerCount(players);
  const reference = candidates.find((candidate) => candidate.trackId === referenceDancer);
  const others = candidates.filter(
    (candidate) => candidate.trackId !== referenceDancer && !candidate.hidden,
  );
  const dancers = (reference === undefined ? others : [reference, ...others]).slice(0, count);
  if (dancers.length === 0) {
    return Array.from({ length: count }, () => referenceDancer);
  }
  const placed = dancers
    .filter((dancer) => dancer.stagePosition !== null)
    .sort((a, b) => (a.stagePosition as number) - (b.stagePosition as number));
  const unplaced = dancers.filter((dancer) => dancer.stagePosition === null);
  const ordered = [...(mirroring === "mirrored" ? placed : placed.reverse()), ...unplaced];
  return Array.from(
    { length: count },
    (_, player) => (ordered[Math.floor((player * ordered.length) / count)] as Candidate).trackId,
  );
}

/**
 * `lineup` for at least as many players as `proposal`: each player keeps their dancer, and a
 * player without one takes the proposal's. The dancers of players past the proposal stay, for
 * when they dance again.
 */
export function fitLineup(lineup: readonly number[], proposal: readonly number[]): number[] {
  const fitted = proposal.map((proposed, player) => lineup[player] ?? proposed);
  return [...fitted, ...lineup.slice(proposal.length)];
}

/**
 * `lineup` after the candidates were joined or separated, or the reference dancer chosen: a
 * player whose dancer is no candidate any more follows the candidate it is a part of now, or the
 * reference dancer.
 */
export function followCandidates(
  lineup: readonly number[],
  candidates: readonly Candidate[],
  referenceDancer: number,
): number[] {
  return lineup.map((dancer) => {
    if (candidates.some((candidate) => candidate.trackId === dancer)) {
      return dancer;
    }
    return (
      candidates.find((candidate) => candidate.parts.includes(dancer))?.trackId ?? referenceDancer
    );
  });
}

/**
 * Whom the players of a prepared video follow at first, from the line-up the engine kept for it:
 * - `null` when it kept none, an empty one, or one with a dancer who is no candidate any more:
 *   nothing was chosen, and each player follows their own dancer by default (see
 *   `followsOwnDancers`);
 * - `"same"` when every player of it follows one and the same dancer: the teacher chose that
 *   everyone follows one dancer, the reference dancer, which they may have chosen again since;
 * - else the line-up, the teacher's own dancer for each player.
 */
export function keptChoice(
  dancerLineup: readonly number[] | null,
  candidates: readonly Candidate[],
): DancerChoice {
  if (dancerLineup === null || dancerLineup.length === 0) {
    return null;
  }
  const known = dancerLineup.every((dancer) =>
    candidates.some((candidate) => candidate.trackId === dancer),
  );
  if (!known) {
    return null;
  }
  return dancerLineup.every((dancer) => dancer === dancerLineup[0]) ? "same" : [...dancerLineup];
}

/** Whether two line-ups give every player the same dancer. */
export function sameLineup(a: readonly number[], b: readonly number[]): boolean {
  return a.length === b.length && a.every((dancer, player) => b[player] === dancer);
}

/** Whether `candidates` offer several dancers to choose from: two or more candidates. */
export function offersSeveralDancers(candidates: readonly Candidate[]): boolean {
  return candidates.length >= 2;
}

/**
 * Whether `candidates` show several dancers without asking to see everyone: two or more
 * candidates that are not brief, so that the line-up proposal gives the players different ones.
 */
export function showsSeveralDancers(candidates: readonly Candidate[]): boolean {
  return candidates.filter((candidate) => !candidate.hidden).length >= 2;
}

/**
 * Whether each of `players` players follows their own dancer of `candidates`: never with one
 * player or one candidate; else as the teacher chose (`"own"`, or `"same"` for everyone following
 * the reference dancer), or, when they have not chosen (`null`), whenever the video shows several
 * dancers that are not brief.
 */
export function followsOwnDancers(
  chosen: "own" | "same" | null,
  players: number,
  candidates: readonly Candidate[],
): boolean {
  if (playerCount(players) < 2 || !offersSeveralDancers(candidates)) {
    return false;
  }
  return chosen === null ? showsSeveralDancers(candidates) : chosen === "own";
}
