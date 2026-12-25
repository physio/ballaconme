import { describe, expect, it } from "vitest";

import {
  FullscreenControl,
  applyFullscreen,
  isFullscreenKey,
  startsFullscreen,
  storedFullscreen,
  type FullscreenWindow,
  type PreferenceStore,
} from "./fullscreen";

function key(key: string, modifiers: Partial<KeyboardEvent> = {}) {
  return { key, altKey: false, ctrlKey: false, metaKey: false, shiftKey: false, repeat: false, ...modifiers };
}

class FakeWindow implements FullscreenWindow {
  changes: boolean[] = [];
  refuses = false;

  constructor(public fullscreen: boolean) {}

  async isFullscreen(): Promise<boolean> {
    return this.fullscreen;
  }

  async setFullscreen(fullscreen: boolean): Promise<void> {
    if (this.refuses) {
      throw new Error("not allowed");
    }
    this.changes.push(fullscreen);
    this.fullscreen = fullscreen;
  }
}

class MemoryStore implements PreferenceStore {
  refuses = false;

  constructor(public value: string | null = null) {}

  get(): string | null {
    if (this.refuses) {
      throw new Error("storage disabled");
    }
    return this.value;
  }

  set(value: string): void {
    if (this.refuses) {
      throw new Error("storage disabled");
    }
    this.value = value;
  }
}

describe("isFullscreenKey", () => {
  it("switches full screen with F11", () => {
    expect(isFullscreenKey(key("F11"))).toBe(true);
  });

  it("never switches full screen with Escape, which is back", () => {
    expect(isFullscreenKey(key("Escape"))).toBe(false);
    expect(isFullscreenKey(key("Esc"))).toBe(false);
  });

  it("ignores other keys, modified presses and a held F11's repeats", () => {
    expect(isFullscreenKey(key("f"))).toBe(false);
    expect(isFullscreenKey(key(""))).toBe(false);
    expect(isFullscreenKey(key("F11", { ctrlKey: true }))).toBe(false);
    expect(isFullscreenKey(key("F11", { altKey: true }))).toBe(false);
    expect(isFullscreenKey(key("F11", { shiftKey: true }))).toBe(false);
    expect(isFullscreenKey(key("F11", { metaKey: true }))).toBe(false);
    expect(isFullscreenKey(key("F11", { repeat: true }))).toBe(false);
  });
});

describe("startsFullscreen", () => {
  it("starts full screen when nothing is remembered", () => {
    expect(startsFullscreen(null)).toBe(true);
  });

  it("starts in a window only when the teacher chose one", () => {
    expect(startsFullscreen("off")).toBe(false);
    expect(startsFullscreen(" off\n")).toBe(false);
    expect(startsFullscreen("on")).toBe(true);
  });

  it("starts full screen when what is stored is unknown or empty", () => {
    expect(startsFullscreen("")).toBe(true);
    expect(startsFullscreen("OFF-ish")).toBe(true);
    expect(startsFullscreen("false")).toBe(true);
  });

  it("reads back what it stores", () => {
    expect(startsFullscreen(storedFullscreen(true))).toBe(true);
    expect(startsFullscreen(storedFullscreen(false))).toBe(false);
  });
});

describe("applyFullscreen", () => {
  it("enters and leaves full screen", async () => {
    const window = new FakeWindow(false);
    expect(await applyFullscreen(window, true)).toBe(true);
    expect(await applyFullscreen(window, false)).toBe(false);
    expect(window.changes).toEqual([true, false]);
  });

  it("changes nothing when the window already is as wanted", async () => {
    const window = new FakeWindow(true);
    expect(await applyFullscreen(window, true)).toBe(true);
    expect(window.changes).toEqual([]);
  });

  it("fails when the window refuses", async () => {
    const window = new FakeWindow(false);
    window.refuses = true;
    await expect(applyFullscreen(window, true)).rejects.toThrow("not allowed");
  });
});

describe("FullscreenControl", () => {
  it("keeps the full-screen window it starts with when nothing is remembered", async () => {
    const window = new FakeWindow(true);
    const control = new FullscreenControl(window, new MemoryStore());
    expect(control.fullscreen).toBe(true);
    expect(await control.start()).toBe(true);
    expect(window.changes).toEqual([]);
  });

  it("starts in a window when the teacher chose one", async () => {
    const window = new FakeWindow(true);
    const control = new FullscreenControl(window, new MemoryStore("off"));
    expect(control.fullscreen).toBe(false);
    expect(await control.start()).toBe(false);
    expect(window.changes).toEqual([false]);
  });

  it("starts full screen when the window opened in one but nothing says so", async () => {
    const window = new FakeWindow(false);
    expect(await new FullscreenControl(window, new MemoryStore()).start()).toBe(true);
    expect(window.changes).toEqual([true]);
  });

  it("starts full screen when the storage cannot be read", async () => {
    const store = new MemoryStore("off");
    store.refuses = true;
    const window = new FakeWindow(true);
    expect(await new FullscreenControl(window, store).start()).toBe(true);
    expect(window.changes).toEqual([]);
  });

  it("toggles with F11 and remembers the teacher's choice", async () => {
    const window = new FakeWindow(true);
    const store = new MemoryStore();
    const control = new FullscreenControl(window, store);
    expect(await control.toggle()).toBe(false);
    expect(store.value).toBe("off");
    expect(await control.toggle()).toBe(true);
    expect(store.value).toBe("on");
    expect(window.changes).toEqual([false, true]);
  });

  it("toggles from what the window is, even when it changed behind the game's back", async () => {
    const window = new FakeWindow(true);
    const control = new FullscreenControl(window, new MemoryStore());
    window.fullscreen = false;
    expect(await control.toggle()).toBe(true);
    expect(control.fullscreen).toBe(true);
  });

  it("applies two quick toggles one after the other", async () => {
    const window = new FakeWindow(true);
    const control = new FullscreenControl(window, new MemoryStore());
    const [first, second] = await Promise.all([control.toggle(), control.toggle()]);
    expect([first, second]).toEqual([false, true]);
    expect(window.changes).toEqual([false, true]);
  });

  it("sets full screen from the game menu and remembers it", async () => {
    const window = new FakeWindow(true);
    const store = new MemoryStore();
    const control = new FullscreenControl(window, store);
    expect(await control.set(false)).toBe(false);
    expect(store.value).toBe("off");
    // Setting what already is changes nothing in the window but still remembers it.
    expect(await control.set(false)).toBe(false);
    expect(window.changes).toEqual([false]);
  });

  it("tells its listeners about every change, and only about changes", async () => {
    const window = new FakeWindow(true);
    const control = new FullscreenControl(window, new MemoryStore());
    const heard: boolean[] = [];
    const stop = control.subscribe((fullscreen) => heard.push(fullscreen));
    await control.set(true);
    await control.toggle();
    await control.toggle();
    stop();
    await control.toggle();
    expect(heard).toEqual([false, true]);
  });

  it("remembers nothing and stays as it was when the window refuses, and goes on afterwards", async () => {
    const window = new FakeWindow(true);
    const store = new MemoryStore();
    const control = new FullscreenControl(window, store);
    window.refuses = true;
    await expect(control.toggle()).rejects.toThrow("not allowed");
    expect(store.value).toBeNull();
    expect(control.fullscreen).toBe(true);
    window.refuses = false;
    expect(await control.toggle()).toBe(false);
  });

  it("still switches full screen when the choice cannot be remembered", async () => {
    const window = new FakeWindow(true);
    const store = new MemoryStore();
    store.refuses = true;
    const control = new FullscreenControl(window, store);
    expect(await control.toggle()).toBe(false);
    expect(window.fullscreen).toBe(false);
  });
});
