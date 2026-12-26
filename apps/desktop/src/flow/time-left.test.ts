import { describe, expect, it } from "vitest";

import {
  MIN_ELAPSED_MS,
  STALL_MS,
  observeProgress,
  secondsLeft,
  type TimeLeft,
} from "./time-left";

/** The estimate after the phase `phase` reached each `[ms, fraction]`, in turn. */
function observe(steps: readonly (readonly [number, number | null])[], phase = "studying"): TimeLeft | null {
  let timeLeft: TimeLeft | null = null;
  for (const [ms, fraction] of steps) {
    timeLeft = observeProgress(timeLeft, phase, fraction, ms);
  }
  return timeLeft;
}

/** One percent a second from 0 at 0 ms, for `seconds` seconds. */
function steady(seconds: number): [number, number][] {
  return Array.from({ length: seconds + 1 }, (_, second) => [second * 1000, second / 100]);
}

describe("secondsLeft", () => {
  it("tells the time left from a steady progress", () => {
    // 10 % in 10 s: 90 % to go takes 90 s.
    expect(secondsLeft(observe(steady(10)), 10_000)).toBeCloseTo(90, 5);
  });

  it("counts down with the clock between two steps", () => {
    expect(secondsLeft(observe(steady(10)), 12_000)).toBeCloseTo(88, 5);
  });

  it("gives no estimate before five percent", () => {
    // 4 % in 8 s: long enough, not far enough.
    expect(secondsLeft(observe(steady(4).map(([ms, f]) => [ms * 2, f])), 8_000)).toBeNull();
    expect(secondsLeft(observe(steady(5).map(([ms, f]) => [ms * 2, f])), 10_000)).not.toBeNull();
  });

  it("gives no estimate before three seconds, however fast the progress", () => {
    const fast = observe([
      [0, 0],
      [1_000, 0.2],
      [2_000, 0.4],
    ]);
    expect(secondsLeft(fast, 2_000)).toBeNull();
    const later = observeProgress(fast, "studying", 0.6, MIN_ELAPSED_MS);
    expect(secondsLeft(later, MIN_ELAPSED_MS)).not.toBeNull();
  });

  it("gives no estimate with nothing observed, or a progress that never moved", () => {
    expect(secondsLeft(null, 0)).toBeNull();
    expect(secondsLeft(observe([[0, 0]]), 5_000)).toBeNull();
    expect(
      secondsLeft(
        observe([
          [0, 0.3],
          [5_000, 0.3],
        ]),
        5_000,
      ),
    ).toBeNull();
  });

  it("gives no estimate while the progress stalls, and one again once it moves", () => {
    const timeLeft = observe(steady(10));
    expect(secondsLeft(timeLeft, 10_000 + STALL_MS)).not.toBeNull();
    expect(secondsLeft(timeLeft, 10_001 + STALL_MS)).toBeNull();
    const moving = observeProgress(timeLeft, "studying", 0.11, 30_000);
    expect(secondsLeft(moving, 30_000)).not.toBeNull();
  });

  it("counts a stall in the rate once the progress moves again, so the estimate grows", () => {
    const before = secondsLeft(observe(steady(10)), 10_000)!;
    // One more percent, but 20 s later.
    const after = secondsLeft(observeProgress(observe(steady(10)), "studying", 0.11, 30_000), 30_000)!;
    expect(after).toBeGreaterThan(before);
  });

  it("is never negative, also long after the last step", () => {
    const timeLeft = observe([
      [0, 0],
      [5_000, 0.9],
    ]);
    expect(secondsLeft(timeLeft, 5_000)).toBeCloseTo(0.556, 2);
    expect(secondsLeft(timeLeft, 5_000 + STALL_MS)).toBe(0);
  });

  it("says nothing is left once the phase is done", () => {
    expect(
      secondsLeft(
        observe([
          [0, 0],
          [4_000, 1],
        ]),
        4_000,
      ),
    ).toBe(0);
  });

  it("smooths a sudden burst instead of following it", () => {
    const steadyEstimate = secondsLeft(observe(steady(10)), 10_000)!;
    // A burst of 20 % in one second after a steady start.
    const burst = observeProgress(observe(steady(10)), "studying", 0.3, 11_000);
    const instant = (1 - 0.3) / (0.2 / 1000) / 1000; // 3.5 s, were the burst the new rate
    const estimate = secondsLeft(burst, 11_000)!;
    expect(estimate).toBeLessThan(steadyEstimate);
    expect(estimate).toBeGreaterThan(instant * 5);
  });
});

describe("observeProgress", () => {
  it("starts afresh in a new phase", () => {
    const studying = observeProgress(observe(steady(10), "downloading"), "studying", 0.5, 11_000);
    expect(studying).toMatchObject({ phase: "studying", startMs: 11_000, startFraction: 0.5, rate: null });
    expect(secondsLeft(studying, 11_000)).toBeNull();
  });

  it("starts afresh when the progress goes back, as a download starting its next file", () => {
    const restarted = observeProgress(observe(steady(10), "downloading"), "downloading", 0.01, 11_000);
    expect(restarted).toMatchObject({ startMs: 11_000, startFraction: 0.01, rate: null });
  });

  it("starts afresh when the clock goes back", () => {
    const back = observeProgress(observe(steady(10)), "studying", 0.2, 5_000);
    expect(back).toMatchObject({ startMs: 5_000, startFraction: 0.2, rate: null });
  });

  it("forgets the estimate when the progress is unknown or not a number", () => {
    const timeLeft = observe(steady(10));
    expect(observeProgress(timeLeft, "studying", null, 11_000)).toBeNull();
    expect(observeProgress(timeLeft, "studying", Number.NaN, 11_000)).toBeNull();
    expect(observeProgress(timeLeft, "studying", 0.2, Number.NaN)).toBeNull();
  });

  it("keeps the shares between 0 and 1", () => {
    expect(observeProgress(null, "studying", -0.5, 0)).toMatchObject({ startFraction: 0 });
    expect(observeProgress(null, "studying", 1.5, 0)).toMatchObject({ startFraction: 1 });
  });

  it("changes nothing when the progress stands still", () => {
    const timeLeft = observe(steady(10));
    expect(observeProgress(timeLeft, "studying", 0.1, 12_000)).toBe(timeLeft);
  });
});
