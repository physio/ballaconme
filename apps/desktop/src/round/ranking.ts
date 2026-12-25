/**
 * The ranking of the results: the players ordered by score, best first. Absent players, whom the
 * camera never saw in the whole round, and resting players, whose dancer did not dance in the
 * round, are not ranked: they did not play, so they are neither last nor first.
 */

import type { Scorecard } from "../ipc/contract";
import type { PlayerView } from "./round-state";

/** A player on the results. */
export interface RankedPlayer {
  /**
   * The place, from 1, or `null` for an absent or a resting player. Players with the same score
   * share it.
   */
  readonly place: number | null;
  /** The player's index in the round, from 0. */
  readonly index: number;
  readonly player: PlayerView;
}

/**
 * Whether the camera never saw the player in the whole round: no move judged, and at least one
 * unseen. A player with no move at all (every move skipped) is not absent.
 */
export function isAbsent(scorecard: Pick<Scorecard, "judgedMoves" | "unseenMoves">): boolean {
  return scorecard.judgedMoves === 0 && scorecard.unseenMoves > 0;
}

/**
 * `players` ranked by score, best first, then the players who did not play, in player order and
 * without a place: the absent players and the resting players, at the `resting` indices (from 0).
 * Equal scores share a place, and the place after them skips as many (1, 1, 3); among equal
 * scores, player 1 comes first.
 */
export function rankPlayers(
  players: readonly PlayerView[],
  resting: readonly number[] = [],
): RankedPlayer[] {
  const indexed = players.map((player, index) => ({ player, index }));
  const unranked = ({ player, index }: { player: PlayerView; index: number }): boolean =>
    isAbsent(player.scorecard) || resting.includes(index);
  const ordered = indexed
    .filter((entry) => !unranked(entry))
    .sort((a, b) => b.player.scorecard.score - a.player.scorecard.score || a.index - b.index);
  const ranked = ordered.map(({ player, index }) => {
    // The first player with this score: the player themselves when nobody else has it.
    const first = ordered.findIndex((other) => other.player.scorecard.score === player.scorecard.score);
    return { place: first + 1, index, player };
  });
  const absent = indexed
    .filter(unranked)
    .map(({ player, index }) => ({ place: null, index, player }));
  return [...ranked, ...absent];
}

/**
 * The winners among `players`, of whom those at the `resting` indices rested all round: the
 * indices of those first in the ranking, player 1 first. Several winners share the win; with one
 * player in the ranking or none, nobody wins.
 */
export function winners(players: readonly PlayerView[], resting: readonly number[] = []): number[] {
  const ranked = rankPlayers(players, resting).filter((entry) => entry.place !== null);
  if (ranked.length < 2) {
    return [];
  }
  return ranked.filter((entry) => entry.place === 1).map((entry) => entry.index);
}
