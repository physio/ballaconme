/**
 * The idle pointer (ADR 0027): as in games, the mouse pointer hides when nobody uses it, so that
 * nothing floats over the video or the screens on the projector. It hides after a short time
 * without mouse movement, and at once when a round starts; it shows again on the first movement.
 * It never hides while a mouse button is held or while the teacher types in a text field.
 *
 * `PointerIdle` decides, with the time given to it; `watchPointer` feeds it the page's events and
 * hides the pointer with a class on the root element (`cursor: none` in the stylesheet).
 */

/** How long the pointer stays without movement before it hides, in milliseconds. */
export const POINTER_IDLE_MS = 2500;

/** The class on the root element while the pointer hides. */
export const POINTER_IDLE_CLASS = "pointer-idle";

/**
 * When the idle pointer hides: after `idleMs` without movement, or at once when asked (a round
 * starts); never while a button is held or the teacher types; shown again by movement or a press.
 * Typing only keeps a showing pointer from hiding: it never shows a hidden one.
 */
export class PointerIdle {
  private lastActivity: number;
  private held = false;
  private forced = false;
  private hiddenNow = false;
  private position: { readonly x: number; readonly y: number } | null = null;

  /** Starts at `now`, the pointer showing, hiding after `idleMs` without movement. */
  constructor(
    now: number,
    readonly idleMs = POINTER_IDLE_MS,
  ) {
    if (!Number.isFinite(idleMs) || idleMs <= 0) {
      throw new RangeError(`the pointer's idle time must be a positive number of ms, not ${idleMs}`);
    }
    this.lastActivity = now;
  }

  /** Whether the pointer hides, as of the last `update`. */
  get hidden(): boolean {
    return this.hiddenNow;
  }

  /**
   * The mouse is at (`x`, `y`) at `now`: the pointer shows. Returns whether it moved: an event at
   * the place it already was (the page sends some when what is under the pointer changes) is no
   * movement, and neither is one without a place.
   */
  move(x: number, y: number, now: number): boolean {
    if (!Number.isFinite(x) || !Number.isFinite(y)) {
      return false;
    }
    const last = this.position;
    this.position = { x, y };
    if (last !== null && last.x === x && last.y === y) {
      return false;
    }
    this.wake(now);
    return true;
  }

  /** A mouse button went down at `now`: the pointer shows until it is released. */
  press(now: number): void {
    this.held = true;
    this.wake(now);
  }

  /** The mouse buttons were released at `now` (or the window lost them): the idle time starts. */
  release(now: number): void {
    if (this.held) {
      this.held = false;
      this.wake(now);
    }
  }

  /** Hides the pointer at the next `update`, as a round starts; movement or a press shows it. */
  hideNow(): void {
    this.forced = true;
  }

  /**
   * Hides the pointer if its time has come at `now`, `typing` telling whether the teacher types
   * in a text field. Returns whether it hides.
   */
  update(now: number, typing: boolean): boolean {
    if (!this.hiddenNow && this.remaining(now, typing) === 0) {
      this.hiddenNow = true;
    }
    return this.hiddenNow;
  }

  /**
   * How long until the pointer hides, from `now`, in milliseconds: 0 when its time has come, and
   * `undefined` when there is nothing to wait for: it hides already, a button is held, or the
   * teacher types.
   */
  remaining(now: number, typing: boolean): number | undefined {
    if (this.hiddenNow || this.held || typing) {
      return undefined;
    }
    if (this.forced) {
      return 0;
    }
    const elapsed = now - this.lastActivity;
    if (!Number.isFinite(elapsed) || elapsed < 0) {
      // A clock that went back: count the idle time from now.
      this.lastActivity = now;
      return this.idleMs;
    }
    return Math.max(0, this.idleMs - elapsed);
  }

  private wake(now: number): void {
    this.lastActivity = now;
    this.forced = false;
    this.hiddenNow = false;
  }
}

/** What `watchPointer` needs from the page; the real page by default. */
export interface PointerWatchOptions {
  /** Where the pointer's events come from: the window. */
  readonly events: Pick<EventTarget, "addEventListener" | "removeEventListener">;
  /** What gets `POINTER_IDLE_CLASS`: the root element. */
  readonly root: Pick<HTMLElement, "classList">;
  /** Whether the teacher types in a text field. */
  readonly typing: () => boolean;
  /** The clock, in milliseconds. */
  readonly now: () => number;
  readonly setTimeout: (callback: () => void, ms: number) => unknown;
  readonly clearTimeout: (handle: unknown) => void;
  readonly idleMs?: number;
}

/** The pointer watched by `watchPointer`. */
export interface PointerWatch {
  /** Hides the pointer at once (a round starts), unless a button is held or the teacher types. */
  hideNow(): void;
  /** Whether the pointer hides. */
  readonly hidden: boolean;
  /** Stops watching and shows the pointer. */
  dispose(): void;
}

/**
 * Hides the mouse pointer after `idleMs` without movement and shows it on movement, with
 * `POINTER_IDLE_CLASS` on `root`. Touch and pen never count: only the mouse has a pointer. One
 * timer at a time, set again only when it fires early: movement costs no timer.
 */
export function watchPointer(options: PointerWatchOptions): PointerWatch {
  const idle = new PointerIdle(options.now(), options.idleMs);
  let timer: unknown = undefined;

  const draw = (): void => {
    options.root.classList.toggle(POINTER_IDLE_CLASS, idle.hidden);
  };

  /** Hides the pointer if its time has come, and makes sure a timer checks again when it will. */
  const check = (): void => {
    const now = options.now();
    const typing = options.typing();
    idle.update(now, typing);
    draw();
    const remaining = idle.remaining(now, typing);
    if (timer === undefined && remaining !== undefined) {
      timer = options.setTimeout(() => {
        timer = undefined;
        check();
      }, remaining);
    }
  };

  const isMouse = (event: Event): boolean => (event as PointerEvent).pointerType === "mouse";

  const listeners: [string, (event: Event) => void][] = [
    [
      "pointermove",
      (event) => {
        const pointer = event as PointerEvent;
        if (isMouse(event) && idle.move(pointer.screenX, pointer.screenY, options.now())) {
          check();
        }
      },
    ],
    [
      "pointerdown",
      (event) => {
        if (isMouse(event)) {
          idle.press(options.now());
          check();
        }
      },
    ],
    [
      "pointerup",
      (event) => {
        if (isMouse(event) && (event as PointerEvent).buttons === 0) {
          idle.release(options.now());
          check();
        }
      },
    ],
    [
      "pointercancel",
      (event) => {
        if (isMouse(event)) {
          idle.release(options.now());
          check();
        }
      },
    ],
    [
      // A button released outside the window is never seen: losing the window releases it.
      // Only the window's own blur: the elements' blurs reach the window too, while capturing.
      "blur",
      (event) => {
        if (event.target === options.events) {
          idle.release(options.now());
          check();
        }
      },
    ],
    // Typing starts and stops with keys and with the focus: then the pointer may hide again.
    ["keyup", () => check()],
    ["focusin", () => check()],
  ];
  for (const [type, listener] of listeners) {
    options.events.addEventListener(type, listener, true);
  }
  check();

  return {
    hideNow: () => {
      idle.hideNow();
      check();
    },
    get hidden() {
      return idle.hidden;
    },
    dispose: () => {
      for (const [type, listener] of listeners) {
        options.events.removeEventListener(type, listener, true);
      }
      if (timer !== undefined) {
        options.clearTimeout(timer);
        timer = undefined;
      }
      options.root.classList.toggle(POINTER_IDLE_CLASS, false);
    },
  };
}
