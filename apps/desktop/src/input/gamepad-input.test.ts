import { beforeEach, describe, expect, it } from "vitest";

import { GamepadInput, browserGamepads, type GamepadLike, type GamepadPlatform } from "./gamepad-input";
import { REPEAT_DELAY_MS, type GamepadCommand } from "./gamepad-mapping";

/** A pad in slot `index` with `pressed` buttons down. */
function pad(index: number, pressed: readonly number[] = [], axes: readonly number[] = [0, 0]): GamepadLike {
  return {
    index,
    connected: true,
    buttons: Array.from({ length: 17 }, (_, button) => ({ pressed: pressed.includes(button) })),
    axes,
  };
}

/** The browser's side, played by the test: pads, frames, a clock and the connection events. */
class FakeBrowser {
  pads: (GamepadLike | null)[] = [];
  frames = new Map<number, () => void>();
  nextFrame = 1;
  time = 0;
  refuses = false;
  readonly events = new EventTarget();

  platform(withApi = true): GamepadPlatform {
    return {
      getGamepads: withApi
        ? () => {
            if (this.refuses) {
              throw new Error("not allowed");
            }
            return this.pads;
          }
        : undefined,
      events: this.events,
      requestFrame: (callback) => {
        const handle = this.nextFrame++;
        this.frames.set(handle, callback);
        return handle;
      },
      cancelFrame: (handle) => void this.frames.delete(handle),
      now: () => this.time,
    };
  }

  /** Runs the pending frame, `ms` later. */
  frame(ms = 16): void {
    this.time += ms;
    const pending = [...this.frames.values()];
    this.frames.clear();
    for (const callback of pending) {
      callback();
    }
  }

  connect(...pads: GamepadLike[]): void {
    this.pads = pads;
    this.events.dispatchEvent(new Event("gamepadconnected"));
  }

  disconnect(): void {
    this.pads = [];
    this.events.dispatchEvent(new Event("gamepaddisconnected"));
  }
}

let browser: FakeBrowser;
let commands: GamepadCommand[];
let input: GamepadInput;

beforeEach(() => {
  browser = new FakeBrowser();
  commands = [];
  input = new GamepadInput(browser.platform(), (command) => commands.push(command));
});

describe("GamepadInput", () => {
  it("reads nothing, and asks for no frame, while no pad is connected", () => {
    expect(input.start()).toBe(true);
    expect(input.reading).toBe(false);
    expect(browser.frames.size).toBe(0);
  });

  it("starts reading when a pad connects, and turns its presses into commands", () => {
    input.start();
    browser.connect(pad(0, [0]));
    expect(input.reading).toBe(true);
    browser.frame();
    // The press that woke the pad presses nothing.
    expect(commands).toEqual([]);
    browser.pads = [pad(0)];
    browser.frame();
    browser.pads = [pad(0, [0])];
    browser.frame();
    expect(commands).toEqual(["confirm"]);
  });

  it("repeats a held direction on the frames, as a held arrow key", () => {
    input.start();
    browser.connect(pad(0));
    browser.frame();
    browser.pads = [pad(0, [13])];
    browser.frame();
    for (let elapsed = 0; elapsed < REPEAT_DELAY_MS; elapsed += 16) {
      browser.frame();
    }
    expect(commands).toEqual(["down", "down"]);
  });

  it("reads a pad connected before it started", () => {
    browser.pads = [pad(0)];
    input.start();
    expect(input.reading).toBe(true);
  });

  it("stops asking for frames once the last pad is gone, in the middle of a press too", () => {
    input.start();
    browser.connect(pad(0));
    browser.frame();
    browser.pads = [pad(0, [13])];
    browser.frame();
    expect(commands).toEqual(["down"]);
    browser.disconnect();
    browser.frame();
    expect(input.reading).toBe(false);
    expect(browser.frames.size).toBe(0);
    browser.frame(REPEAT_DELAY_MS);
    expect(commands).toEqual(["down"]);
  });

  it("starts again when a pad connects after the last one went", () => {
    input.start();
    browser.connect(pad(0));
    browser.frame();
    browser.disconnect();
    browser.frame();
    browser.connect(pad(1));
    expect(input.reading).toBe(true);
  });

  it("keeps reading the pads left when one of two disconnects", () => {
    input.start();
    browser.connect(pad(0), pad(1));
    browser.frame();
    browser.pads = [pad(1)];
    browser.events.dispatchEvent(new Event("gamepaddisconnected"));
    browser.frame();
    browser.pads = [pad(1, [1])];
    browser.frame();
    expect(commands).toEqual(["back"]);
    expect(input.reading).toBe(true);
  });

  it("asks for one frame at a time, however many connections are announced", () => {
    input.start();
    browser.connect(pad(0));
    browser.connect(pad(0), pad(1));
    expect(browser.frames.size).toBe(1);
  });

  it("skips empty slots and pads that are listed but not connected", () => {
    input.start();
    browser.connect(pad(1));
    browser.pads = [null, { ...pad(1), connected: false }];
    browser.frame();
    expect(input.reading).toBe(false);
  });

  it("does nothing where the Gamepad API is missing", () => {
    const without = new GamepadInput(browser.platform(false), (command) => commands.push(command));
    expect(without.start()).toBe(false);
    browser.connect(pad(0));
    expect(without.reading).toBe(false);
    expect(browser.frames.size).toBe(0);
  });

  it("takes a browser that refuses to list the pads for no pad at all", () => {
    input.start();
    browser.refuses = true;
    browser.connect(pad(0));
    browser.frame();
    expect(input.reading).toBe(false);
    expect(commands).toEqual([]);
  });

  it("keeps reading when acting on a command fails", () => {
    const failing = new GamepadInput(browser.platform(), () => {
      throw new Error("the screen went away");
    });
    failing.start();
    browser.connect(pad(0));
    browser.frame();
    browser.pads = [pad(0, [0])];
    expect(() => browser.frame()).toThrow("the screen went away");
    expect(failing.reading).toBe(true);
    failing.stop();
    input.stop();
  });

  it("stops reading and listening when stopped, forgetting what the pads held", () => {
    input.start();
    browser.connect(pad(0, [0]));
    browser.frame();
    input.stop();
    expect(input.reading).toBe(false);
    expect(browser.frames.size).toBe(0);
    browser.connect(pad(0));
    expect(browser.frames.size).toBe(0);
    // Started again, the held button is seen afresh: nothing is pressed.
    input.start();
    browser.pads = [pad(0, [0])];
    browser.frame();
    expect(commands).toEqual([]);
  });

  it("starts once, however often it is asked", () => {
    expect(input.start()).toBe(true);
    expect(input.start()).toBe(true);
    browser.connect(pad(0));
    expect(browser.frames.size).toBe(1);
  });
});

describe("browserGamepads", () => {
  function fakeWindow(getGamepads?: () => (GamepadLike | null)[]) {
    const events = new EventTarget();
    const requested: (() => void)[] = [];
    const cancelled: number[] = [];
    return {
      requested,
      cancelled,
      window: {
        addEventListener: events.addEventListener.bind(events),
        removeEventListener: events.removeEventListener.bind(events),
        requestAnimationFrame: (callback: FrameRequestCallback) => requested.push(() => callback(0)),
        cancelAnimationFrame: (handle: number) => void cancelled.push(handle),
        navigator: getGamepads === undefined ? {} : { getGamepads },
        performance: { now: () => 42 },
      },
    };
  }

  it("lists the pads with the window's navigator, frames and clock", () => {
    const listed = [pad(0)];
    const { window, requested, cancelled } = fakeWindow(function (this: unknown) {
      // Called on the navigator, as the browser requires.
      expect(this).toBe(window.navigator);
      return listed;
    });
    const platform = browserGamepads(window);
    expect(platform.getGamepads?.()).toBe(listed);
    let framed = false;
    expect(platform.requestFrame(() => (framed = true))).toBe(1);
    requested[0]!();
    expect(framed).toBe(true);
    platform.cancelFrame(7);
    expect(cancelled).toEqual([7]);
    expect(platform.now()).toBe(42);
    expect(platform.events).toBe(window);
  });

  it("has no pads to list where the navigator has no Gamepad API", () => {
    expect(browserGamepads(fakeWindow().window).getGamepads).toBeUndefined();
  });
});
