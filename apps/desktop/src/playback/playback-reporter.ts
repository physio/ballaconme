/**
 * Playback reports: what the `<video>` element just did, told to the engine as `docs/ipc.md`
 * says.
 */

import type { PlaybackReport } from "../ipc/contract";

/** The `<video>` events that are reported. */
export const REPORTED_VIDEO_EVENTS = ["playing", "pause", "seeked", "timeupdate", "ended"] as const;

/** A `<video>` event that is reported. */
export type ReportedVideoEvent = (typeof REPORTED_VIDEO_EVENTS)[number];

/** What a report needs from the `<video>` element when an event fires. */
export interface PlaybackSnapshot {
  readonly currentTime: number;
  readonly paused: boolean;
  readonly ended: boolean;
}

/**
 * The report for `event`, or `undefined` when nothing is to be reported:
 * - a `pause` that fires just before `ended` (`video.ended` is already true);
 * - a `timeupdate` while the video is not playing (it also fires on pause and seek);
 * - a position the engine would reject, negative or not finite (before the video has loaded).
 */
export function playbackReportFor(
  event: ReportedVideoEvent,
  video: PlaybackSnapshot,
): PlaybackReport | undefined {
  const positionSecs = video.currentTime;
  if (!Number.isFinite(positionSecs) || positionSecs < 0) {
    return undefined;
  }
  switch (event) {
    case "playing":
      return { type: "playing", positionSecs };
    case "pause":
      return video.ended ? undefined : { type: "paused", positionSecs };
    case "seeked":
      return { type: "seeked", positionSecs };
    case "timeupdate":
      return video.paused || video.ended ? undefined : { type: "timeUpdate", positionSecs };
    case "ended":
      return { type: "ended", positionSecs };
  }
}

/** The `<video>` element, as the reporter sees it. */
export type PlaybackSource = PlaybackSnapshot & Pick<EventTarget, "addEventListener" | "removeEventListener">;

/**
 * Reports every playback event of `video` through `report` while `enabled()` is true, and
 * returns a function that stops reporting.
 */
export function attachPlaybackReporter(
  video: PlaybackSource,
  report: (report: PlaybackReport) => void,
  enabled: () => boolean,
): () => void {
  const listeners = REPORTED_VIDEO_EVENTS.map((event) => {
    const listener = () => {
      if (!enabled()) {
        return;
      }
      const playbackReport = playbackReportFor(event, video);
      if (playbackReport) {
        report(playbackReport);
      }
    };
    video.addEventListener(event, listener);
    return { event, listener };
  });
  return () => {
    for (const { event, listener } of listeners) {
      video.removeEventListener(event, listener);
    }
  };
}
