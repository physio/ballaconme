/**
 * The **time left** of a loading phase (ADR 0030): an estimate made from the progress so far, the
 * way a game's loading screen or a download tells it. Pure: the clock comes in as `nowMs`.
 *
 * The rate of progress is smoothed (an exponential moving average over about ten seconds), so
 * that the estimate does not jump with each event. There is no estimate before enough progress
 * (5 % of the phase, over 3 seconds), while the progress stalls (nothing for 15 seconds), nor
 * for a phase whose progress is unknown. A new phase, or progress going back (a download
 * starting the video's next file), starts a fresh estimate. The estimate is never negative.
 */

/** No estimate before this share of the phase is done since it started. */
export const MIN_PROGRESS = 0.05;

/** No estimate before the phase has run this long, in milliseconds. */
export const MIN_ELAPSED_MS = 3_000;

/** No estimate once the progress has not moved for this long, in milliseconds. */
export const STALL_MS = 15_000;

/** How long the smoothing of the rate remembers, in milliseconds. */
export const SMOOTHING_MS = 10_000;

/** What the estimate knows of the phase on show. */
export interface TimeLeft {
  readonly phase: string;
  readonly startMs: number;
  readonly startFraction: number;
  /** When the progress last moved forward, and where to. */
  readonly lastMs: number;
  readonly lastFraction: number;
  /** The smoothed share of the phase done per millisecond, or `null` before it moved. */
  readonly rate: number | null;
}

/** A fresh estimate of `phase`, from `fraction` at `nowMs`. */
function fresh(phase: string, fraction: number, nowMs: number): TimeLeft {
  return { phase, startMs: nowMs, startFraction: fraction, lastMs: nowMs, lastFraction: fraction, rate: null };
}

/**
 * What the estimate knows after the phase `phase` reached `fraction` (from 0 to 1, or `null`
 * when unknown) at `nowMs`, given what it knew, `previous` (`null` at first).
 * - an unknown progress forgets the estimate, as does a time or a share that is not a number;
 * - a new phase, progress going back, or a clock going back start afresh;
 * - progress moving forward updates the smoothed rate: the average rate since the phase
 *   started at first, then each step's rate weighed by how long it took;
 * - no progress changes nothing, so that the next step's rate counts the stall.
 */
export function observeProgress(
  previous: TimeLeft | null,
  phase: string,
  fraction: number | null,
  nowMs: number,
): TimeLeft | null {
  if (fraction === null || !Number.isFinite(fraction) || !Number.isFinite(nowMs)) {
    return null;
  }
  const share = Math.min(Math.max(fraction, 0), 1);
  if (
    previous === null ||
    previous.phase !== phase ||
    share < previous.lastFraction ||
    nowMs < previous.lastMs
  ) {
    return fresh(phase, share, nowMs);
  }
  const moved = share - previous.lastFraction;
  const took = nowMs - previous.lastMs;
  if (moved <= 0 || took <= 0) {
    return previous;
  }
  const stepRate = moved / took;
  const rate =
    previous.rate === null
      ? (share - previous.startFraction) / (nowMs - previous.startMs)
      : previous.rate + (stepRate - previous.rate) * (1 - Math.exp(-took / SMOOTHING_MS));
  return { ...previous, lastMs: nowMs, lastFraction: share, rate };
}

/**
 * The seconds left in the phase at `nowMs`, or `null` without an estimate: before enough
 * progress, while it stalls, or with nothing known. Between two steps it counts down with the
 * clock, and stops at zero.
 */
export function secondsLeft(timeLeft: TimeLeft | null, nowMs: number): number | null {
  if (timeLeft === null || timeLeft.rate === null || !(timeLeft.rate > 0) || !Number.isFinite(nowMs)) {
    return null;
  }
  if (
    timeLeft.lastFraction - timeLeft.startFraction < MIN_PROGRESS ||
    timeLeft.lastMs - timeLeft.startMs < MIN_ELAPSED_MS ||
    nowMs - timeLeft.lastMs > STALL_MS
  ) {
    return null;
  }
  const sinceLast = Math.max(0, nowMs - timeLeft.lastMs);
  const leftMs = (1 - timeLeft.lastFraction) / timeLeft.rate - sinceLast;
  return Math.max(0, leftMs / 1000);
}
