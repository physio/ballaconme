/**
 * The dancer line-up of the ready screen: which candidate each player follows when the reference
 * video shows several dancers with different parts. The engine keeps the line-up of the last
 * round started; the line-up proposal is made here, from the candidates' stage positions. It
 * knows nothing about the DOM.
 */

import type { Candidate, Mirroring } from "../ipc/contract";
import { playerCount } from "./round-choice";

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
 * The line-up a prepared video starts with: the one the engine kept, when every dancer in it is
 * still a candidate, else `null` (every player follows the reference dancer).
 */
export function keptLineup(
  dancerLineup: readonly number[] | null,
  candidates: readonly Candidate[],
): number[] | null {
  if (dancerLineup === null || dancerLineup.length === 0) {
    return null;
  }
  const known = dancerLineup.every((dancer) =>
    candidates.some((candidate) => candidate.trackId === dancer),
  );
  return known ? [...dancerLineup] : null;
}

/** Whether two line-ups give every player the same dancer. */
export function sameLineup(a: readonly number[], b: readonly number[]): boolean {
  return a.length === b.length && a.every((dancer, player) => b[player] === dancer);
}

/** Whether `candidates` offer several dancers to choose from: two or more candidates. */
export function offersSeveralDancers(candidates: readonly Candidate[]): boolean {
  return candidates.length >= 2;
}
