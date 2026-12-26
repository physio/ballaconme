/**
 * Reads the gamepads through the browser's Gamepad API (ADR 0026) and turns their buttons into
 * game commands with the gamepad mapping (`gamepad-mapping.ts`).
 *
 * The Gamepad API has no button events: pads must be read. They are read on animation frames,
 * and only while one is connected: with no pad, nothing runs. The browser lists a pad only once a
 * button of it was pressed, and says so with `gamepadconnected`; `gamepaddisconnected`, or a pad
 * missing from the list, ends its reading, and the last one gone stops the frames. Where the
 * Gamepad API is missing (an old webview, an insecure page), the module does nothing.
 *
 * A gamepad only drives the menus and the pause: nothing it does reaches the scoring.
 */

import { readPads, type GamepadCommand, type IndexedPad, type PadState } from "./gamepad-mapping";

/** What the module reads of a pad: the parts of `Gamepad` it needs. */
export interface GamepadLike {
  readonly index: number;
  readonly connected: boolean;
  readonly buttons: readonly { readonly pressed: boolean }[];
  readonly axes: readonly number[];
}

/** What the module needs of the browser; `browserGamepads(window)` gives the real ones. */
export interface GamepadPlatform {
  /** `navigator.getGamepads`, or `undefined` where the Gamepad API is missing. */
  readonly getGamepads: (() => readonly (GamepadLike | null)[]) | undefined;
  /** Where `gamepadconnected` and `gamepaddisconnected` are sent: the window. */
  readonly events: Pick<EventTarget, "addEventListener" | "removeEventListener">;
  readonly requestFrame: (callback: () => void) => number;
  readonly cancelFrame: (handle: number) => void;
  /** The clock of the repeats, in milliseconds. */
  readonly now: () => number;
}

/** The browser's gamepads, frames and clock in `window`. */
export function browserGamepads(
  window: Pick<Window, "addEventListener" | "removeEventListener" | "requestAnimationFrame" | "cancelAnimationFrame"> & {
    readonly navigator: { readonly getGamepads?: unknown };
    readonly performance: { now(): number };
  },
): GamepadPlatform {
  const { navigator } = window;
  const getGamepads =
    typeof navigator.getGamepads === "function"
      ? () => (navigator.getGamepads as () => readonly (GamepadLike | null)[]).call(navigator)
      : undefined;
  return {
    getGamepads,
    events: window,
    requestFrame: (callback) => window.requestAnimationFrame(() => callback()),
    cancelFrame: (handle) => window.cancelAnimationFrame(handle),
    now: () => window.performance.now(),
  };
}

/** What a pad holds, as the mapping reads it. */
function snapshotOf(pad: GamepadLike): IndexedPad {
  return {
    index: pad.index,
    buttons: Array.from(pad.buttons, (button) => button?.pressed === true),
    axes: Array.from(pad.axes),
  };
}

/** Reads the connected gamepads while there are any, and gives their commands to `onCommand`. */
export class GamepadInput {
  private readonly platform: GamepadPlatform;
  private readonly onCommand: (command: GamepadCommand) => void;
  private states: Map<number, PadState> = new Map();
  /** The pending animation frame while reading, or `null`. */
  private frame: number | null = null;
  private started = false;
  private readonly wake = (): void => this.schedule();

  constructor(platform: GamepadPlatform, onCommand: (command: GamepadCommand) => void) {
    this.platform = platform;
    this.onCommand = onCommand;
  }

  /** Whether the pads are being read: a pad is connected. */
  get reading(): boolean {
    return this.frame !== null;
  }

  /**
   * Starts listening for pads, reading at once one already connected. Returns `false`, and does
   * nothing, where the Gamepad API is missing.
   */
  start(): boolean {
    if (this.platform.getGamepads === undefined) {
      return false;
    }
    if (!this.started) {
      this.started = true;
      this.platform.events.addEventListener("gamepadconnected", this.wake);
      this.platform.events.addEventListener("gamepaddisconnected", this.wake);
      if (this.connectedPads().length > 0) {
        this.schedule();
      }
    }
    return true;
  }

  /** Stops reading and listening; what the pads hold is forgotten. */
  stop(): void {
    if (this.started) {
      this.platform.events.removeEventListener("gamepadconnected", this.wake);
      this.platform.events.removeEventListener("gamepaddisconnected", this.wake);
      this.started = false;
    }
    if (this.frame !== null) {
      this.platform.cancelFrame(this.frame);
      this.frame = null;
    }
    this.states = new Map();
  }

  /** Reads on the next frame, unless already. */
  private schedule(): void {
    if (this.started && this.frame === null) {
      this.frame = this.platform.requestFrame(() => this.read());
    }
  }

  /** The pads connected now; none when the browser refuses to list them. */
  private connectedPads(): IndexedPad[] {
    let pads: readonly (GamepadLike | null)[];
    try {
      pads = this.platform.getGamepads?.() ?? [];
    } catch {
      return [];
    }
    return Array.from(pads)
      .filter((pad): pad is GamepadLike => pad !== null && pad !== undefined && pad.connected)
      .map(snapshotOf);
  }

  /** One frame: reads the pads, gives their commands, and reads again next frame while any is left. */
  private read(): void {
    this.frame = null;
    const pads = this.connectedPads();
    if (pads.length === 0) {
      // The last pad is gone: no more frames until one connects.
      this.states = new Map();
      return;
    }
    const { states, commands } = readPads(this.states, pads, this.platform.now());
    this.states = states;
    // The next frame first, so that a command that throws never stops the reading.
    this.schedule();
    for (const command of commands) {
      this.onCommand(command);
    }
  }
}
