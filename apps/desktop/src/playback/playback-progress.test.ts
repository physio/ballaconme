import { describe, expect, it } from "vitest";

import {
  playbackDuration,
  playbackProgress,
  progressSpans,
  type PlaybackPosition,
} from "./playback-progress";

function at(currentTime: number, overrides: Partial<PlaybackPosition> = {}): PlaybackPosition {
  return { currentTime, duration: 200, ended: false, ...overrides };
}

describe("playbackDuration", () => {
  it("uses the media's own length once it is known", () => {
    expect(playbackDuration(181.3, 180)).toBe(181.3);
  });

  it("falls back on the prepared length before the metadata is loaded", () => {
    expect(playbackDuration(Number.NaN, 180)).toBe(180);
    expect(playbackDuration(0, 180)).toBe(180);
  });

  it("ignores an endless or invalid media length", () => {
    expect(playbackDuration(Number.POSITIVE_INFINITY, 180)).toBe(180);
    expect(playbackDuration(-5, 180)).toBe(180);
  });

  it("is zero when no length is known", () => {
    expect(playbackDuration(Number.NaN, 0)).toBe(0);
    expect(playbackDuration(Number.NaN, Number.NaN)).toBe(0);
  });
});

describe("playbackProgress", () => {
  it("gives the fraction, time gone and time to go", () => {
    expect(playbackProgress(at(50), 180)).toEqual({
      fraction: 0.25,
      elapsedSecs: 50,
      remainingSecs: 150,
      durationSecs: 200,
    });
  });

  it("starts empty", () => {
    expect(playbackProgress(at(0), 180)).toMatchObject({ fraction: 0, remainingSecs: 200 });
  });

  it("follows a seek backwards or forwards, as it reads the position each time", () => {
    expect(playbackProgress(at(150), 0).fraction).toBe(0.75);
    expect(playbackProgress(at(20), 0).fraction).toBe(0.1);
  });

  it("is full once the video has ended, whatever the position says", () => {
    expect(playbackProgress(at(199.96, { ended: true }), 0)).toEqual({
      fraction: 1,
      elapsedSecs: 200,
      remainingSecs: 0,
      durationSecs: 200,
    });
  });

  it("keeps the position within the video", () => {
    expect(playbackProgress(at(250), 0)).toMatchObject({ fraction: 1, remainingSecs: 0 });
    expect(playbackProgress(at(-3), 0)).toMatchObject({ fraction: 0, elapsedSecs: 0 });
  });

  it("treats a position that is not a number as the start", () => {
    expect(playbackProgress(at(Number.NaN), 0)).toMatchObject({ fraction: 0, elapsedSecs: 0 });
  });

  it("uses the prepared length until the media knows its own", () => {
    expect(playbackProgress(at(45, { duration: Number.NaN }), 180)).toMatchObject({
      fraction: 0.25,
      durationSecs: 180,
    });
  });

  it("shows nothing played when no length is known", () => {
    expect(playbackProgress(at(12, { duration: Number.NaN }), 0)).toEqual({
      fraction: 0,
      elapsedSecs: 0,
      remainingSecs: 0,
      durationSecs: 0,
    });
  });
});

describe("progressSpans", () => {
  it("lays out the intro, the dance segments, a pause and the outro", () => {
    expect(
      progressSpans(200, [
        { startSecs: 10, endSecs: 90 },
        { startSecs: 100, endSecs: 180 },
      ]),
    ).toEqual([
      { kind: "rest", start: 0, width: 0.05 },
      { kind: "dance", start: 0.05, width: 0.4 },
      { kind: "rest", start: 0.45, width: 0.05 },
      { kind: "dance", start: 0.5, width: 0.4 },
      { kind: "rest", start: 0.9, width: 0.1 },
    ]);
  });

  it("has no rest part when the dance fills the video", () => {
    expect(progressSpans(100, [{ startSecs: 0, endSecs: 100 }])).toEqual([
      { kind: "dance", start: 0, width: 1 },
    ]);
  });

  it("puts segments in order and merges those that overlap or touch", () => {
    expect(
      progressSpans(100, [
        { startSecs: 60, endSecs: 80 },
        { startSecs: 20, endSecs: 40 },
        { startSecs: 30, endSecs: 50 },
        { startSecs: 50, endSecs: 55 },
      ]),
    ).toEqual([
      { kind: "rest", start: 0, width: 0.2 },
      { kind: "dance", start: 0.2, width: 0.35 },
      { kind: "rest", start: 0.55, width: 0.05 },
      { kind: "dance", start: 0.6, width: 0.2 },
      { kind: "rest", start: 0.8, width: 0.2 },
    ]);
  });

  it("keeps segments within the video and drops those outside it, empty or invalid", () => {
    expect(
      progressSpans(100, [
        { startSecs: -10, endSecs: 25 },
        { startSecs: 90, endSecs: 130 },
        { startSecs: 120, endSecs: 140 },
        { startSecs: 50, endSecs: 50 },
        { startSecs: 70, endSecs: 60 },
        { startSecs: Number.NaN, endSecs: 80 },
      ]),
    ).toEqual([
      { kind: "dance", start: 0, width: 0.25 },
      { kind: "rest", start: 0.25, width: 0.65 },
      { kind: "dance", start: 0.9, width: 0.1 },
    ]);
  });

  it("is all rest when the video has no dance segment", () => {
    expect(progressSpans(100, [])).toEqual([{ kind: "rest", start: 0, width: 1 }]);
  });

  it("marks nothing while the segments are not known", () => {
    expect(progressSpans(100, null)).toEqual([]);
  });

  it("marks nothing while the length is not known", () => {
    expect(progressSpans(0, [{ startSecs: 1, endSecs: 2 }])).toEqual([]);
    expect(progressSpans(Number.NaN, [{ startSecs: 1, endSecs: 2 }])).toEqual([]);
  });

  it("covers the whole bar, without gaps", () => {
    const spans = progressSpans(171.5, [
      { startSecs: 4.5, endSecs: 92 },
      { startSecs: 96, endSecs: 171.5 },
    ]);
    let cursor = 0;
    for (const span of spans) {
      expect(span.start).toBeCloseTo(cursor, 12);
      cursor = span.start + span.width;
    }
    expect(cursor).toBeCloseTo(1, 12);
  });
});
