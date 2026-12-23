/**
 * Follows the `<video>` element's position for the progress bar: once per frame while it plays,
 * and on each change of state (pause, seek, end, new duration) while it does not. Nothing goes
 * to the engine: this is read straight from the element.
 */

import type { PlaybackPosition } from "./playback-progress";

/** The `<video>` events after which the position or the length may have changed. */
export const FOLLOWED_VIDEO_EVENTS = [
  "loadedmetadata",
  "durationchange",
  "emptied",
  "playing",
  "pause",
  "seeking",
  "seeked",
  "timeupdate",
  "ended",
] as const;

/** The `<video>` element, as the progress sees it. */
export type ProgressSource = PlaybackPosition &
  Pick<HTMLMediaElement, "paused"> &
  Pick<EventTarget, "addEventListener" | "removeEventListener">;

/** Schedules `callback` before the next repaint, like `requestAnimationFrame`. */
export type FrameRequest = (callback: () => void) => void;

/**
 * Calls `onChange` now, on every followed event of `source` and on every frame while it plays,
 * until the returned function is called.
 */
export function followPlayback(
  source: ProgressSource,
  onChange: () => void,
  requestFrame: FrameRequest,
): () => void {
  let following = true;
  let looping = false;
  const isPlaying = () => !source.paused && !source.ended;
  const frame = () => {
    if (!following || !isPlaying()) {
      looping = false;
      if (following) {
        onChange();
      }
      return;
    }
    onChange();
    requestFrame(frame);
  };
  const changed = () => {
    if (!following) {
      return;
    }
    onChange();
    if (!looping && isPlaying()) {
      looping = true;
      requestFrame(frame);
    }
  };
  for (const event of FOLLOWED_VIDEO_EVENTS) {
    source.addEventListener(event, changed);
  }
  changed();
  return () => {
    following = false;
    for (const event of FOLLOWED_VIDEO_EVENTS) {
      source.removeEventListener(event, changed);
    }
  };
}
