/**
 * How long streaks are celebrated on the projector: at each streak milestone the player's lane
 * bursts, and the streak's 🔥 grows with the streak tier.
 */

/** The streak lengths celebrated when a streak reaches them, shortest first. */
export const STREAK_MILESTONES: readonly number[] = [5, 10, 20];

/** How many streak milestones a streak has reached: 0 below the first, 3 from the last. */
export type StreakTier = 0 | 1 | 2 | 3;

/** The streak tier of `streak`; 0 for anything that is not a streak length. */
export function streakTier(streak: number): StreakTier {
  if (!Number.isFinite(streak)) {
    return 0;
  }
  return STREAK_MILESTONES.filter((milestone) => streak >= milestone).length as StreakTier;
}

/**
 * The streak milestone reached when the streak went from `previous` to `current`, or `null`
 * when none was: the highest one when several were passed at once. A streak that did not grow
 * reaches none, so that a milestone is celebrated once, when it is reached.
 */
export function reachedStreakMilestone(previous: number, current: number): number | null {
  if (!Number.isFinite(previous) || !Number.isFinite(current) || current <= previous) {
    return null;
  }
  const reached = STREAK_MILESTONES.filter(
    (milestone) => previous < milestone && current >= milestone,
  );
  return reached.at(-1) ?? null;
}
