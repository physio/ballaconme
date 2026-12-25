import { describe, expect, it } from "vitest";

import {
  COUNT_UP_DELAY_MS,
  COUNT_UP_MS,
  FINISH_MS,
  PLACES_HOLD_MS,
  RESULTS_STEPS,
  REVEAL_GAP_MS,
  REVEAL_LAND_MS,
  SCORES_HOLD_MS,
  WINNER_MS,
  countUp,
  nextStep,
  placesStepMs,
  revealGroups,
  scoresStepMs,
  stepMs,
  winnerDelayMs,
} from "./results-sequence";

describe("the steps of the results sequence", () => {
  it("goes from the scores to the places to the end, and stays at the end", () => {
    expect(RESULTS_STEPS).toEqual(["scores", "places", "end"]);
    expect(nextStep("scores")).toBe("places");
    expect(nextStep("places")).toBe("end");
    expect(nextStep("end")).toBe("end");
  });

  it("keeps the whole sequence short enough for a class: a few seconds before the menu", () => {
    const fourPlayers = { groups: 4, winner: true };
    const total = FINISH_MS + scoresStepMs() + placesStepMs(fourPlayers);
    expect(total).toBeGreaterThan(4000);
    expect(total).toBeLessThanOrEqual(9000);
    // "Fine!" lasts about a second and a half, the count-up about as long.
    expect(FINISH_MS).toBe(1500);
    expect(COUNT_UP_MS).toBe(1500);
  });

  it("counts the scores up, then leaves them on show for a moment", () => {
    expect(scoresStepMs()).toBe(COUNT_UP_DELAY_MS + COUNT_UP_MS + SCORES_HOLD_MS);
    expect(stepMs("scores", { groups: 2, winner: true })).toBe(scoresStepMs());
  });

  it("lands the places one group after the other, then announces the winner", () => {
    expect(winnerDelayMs({ groups: 4 })).toBe(3 * REVEAL_GAP_MS + REVEAL_LAND_MS);
    expect(placesStepMs({ groups: 4, winner: true })).toBe(winnerDelayMs({ groups: 4 }) + WINNER_MS);
    expect(placesStepMs({ groups: 2, winner: true })).toBeLessThan(placesStepMs({ groups: 4, winner: true }));
  });

  it("shows a lone player's fun title briefly, with no winner to announce", () => {
    expect(placesStepMs({ groups: 1, winner: false })).toBe(REVEAL_LAND_MS + PLACES_HOLD_MS);
    expect(placesStepMs({ groups: 1, winner: false })).toBeLessThan(placesStepMs({ groups: 2, winner: true }));
  });

  it("holds the places only briefly when nobody played, with nothing to reveal", () => {
    expect(placesStepMs({ groups: 0, winner: false })).toBe(PLACES_HOLD_MS);
    expect(winnerDelayMs({ groups: 0 })).toBe(REVEAL_LAND_MS);
  });

  it("treats a group count that is not a whole number as none or rounds it down", () => {
    expect(placesStepMs({ groups: Number.NaN, winner: false })).toBe(PLACES_HOLD_MS);
    expect(placesStepMs({ groups: -3, winner: false })).toBe(PLACES_HOLD_MS);
    expect(placesStepMs({ groups: 2.7, winner: false })).toBe(placesStepMs({ groups: 2, winner: false }));
  });

  it("waits at the end for the teacher, for ever", () => {
    expect(stepMs("end", { groups: 4, winner: true })).toBe(Number.POSITIVE_INFINITY);
  });
});

describe("countUp", () => {
  it("counts a score up from 0 to the final score over the count-up", () => {
    expect(countUp(1840, 0)).toBe(0);
    expect(countUp(1840, COUNT_UP_DELAY_MS)).toBe(0);
    const middle = countUp(1840, COUNT_UP_DELAY_MS + COUNT_UP_MS / 2);
    expect(middle).toBeGreaterThan(0);
    expect(middle).toBeLessThan(1840);
    expect(countUp(1840, COUNT_UP_DELAY_MS + COUNT_UP_MS)).toBe(1840);
  });

  it("runs fast first and slows down near the final score", () => {
    const quarter = countUp(1000, COUNT_UP_DELAY_MS + COUNT_UP_MS / 4);
    // Ease-out: more than a quarter of the points in the first quarter of the time.
    expect(quarter).toBeGreaterThan(250);
  });

  it("never goes past the final score, nor down", () => {
    let previous = 0;
    for (let elapsed = 0; elapsed <= COUNT_UP_DELAY_MS + COUNT_UP_MS + 500; elapsed += 37) {
      const shown = countUp(777, elapsed);
      expect(shown).toBeGreaterThanOrEqual(previous);
      expect(shown).toBeLessThanOrEqual(777);
      expect(Number.isInteger(shown)).toBe(true);
      previous = shown;
    }
    expect(previous).toBe(777);
  });

  it("shows a score of 0 at once", () => {
    expect(countUp(0, 0)).toBe(0);
    expect(countUp(0, COUNT_UP_DELAY_MS + 10)).toBe(0);
  });

  it("shows a score that is not a positive finite number as it is", () => {
    expect(countUp(-5, 500)).toBe(-5);
    expect(countUp(Number.NaN, 500)).toBeNaN();
    expect(countUp(Number.POSITIVE_INFINITY, 500)).toBe(Number.POSITIVE_INFINITY);
  });

  it("counts an elapsed time that is not a finite number, or a negative one, as the start", () => {
    expect(countUp(500, Number.NaN)).toBe(0);
    expect(countUp(500, -1000)).toBe(0);
  });
});

describe("revealGroups", () => {
  it("reveals the last place first and the first place last", () => {
    expect(revealGroups([1, 2, 3, 4])).toEqual([3, 2, 1, 0]);
    expect(revealGroups([2, 1])).toEqual([0, 1]);
  });

  it("lands players who share a place together", () => {
    // A tie for the first place, then the third.
    expect(revealGroups([1, 3, 1])).toEqual([1, 0, 1]);
    expect(revealGroups([1, 1])).toEqual([0, 0]);
  });

  it("gives players without a place no group", () => {
    expect(revealGroups([null, 1, null, 2])).toEqual([null, 1, null, 0]);
    expect(revealGroups([null, null])).toEqual([null, null]);
  });

  it("gives a lone player the only group, and nobody none", () => {
    expect(revealGroups([1])).toEqual([0]);
    expect(revealGroups([])).toEqual([]);
  });
});
