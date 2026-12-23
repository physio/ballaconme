import { describe, expect, it } from "vitest";

import { STREAK_MILESTONES, reachedStreakMilestone, streakTier } from "./streak";

describe("STREAK_MILESTONES", () => {
  it("celebrates streaks of 5, 10 and 20", () => {
    expect(STREAK_MILESTONES).toEqual([5, 10, 20]);
  });
});

describe("streakTier", () => {
  it("is 0 below the first milestone", () => {
    expect(streakTier(0)).toBe(0);
    expect(streakTier(1)).toBe(0);
    expect(streakTier(4)).toBe(0);
  });

  it("goes up exactly at each milestone", () => {
    expect(streakTier(5)).toBe(1);
    expect(streakTier(9)).toBe(1);
    expect(streakTier(10)).toBe(2);
    expect(streakTier(19)).toBe(2);
    expect(streakTier(20)).toBe(3);
  });

  it("stays at the top tier for any longer streak", () => {
    expect(streakTier(21)).toBe(3);
    expect(streakTier(1000)).toBe(3);
    expect(streakTier(Number.POSITIVE_INFINITY)).toBe(0);
  });

  it("is 0 for what is not a streak", () => {
    expect(streakTier(-3)).toBe(0);
    expect(streakTier(Number.NaN)).toBe(0);
  });
});

describe("reachedStreakMilestone", () => {
  it("tells the milestone a growing streak reaches", () => {
    expect(reachedStreakMilestone(4, 5)).toBe(5);
    expect(reachedStreakMilestone(9, 10)).toBe(10);
    expect(reachedStreakMilestone(19, 20)).toBe(20);
  });

  it("reaches none between milestones or past the last", () => {
    expect(reachedStreakMilestone(0, 1)).toBeNull();
    expect(reachedStreakMilestone(5, 6)).toBeNull();
    expect(reachedStreakMilestone(20, 21)).toBeNull();
  });

  it("reaches none when the streak stays or breaks", () => {
    expect(reachedStreakMilestone(5, 5)).toBeNull();
    expect(reachedStreakMilestone(12, 0)).toBeNull();
  });

  it("tells the highest milestone when several are passed at once", () => {
    expect(reachedStreakMilestone(0, 12)).toBe(10);
    expect(reachedStreakMilestone(3, 25)).toBe(20);
  });

  it("reaches none for what is not a streak", () => {
    expect(reachedStreakMilestone(Number.NaN, 5)).toBeNull();
    expect(reachedStreakMilestone(4, Number.NaN)).toBeNull();
    expect(reachedStreakMilestone(4, Number.POSITIVE_INFINITY)).toBeNull();
  });
});
