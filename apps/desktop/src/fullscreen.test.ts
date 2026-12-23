import { describe, expect, it } from "vitest";

import { applyFullscreen, fullscreenCommand, type FullscreenWindow } from "./fullscreen";

function key(key: string, modifiers: Partial<KeyboardEvent> = {}) {
  return { key, altKey: false, ctrlKey: false, metaKey: false, shiftKey: false, ...modifiers };
}

class FakeWindow implements FullscreenWindow {
  changes: boolean[] = [];

  constructor(public fullscreen: boolean) {}

  async isFullscreen(): Promise<boolean> {
    return this.fullscreen;
  }

  async setFullscreen(fullscreen: boolean): Promise<void> {
    this.changes.push(fullscreen);
    this.fullscreen = fullscreen;
  }
}

describe("fullscreenCommand", () => {
  it("toggles on F11 and leaves on Escape", () => {
    expect(fullscreenCommand(key("F11"))).toBe("toggle");
    expect(fullscreenCommand(key("Escape"))).toBe("leave");
  });

  it("ignores other keys and modified presses", () => {
    expect(fullscreenCommand(key("f"))).toBeUndefined();
    expect(fullscreenCommand(key(""))).toBeUndefined();
    expect(fullscreenCommand(key("F11", { ctrlKey: true }))).toBeUndefined();
    expect(fullscreenCommand(key("Escape", { shiftKey: true }))).toBeUndefined();
  });
});

describe("applyFullscreen", () => {
  it("enters and leaves full screen on toggle", async () => {
    const window = new FakeWindow(false);
    expect(await applyFullscreen(window, "toggle")).toBe(true);
    expect(await applyFullscreen(window, "toggle")).toBe(false);
    expect(window.changes).toEqual([true, false]);
  });

  it("leaves full screen on leave", async () => {
    const window = new FakeWindow(true);
    expect(await applyFullscreen(window, "leave")).toBe(false);
    expect(window.changes).toEqual([false]);
  });

  it("changes nothing when leaving a window that is not full screen", async () => {
    const window = new FakeWindow(false);
    expect(await applyFullscreen(window, "leave")).toBe(false);
    expect(window.changes).toEqual([]);
  });
});
