import { describe, expect, it } from "vitest";

import type { PlaybackReport } from "../ipc/contract";
import {
  attachPlaybackReporter,
  playbackReportFor,
  type PlaybackSnapshot,
  type ReportedVideoEvent,
} from "./playback-reporter";

function snapshot(overrides: Partial<PlaybackSnapshot> = {}): PlaybackSnapshot {
  return { currentTime: 12.25, paused: false, ended: false, ...overrides };
}

class FakeVideo extends EventTarget implements PlaybackSnapshot {
  currentTime = 0;
  paused = true;
  ended = false;

  fire(event: ReportedVideoEvent, state: Partial<PlaybackSnapshot> = {}): void {
    Object.assign(this, state);
    this.dispatchEvent(new Event(event));
  }
}

describe("playbackReportFor", () => {
  it("maps each video event to its report, with the current time", () => {
    expect(playbackReportFor("playing", snapshot())).toEqual({ type: "playing", positionSecs: 12.25 });
    expect(playbackReportFor("pause", snapshot({ paused: true }))).toEqual({
      type: "paused",
      positionSecs: 12.25,
    });
    expect(playbackReportFor("seeked", snapshot())).toEqual({ type: "seeked", positionSecs: 12.25 });
    expect(playbackReportFor("timeupdate", snapshot())).toEqual({
      type: "timeUpdate",
      positionSecs: 12.25,
    });
    expect(playbackReportFor("ended", snapshot({ ended: true, paused: true }))).toEqual({
      type: "ended",
      positionSecs: 12.25,
    });
  });

  it("skips the pause that fires just before the end", () => {
    expect(playbackReportFor("pause", snapshot({ paused: true, ended: true }))).toBeUndefined();
  });

  it("skips time updates while the video is not playing", () => {
    expect(playbackReportFor("timeupdate", snapshot({ paused: true }))).toBeUndefined();
    expect(playbackReportFor("timeupdate", snapshot({ ended: true }))).toBeUndefined();
  });

  it("skips positions the engine would reject", () => {
    for (const currentTime of [-0.5, Number.NaN, Number.POSITIVE_INFINITY]) {
      expect(playbackReportFor("playing", snapshot({ currentTime }))).toBeUndefined();
    }
  });

  it("reports the very start of the video", () => {
    expect(playbackReportFor("seeked", snapshot({ currentTime: 0 }))).toEqual({
      type: "seeked",
      positionSecs: 0,
    });
  });
});

describe("attachPlaybackReporter", () => {
  it("reports a play, pause, seek and end in order", () => {
    const video = new FakeVideo();
    const reports: PlaybackReport[] = [];
    attachPlaybackReporter(video, (report) => reports.push(report), () => true);
    video.fire("playing", { currentTime: 0, paused: false });
    video.fire("timeupdate", { currentTime: 0.25 });
    video.fire("pause", { currentTime: 1, paused: true });
    video.fire("timeupdate", { currentTime: 1 });
    video.fire("seeked", { currentTime: 10 });
    video.fire("playing", { paused: false });
    video.fire("pause", { currentTime: 180, paused: true, ended: true });
    video.fire("ended");
    expect(reports.map((report) => report.type)).toEqual([
      "playing",
      "timeUpdate",
      "paused",
      "seeked",
      "playing",
      "ended",
    ]);
    expect(reports.at(-1)).toEqual({ type: "ended", positionSecs: 180 });
  });

  it("reports nothing while disabled", () => {
    const video = new FakeVideo();
    const reports: PlaybackReport[] = [];
    let enabled = false;
    attachPlaybackReporter(video, (report) => reports.push(report), () => enabled);
    video.fire("playing", { paused: false });
    enabled = true;
    video.fire("seeked");
    expect(reports.map((report) => report.type)).toEqual(["seeked"]);
  });

  it("stops reporting once detached", () => {
    const video = new FakeVideo();
    const reports: PlaybackReport[] = [];
    const detach = attachPlaybackReporter(video, (report) => reports.push(report), () => true);
    detach();
    video.fire("playing", { paused: false });
    expect(reports).toEqual([]);
  });
});
