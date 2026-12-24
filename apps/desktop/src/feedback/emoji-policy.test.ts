import { describe, expect, it } from "vitest";

import type { Judgement } from "../ipc/contract";
import { COMEBACK_EMOJI, JUDGEMENT_EMOJI, MISS_RUN_EMOJI } from "./emoji";
import {
  COMEBACK_AFTER_MISSES,
  DEFAULT_FEEDBACK_OPTIONS,
  FRESH_FEEDBACK_MEMORY,
  MIN_EMOJI_GAP_SECS,
  MISS_RUN_LENGTH,
  NOTABLE_MOMENTS,
  afterUnseenMove,
  judgementFeedback,
  maxEmojiPerMove,
  notableMoment,
  withinPace,
  type FeedbackMemory,
  type JudgedMove,
} from "./emoji-policy";

/** A random source that returns `values` in turn, then repeats the last one. */
function sequence(...values: number[]): () => number {
  let next = 0;
  return () => values[Math.min(next++, values.length - 1)] ?? 0;
}

/** A move judged `judgement`, ending at `endSecs`, with the streak going from `previous` to `streak`. */
function move(judgement: Judgement, endSecs = 10, previous = 0, streak = 0): JudgedMove {
  return { judgement, endSecs, previousStreak: previous, streak };
}

/**
 * Feeds `judgements`, one move a second from 1 s, to a player whose lane is always free, and
 * returns the emoji shown (or `null`) for each, following the domain's streak rule.
 */
function play(judgements: readonly Judgement[], random = sequence(0)): (string | null)[] {
  let memory: FeedbackMemory = FRESH_FEEDBACK_MEMORY;
  let streak = 0;
  return judgements.map((judgement, index) => {
    const next = judgement === "perfect" || judgement === "good" ? streak + 1 : 0;
    const result = judgementFeedback(memory, move(judgement, index + 1, streak, next), true, random);
    memory = result.memory;
    streak = next;
    return result.feedback?.emoji ?? null;
  });
}

describe("the policy's constants", () => {
  it("shows the 💩 after three misses, a comeback after two, and an emoji every three seconds at most", () => {
    expect(MISS_RUN_LENGTH).toBe(3);
    expect(COMEBACK_AFTER_MISSES).toBe(2);
    expect(MIN_EMOJI_GAP_SECS).toBe(3);
  });

  it("lists every notable moment, the most important first", () => {
    expect(NOTABLE_MOMENTS).toEqual(["streakMilestone", "comeback", "missRun", "perfect"]);
  });
});

describe("maxEmojiPerMove", () => {
  it("lets one lane in two show an emoji on the same move, rounded up", () => {
    expect([1, 2, 3, 4].map(maxEmojiPerMove)).toEqual([1, 1, 2, 2]);
  });

  it("lets a single lane show one for a count that makes no sense, and caps it at four players", () => {
    expect(maxEmojiPerMove(0)).toBe(1);
    expect(maxEmojiPerMove(Number.NaN)).toBe(1);
    expect(maxEmojiPerMove(9)).toBe(2);
  });
});

describe("notableMoment", () => {
  it("finds a PERFECT notable, and GOOD, OK and a single MISS ordinary", () => {
    expect(notableMoment(FRESH_FEEDBACK_MEMORY, move("perfect", 1, 0, 1))).toBe("perfect");
    expect(notableMoment(FRESH_FEEDBACK_MEMORY, move("good", 1, 0, 1))).toBeNull();
    expect(notableMoment(FRESH_FEEDBACK_MEMORY, move("ok"))).toBeNull();
    expect(notableMoment(FRESH_FEEDBACK_MEMORY, move("miss"))).toBeNull();
  });

  it("finds a streak milestone, even on a GOOD, before anything else", () => {
    expect(notableMoment(FRESH_FEEDBACK_MEMORY, move("good", 5, 4, 5))).toBe("streakMilestone");
    expect(notableMoment(FRESH_FEEDBACK_MEMORY, move("perfect", 10, 9, 10))).toBe("streakMilestone");
    expect(notableMoment(FRESH_FEEDBACK_MEMORY, move("good", 6, 5, 6))).toBeNull();
  });

  it("finds a comeback in a GOOD or better after two misses in a row or more", () => {
    const twoMisses = { ...FRESH_FEEDBACK_MEMORY, missRun: 2 };
    expect(notableMoment(twoMisses, move("good", 3, 0, 1))).toBe("comeback");
    expect(notableMoment({ ...twoMisses, missRun: 5 }, move("perfect", 3, 0, 1))).toBe("comeback");
    expect(notableMoment({ ...twoMisses, missRun: 1 }, move("good", 3, 0, 1))).toBeNull();
    expect(notableMoment(twoMisses, move("ok"))).toBeNull();
  });

  it("finds a miss run on the third miss in a row, once per run", () => {
    expect(notableMoment({ ...FRESH_FEEDBACK_MEMORY, missRun: 1 }, move("miss"))).toBeNull();
    expect(notableMoment({ ...FRESH_FEEDBACK_MEMORY, missRun: 2 }, move("miss"))).toBe("missRun");
    expect(notableMoment({ ...FRESH_FEEDBACK_MEMORY, missRun: 5 }, move("miss"))).toBe("missRun");
    expect(
      notableMoment({ ...FRESH_FEEDBACK_MEMORY, missRun: 5, missRunShown: true }, move("miss")),
    ).toBeNull();
  });

  it("never completes a miss run or a comeback with a count that is not a whole number from 1", () => {
    for (const count of [0, -3, 2.5, Number.NaN]) {
      const options = { ...DEFAULT_FEEDBACK_OPTIONS, missRunLength: count, comebackAfterMisses: count };
      const memory = { ...FRESH_FEEDBACK_MEMORY, missRun: 9 };
      expect(notableMoment(memory, move("miss"), options), String(count)).toBeNull();
      expect(notableMoment(memory, move("good", 1, 0, 1), options), String(count)).toBeNull();
    }
  });
});

describe("withinPace", () => {
  const shownAt5 = { ...FRESH_FEEDBACK_MEMORY, lastEmojiAtSecs: 5 };

  it("lets the first emoji of a player through", () => {
    expect(withinPace(FRESH_FEEDBACK_MEMORY, "perfect", 0)).toBe(true);
  });

  it("waits the minimum gap after the player's last emoji, inclusive", () => {
    expect(withinPace(shownAt5, "perfect", 7.9)).toBe(false);
    expect(withinPace(shownAt5, "perfect", 5 + MIN_EMOJI_GAP_SECS)).toBe(true);
    expect(withinPace(shownAt5, "missRun", 6)).toBe(false);
  });

  it("lets a streak milestone through at any time", () => {
    expect(withinPace(shownAt5, "streakMilestone", 5)).toBe(true);
  });

  it("never lets a move without a finite end through, except a milestone", () => {
    expect(withinPace(shownAt5, "perfect", Number.NaN)).toBe(false);
    expect(withinPace(shownAt5, "streakMilestone", Number.NaN)).toBe(true);
  });
});

describe("judgementFeedback", () => {
  it("shows a PERFECT with an emoji of its level, and remembers it", () => {
    const { feedback, memory } = judgementFeedback(FRESH_FEEDBACK_MEMORY, move("perfect", 4, 0, 1), true, () => 0);
    expect(feedback).toEqual({ judgement: "perfect", emoji: JUDGEMENT_EMOJI.perfect[0], moment: "perfect" });
    expect(memory).toEqual({ lastEmoji: JUDGEMENT_EMOJI.perfect[0], lastEmojiAtSecs: 4, missRun: 0, missRunShown: false });
  });

  it("shows nothing for ordinary judgements", () => {
    expect(play(["good", "ok", "miss", "ok", "good"])).toEqual([null, null, null, null, null]);
  });

  it("shows far fewer emoji than moves for a player who dances well", () => {
    const shown = play(Array.from({ length: 24 }, () => "perfect" as const));
    const emoji = shown.filter((value) => value !== null);
    // A PERFECT every three seconds at most, plus the milestones at 5, 10 and 20.
    expect(emoji.length).toBeLessThanOrEqual(24 / MIN_EMOJI_GAP_SECS + 3);
    expect(emoji.length).toBeGreaterThan(3);
  });

  it("never shows the same emoji twice in a row", () => {
    const shown = play(["perfect", "good", "good", "perfect", "good", "good", "perfect"], sequence(0)).filter(
      (value) => value !== null,
    );
    expect(shown.length).toBeGreaterThan(1);
    for (let i = 1; i < shown.length; i += 1) {
      expect(shown[i]).not.toBe(shown[i - 1]);
    }
  });

  it("shows the 💩 on the third miss in a row, and not again until the run ends", () => {
    const shown = play(["miss", "miss", "miss", "miss", "miss", "miss", "miss"]);
    expect(shown).toEqual([null, null, MISS_RUN_EMOJI, null, null, null, null]);
  });

  it("shows the 💩 again for a new miss run once the last one ended", () => {
    const shown = play(["miss", "miss", "miss", "ok", "miss", "miss", "miss"]);
    expect(shown.filter((emoji) => emoji === MISS_RUN_EMOJI)).toHaveLength(2);
  });

  it("holds the 💩 back within the emoji pace, and shows it on a later miss of the run", () => {
    // Half-second moves: a PERFECT ends at 1 s, the third miss at 2.5 s, too close to it.
    let memory = judgementFeedback(FRESH_FEEDBACK_MEMORY, move("perfect", 1, 0, 1), true, () => 0).memory;
    const shown = [1.5, 2, 2.5, 3, 3.5, 4].map((endSecs) => {
      const result = judgementFeedback(memory, move("miss", endSecs), true, () => 0);
      memory = result.memory;
      return result.feedback?.emoji ?? null;
    });
    expect(shown).toEqual([null, null, null, null, null, MISS_RUN_EMOJI]);
  });

  it("celebrates a comeback after a few misses", () => {
    const shown = play(["miss", "miss", "good"]);
    expect(COMEBACK_EMOJI).toContain(shown[2]);
  });

  it("celebrates a streak milestone even right after another emoji", () => {
    const shown = play(["good", "good", "good", "perfect", "good"]);
    expect(shown[3]).not.toBeNull();
    expect(JUDGEMENT_EMOJI.good).toContain(shown[4]);
  });

  it("shows nothing when the lane is not free, and keeps the pace for the next move", () => {
    const blocked = judgementFeedback(FRESH_FEEDBACK_MEMORY, move("perfect", 4, 0, 1), false, () => 0);
    expect(blocked.feedback).toBeNull();
    expect(blocked.memory).toEqual(FRESH_FEEDBACK_MEMORY);
    const next = judgementFeedback(blocked.memory, move("perfect", 5, 1, 2), true, () => 0);
    expect(next.feedback?.moment).toBe("perfect");
  });

  it("counts the misses in a row even when nothing shows", () => {
    const first = judgementFeedback(FRESH_FEEDBACK_MEMORY, move("miss"), true, () => 0);
    expect(first.feedback).toBeNull();
    expect(first.memory.missRun).toBe(1);
    const after = judgementFeedback(first.memory, move("ok", 11), true, () => 0);
    expect(after.memory.missRun).toBe(0);
  });

  it("keeps the time of the last emoji when a milestone comes with a garbled move end", () => {
    const memory = { ...FRESH_FEEDBACK_MEMORY, lastEmojiAtSecs: 3 };
    const { feedback, memory: next } = judgementFeedback(memory, move("good", Number.NaN, 4, 5), true, () => 0);
    expect(feedback?.moment).toBe("streakMilestone");
    expect(next.lastEmojiAtSecs).toBe(3);
  });
});

describe("afterUnseenMove", () => {
  it("ends the miss run, so that a player who comes back starts afresh", () => {
    const memory = { lastEmoji: "🐢", lastEmojiAtSecs: 4, missRun: 2, missRunShown: false };
    const back = afterUnseenMove(memory);
    expect(back).toEqual({ ...memory, missRun: 0 });
    // Back with a miss: no 💩, and a GOOD is no comeback.
    expect(judgementFeedback(back, move("miss", 20), true, () => 0).feedback).toBeNull();
    expect(notableMoment(back, move("good", 20, 0, 1))).toBeNull();
  });

  it("lets a new miss run show its 💩 again", () => {
    const back = afterUnseenMove({ ...FRESH_FEEDBACK_MEMORY, missRun: 4, missRunShown: true });
    expect(back.missRunShown).toBe(false);
  });

  it("keeps a memory without a miss run as it is", () => {
    expect(afterUnseenMove(FRESH_FEEDBACK_MEMORY)).toBe(FRESH_FEEDBACK_MEMORY);
  });
});
