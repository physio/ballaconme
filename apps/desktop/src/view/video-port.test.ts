import { describe, expect, it } from "vitest";

import { HtmlVideoPort, type VideoElement } from "./video-port";

class FakeVideoElement implements VideoElement {
  src = "";
  paused = true;
  readonly log: string[] = [];
  private time = 0;
  playResult: Promise<void> = Promise.resolve();

  get currentTime(): number {
    return this.time;
  }
  set currentTime(value: number) {
    this.log.push(`seek ${value}`);
    this.time = value;
  }
  play(): Promise<void> {
    this.log.push("play");
    this.paused = false;
    return this.playResult;
  }
  pause(): void {
    this.log.push("pause");
    this.paused = true;
  }
  load(): void {
    this.log.push("load");
  }
  removeAttribute(name: string): void {
    this.log.push(`remove ${name}`);
    this.src = "";
  }
}

describe("HtmlVideoPort", () => {
  it("loads a video from its URL", () => {
    const video = new FakeVideoElement();
    new HtmlVideoPort(video).load("http://asset.localhost/v.mp4");
    expect(video.src).toBe("http://asset.localhost/v.mp4");
    expect(video.log).toEqual(["load"]);
  });

  it("unloads the video", () => {
    const video = new FakeVideoElement();
    const port = new HtmlVideoPort(video);
    port.load("x");
    port.unload();
    expect(video.src).toBe("");
    expect(video.log).toEqual(["load", "pause", "remove src", "load"]);
  });

  it("rewinds to the start, paused, without seeking when already there", () => {
    const video = new FakeVideoElement();
    const port = new HtmlVideoPort(video);
    port.rewind();
    expect(video.log).toEqual(["pause"]);
    video.currentTime = 42;
    video.log.length = 0;
    port.rewind();
    expect(video.log).toEqual(["pause", "seek 0"]);
  });

  it("plays from the start, seeking only when needed", async () => {
    const video = new FakeVideoElement();
    const port = new HtmlVideoPort(video);
    await port.playFromStart();
    expect(video.log).toEqual(["play"]);
    video.currentTime = 9;
    video.log.length = 0;
    await port.playFromStart();
    expect(video.log).toEqual(["seek 0", "play"]);
    expect(port.paused).toBe(false);
  });

  it("passes on a refused play", async () => {
    const video = new FakeVideoElement();
    video.playResult = Promise.reject(new DOMException("no", "NotAllowedError"));
    await expect(new HtmlVideoPort(video).resume()).rejects.toThrow("no");
  });

  it("pauses and resumes", async () => {
    const video = new FakeVideoElement();
    const port = new HtmlVideoPort(video);
    await port.resume();
    port.pause();
    expect(port.paused).toBe(true);
    expect(video.log).toEqual(["play", "pause"]);
  });
});
