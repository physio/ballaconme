/**
 * Fun titles: a kid-friendly title for each player on the results, chosen from their own
 * judgement counts and best streak. Every title praises something the player did; none mocks
 * them, however the round went, and none depends on the other players.
 */

import { STREAK_MILESTONES } from "../feedback/streak";
import type { JudgementCounts, PlayerView } from "./round-state";

/** The fun titles, from the rarest to the one anybody gets. */
export const FUN_TITLES = [
  "flawless",
  "onFire",
  "rhythmStar",
  "smoothMover",
  "stepByStep",
  "fullOfEnergy",
  "warmedUp",
] as const;

/** A fun title. */
export type FunTitle = (typeof FUN_TITLES)[number];

/** The best streak that earns `onFire`: the second streak milestone. */
export const ON_FIRE_STREAK = STREAK_MILESTONES[1] ?? 10;

/** The moves judged in all. */
function judged(counts: JudgementCounts): number {
  return counts.perfect + counts.good + counts.ok + counts.miss;
}

/**
 * The fun title of `player`, the first that fits:
 *
 * - `warmedUp`: no move was judged (the player warmed up at least);
 * - `flawless`: no move missed;
 * - `onFire`: a best streak of at least `ON_FIRE_STREAK`;
 * - `rhythmStar`: PERFECT is their most frequent judgement (or ties for it);
 * - `smoothMover`: at least half the moves GOOD or better;
 * - `stepByStep`: at least as many OK as MISS;
 * - `fullOfEnergy`: otherwise.
 */
export function funTitle(player: Pick<PlayerView, "counts" | "scorecard">): FunTitle {
  const { counts } = player;
  const total = judged(counts);
  if (total === 0) {
    return "warmedUp";
  }
  if (counts.miss === 0) {
    return "flawless";
  }
  if (player.scorecard.bestStreak >= ON_FIRE_STREAK) {
    return "onFire";
  }
  if (counts.perfect > 0 && counts.perfect >= Math.max(counts.good, counts.ok, counts.miss)) {
    return "rhythmStar";
  }
  if (2 * (counts.perfect + counts.good) >= total) {
    return "smoothMover";
  }
  if (counts.ok >= counts.miss) {
    return "stepByStep";
  }
  return "fullOfEnergy";
}
