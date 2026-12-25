// @vitest-environment happy-dom

import { beforeEach, describe, expect, it } from "vitest";

import { POINTER_IDLE_CLASS, POINTER_IDLE_MS, PointerIdle, watchPointer, type PointerWatch } from "./pointer-idle";

describe("PointerIdle", () => {
  it("hides the pointer after the idle time without movement", () => {
    const idle = new PointerIdle(0);
    expect(idle.update(POINTER_IDLE_MS - 1, false)).toBe(false);
    expect(idle.update(POINTER_IDLE_MS, false)).toBe(true);
    expect(idle.hidden).toBe(true);
  });

  it("waits about two and a half seconds by default", () => {
    expect(POINTER_IDLE_MS).toBeGreaterThanOrEqual(2000);
    expect(POINTER_IDLE_MS).toBeLessThanOrEqual(3000);
  });

  it("shows the pointer again on movement, and counts the idle time from it", () => {
    const idle = new PointerIdle(0, 1000);
    idle.update(1000, false);
    expect(idle.move(10, 10, 1500)).toBe(true);
    expect(idle.hidden).toBe(false);
    expect(idle.update(2499, false)).toBe(false);
    expect(idle.update(2500, false)).toBe(true);
  });

  it("tells how long until it hides, and nothing to wait for once hidden", () => {
    const idle = new PointerIdle(0, 1000);
    expect(idle.remaining(0, false)).toBe(1000);
    expect(idle.remaining(400, false)).toBe(600);
    expect(idle.remaining(5000, false)).toBe(0);
    idle.update(5000, false);
    expect(idle.remaining(6000, false)).toBeUndefined();
  });

  it("ignores events at the place the pointer already is", () => {
    const idle = new PointerIdle(0, 1000);
    expect(idle.move(5, 5, 0)).toBe(true);
    idle.update(1000, false);
    expect(idle.move(5, 5, 1200)).toBe(false);
    expect(idle.hidden).toBe(true);
  });

  it("ignores movement without a place", () => {
    const idle = new PointerIdle(0, 1000);
    idle.update(1000, false);
    expect(idle.move(Number.NaN, 3, 1200)).toBe(false);
    expect(idle.move(3, Number.POSITIVE_INFINITY, 1200)).toBe(false);
    expect(idle.hidden).toBe(true);
  });

  it("never hides the pointer while a mouse button is held", () => {
    const idle = new PointerIdle(0, 1000);
    idle.press(0);
    expect(idle.update(60_000, false)).toBe(false);
    expect(idle.remaining(60_000, false)).toBeUndefined();
    idle.release(60_000);
    expect(idle.update(60_999, false)).toBe(false);
    expect(idle.update(61_000, false)).toBe(true);
  });

  it("shows a hidden pointer when a button goes down", () => {
    const idle = new PointerIdle(0, 1000);
    idle.update(1000, false);
    idle.press(1100);
    expect(idle.hidden).toBe(false);
  });

  it("does not restart the idle time on a release without a press", () => {
    const idle = new PointerIdle(0, 1000);
    idle.release(900);
    expect(idle.update(1000, false)).toBe(true);
  });

  it("never hides the pointer while the teacher types in a text field", () => {
    const idle = new PointerIdle(0, 1000);
    expect(idle.update(5000, true)).toBe(false);
    expect(idle.remaining(5000, true)).toBeUndefined();
    // Typing over, the time has long come.
    expect(idle.update(5001, false)).toBe(true);
  });

  it("keeps a hidden pointer hidden when the teacher starts typing", () => {
    const idle = new PointerIdle(0, 1000);
    idle.update(1000, false);
    expect(idle.update(1500, true)).toBe(true);
  });

  it("hides the pointer at once as a round starts, until it moves", () => {
    const idle = new PointerIdle(0, 1000);
    idle.hideNow();
    expect(idle.update(1, false)).toBe(true);
    idle.move(1, 1, 2);
    expect(idle.update(3, false)).toBe(false);
  });

  it("does not hide the pointer at once while a button is held, and forgets it on release", () => {
    const idle = new PointerIdle(0, 1000);
    idle.press(0);
    idle.hideNow();
    expect(idle.update(1, false)).toBe(false);
    idle.release(2);
    expect(idle.update(3, false)).toBe(false);
    expect(idle.update(1002, false)).toBe(true);
  });

  it("counts from now when the clock goes back", () => {
    const idle = new PointerIdle(10_000, 1000);
    expect(idle.remaining(5000, false)).toBe(1000);
    expect(idle.update(5999, false)).toBe(false);
    expect(idle.update(6000, false)).toBe(true);
  });

  it("refuses an idle time that is not a positive number", () => {
    for (const idleMs of [0, -1, Number.NaN, Number.POSITIVE_INFINITY]) {
      expect(() => new PointerIdle(0, idleMs)).toThrow(RangeError);
    }
  });
});

describe("watchPointer", () => {
  let clock: number;
  let timers: { at: number; callback: () => void; handle: number }[];
  let nextHandle: number;
  let typing: boolean;
  let events: EventTarget;
  let root: HTMLElement;
  let watch: PointerWatch;

  /** Moves the clock to `at`, firing the timers due by then. */
  function advance(to: number): void {
    for (;;) {
      timers.sort((a, b) => a.at - b.at);
      const due = timers[0];
      if (due === undefined || due.at > to) {
        break;
      }
      timers.shift();
      clock = due.at;
      due.callback();
    }
    clock = to;
  }

  function pointer(type: string, init: { x?: number; y?: number; kind?: string; buttons?: number } = {}): void {
    const event = new Event(type);
    Object.assign(event, {
      pointerType: init.kind ?? "mouse",
      screenX: init.x ?? 0,
      screenY: init.y ?? 0,
      buttons: init.buttons ?? 0,
    });
    events.dispatchEvent(event);
  }

  function hidden(): boolean {
    return root.classList.contains(POINTER_IDLE_CLASS);
  }

  beforeEach(() => {
    clock = 0;
    timers = [];
    nextHandle = 0;
    typing = false;
    // The window, in the page: what its elements' events reach while capturing.
    events = document.createElement("div");
    root = document.createElement("html");
    watch = watchPointer({
      events,
      root,
      typing: () => typing,
      now: () => clock,
      setTimeout: (callback, ms) => {
        nextHandle += 1;
        timers.push({ at: clock + ms, callback, handle: nextHandle });
        return nextHandle;
      },
      clearTimeout: (handle) => {
        timers = timers.filter((timer) => timer.handle !== handle);
      },
      idleMs: 2000,
    });
  });

  it("hides the pointer with a class on the root after two idle seconds", () => {
    advance(1999);
    expect(hidden()).toBe(false);
    advance(2000);
    expect(hidden()).toBe(true);
    expect(watch.hidden).toBe(true);
  });

  it("shows the pointer again on mouse movement, and hides it after the next idle time", () => {
    advance(2000);
    clock = 2500;
    pointer("pointermove", { x: 4, y: 4 });
    expect(hidden()).toBe(false);
    advance(4499);
    expect(hidden()).toBe(false);
    advance(4500);
    expect(hidden()).toBe(true);
  });

  it("keeps one timer however much the mouse moves", () => {
    for (let x = 1; x <= 50; x += 1) {
      clock = x * 10;
      pointer("pointermove", { x });
    }
    expect(timers).toHaveLength(1);
    advance(2499);
    expect(hidden()).toBe(false);
    advance(2500);
    expect(hidden()).toBe(true);
  });

  it("never shows the pointer for touch or pen", () => {
    advance(2000);
    pointer("pointermove", { x: 9, kind: "touch" });
    pointer("pointerdown", { x: 9, kind: "pen" });
    expect(hidden()).toBe(true);
  });

  it("never hides the pointer while a mouse button is held", () => {
    pointer("pointerdown", { buttons: 1 });
    advance(60_000);
    expect(hidden()).toBe(false);
    // Releasing one of two buttons still holds the other.
    pointer("pointerup", { buttons: 2 });
    advance(120_000);
    expect(hidden()).toBe(false);
    pointer("pointerup", { buttons: 0 });
    advance(122_000);
    expect(hidden()).toBe(true);
  });

  it("releases the buttons when the window loses them, but not when an element blurs", () => {
    pointer("pointerdown", { buttons: 1 });
    // A button of the page loses the focus: its blur reaches the window while capturing.
    const button = document.createElement("button");
    (events as HTMLElement).append(button);
    button.dispatchEvent(new Event("blur"));
    advance(10_000);
    expect(hidden()).toBe(false);
    events.dispatchEvent(new Event("blur"));
    advance(12_000);
    expect(hidden()).toBe(true);
  });

  it("never hides the pointer while the teacher types, and hides it once typing stops", () => {
    typing = true;
    events.dispatchEvent(new Event("keyup"));
    advance(30_000);
    expect(hidden()).toBe(false);
    typing = false;
    events.dispatchEvent(new Event("keyup"));
    expect(hidden()).toBe(true);
  });

  it("hides the pointer at once when a round starts", () => {
    clock = 100;
    watch.hideNow();
    expect(hidden()).toBe(true);
    pointer("pointermove", { x: 50 });
    expect(hidden()).toBe(false);
  });

  it("stops watching and shows the pointer when disposed", () => {
    advance(2000);
    watch.dispose();
    expect(hidden()).toBe(false);
    pointer("pointermove", { x: 1 });
    advance(10_000);
    expect(hidden()).toBe(false);
    expect(timers).toHaveLength(0);
  });

  it("clears its pending timer when disposed", () => {
    expect(timers).toHaveLength(1);
    watch.dispose();
    expect(timers).toHaveLength(0);
  });
});
