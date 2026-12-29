/**
 * The loading screen (ADR 0030): what a preparation shows of its progress, the way a game's
 * loading screen does. The engine's progress events become a **loading phase** named in plain
 * words, and one bar for the whole preparation, which never goes back. Pure: no DOM, no clock.
 */

import type { PreparationProgress } from "../ipc/contract";

/**
 * What is being loaded: a new video (downloaded and studied), a library dance (its moves come
 * from the library: a short load), a dance of the community library (its moves come from the
 * shared data: a short load too, ADR 0033), or a library entry analysed again (studied again).
 */
export type LoadingKind = "newVideo" | "libraryDance" | "communityDance" | "reanalysis";

/**
 * The loading phases, in the order they come; any of them may be skipped. `fetched` is the moment
 * the video is here, downloaded or taken from the playback cache, before anything else. Then the
 * colleagues' server may be looked up (`lookingUp`), and a colleague's analysis downloaded
 * (`sharedDownload`) instead of the pose models and the study.
 */
export type LoadingPhase =
  | "starting"
  | "downloading"
  | "fetched"
  | "lookingUp"
  | "sharedDownload"
  | "poseModels"
  | "studying";

/**
 * What the bar expects: a whole analysis (download, pose models, study), or a short load (the
 * download at most, and the pose models if they come).
 */
export type LoadingPlan = "analysis" | "short";

/** Where a phase lies on the bar, as shares of the whole preparation. */
interface Span {
  readonly start: number;
  readonly end: number;
}

type ActivePhase = Exclude<LoadingPhase, "starting">;

/**
 * Each plan's phases on the bar. The study is most of an analysis; a short load has no study, so
 * a study turning up in one makes it an analysis. Looking the colleagues' server up takes no room
 * (it is quick, and the bar waits); a colleague's analysis fills the rest of the bar, since it
 * replaces the pose models and the study.
 */
const SPANS: Readonly<Record<LoadingPlan, Readonly<Record<ActivePhase, Span | null>>>> = {
  analysis: {
    downloading: { start: 0, end: 0.15 },
    fetched: { start: 0.15, end: 0.15 },
    lookingUp: { start: 0.15, end: 0.15 },
    sharedDownload: { start: 0.15, end: 1 },
    poseModels: { start: 0.15, end: 0.2 },
    studying: { start: 0.2, end: 1 },
  },
  short: {
    downloading: { start: 0, end: 0.9 },
    fetched: { start: 0.9, end: 0.9 },
    lookingUp: { start: 0.9, end: 0.9 },
    sharedDownload: { start: 0.9, end: 1 },
    poseModels: { start: 0.9, end: 1 },
    studying: null,
  },
};

/** The phase whose end is the end of the preparation: the time left is told for it. */
const LAST_PHASE: Readonly<Record<LoadingPlan, ActivePhase>> = {
  analysis: "studying",
  short: "downloading",
};

/** How far a preparation has got, as the loading screen shows it. */
export interface Loading {
  readonly plan: LoadingPlan;
  readonly phase: LoadingPhase;
  /** The share of the current phase done, from 0 to 1, or `null` when unknown. */
  readonly phaseFraction: number | null;
  /** The share of the whole preparation done, from 0 to 1: the bar. */
  readonly overall: number;
}

/** A preparation of `kind` that has not reported anything yet. */
export function startLoading(kind: LoadingKind): Loading {
  return {
    plan: kind === "libraryDance" || kind === "communityDance" ? "short" : "analysis",
    phase: "starting",
    phaseFraction: null,
    overall: 0,
  };
}

/** `part` out of `whole`, between 0 and 1, or `null` when the whole is unknown or not a number. */
function shareOf(part: number, whole: number | null): number | null {
  if (whole === null || !Number.isFinite(whole) || whole <= 0 || !Number.isFinite(part)) {
    return null;
  }
  return Math.min(Math.max(part / whole, 0), 1);
}

/**
 * The loading after `progress`:
 * - the video fetched moves the bar past the download, whether one ran or the video came from
 *   the playback cache without one;
 * - each other event sets its phase and how much of it is done, and moves the bar to where that
 *   lies in the plan, never back: a download restarting with the video's next file keeps it;
 * - a phase the plan has no room for (the study, in a short load: the library had to study the
 *   video again) makes the plan an analysis, and the bar goes back, to the study;
 * - the pose models or the study after a colleague's analysis (it did not fit the video, so it
 *   is studied here after all) send the bar back too, to where they lie.
 */
export function advanceLoading(loading: Loading, progress: PreparationProgress): Loading {
  let phase: ActivePhase;
  let fraction: number | null;
  switch (progress.type) {
    case "videoFetched":
      phase = "fetched";
      fraction = 1;
      break;
    case "downloading":
      phase = "downloading";
      fraction = shareOf(progress.downloadedBytes, progress.totalBytes);
      break;
    case "lookingUpSharedAnalysis":
      phase = "lookingUp";
      fraction = null;
      break;
    case "downloadingSharedAnalysis":
      phase = "sharedDownload";
      fraction = shareOf(progress.downloadedBytes, progress.totalBytes);
      break;
    case "preparingPoseModels":
      phase = "poseModels";
      fraction = null;
      break;
    case "extracting":
      phase = "studying";
      fraction = shareOf(progress.reachedSecs, progress.durationSecs);
      break;
  }
  const replanned = SPANS[loading.plan][phase] === null;
  const fellBack =
    loading.phase === "sharedDownload" && (phase === "poseModels" || phase === "studying");
  const plan: LoadingPlan = replanned ? "analysis" : loading.plan;
  const span = SPANS[plan][phase]!;
  const reached = span.start + (span.end - span.start) * (fraction ?? 0);
  return {
    plan,
    phase,
    phaseFraction: fraction,
    overall: replanned || fellBack ? reached : Math.max(loading.overall, reached),
  };
}

/**
 * Whether the time left can be told: in the plan's last phase, while how much of it is done is
 * known. Before it, the time the later phases take is unknown.
 */
export function tellsTimeLeft(loading: Loading): boolean {
  return loading.phase === LAST_PHASE[loading.plan] && loading.phaseFraction !== null;
}

/** Whether cancelling asks first: once the study is under way, cancelling throws it away. */
export function asksBeforeCancelling(loading: Loading): boolean {
  return loading.phase === "studying";
}
