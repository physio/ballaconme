/**
 * Turns numbers of the contract (seconds, bytes, progress) into what the screens show.
 */

import type { DanceSegment, PreparationProgress } from "../ipc/contract";
import type { Loading } from "../flow/loading";
import type { Strings } from "./strings";

/** A time as `m:ss` (or `h:mm:ss` from one hour). Negative or non-finite times show as `0:00`. */
export function formatClock(secs: number): string {
  const whole = Number.isFinite(secs) && secs > 0 ? Math.floor(secs) : 0;
  const hours = Math.floor(whole / 3600);
  const minutes = Math.floor((whole % 3600) / 60);
  const seconds = String(whole % 60).padStart(2, "0");
  return hours > 0
    ? `${hours}:${String(minutes).padStart(2, "0")}:${seconds}`
    : `${minutes}:${seconds}`;
}

/**
 * A time still to go as `−m:ss`, rounded up to the second, so that it reaches `−0:00` only at
 * the end and adds up with `formatClock` of the time gone. Negative or non-finite times show as
 * `−0:00`.
 */
export function formatRemainingClock(secs: number): string {
  // A millisecond of slack keeps rounding noise (2.0000001 s) from adding a second.
  const rounded = Number.isFinite(secs) && secs > 0 ? Math.ceil(secs - 0.001) : 0;
  return `−${formatClock(rounded)}`;
}

/** Dance segments as `0:04–1:32, 1:36–2:51`. */
export function formatSegments(segments: readonly DanceSegment[]): string {
  return segments
    .map((segment) => `${formatClock(segment.startSecs)}–${formatClock(segment.endSecs)}`)
    .join(", ");
}

/** A size in megabytes with one decimal, in the locale of `strings`. */
export function formatMegabytes(bytes: number, strings: Pick<Strings, "locale">): string {
  const megabytes = Number.isFinite(bytes) && bytes > 0 ? bytes / (1024 * 1024) : 0;
  const number = megabytes.toLocaleString(strings.locale, {
    minimumFractionDigits: 1,
    maximumFractionDigits: 1,
  });
  return `${number} MB`;
}

/**
 * A size on disk in the locale of `strings`, in decimal units as the playback cache's limit is
 * given (5 GB): gigabytes with one decimal from 1 GB, else whole megabytes, at least 1 MB for any
 * byte. Zero, negative or non-finite sizes show as `0 MB`.
 */
export function formatSize(bytes: number, strings: Pick<Strings, "locale">): string {
  if (!Number.isFinite(bytes) || bytes <= 0) {
    return "0 MB";
  }
  if (bytes >= 999_500_000) {
    const gigabytes = (bytes / 1e9).toLocaleString(strings.locale, {
      minimumFractionDigits: 1,
      maximumFractionDigits: 1,
    });
    return `${gigabytes} GB`;
  }
  const megabytes = Math.max(1, Math.round(bytes / 1e6)).toLocaleString(strings.locale);
  return `${megabytes} MB`;
}

/**
 * A day, from milliseconds since 1970-01-01 UTC, in the locale of `strings`, with the month
 * written out (`23 dicembre 2026`). An invalid time shows as `""`.
 */
export function formatDate(epochMs: number, strings: Pick<Strings, "locale">): string {
  const date = new Date(epochMs);
  if (!Number.isFinite(epochMs) || Number.isNaN(date.getTime())) {
    return "";
  }
  return date.toLocaleDateString(strings.locale, {
    day: "numeric",
    month: "long",
    year: "numeric",
  });
}

/**
 * The day a community dance was first shared (`YYYY-MM-DD`, UTC) as the language writes it: "12
 * dicembre", with the year when it is not the year of `nowMs` ("12 dicembre 2025"); `""` for
 * anything that is not such a day.
 */
export function formatShareDate(
  sharedOn: string,
  strings: Pick<Strings, "locale">,
  nowMs: number = Date.now(),
): string {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(sharedOn);
  if (match === null) {
    return "";
  }
  const [year, month, day] = [Number(match[1]), Number(match[2]), Number(match[3])];
  const date = new Date(Date.UTC(year, month - 1, day));
  if (date.getUTCFullYear() !== year || date.getUTCMonth() !== month - 1 || date.getUTCDate() !== day) {
    return "";
  }
  const thisYear = new Date(nowMs).getUTCFullYear() === year;
  return date.toLocaleDateString(strings.locale, {
    day: "numeric",
    month: "long",
    ...(thisYear ? {} : { year: "numeric" }),
    timeZone: "UTC",
  });
}

/**
 * How many calendar days, in the local time zone, lie between the day of `epochMs` and the day of
 * `nowMs`: 0 the same day, 1 the day before, negative for a later day (a clock set back). `null`
 * when either is not a date.
 */
export function calendarDaysAgo(epochMs: number, nowMs: number): number | null {
  const then = new Date(epochMs);
  const now = new Date(nowMs);
  if (Number.isNaN(then.getTime()) || Number.isNaN(now.getTime())) {
    return null;
  }
  // The local calendar day as a whole number of days, so that a change of summer time counts no hour.
  const day = (date: Date) => Date.UTC(date.getFullYear(), date.getMonth(), date.getDate()) / 86_400_000;
  return day(now) - day(then);
}

/** Up to how many days ago a video's last dance is told in days; earlier ones by their date. */
export const DANCED_DAYS_AGO_MAX = 6;

/**
 * When a video was last danced, from milliseconds since 1970-01-01 UTC, as the library's facts
 * tell it at `nowMs`: today, yesterday, a few days ago, else on its date. `""` for a time that is
 * not a date.
 */
export function formatLastDanced(
  epochMs: number,
  nowMs: number,
  strings: Pick<
    Strings,
    "locale" | "libraryDancedToday" | "libraryDancedYesterday" | "libraryDancedDaysAgo" | "libraryDancedOn"
  >,
): string {
  const days = calendarDaysAgo(epochMs, nowMs);
  if (days === null) {
    return "";
  }
  if (days === 0) {
    return strings.libraryDancedToday;
  }
  if (days === 1) {
    return strings.libraryDancedYesterday;
  }
  if (days > 1 && days <= DANCED_DAYS_AGO_MAX) {
    return strings.libraryDancedDaysAgo(days);
  }
  const date = formatDate(epochMs, strings);
  return date === "" ? "" : strings.libraryDancedOn(date);
}

/** How the loading screen names the phase on show, with a detail. */
export interface LoadingText {
  readonly label: string;
  /** Extra detail, or `""`. */
  readonly detail: string;
}

/**
 * What the loading screen says of `loading`, the last event being `progress`: the phase in plain
 * words, and how far it has got when the engine tells it (the megabytes downloaded, the time of
 * the video studied). The pose models' "the first time it can take minutes" is for an analysis
 * only: a short load says nothing more.
 */
export function loadingText(
  loading: Loading,
  progress: PreparationProgress | null,
  strings: Strings,
): LoadingText {
  switch (loading.phase) {
    case "starting":
      return { label: strings.preparationStarting, detail: "" };
    case "downloading": {
      if (progress?.type !== "downloading") {
        return { label: strings.downloading, detail: "" };
      }
      const downloaded = formatMegabytes(progress.downloadedBytes, strings);
      const detail =
        loading.phaseFraction === null || progress.totalBytes === null
          ? downloaded
          : strings.downloadedOf(downloaded, formatMegabytes(progress.totalBytes, strings));
      return { label: strings.downloading, detail };
    }
    case "fetched":
      return { label: strings.videoFetched, detail: "" };
    case "lookingUp":
      return { label: strings.lookingUpSharedAnalysis, detail: "" };
    case "sharedDownload": {
      if (progress?.type !== "downloadingSharedAnalysis") {
        return { label: strings.downloadingSharedAnalysis, detail: "" };
      }
      const downloaded = formatMegabytes(progress.downloadedBytes, strings);
      const detail =
        loading.phaseFraction === null || progress.totalBytes === null
          ? downloaded
          : strings.downloadedOf(downloaded, formatMegabytes(progress.totalBytes, strings));
      return { label: strings.downloadingSharedAnalysis, detail };
    }
    case "poseModels":
      return {
        label: strings.preparingPoseModels,
        detail: loading.plan === "analysis" ? strings.preparingPoseModelsDetail : "",
      };
    case "studying": {
      if (progress?.type !== "extracting") {
        return { label: strings.extracting, detail: "" };
      }
      const detail =
        loading.phaseFraction === null
          ? formatClock(progress.reachedSecs)
          : strings.extractedOf(formatClock(progress.reachedSecs), formatClock(progress.durationSecs));
      return { label: strings.extracting, detail };
    }
  }
}

/** Up to how many seconds left the loading screen says it is almost ready. */
export const ALMOST_READY_SECS = 10;

/**
 * The time left as the loading screen says it, from `secs` (`null` without an estimate): almost
 * ready, under a minute, about so many minutes (rounded up, so that it is rather done early), or
 * over an hour. Without an estimate, or with one that is not a number, it is being worked out.
 */
export function formatTimeLeft(
  secs: number | null,
  strings: Pick<
    Strings,
    "timeLeftEstimating" | "timeLeftAlmost" | "timeLeftUnderMinute" | "timeLeftMinutes" | "timeLeftOverHour"
  >,
): string {
  if (secs === null || Number.isNaN(secs)) {
    return strings.timeLeftEstimating;
  }
  if (secs <= ALMOST_READY_SECS) {
    return strings.timeLeftAlmost;
  }
  if (secs < 60) {
    return strings.timeLeftUnderMinute;
  }
  const minutes = Math.ceil(secs / 60);
  return minutes > 60 ? strings.timeLeftOverHour : strings.timeLeftMinutes(minutes);
}
