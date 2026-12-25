import { describe, expect, it } from "vitest";

import { REPLAY_HOLD_MS, REPLAY_PASSES, REPLAY_SPEED, passMs, replayInstant } from "./replay-schedule";

const oneSecond = { durationSecs: 1 };
const halfSecond = { durationSecs: 0.5 };

describe("passMs", () => {
  it("plays a clip slower than life, then holds its last pose", () => {
    expect(passMs(oneSecond)).toBeCloseTo(1000 / REPLAY_SPEED + REPLAY_HOLD_MS);
    expect(REPLAY_SPEED).toBeLessThan(1);
  });

  it("holds a clip without duration, or with a broken one, for the hold alone", () => {
    expect(passMs({ durationSecs: 0 })).toBe(REPLAY_HOLD_MS);
    expect(passMs({ durationSecs: -2 })).toBe(REPLAY_HOLD_MS);
    expect(passMs({ durationSecs: Number.NaN })).toBe(REPLAY_HOLD_MS);
  });
});

describe("replayInstant", () => {
  it("starts with the first clip, from its start", () => {
    expect(replayInstant([oneSecond, halfSecond], 0)).toEqual({ clip: 0, timeSecs: 0 });
  });

  it("plays a clip slower than life", () => {
    expect(replayInstant([oneSecond], 400)?.timeSecs).toBeCloseTo(0.4 * REPLAY_SPEED);
  });

  it("holds the last pose at the end of a pass", () => {
    const end = passMs(oneSecond) - REPLAY_HOLD_MS / 2;
    expect(replayInstant([oneSecond], end)).toEqual({ clip: 0, timeSecs: 1 });
  });

  it("plays each clip several times before the next one", () => {
    const pass = passMs(oneSecond);
    expect(replayInstant([oneSecond, halfSecond], pass + 10)?.clip).toBe(0);
    expect(replayInstant([oneSecond, halfSecond], pass * REPLAY_PASSES + 10)?.clip).toBe(1);
  });

  it("loops back to the first clip after the last one", () => {
    const cycle = (passMs(oneSecond) + passMs(halfSecond)) * REPLAY_PASSES;
    expect(replayInstant([oneSecond, halfSecond], cycle + 1)?.clip).toBe(0);
  });

  it("starts from the beginning for a negative or broken elapsed time", () => {
    expect(replayInstant([oneSecond], -50)).toEqual({ clip: 0, timeSecs: 0 });
    expect(replayInstant([oneSecond], Number.NaN)).toEqual({ clip: 0, timeSecs: 0 });
  });

  it("shows nothing without clips", () => {
    expect(replayInstant([], 100)).toBeUndefined();
  });

  it("shows a clip of a single pose, which lasts no time", () => {
    expect(replayInstant([{ durationSecs: 0 }], 300)).toEqual({ clip: 0, timeSecs: 0 });
  });
});
