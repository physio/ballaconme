/**
 * The playback progress bar of the round screen, along the bottom edge: the time gone, a thin
 * bar with the dance segments marked and the time to go.
 *
 * It moves by transforms only, and writes to the DOM only what changed, as it may be updated
 * on every frame.
 */

import { formatClock, formatRemainingClock } from "../i18n/format";
import type { Strings } from "../i18n/strings";
import type { PlaybackProgress, ProgressSpan } from "../playback/playback-progress";
import { el } from "./dom";

/** The smallest change of the bar worth drawing: well under a pixel on a projector. */
const FRACTION_STEP = 1 / 4000;

/** The progress bar. */
export class ProgressBar {
  readonly root = el("div", "playback-progress");
  private readonly elapsed = el("span", "progress-time progress-elapsed", formatClock(0));
  private readonly remaining = el("span", "progress-time progress-remaining", formatRemainingClock(0));
  private readonly line = el("div", "progress-line");
  private readonly spans = el("div", "progress-spans");
  private readonly fill = el("div", "progress-fill");
  private readonly headRail = el("div", "progress-head-rail");
  private shownFraction = Number.NaN;
  private shownElapsed = "";
  private shownRemaining = "";
  private shownDuration = "";

  constructor(private readonly strings: Strings) {
    this.root.setAttribute("role", "progressbar");
    this.root.setAttribute("aria-label", strings.playbackProgress);
    this.root.setAttribute("aria-valuemin", "0");
    this.root.setAttribute("aria-valuemax", "100");
    this.headRail.append(el("div", "progress-head"));
    this.line.append(this.fill, this.spans, this.headRail);
    this.root.append(this.elapsed, this.line, this.remaining);
    this.show({ fraction: 0, elapsedSecs: 0, remainingSecs: 0, durationSecs: 0 });
  }

  /** Marks `spans` on the bar, replacing those marked before. */
  setSpans(spans: readonly ProgressSpan[]): void {
    this.spans.replaceChildren(
      ...spans.map((span) => {
        const part = el("div", `progress-span ${span.kind}`);
        part.style.left = percent(span.start);
        part.style.width = percent(span.width);
        return part;
      }),
    );
  }

  /** Shows `progress`. */
  show(progress: PlaybackProgress): void {
    const fraction = Math.min(Math.max(progress.fraction, 0), 1);
    if (
      Number.isNaN(this.shownFraction) ||
      Math.abs(fraction - this.shownFraction) >= FRACTION_STEP ||
      (fraction !== this.shownFraction && (fraction === 0 || fraction === 1))
    ) {
      this.shownFraction = fraction;
      this.fill.style.transform = `scaleX(${fraction})`;
      this.headRail.style.transform = `translateX(${percent(fraction)})`;
      this.root.setAttribute("aria-valuenow", String(Math.round(fraction * 100)));
    }
    const elapsed = formatClock(progress.elapsedSecs);
    const remaining = formatRemainingClock(progress.remainingSecs);
    const duration = formatClock(progress.durationSecs);
    if (elapsed !== this.shownElapsed || duration !== this.shownDuration) {
      this.elapsed.textContent = elapsed;
      this.root.setAttribute("aria-valuetext", this.strings.playbackPosition(elapsed, duration));
      this.shownElapsed = elapsed;
      this.shownDuration = duration;
    }
    if (remaining !== this.shownRemaining) {
      this.remaining.textContent = remaining;
      this.shownRemaining = remaining;
    }
  }
}

function percent(fraction: number): string {
  return `${fraction * 100}%`;
}
