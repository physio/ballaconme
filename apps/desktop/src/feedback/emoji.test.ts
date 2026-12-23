import { describe, expect, it } from "vitest";

import type { Judgement } from "../ipc/contract";
import { FUN_TITLES } from "../round/fun-title";
import {
  DEFAULT_FEEDBACK_OPTIONS,
  FUN_TITLE_EMOJI,
  PLACE_MEDALS,
  WINNER_EMOJI,
  judgementSize,
  placeMedal,
  FRESH_FEEDBACK_MEMORY,
  JUDGEMENT_EMOJI,
  JUDGEMENT_LEVELS,
  LEVEL_EMOJI,
  MISS_RUN_EMOJI,
  MISS_RUN_LENGTH,
  judgementFeedback,
  pickEmoji,
  type FeedbackMemory,
} from "./emoji";

/** A random source that returns `values` in turn, then repeats the last one. */
function sequence(...values: number[]): () => number {
  let next = 0;
  return () => values[Math.min(next++, values.length - 1)] ?? 0;
}

/** Feeds `judgements` one after the other and returns the emoji shown. */
function show(judgements: Judgement[], random = sequence(0)): string[] {
  let memory: FeedbackMemory = FRESH_FEEDBACK_MEMORY;
  return judgements.map((judgement) => {
    const result = judgementFeedback(memory, judgement, random);
    memory = result.memory;
    return result.feedback.emoji;
  });
}

describe("the emoji table", () => {
  it("has kid-friendly emoji for every level, and the level emoji is one of them", () => {
    for (const level of JUDGEMENT_LEVELS) {
      expect(JUDGEMENT_EMOJI[level].length).toBeGreaterThan(1);
      expect(JUDGEMENT_EMOJI[level]).toContain(LEVEL_EMOJI[level]);
    }
  });

  it("never uses the miss run emoji for a single judgement", () => {
    for (const level of JUDGEMENT_LEVELS) {
      expect(JUDGEMENT_EMOJI[level]).not.toContain(MISS_RUN_EMOJI);
    }
  });

  it("completes a miss run after three misses by default", () => {
    expect(MISS_RUN_LENGTH).toBe(3);
  });
});

describe("pickEmoji", () => {
  it("picks by the random number across the list", () => {
    expect(pickEmoji(["a", "b", "c"], undefined, () => 0)).toBe("a");
    expect(pickEmoji(["a", "b", "c"], undefined, () => 0.5)).toBe("b");
    expect(pickEmoji(["a", "b", "c"], undefined, () => 0.99)).toBe("c");
  });

  it("never picks the previous emoji when there is another one", () => {
    for (const random of [0, 0.3, 0.6, 0.99]) {
      expect(pickEmoji(["a", "b", "c"], "a", () => random)).not.toBe("a");
    }
    expect(pickEmoji(["a", "b"], "b", () => 0.99)).toBe("a");
  });

  it("repeats the only emoji of a one-emoji list", () => {
    expect(pickEmoji(["a"], "a", () => 0.5)).toBe("a");
  });

  it("clamps random numbers out of range or not finite", () => {
    expect(pickEmoji(["a", "b"], undefined, () => 1)).toBe("b");
    expect(pickEmoji(["a", "b"], undefined, () => 7)).toBe("b");
    expect(pickEmoji(["a", "b"], undefined, () => -1)).toBe("a");
    expect(pickEmoji(["a", "b"], undefined, () => Number.NaN)).toBe("a");
  });

  it("fails on an empty list", () => {
    expect(() => pickEmoji([], undefined, () => 0)).toThrow(/no emoji/);
  });
});

describe("judgementFeedback", () => {
  it("shows an emoji of the judgement's level", () => {
    for (const level of JUDGEMENT_LEVELS) {
      const { feedback } = judgementFeedback(FRESH_FEEDBACK_MEMORY, level, Math.random);
      expect(JUDGEMENT_EMOJI[level]).toContain(feedback.emoji);
      expect(feedback.judgement).toBe(level);
      expect(feedback.missRunCompleted).toBe(false);
    }
  });

  it("does not show the same emoji twice in a row when the level repeats", () => {
    const shown = show(["perfect", "perfect", "perfect", "perfect"], sequence(0));
    for (let i = 1; i < shown.length; i += 1) {
      expect(shown[i]).not.toBe(shown[i - 1]);
    }
  });

  it("shows the miss run emoji on the third miss in a row", () => {
    const shown = show(["miss", "miss", "miss"]);
    expect(shown.slice(0, 2)).not.toContain(MISS_RUN_EMOJI);
    expect(shown[2]).toBe(MISS_RUN_EMOJI);
  });

  it("starts the miss run again after it completes", () => {
    const shown = show(["miss", "miss", "miss", "miss", "miss", "miss"]);
    expect(shown.map((emoji) => emoji === MISS_RUN_EMOJI)).toEqual([
      false,
      false,
      true,
      false,
      false,
      true,
    ]);
  });

  it("ends the miss run on any other judgement", () => {
    for (const other of ["perfect", "good", "ok"] as const) {
      const shown = show(["miss", "miss", other, "miss", "miss"]);
      expect(shown).not.toContain(MISS_RUN_EMOJI);
    }
  });

  it("remembers the miss run and the emoji shown", () => {
    const first = judgementFeedback(FRESH_FEEDBACK_MEMORY, "miss", () => 0);
    expect(first.memory).toEqual({ lastEmoji: JUDGEMENT_EMOJI.miss[0], missRun: 1 });
    const third = judgementFeedback({ lastEmoji: "🐢", missRun: 2 }, "miss", () => 0);
    expect(third.feedback.missRunCompleted).toBe(true);
    expect(third.memory).toEqual({ lastEmoji: MISS_RUN_EMOJI, missRun: 0 });
  });

  it("follows a configured miss run length", () => {
    const options = { ...DEFAULT_FEEDBACK_OPTIONS, missRunLength: 1 };
    const { feedback } = judgementFeedback(FRESH_FEEDBACK_MEMORY, "miss", () => 0, options);
    expect(feedback.emoji).toBe(MISS_RUN_EMOJI);
  });

  it("never completes a miss run with a length that is not a whole number from 1", () => {
    for (const missRunLength of [0, -3, 2.5, Number.NaN]) {
      const options = { ...DEFAULT_FEEDBACK_OPTIONS, missRunLength };
      let memory = FRESH_FEEDBACK_MEMORY;
      for (let i = 0; i < 6; i += 1) {
        const result = judgementFeedback(memory, "miss", () => 0, options);
        expect(result.feedback.missRunCompleted).toBe(false);
        memory = result.memory;
      }
    }
  });
});

describe("judgementSize", () => {
  it("is large with one or two players", () => {
    expect(judgementSize(1)).toBe("large");
    expect(judgementSize(2)).toBe("large");
  });

  it("gets smaller as the lanes get narrower", () => {
    expect(judgementSize(3)).toBe("medium");
    expect(judgementSize(4)).toBe("small");
  });

  it("stays large for no player or a count that is not a number, and small beyond four", () => {
    expect(judgementSize(0)).toBe("large");
    expect(judgementSize(Number.NaN)).toBe("large");
    expect(judgementSize(7)).toBe("small");
  });
});

describe("the results' emoji", () => {
  it("gives the first three places a medal, and the others none", () => {
    expect([1, 2, 3].map(placeMedal)).toEqual([...PLACE_MEDALS]);
    expect(placeMedal(4)).toBeUndefined();
  });

  it("gives no medal to a place that is not one", () => {
    expect(placeMedal(0)).toBeUndefined();
    expect(placeMedal(-1)).toBeUndefined();
    expect(placeMedal(1.5)).toBeUndefined();
  });

  it("has an emoji for the winner and for every fun title", () => {
    expect(WINNER_EMOJI).toMatch(/\S/);
    for (const title of FUN_TITLES) {
      expect(FUN_TITLE_EMOJI[title], title).toMatch(/\S/);
    }
    expect(Object.keys(FUN_TITLE_EMOJI).sort()).toEqual([...FUN_TITLES].sort());
  });
});
