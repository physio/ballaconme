/**
 * The timing of the results sequence (ADR 0023): the steps the results screen goes through after
 * "Fine!", how long each one lasts, the score count-up and the order in which the places are
 * revealed. Pure functions of the time elapsed: the view reads a clock on animation frames and
 * asks these where it is.
 *
 * 1. **Scores**: the cards rise in zone order and each score counts up from 0.
 * 2. **Places**: the medals land on the cards, from the last place to the first, each with the
 *    player's fun title, then the winner (or the tie) is announced with a burst.
 * 3. **End**: the best moves replay and the results menu, which waits for the teacher.
 */

/** A step of the results sequence. */
export type ResultsStep = "scores" | "places" | "end";

/** The steps in the order they come. */
export const RESULTS_STEPS: readonly ResultsStep[] = ["scores", "places", "end"];

/** How long the end of the round ("Fine!") shows over the last frame, in milliseconds. */
export const FINISH_MS = 1500;

/** The delay between two result cards rising, from the left, in milliseconds. */
export const CARD_STAGGER_MS = 120;

/** When the scores start counting up, once the cards have risen, in milliseconds. */
export const COUNT_UP_DELAY_MS = 400;

/** How long a score takes to count up from 0 to the final score, in milliseconds. */
export const COUNT_UP_MS = 1500;

/** How long the final scores stay on show before the places, in milliseconds. */
export const SCORES_HOLD_MS = 700;

/** The delay between two places landing, from the last place to the first, in milliseconds. */
export const REVEAL_GAP_MS = 550;

/** How long a place takes to land, and the pause before the winner, in milliseconds. */
export const REVEAL_LAND_MS = 500;

/** How long the winner's announcement lasts before the menu, in milliseconds. */
export const WINNER_MS = 1800;

/** How long the places stay on show before the menu, when nobody is announced, in milliseconds. */
export const PLACES_HOLD_MS = 900;

/** What the places step reveals: how many reveal groups, and whether a winner is announced. */
export interface Reveal {
  /** How many groups of places land one after the other (players who share a place land together). */
  readonly groups: number;
  /** Whether a winner, or a tie, is announced at the end. */
  readonly winner: boolean;
}

/** The step after `step`; the end stays the end. */
export function nextStep(step: ResultsStep): ResultsStep {
  const index = RESULTS_STEPS.indexOf(step);
  return RESULTS_STEPS[Math.min(index + 1, RESULTS_STEPS.length - 1)] ?? "end";
}

/** How long the scores step lasts, in milliseconds: the count-up, then a moment to read. */
export function scoresStepMs(): number {
  return COUNT_UP_DELAY_MS + COUNT_UP_MS + SCORES_HOLD_MS;
}

/** When the winner is announced, from the start of the places step, in milliseconds. */
export function winnerDelayMs(reveal: Pick<Reveal, "groups">): number {
  return Math.max(0, revealGroupCount(reveal.groups) - 1) * REVEAL_GAP_MS + REVEAL_LAND_MS;
}

/** How long the places step lasts, in milliseconds. */
export function placesStepMs(reveal: Reveal): number {
  const groups = revealGroupCount(reveal.groups);
  if (reveal.winner) {
    return winnerDelayMs(reveal) + WINNER_MS;
  }
  if (groups === 0) {
    return PLACES_HOLD_MS;
  }
  return (groups - 1) * REVEAL_GAP_MS + REVEAL_LAND_MS + PLACES_HOLD_MS;
}

/** How long `step` lasts before the next one, in milliseconds: the end waits for the teacher. */
export function stepMs(step: ResultsStep, reveal: Reveal): number {
  switch (step) {
    case "scores":
      return scoresStepMs();
    case "places":
      return placesStepMs(reveal);
    case "end":
      return Number.POSITIVE_INFINITY;
  }
}

/**
 * The score shown `elapsedMs` into the scores step, counting up to `final`: 0 until the count-up
 * starts, then fast and slowing down (ease-out), `final` once it is over. A score of 0 or less, or
 * one that is not a finite number, shows as it is at once; an elapsed time that is not a finite
 * number counts as the start.
 */
export function countUp(final: number, elapsedMs: number): number {
  if (!Number.isFinite(final) || final <= 0) {
    return final;
  }
  const elapsed = Number.isFinite(elapsedMs) ? elapsedMs - COUNT_UP_DELAY_MS : 0;
  const progress = Math.min(Math.max(elapsed / COUNT_UP_MS, 0), 1);
  const eased = 1 - (1 - progress) ** 3;
  return progress >= 1 ? final : Math.min(final, Math.floor(final * eased));
}

/**
 * The reveal group of each entry of `places` (a place from 1, or `null` for a player without
 * one): group 0 is the last place, which lands first, and the first place lands last. Players who
 * share a place share a group. A player without a place has no group.
 */
export function revealGroups(places: readonly (number | null)[]): (number | null)[] {
  const distinct = [...new Set(places.filter((place): place is number => place !== null))].sort(
    (a, b) => b - a,
  );
  return places.map((place) => (place === null ? null : distinct.indexOf(place)));
}

function revealGroupCount(groups: number): number {
  return Number.isFinite(groups) ? Math.max(0, Math.floor(groups)) : 0;
}
