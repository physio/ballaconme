/**
 * Full screen for the projector (ADR 0027). The game starts full screen (the window is created
 * full screen, `tauri.conf.json`) and stays so: F11 and the game menu's "Schermo intero" row
 * switch it, Escape never does (Escape is "back", ADR 0021). The teacher's last choice is
 * remembered on this computer, so that a teacher who prefers a window gets one at the next start.
 *
 * It is the native window's full screen, never the page's Fullscreen API: in WebView2 the page's
 * full screen only fills the window, and the browser leaves it on Escape, which the game could not
 * prevent.
 */

/** What full screen needs from the app window. */
export interface FullscreenWindow {
  isFullscreen(): Promise<boolean>;
  setFullscreen(fullscreen: boolean): Promise<void>;
}

/** Where the teacher's choice is remembered: a string under one key, on this computer only. */
export interface PreferenceStore {
  get(): string | null;
  set(value: string): void;
}

/** The key the choice is stored under, in the page's local storage. */
export const FULLSCREEN_KEY = "ballaconme.fullscreen";

const ON = "on";
const OFF = "off";

/**
 * Whether the game should start full screen, from what was stored: yes unless the teacher chose
 * a window ("off"). Nothing stored, or anything unknown, means full screen.
 */
export function startsFullscreen(stored: string | null): boolean {
  return stored?.trim() !== OFF;
}

/** What is stored for the choice `fullscreen`. */
export function storedFullscreen(fullscreen: boolean): string {
  return fullscreen ? ON : OFF;
}

/** Whether a key press switches full screen: F11, without a modifier, never a held key's repeats. */
export function isFullscreenKey(
  event: Pick<KeyboardEvent, "key" | "altKey" | "ctrlKey" | "metaKey" | "shiftKey" | "repeat">,
): boolean {
  if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey || event.repeat) {
    return false;
  }
  return event.key === "F11";
}

/** Applies `wanted` to `window`, changing it only when it differs; returns whether it is full screen. */
export async function applyFullscreen(window: FullscreenWindow, wanted: boolean): Promise<boolean> {
  if ((await window.isFullscreen()) !== wanted) {
    await window.setFullscreen(wanted);
  }
  return wanted;
}

/**
 * The game's full screen: what it is, switching it, and remembering the teacher's choice. Changes
 * are applied one after the other, so that two quick F11 presses toggle twice.
 */
export class FullscreenControl {
  private current: boolean;
  private queue: Promise<unknown> = Promise.resolve();
  private readonly listeners = new Set<(fullscreen: boolean) => void>();

  constructor(
    private readonly window: FullscreenWindow,
    private readonly store: PreferenceStore,
  ) {
    this.current = startsFullscreen(this.read());
  }

  /** Whether the game is full screen, as far as it knows. */
  get fullscreen(): boolean {
    return this.current;
  }

  /**
   * Starts as the teacher left it: full screen unless they chose a window. The window is created
   * full screen, so this changes it only for a teacher who prefers a window. Resolves to whether
   * it is full screen.
   */
  start(): Promise<boolean> {
    return this.enqueue(async () => {
      const wanted = startsFullscreen(this.read());
      this.show(await applyFullscreen(this.window, wanted));
      return this.current;
    });
  }

  /** Switches full screen on or off (F11), and remembers it. Resolves to whether it is full screen. */
  toggle(): Promise<boolean> {
    return this.enqueue(async () => this.change(!(await this.window.isFullscreen())));
  }

  /** Turns full screen on or off (the game menu), and remembers it. Resolves to whether it is. */
  set(fullscreen: boolean): Promise<boolean> {
    return this.enqueue(() => this.change(fullscreen));
  }

  /** Calls `listener` with every change of full screen. Returns how to stop. */
  subscribe(listener: (fullscreen: boolean) => void): () => void {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }

  private async change(fullscreen: boolean): Promise<boolean> {
    // Nothing is remembered when the window refuses: the next start does as before.
    this.show(await applyFullscreen(this.window, fullscreen));
    try {
      this.store.set(storedFullscreen(fullscreen));
    } catch {
      // Not remembering the choice is fine: the game starts full screen.
    }
    return fullscreen;
  }

  private show(fullscreen: boolean): void {
    if (fullscreen === this.current) {
      return;
    }
    this.current = fullscreen;
    for (const listener of [...this.listeners]) {
      listener(fullscreen);
    }
  }

  private read(): string | null {
    try {
      return this.store.get();
    } catch {
      return null;
    }
  }

  private enqueue<T>(step: () => Promise<T>): Promise<T> {
    // The queue never rejects: a failed change does not stop the next one.
    const next = this.queue.then(step);
    this.queue = next.catch(() => undefined);
    return next;
  }
}
