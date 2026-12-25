// @vitest-environment happy-dom

import { beforeEach, describe, expect, it } from "vitest";

import { Navigator } from "./navigator";
import {
  FAST_STEP_SECS,
  HELD_STEP_MS,
  SLOW_STEPS,
  TimeStepper,
  stepTrimTime,
  trimStepSecs,
} from "./time-stepper";

describe("trimStepSecs", () => {
  it("goes a second at a time for single presses", () => {
    expect(trimStepSecs(0)).toBe(1);
    expect(trimStepSecs(SLOW_STEPS - 1)).toBe(1);
  });

  it("speeds up once the key has been held for a while", () => {
    expect(trimStepSecs(SLOW_STEPS)).toBe(FAST_STEP_SECS);
    expect(trimStepSecs(500)).toBe(FAST_STEP_SECS);
  });

  it("stays slow for a count that makes no sense", () => {
    expect(trimStepSecs(Number.NaN)).toBe(1);
    expect(trimStepSecs(-3)).toBe(1);
  });
});

describe("stepTrimTime", () => {
  it("moves a typed time by a second each way", () => {
    expect(stepTrimTime("1:30", 1, 180, "start")).toBe("1:31");
    expect(stepTrimTime("1:30", -1, 180, "end")).toBe("1:29");
    expect(stepTrimTime("90", 5, 180, "start")).toBe("1:35");
  });

  it("starts an empty start from the beginning, and an empty end from the end", () => {
    expect(stepTrimTime("", 1, 180, "start")).toBe("0:01");
    expect(stepTrimTime("", -1, 180, "end")).toBe("2:59");
  });

  it("empties a time that reaches its edge of the video", () => {
    expect(stepTrimTime("0:01", -1, 180, "start")).toBe("");
    expect(stepTrimTime("", -1, 180, "start")).toBe("");
    expect(stepTrimTime("2:59", 1, 180, "end")).toBe("");
    expect(stepTrimTime("", 5, 180, "end")).toBe("");
  });

  it("keeps the time inside the video", () => {
    expect(stepTrimTime("2:58", 5, 180, "start")).toBe("3:00");
    expect(stepTrimTime("0:03", -5, 180, "end")).toBe("0:00");
  });

  it("steps onto whole seconds from a typed fraction", () => {
    expect(stepTrimTime("1:30.5", 1, 180, "start")).toBe("1:31");
    expect(stepTrimTime("1:30.5", -1, 180, "start")).toBe("1:30");
  });

  it("starts again from the edge when the typed time cannot be read", () => {
    expect(stepTrimTime("abc", 1, 180, "start")).toBe("0:01");
    expect(stepTrimTime("abc", -1, 180, "end")).toBe("2:59");
  });

  it("copes with a video whose length is unknown", () => {
    expect(stepTrimTime("", 1, Number.NaN, "start")).toBe("");
    expect(stepTrimTime("", -1, 0, "end")).toBe("");
  });
});

describe("TimeStepper", () => {
  let clock: number;
  let changes: number;
  let stepper: TimeStepper;

  beforeEach(() => {
    clock = 0;
    changes = 0;
    stepper = new TimeStepper({
      id: "trim-start",
      edge: "start",
      placeholder: "From the start",
      durationSecs: () => 180,
      changed: () => {
        changes += 1;
      },
      now: () => clock,
    });
    document.body.replaceChildren(stepper.root);
  });

  it("is a text field between two arrows, empty meaning the edge", () => {
    expect(stepper.input.id).toBe("trim-start");
    expect(stepper.input.placeholder).toBe("From the start");
    expect(stepper.value).toBe("");
    expect(stepper.root.querySelectorAll(".cycler-arrow")).toHaveLength(2);
  });

  it("steps a second per press, and says so", () => {
    stepper.step(1);
    clock += 1000;
    stepper.step(1);
    expect(stepper.value).toBe("0:02");
    expect(changes).toBe(2);
  });

  it("speeds up while the key is held, and slows down again after a pause", () => {
    for (let press = 0; press <= SLOW_STEPS; press += 1) {
      stepper.step(1);
      clock += HELD_STEP_MS / 2;
    }
    expect(stepper.value).toBe(`0:${String(SLOW_STEPS + FAST_STEP_SECS).padStart(2, "0")}`);
    clock += HELD_STEP_MS * 4;
    stepper.step(-1);
    expect(stepper.value).toBe(`0:${String(SLOW_STEPS + FAST_STEP_SECS - 1).padStart(2, "0")}`);
  });

  it("steps with a click on an arrow, selecting the field", () => {
    stepper.root.querySelector<HTMLElement>(".cycler-next")!.click();
    expect(stepper.value).toBe("0:01");
    expect(document.activeElement).toBe(stepper.input);
    clock += 1000;
    stepper.root.querySelector<HTMLElement>(".cycler-previous")!.click();
    expect(stepper.value).toBe("");
  });

  it("tells about typed changes too", () => {
    stepper.value = "1:00";
    stepper.input.dispatchEvent(new Event("input"));
    expect(changes).toBe(1);
    expect(stepper.value).toBe("1:00");
  });

  it("takes the left and right arrows of the game's navigation while not typed in", () => {
    const navigator = new Navigator({
      root: document.body,
      screen: () => document.body,
      measure: () => ({ left: 0, top: 0, width: 100, height: 40 }),
    });
    stepper.input.focus();
    navigator.run("right");
    expect(stepper.value).toBe("0:01");
    expect(document.activeElement).toBe(stepper.input);
  });
});
