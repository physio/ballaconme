/**
 * When the replay shows which player's best moment, and which instant of it: each player's
 * clip plays a few times, a little slower than life, holding its last pose for a moment, then
 * the next player's, and round again until the teacher skips it or leaves the results.
 */

import type { ReplayClip } from "./replay-clips";

/** How fast a clip plays: a little slower than life, so that the move reads on the projector. */
export const REPLAY_SPEED = 0.75;

/** How many times each player's clip plays before the next player's. */
export const REPLAY_PASSES = 2;

/** How long the last pose of a clip stays on show before the clip plays again, in milliseconds. */
export const REPLAY_HOLD_MS = 700;

/** What the replay shows at an instant: whose clip, and where in it. */
export interface ReplayInstant {
  /** The index of the clip among the clips played. */
  readonly clip: number;
  /** Seconds from the start of the clip's move. */
  readonly timeSecs: number;
}

/** How long one pass of `clip` lasts on screen, in milliseconds: played slower, then held. */
export function passMs(clip: Pick<ReplayClip, "durationSecs">): number {
  const duration = Number.isFinite(clip.durationSecs) ? Math.max(clip.durationSecs, 0) : 0;
  return (duration * 1000) / REPLAY_SPEED + REPLAY_HOLD_MS;
}

/**
 * What the replay of `clips` shows `elapsedMs` after it started, looping over every clip, each
 * played `REPLAY_PASSES` times. `undefined` without clips. A negative or non-finite elapsed time
 * counts as the start.
 */
export function replayInstant(
  clips: readonly Pick<ReplayClip, "durationSecs">[],
  elapsedMs: number,
): ReplayInstant | undefined {
  if (clips.length === 0) {
    return undefined;
  }
  const passes = clips.map(passMs);
  const cycle = passes.reduce((total, pass) => total + pass * REPLAY_PASSES, 0);
  let left = Number.isFinite(elapsedMs) && elapsedMs > 0 ? elapsedMs % cycle : 0;
  for (const [clip, pass] of passes.entries()) {
    const shown = pass * REPLAY_PASSES;
    if (left < shown) {
      const intoPass = left % pass;
      const playMs = pass - REPLAY_HOLD_MS;
      return { clip, timeSecs: (Math.min(intoPass, playMs) * REPLAY_SPEED) / 1000 };
    }
    left -= shown;
  }
  // Only rounding can get here: show the end of the last clip.
  const last = clips.length - 1;
  return { clip: last, timeSecs: Math.max(clips[last]?.durationSecs ?? 0, 0) };
}
