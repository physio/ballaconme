import { describe, expect, it } from "vitest";

import { FUN_TITLES } from "../round/fun-title";
import {
  COMEBACK_EMOJI,
  FUN_TITLE_EMOJI,
  PLACE_MEDALS,
  WAITING_EMOJI,
  WINNER_EMOJI,
  judgementSize,
  placeMedal,
  JUDGEMENT_EMOJI,
  JUDGEMENT_LEVELS,
  LEVEL_EMOJI,
  MISS_RUN_EMOJI,
  pickEmoji,
} from "./emoji";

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

  it("has several comeback emoji, none of them the miss run emoji", () => {
    expect(COMEBACK_EMOJI.length).toBeGreaterThan(1);
    expect(COMEBACK_EMOJI).not.toContain(MISS_RUN_EMOJI);
  });

  it("waits for an absent player with an emoji of its own", () => {
    expect(WAITING_EMOJI).toMatch(/\S/);
    expect(Object.values(JUDGEMENT_EMOJI).flat()).not.toContain(WAITING_EMOJI);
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
