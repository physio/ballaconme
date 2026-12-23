/**
 * The ranking of the results: the players ordered by score, best first.
 */

import type { PlayerView } from "./round-state";

/** A player in the ranking. */
export interface RankedPlayer {
  /** The place, from 1. Players with the same score share it. */
  readonly place: number;
  /** The player's index in the round, from 0. */
  readonly index: number;
  readonly player: PlayerView;
}

/**
 * `players` ranked by score, best first. Equal scores share a place, and the place after them
 * skips as many (1, 1, 3); among equal scores, player 1 comes first.
 */
export function rankPlayers(players: readonly PlayerView[]): RankedPlayer[] {
  const ordered = players
    .map((player, index) => ({ player, index }))
    .sort((a, b) => b.player.scorecard.score - a.player.scorecard.score || a.index - b.index);
  return ordered.map(({ player, index }) => {
    // The first player with this score: the player themselves when nobody else has it.
    const first = ordered.findIndex((other) => other.player.scorecard.score === player.scorecard.score);
    return { place: first + 1, index, player };
  });
}
