import { describe, expect, it } from "vitest";

import { LATENCY_WINDOW_SIZE, NO_LATENCY, summarizeLatency, withLatency } from "./latency";

function windowOf(...latencies: number[]) {
  return latencies.reduce((window, latency) => withLatency(window, latency), NO_LATENCY);
}

describe("withLatency", () => {
  it("adds each latency after the earlier ones", () => {
    expect(windowOf(0.02, 0.03).samplesSecs).toEqual([0.02, 0.03]);
  });

  it("keeps only the last latencies of the window", () => {
    const window = windowOf(...Array.from({ length: LATENCY_WINDOW_SIZE + 5 }, (_, i) => i));
    expect(window.samplesSecs).toHaveLength(LATENCY_WINDOW_SIZE);
    expect(window.samplesSecs[0]).toBe(5);
    expect(withLatency(windowOf(1, 2, 3), 4, 2).samplesSecs).toEqual([3, 4]);
  });

  it("keeps the latest latency with a window of one, or less", () => {
    expect(withLatency(windowOf(1, 2), 3, 1).samplesSecs).toEqual([3]);
    expect(withLatency(windowOf(1, 2), 3, 0).samplesSecs).toEqual([3]);
  });

  it("keeps the default number of latencies for a size that is not a number", () => {
    let window = NO_LATENCY;
    for (let i = 0; i < LATENCY_WINDOW_SIZE + 3; i += 1) {
      window = withLatency(window, i, Number.NaN);
    }
    expect(window.samplesSecs).toHaveLength(LATENCY_WINDOW_SIZE);
  });

  it("ignores negative and non-finite latencies", () => {
    const window = windowOf(0.02);
    for (const bad of [-0.001, Number.NaN, Number.POSITIVE_INFINITY]) {
      expect(withLatency(window, bad)).toBe(window);
    }
  });

  it("accepts a latency of zero", () => {
    expect(windowOf(0).samplesSecs).toEqual([0]);
  });
});

describe("summarizeLatency", () => {
  it("gives the latest, mean and worst latency in milliseconds", () => {
    expect(summarizeLatency(windowOf(0.02, 0.04, 0.021))).toEqual({
      latestMs: 21,
      meanMs: 27,
      worstMs: 40,
    });
  });

  it("has nothing to summarize before the first latency", () => {
    expect(summarizeLatency(NO_LATENCY)).toBeNull();
  });

  it("summarizes a single latency of zero", () => {
    expect(summarizeLatency(windowOf(0))).toEqual({ latestMs: 0, meanMs: 0, worstMs: 0 });
  });
});
