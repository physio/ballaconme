/**
 * The capture-to-pose latency of the last live poses, for the developer overlay: how long
 * after a camera frame was captured its poses reached the round in the engine.
 */

/** How many of the last latencies are kept: about 2 s of live poses, at 25 per second. */
export const LATENCY_WINDOW_SIZE = 50;

/** The last capture-to-pose latencies, oldest first, in seconds. */
export interface LatencyWindow {
  readonly samplesSecs: readonly number[];
}

/** No latency measured yet. */
export const NO_LATENCY: LatencyWindow = { samplesSecs: [] };

/**
 * The window with `latencySecs` added, keeping the last `size` latencies (at least one; the
 * default size when `size` is not a finite number). A latency that is negative or not a finite
 * number is ignored, and the window is returned unchanged.
 */
export function withLatency(
  window: LatencyWindow,
  latencySecs: number,
  size: number = LATENCY_WINDOW_SIZE,
): LatencyWindow {
  if (!Number.isFinite(latencySecs) || latencySecs < 0) {
    return window;
  }
  const capacity = Number.isFinite(size) ? Math.max(Math.floor(size), 1) : LATENCY_WINDOW_SIZE;
  const kept = capacity - 1;
  const earlier = kept === 0 ? [] : window.samplesSecs.slice(-kept);
  return { samplesSecs: [...earlier, latencySecs] };
}

/** The latest, mean and worst latency of a window, in whole milliseconds. */
export interface LatencySummary {
  readonly latestMs: number;
  readonly meanMs: number;
  readonly worstMs: number;
}

/** The summary of `window`, or `null` when it holds no latency. */
export function summarizeLatency(window: LatencyWindow): LatencySummary | null {
  const samples = window.samplesSecs;
  const latest = samples[samples.length - 1];
  if (latest === undefined) {
    return null;
  }
  const total = samples.reduce((sum, sample) => sum + sample, 0);
  const worst = samples.reduce((max, sample) => Math.max(max, sample), 0);
  const ms = (secs: number) => Math.round(secs * 1000);
  return { latestMs: ms(latest), meanMs: ms(total / samples.length), worstMs: ms(worst) };
}
