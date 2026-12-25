import { describe, expect, it } from "vitest";

import {
  OPEN_PAUSE_MENU,
  RESUME_COUNTDOWN_SECS,
  nextResumeStep,
  pauseKeyAction,
  type PauseMenu,
} from "./pause-menu";

const confirming: PauseMenu = { kind: "menu", confirmingQuit: true };
const resuming: PauseMenu = { kind: "resuming", secondsLeft: 2 };

describe("pauseKeyAction", () => {
  it("pauses on Space or Escape while the round plays, wherever the focus is", () => {
    for (const key of ["space", "escape"] as const) {
      expect(pauseKeyAction(null, key, false)).toBe("pause");
      expect(pauseKeyAction(null, key, true)).toBe("pause");
    }
  });

  it("resumes on Escape from the menu, as in classic games", () => {
    expect(pauseKeyAction(OPEN_PAUSE_MENU, "escape", true)).toBe("resume");
    expect(pauseKeyAction(OPEN_PAUSE_MENU, "escape", false)).toBe("resume");
  });

  it("lets Space press the focused button of the menu instead of acting itself", () => {
    expect(pauseKeyAction(OPEN_PAUSE_MENU, "space", true)).toBe("none");
    expect(pauseKeyAction(confirming, "space", true)).toBe("none");
  });

  it("resumes on Space from the menu when no button has the focus", () => {
    expect(pauseKeyAction(OPEN_PAUSE_MENU, "space", false)).toBe("resume");
  });

  it("goes back to the menu on Escape from the quit confirmation, never quitting by key", () => {
    expect(pauseKeyAction(confirming, "escape", true)).toBe("backToMenu");
    expect(pauseKeyAction(confirming, "escape", false)).toBe("backToMenu");
    expect(pauseKeyAction(confirming, "space", false)).toBe("none");
  });

  it("stops the resume countdown and goes back to the menu on either key", () => {
    for (const key of ["space", "escape"] as const) {
      expect(pauseKeyAction(resuming, key, false)).toBe("backToMenu");
      expect(pauseKeyAction(resuming, key, true)).toBe("backToMenu");
    }
  });
});

describe("nextResumeStep", () => {
  it("counts the resume countdown down one second at a time", () => {
    expect(nextResumeStep(RESUME_COUNTDOWN_SECS)).toEqual({ kind: "resuming", secondsLeft: 2 });
    expect(nextResumeStep(2)).toEqual({ kind: "resuming", secondsLeft: 1 });
  });

  it("ends the countdown after its last second, never showing zero", () => {
    expect(nextResumeStep(1)).toBeNull();
    expect(nextResumeStep(0)).toBeNull();
    expect(nextResumeStep(-3)).toBeNull();
  });

  it("ends the countdown at once for a number that is not one", () => {
    expect(nextResumeStep(Number.NaN)).toBeNull();
    expect(nextResumeStep(Number.POSITIVE_INFINITY)).toBeNull();
  });

  it("counts from the whole seconds of a fractional start", () => {
    expect(nextResumeStep(2.7)).toEqual({ kind: "resuming", secondsLeft: 1 });
  });
});
