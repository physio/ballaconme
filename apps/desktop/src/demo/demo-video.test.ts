import { beforeEach, describe, expect, it } from "vitest";

import { commandSamples } from "../ipc/contract.fixtures";
import type { PlaybackReport } from "../ipc/contract";
import { attachPlaybackReporter } from "../playback/playback-reporter";
import { HtmlVideoPort } from "../view/video-port";
import { DEMO_MOVES, type DemoTimers } from "./demo-engine";
import { DemoVideo, demoVideo } from "./demo-video";

/** Timers that run only when the test says so. */
class ManualTimers implements DemoTimers {
  private readonly callbacks = new Map<number, () => void>();
  private next = 1;

  setInterval(callback: () => void): unknown {
    const handle = this.next++;
    this.callbacks.set(handle, callback);
    return handle;
  }

  clearInterval(handle: unknown): void {
    this.callbacks.delete(handle as number);
  }

  get running(): number {
    return this.callbacks.size;
  }

  run(): void {
    for (const callback of [...this.callbacks.values()]) {
      callback();
    }
  }
}

let nowMs: number;
let timers: ManualTimers;
let video: DemoVideo;
let events: string[];

function create(duration = 60, rate = 1): DemoVideo {
  const created = new DemoVideo(duration, rate, () => nowMs, timers);
  for (const type of ["play", "playing", "pause", "seeking", "seeked", "timeupdate", "ended", "emptied"]) {
    created.addEventListener(type, () => events.push(type));
  }
  return created;
}

beforeEach(() => {
  nowMs = 1000;
  timers = new ManualTimers();
  events = [];
  video = create();
});

describe("DemoVideo", () => {
  it("waits paused at the start", () => {
    expect(video.paused).toBe(true);
    expect(video.ended).toBe(false);
    expect(video.currentTime).toBe(0);
    expect(video.duration).toBe(60);
  });

  it("plays in real time and fires the events of a video that starts", async () => {
    await video.play();
    expect(video.paused).toBe(false);
    expect(events).toEqual(["play", "playing"]);
    nowMs += 2500;
    expect(video.currentTime).toBe(2.5);
    timers.run();
    expect(events.at(-1)).toBe("timeupdate");
  });

  it("plays faster with a higher rate", async () => {
    video = create(60, 4);
    await video.play();
    nowMs += 1000;
    expect(video.currentTime).toBe(4);
  });

  it("stops the clock on pause and goes on from there", async () => {
    await video.play();
    nowMs += 3000;
    video.pause();
    expect(events.at(-1)).toBe("pause");
    expect(timers.running).toBe(0);
    nowMs += 5000;
    expect(video.currentTime).toBe(3);
    await video.play();
    nowMs += 1000;
    expect(video.currentTime).toBe(4);
  });

  it("does nothing when paused twice or played twice", async () => {
    video.pause();
    await video.play();
    await video.play();
    expect(events).toEqual(["play", "playing"]);
    expect(timers.running).toBe(1);
  });

  it("seeks, while paused or playing, within the video", async () => {
    video.currentTime = 30;
    expect(events).toEqual(["seeking", "seeked"]);
    expect(video.currentTime).toBe(30);
    await video.play();
    nowMs += 1000;
    video.currentTime = 10;
    nowMs += 1000;
    expect(video.currentTime).toBe(11);
    video.currentTime = 500;
    expect(video.currentTime).toBe(60);
    video.currentTime = Number.NaN;
    expect(video.currentTime).toBe(0);
  });

  it("pauses at the end and says it ended, like the element", async () => {
    await video.play();
    nowMs += 61_000;
    expect(video.currentTime).toBe(60);
    timers.run();
    expect(events.slice(-3)).toEqual(["timeupdate", "pause", "ended"]);
    expect(video.paused).toBe(true);
    expect(video.ended).toBe(true);
    expect(timers.running).toBe(0);
  });

  it("plays again from the start once it has ended", async () => {
    await video.play();
    nowMs += 61_000;
    timers.run();
    await video.play();
    expect(video.ended).toBe(false);
    expect(video.currentTime).toBe(0);
  });

  it("goes back to the start, paused, when loaded", async () => {
    await video.play();
    nowMs += 5000;
    video.load();
    expect(video.paused).toBe(true);
    expect(video.currentTime).toBe(0);
    expect(events.at(-1)).toBe("emptied");
    expect(timers.running).toBe(0);
  });

  it("forgets its source when told to", () => {
    video.src = "demo";
    video.removeAttribute("other");
    expect(video.src).toBe("demo");
    video.removeAttribute("src");
    expect(video.src).toBe("");
  });

  it("drives the video port and the playback reports like the element", async () => {
    const reports: PlaybackReport[] = [];
    attachPlaybackReporter(video, (report) => reports.push(report), () => true);
    const port = new HtmlVideoPort(video);
    await port.playFromStart();
    nowMs += 2000;
    port.pause();
    nowMs += 61_000;
    await port.resume();
    nowMs += 61_000;
    timers.run();
    expect(reports.map((report) => report.type)).toEqual(["playing", "paused", "playing", "ended"]);
    expect(reports.at(-1)).toEqual({ type: "ended", positionSecs: 60 });
  });
});

describe("demoVideo", () => {
  it("is as long as the demo's video and ends two seconds before the demo's last move", async () => {
    const duration = commandSamples.prepare_choreography.results[0]!.durationSecs;
    const created = demoVideo(() => nowMs, timers);
    expect(created.duration).toBe(duration);
    await created.play();
    nowMs += (DEMO_MOVES - 2) * 1000 - 100;
    expect(created.currentTime).toBeLessThan(duration);
    nowMs += 100;
    expect(created.currentTime).toBeCloseTo(duration, 9);
  });
});
