/**
 * A time stepper: one end of the dance trim, "◀ 1:30 ▶". ← and → move the time by a second,
 * faster while the key is held down; the time can still be typed (Enter starts typing, like every
 * text field) or clicked into. An empty field means the edge of the video: from the start, or to
 * the end. The text stays the source of truth: `round-choice.ts` reads it when the round starts.
 */

import { parseTime } from "../flow/round-choice";
import { formatClock } from "../i18n/format";
import { el } from "./dom";
import { onAdjust } from "./navigator";

/** Which end of the dance trim a stepper sets. */
export type TrimEdge = "start" | "end";

/** Two steps closer in time than this, in milliseconds, belong to one hold of the key. */
export const HELD_STEP_MS = 250;

/** How many steps of one hold go a second at a time, before they speed up. */
export const SLOW_STEPS = 10;

/** How far a step goes once a hold speeds up, in seconds. */
export const FAST_STEP_SECS = 5;

/**
 * How many seconds a step goes, after `rapidSteps` steps of the same hold before it: a second at a
 * time, then `FAST_STEP_SECS` once the key has been held for `SLOW_STEPS` steps.
 */
export function trimStepSecs(rapidSteps: number): number {
  return Number.isFinite(rapidSteps) && rapidSteps >= SLOW_STEPS ? FAST_STEP_SECS : 1;
}

/**
 * The trim text `text` moved by `secs` seconds (negative: earlier) within a video of
 * `durationSecs`, as `m:ss`. An empty or unreadable text starts from the `edge` of the video; a
 * time that reaches that edge becomes empty again ("from the start", "to the end"). Times stay
 * within the video and on whole seconds.
 */
export function stepTrimTime(text: string, secs: number, durationSecs: number, edge: TrimEdge): string {
  const end = Number.isFinite(durationSecs) && durationSecs > 0 ? Math.floor(durationSecs) : 0;
  const typed = parseTime(text);
  const from = typed === null || typed === undefined ? (edge === "start" ? 0 : end) : typed;
  const whole = secs > 0 ? Math.floor(from) : Math.ceil(from);
  const moved = Math.min(Math.max(whole + (Number.isFinite(secs) ? Math.trunc(secs) : 0), 0), end);
  if ((edge === "start" && moved <= 0) || (edge === "end" && moved >= end)) {
    return "";
  }
  return formatClock(moved);
}

/** What a time stepper shows and does. */
export interface TimeStepperOptions {
  readonly id: string;
  readonly edge: TrimEdge;
  /** What the empty field means: "Dall'inizio", "Fino alla fine". */
  readonly placeholder: string;
  /** The length of the video, in seconds. */
  readonly durationSecs: () => number;
  /** Called after each change, stepped or typed. */
  readonly changed: () => void;
  /** The clock steps are timed with, in milliseconds; `performance.now` by default. */
  readonly now?: () => number;
}

/** One end of the dance trim, "◀ m:ss ▶". */
export class TimeStepper {
  readonly root = el("div", "time-stepper");
  readonly input = el("input", "time-input");
  private lastStepAt = Number.NEGATIVE_INFINITY;
  private rapidSteps = 0;
  private readonly now: () => number;

  constructor(private readonly options: TimeStepperOptions) {
    this.now = options.now ?? (() => performance.now());
    this.input.id = options.id;
    this.input.type = "text";
    this.input.inputMode = "decimal";
    this.input.autocomplete = "off";
    this.input.spellcheck = false;
    this.input.placeholder = options.placeholder;
    this.input.addEventListener("input", () => options.changed());
    const previous = el("span", "cycler-arrow cycler-previous", "◀");
    const next = el("span", "cycler-arrow cycler-next", "▶");
    for (const [arrow, step] of [
      [previous, -1],
      [next, 1],
    ] as const) {
      arrow.setAttribute("aria-hidden", "true");
      // A click on an arrow steps, and leaves the selection on the field.
      arrow.addEventListener("mousedown", (event) => event.preventDefault());
      arrow.addEventListener("click", () => {
        this.input.focus();
        this.step(step);
      });
    }
    this.root.append(previous, this.input, next);
    this.input.dataset.promptAdjust = "value";
    onAdjust(this.input, (step) => {
      this.step(step);
      return true;
    });
  }

  /** The text of the field. */
  get value(): string {
    return this.input.value;
  }

  set value(text: string) {
    this.input.value = text;
  }

  /** Moves the time a step earlier (`-1`) or later (`1`), faster while the key is held down. */
  step(step: -1 | 1): void {
    const now = this.now();
    this.rapidSteps = now - this.lastStepAt <= HELD_STEP_MS ? this.rapidSteps + 1 : 0;
    this.lastStepAt = now;
    const secs = step * trimStepSecs(this.rapidSteps);
    this.input.value = stepTrimTime(this.input.value, secs, this.options.durationSecs(), this.options.edge);
    this.options.changed();
  }
}
