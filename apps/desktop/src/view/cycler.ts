/**
 * A cycler: the game's way of choosing one value of a short list, "◀ value ▶", instead of a
 * drop-down or a row of radio buttons. ← and → step through the values, wrapping around, while
 * the selection stays on it; Enter, Space or a click on the value steps on; a click on ◀ or ▶
 * steps that way. It is one button, so that the selection highlight and the mouse work on it as
 * on every other control. Used for a player's bib and dancer in the lobby and for the rows of the
 * settings screen.
 */

import { el } from "./dom";
import { onAdjust } from "./navigator";

/**
 * The value `step` places from `current` in `values` (1: the next, -1: the previous), wrapping
 * around at both ends; the first value when `current` is not one of them, and `undefined` when
 * there are none.
 */
export function cycle<T>(values: readonly T[], current: T | undefined, step: -1 | 1): T | undefined {
  if (values.length === 0) {
    return undefined;
  }
  const at = current === undefined ? -1 : values.indexOf(current);
  if (at < 0) {
    return values[0];
  }
  return values[(at + step + values.length) % values.length];
}

/** What a cycler shows and does. */
export interface CyclerOptions<T> {
  /** A class for the cycler's button, besides `cycler`. */
  readonly className?: string;
  /** What the cycler chooses, for screen readers: "Pettorina del giocatore 1". */
  readonly label: string;
  /** How a value reads on the cycler. */
  readonly text: (value: T) => string;
  /** A picture shown before the value's text (a colour, a dancer's snapshot), if any. */
  readonly picture?: (value: T) => Node | null;
  /** Called when the player steps to another value; the cycler shows it at once. */
  readonly choose: (value: T) => void;
}

/** One cycler, "◀ value ▶". */
export class Cycler<T> {
  readonly root: HTMLButtonElement;
  private readonly picture = el("span", "cycler-picture");
  private readonly text = el("span", "cycler-text");
  private values: readonly T[] = [];
  private current: T | undefined;

  constructor(private readonly options: CyclerOptions<T>) {
    this.root = el("button", `cycler${options.className ? ` ${options.className}` : ""}`);
    this.root.type = "button";
    const previous = el("span", "cycler-arrow cycler-previous", "◀");
    previous.dataset.step = "-1";
    const next = el("span", "cycler-arrow cycler-next", "▶");
    next.dataset.step = "1";
    for (const arrow of [previous, next]) {
      arrow.setAttribute("aria-hidden", "true");
    }
    const value = el("span", "cycler-value");
    value.append(this.picture, this.text);
    this.root.append(previous, value, next);
    this.root.addEventListener("click", (event) => {
      const arrow = (event.target as Element | null)?.closest?.("[data-step]");
      this.step(arrow instanceof HTMLElement && arrow.dataset.step === "-1" ? -1 : 1);
    });
    // ← and → change the value while the selection stays on it; with a single value they move on.
    onAdjust(this.root, (step) => this.step(step));
    this.root.dataset.promptAdjust = "value";
  }

  /** The value on show, or `undefined` when there is none. */
  get value(): T | undefined {
    return this.current;
  }

  /** Whether the cycler can be used. */
  set disabled(disabled: boolean) {
    this.root.disabled = disabled;
  }

  get disabled(): boolean {
    return this.root.disabled;
  }

  /** Shows `current` among `values`. */
  show(values: readonly T[], current: T | undefined): void {
    this.values = [...values];
    this.current = current !== undefined && values.includes(current) ? current : values[0];
    this.draw();
  }

  /**
   * Steps to the previous (`-1`) or next (`1`) value and tells `choose`. Returns whether there was
   * another value to step to.
   */
  step(step: -1 | 1): boolean {
    if (this.values.length < 2 || this.root.disabled) {
      return false;
    }
    const next = cycle(this.values, this.current, step);
    if (next === undefined || next === this.current) {
      return false;
    }
    this.current = next;
    this.draw();
    this.options.choose(next);
    return true;
  }

  private draw(): void {
    const current = this.current;
    const text = current === undefined ? "" : this.options.text(current);
    this.text.textContent = text;
    const picture = current === undefined ? null : (this.options.picture?.(current) ?? null);
    this.picture.replaceChildren(...(picture === null ? [] : [picture]));
    this.picture.hidden = picture === null;
    this.root.dataset.value = current === undefined ? "" : String(current);
    this.root.classList.toggle("single", this.values.length < 2);
    this.root.setAttribute("aria-label", text === "" ? this.options.label : `${this.options.label}: ${text}`);
  }
}
