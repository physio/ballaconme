import { describe, expect, it } from "vitest";

import type { PreparationProgress } from "../ipc/contract";
import {
  advanceLoading,
  asksBeforeCancelling,
  startLoading,
  tellsTimeLeft,
  type Loading,
  type LoadingKind,
} from "./loading";

const downloading = (downloadedBytes: number, totalBytes: number | null = 100): PreparationProgress => ({
  type: "downloading",
  downloadedBytes,
  totalBytes,
});
const fetched: PreparationProgress = { type: "videoFetched", title: "Dance", thumbnail: null };
const poseModels: PreparationProgress = { type: "preparingPoseModels" };
const studying = (reachedSecs: number, durationSecs = 100): PreparationProgress => ({
  type: "extracting",
  reachedSecs,
  durationSecs,
});

const lookingUp: PreparationProgress = { type: "lookingUpSharedAnalysis" };
const sharedDownload = (downloadedBytes: number, totalBytes: number | null = 100): PreparationProgress => ({
  type: "downloadingSharedAnalysis",
  downloadedBytes,
  totalBytes,
});

/** The loading of a preparation of `kind` after each of `events`. */
function after(kind: LoadingKind, ...events: PreparationProgress[]): Loading {
  return events.reduce(advanceLoading, startLoading(kind));
}

describe("startLoading", () => {
  it("expects a whole analysis for a new video and a re-analysis, a short load for a library dance", () => {
    expect(startLoading("newVideo")).toEqual({ plan: "analysis", phase: "starting", phaseFraction: null, overall: 0 });
    expect(startLoading("reanalysis").plan).toBe("analysis");
    expect(startLoading("libraryDance").plan).toBe("short");
  });

  it("expects a short load for a community dance, whose moves come from the shared data", () => {
    expect(startLoading("communityDance")).toEqual({ plan: "short", phase: "starting", phaseFraction: null, overall: 0 });
  });

  it("turns a community dance into an analysis when the shared data fail and the video is studied", () => {
    const studying = advanceLoading(startLoading("communityDance"), {
      type: "extracting",
      reachedSecs: 10,
      durationSecs: 100,
    });
    expect(studying.plan).toBe("analysis");
  });
});

describe("advanceLoading", () => {
  it("moves the bar through a new video's download, pose models and study", () => {
    const half = after("newVideo", downloading(50));
    expect(half).toMatchObject({ phase: "downloading", phaseFraction: 0.5, overall: 0.075 });
    expect(after("newVideo", downloading(100), fetched, poseModels)).toMatchObject({
      phase: "poseModels",
      phaseFraction: null,
      overall: 0.15,
    });
    const study = after("newVideo", downloading(100), fetched, poseModels, studying(50));
    expect(study).toMatchObject({ phase: "studying", phaseFraction: 0.5 });
    expect(study.overall).toBeCloseTo(0.6, 10);
    expect(after("newVideo", studying(100)).overall).toBe(1);
  });

  it("fills most of the bar with the download of a library dance", () => {
    expect(after("libraryDance", downloading(50))).toMatchObject({ plan: "short", overall: 0.45 });
    expect(after("libraryDance", downloading(100), fetched, poseModels).overall).toBe(0.9);
  });

  it("starts further along when the download is skipped, as for a video already here", () => {
    const studied = after("newVideo", fetched, poseModels, studying(0));
    expect(studied).toMatchObject({ phase: "studying", overall: 0.2 });
  });

  it("moves past the download when the video is fetched", () => {
    expect(after("newVideo", downloading(30), fetched)).toMatchObject({
      phase: "fetched",
      phaseFraction: 1,
      overall: 0.15,
    });
  });

  it("starts a cached library dance past the download, without one", () => {
    expect(after("libraryDance", fetched)).toMatchObject({ plan: "short", phase: "fetched", overall: 0.9 });
    expect(after("newVideo", fetched)).toMatchObject({ plan: "analysis", phase: "fetched", overall: 0.15 });
  });

  it("never moves the bar back when the download starts the video's next file", () => {
    const next = after("newVideo", downloading(100), downloading(10));
    expect(next.phaseFraction).toBe(0.1);
    expect(next.overall).toBe(0.15);
  });

  it("turns a library dance that must be studied again into an analysis, the bar going back to the study", () => {
    const studied = after("libraryDance", downloading(100), studying(10));
    expect(studied).toMatchObject({ plan: "analysis", phase: "studying", phaseFraction: 0.1 });
    expect(studied.overall).toBeCloseTo(0.28, 10);
    // From then on it never goes back.
    expect(advanceLoading(studied, studying(5)).overall).toBeCloseTo(0.28, 10);
  });

  it("keeps the bar where it was for a phase whose progress is unknown", () => {
    expect(after("newVideo", downloading(10, null))).toMatchObject({ phaseFraction: null, overall: 0 });
    expect(after("newVideo", downloading(50), downloading(70, 0))).toMatchObject({
      phaseFraction: null,
      overall: 0.075,
    });
    expect(after("newVideo", studying(10, Number.NaN)).phaseFraction).toBeNull();
  });

  it("keeps the shares between 0 and 1, whatever the engine says", () => {
    expect(after("newVideo", downloading(500)).phaseFraction).toBe(1);
    expect(after("newVideo", studying(-5)).phaseFraction).toBe(0);
    expect(after("newVideo", studying(500)).overall).toBe(1);
  });
});

describe("advanceLoading with a colleagues' server", () => {
  it("keeps the bar after the video while the server is asked", () => {
    expect(after("newVideo", downloading(100), fetched, lookingUp)).toMatchObject({
      plan: "analysis",
      phase: "lookingUp",
      phaseFraction: null,
      overall: 0.15,
    });
  });

  it("fills the rest of the bar with a colleague's analysis, in place of the study", () => {
    const half = after("newVideo", downloading(100), fetched, lookingUp, sharedDownload(50));
    expect(half).toMatchObject({ phase: "sharedDownload", phaseFraction: 0.5 });
    expect(half.overall).toBeCloseTo(0.575, 10);
    expect(after("newVideo", fetched, lookingUp, sharedDownload(100)).overall).toBe(1);
  });

  it("goes back to the pose models and the study when a colleague's analysis does not fit", () => {
    const fellBack = after("newVideo", fetched, lookingUp, sharedDownload(100), poseModels);
    expect(fellBack).toMatchObject({ phase: "poseModels", overall: 0.15 });
    const studied = advanceLoading(fellBack, studying(50));
    expect(studied.overall).toBeCloseTo(0.6, 10);
  });

  it("keeps the bar where it was when the analysis's size is unknown", () => {
    expect(after("newVideo", fetched, lookingUp, sharedDownload(10, null))).toMatchObject({
      phaseFraction: null,
      overall: 0.15,
    });
  });

  it("looks a library dance up near its end, the short plan kept", () => {
    expect(after("libraryDance", downloading(100), fetched, lookingUp)).toMatchObject({ plan: "short", overall: 0.9 });
    expect(after("libraryDance", fetched, lookingUp, sharedDownload(100)).overall).toBe(1);
  });

  it("neither tells the time left nor asks before cancelling while it looks up or downloads", () => {
    for (const loading of [after("newVideo", lookingUp), after("newVideo", lookingUp, sharedDownload(30))]) {
      expect(tellsTimeLeft(loading)).toBe(false);
      expect(asksBeforeCancelling(loading)).toBe(false);
    }
  });
});

describe("tellsTimeLeft", () => {
  it("tells it in the study of an analysis, not in the phases before it", () => {
    expect(tellsTimeLeft(after("newVideo", studying(10)))).toBe(true);
    expect(tellsTimeLeft(after("newVideo", downloading(10)))).toBe(false);
    expect(tellsTimeLeft(after("newVideo", poseModels))).toBe(false);
    expect(tellsTimeLeft(startLoading("newVideo"))).toBe(false);
  });

  it("tells it in the download of a library dance, whose last phase it is", () => {
    expect(tellsTimeLeft(after("libraryDance", downloading(10)))).toBe(true);
    expect(tellsTimeLeft(after("libraryDance", poseModels))).toBe(false);
    expect(tellsTimeLeft(after("libraryDance", fetched))).toBe(false);
  });

  it("does not tell it while how much is done is unknown", () => {
    expect(tellsTimeLeft(after("libraryDance", downloading(10, null)))).toBe(false);
    expect(tellsTimeLeft(after("newVideo", studying(10, 0)))).toBe(false);
  });
});

describe("asksBeforeCancelling", () => {
  it("asks once the study is under way, and cancels at once before it", () => {
    expect(asksBeforeCancelling(after("reanalysis", studying(0)))).toBe(true);
    expect(asksBeforeCancelling(after("libraryDance", downloading(100), studying(1)))).toBe(true);
    expect(asksBeforeCancelling(startLoading("newVideo"))).toBe(false);
    expect(asksBeforeCancelling(after("newVideo", downloading(90)))).toBe(false);
    expect(asksBeforeCancelling(after("newVideo", downloading(100), fetched, poseModels))).toBe(false);
    expect(asksBeforeCancelling(after("newVideo", fetched))).toBe(false);
  });
});
