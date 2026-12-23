/**
 * How far the reference video has played, for the progress bar of the round screen, and where
 * its dance segments lie on that bar. Pure: the view reads the `<video>` element and draws.
 */

import type { DanceSegment } from "../ipc/contract";

/** What the progress needs from the `<video>` element. */
export interface PlaybackPosition {
  readonly currentTime: number;
  /** `NaN` until the video's metadata is loaded, as `HTMLMediaElement.duration`. */
  readonly duration: number;
  readonly ended: boolean;
}

/** How far the video has played. */
export interface PlaybackProgress {
  /** From 0 (start) to 1 (end). */
  readonly fraction: number;
  readonly elapsedSecs: number;
  readonly remainingSecs: number;
  /** The length of the video, or 0 when it is not known. */
  readonly durationSecs: number;
}

/** A part of the progress bar: dancing (scored) or resting (intro, outro, pauses). */
export interface ProgressSpan {
  readonly kind: "dance" | "rest";
  /** Where it starts, from 0 (start of the video) to 1 (end). */
  readonly start: number;
  /** How much of the bar it takes, from 0 to 1. */
  readonly width: number;
}

function isPositive(secs: number): boolean {
  return Number.isFinite(secs) && secs > 0;
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), max);
}

/**
 * The length of the video: the media's own once it is known, else `knownSecs` (from the
 * prepared choreography), else 0.
 */
export function playbackDuration(mediaSecs: number, knownSecs: number): number {
  if (isPositive(mediaSecs)) {
    return mediaSecs;
  }
  return isPositive(knownSecs) ? knownSecs : 0;
}

/**
 * How far `position` is into the video. The position is kept within the video, and the video
 * is full once it has ended. Without a known length, nothing has played.
 */
export function playbackProgress(position: PlaybackPosition, knownSecs: number): PlaybackProgress {
  const durationSecs = playbackDuration(position.duration, knownSecs);
  if (durationSecs === 0) {
    return { fraction: 0, elapsedSecs: 0, remainingSecs: 0, durationSecs };
  }
  const current = Number.isFinite(position.currentTime) ? position.currentTime : 0;
  const elapsedSecs = position.ended ? durationSecs : clamp(current, 0, durationSecs);
  return {
    fraction: elapsedSecs / durationSecs,
    elapsedSecs,
    remainingSecs: durationSecs - elapsedSecs,
    durationSecs,
  };
}

/**
 * The parts of a bar for a video of `durationSecs` with `segments`, from start to end, covering
 * it all: the dance segments (kept within the video, in order, overlaps merged) and the rest
 * between them. No parts when the segments or the length are not known; one rest part when the
 * video has no dance segment.
 */
export function progressSpans(
  durationSecs: number,
  segments: readonly DanceSegment[] | null,
): ProgressSpan[] {
  if (segments === null || !isPositive(durationSecs)) {
    return [];
  }
  const dances = segments
    .filter((segment) => Number.isFinite(segment.startSecs) && Number.isFinite(segment.endSecs))
    .map((segment) => ({
      start: clamp(segment.startSecs, 0, durationSecs),
      end: clamp(segment.endSecs, 0, durationSecs),
    }))
    .filter((segment) => segment.end > segment.start)
    .sort((a, b) => a.start - b.start);
  const spans: ProgressSpan[] = [];
  const push = (kind: ProgressSpan["kind"], start: number, end: number) => {
    spans.push({ kind, start: start / durationSecs, width: (end - start) / durationSecs });
  };
  let cursor = 0;
  let dance: { start: number; end: number } | undefined;
  for (const segment of dances) {
    if (dance && segment.start <= dance.end) {
      dance.end = Math.max(dance.end, segment.end);
      continue;
    }
    if (dance) {
      push("dance", dance.start, dance.end);
      cursor = dance.end;
    }
    if (segment.start > cursor) {
      push("rest", cursor, segment.start);
    }
    dance = { ...segment };
  }
  if (dance) {
    push("dance", dance.start, dance.end);
    cursor = dance.end;
  }
  if (cursor < durationSecs) {
    push("rest", cursor, durationSecs);
  }
  return spans;
}
