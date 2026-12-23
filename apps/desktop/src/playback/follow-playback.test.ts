import { beforeEach, describe, expect, it } from "vitest";

import { FOLLOWED_VIDEO_EVENTS, followPlayback, type ProgressSource } from "./follow-playback";

class FakeVideo extends EventTarget implements ProgressSource {
  currentTime = 0;
  duration = Number.NaN;
  paused = true;
  ended = false;

  fire(event: string, state: Partial<Omit<ProgressSource, keyof EventTarget>> = {}): void {
    Object.assign(this, state);
    this.dispatchEvent(new Event(event));
  }
}

let video: FakeVideo;
let frames: (() => void)[];
let changes: number;

function follow(): () => void {
  return followPlayback(video, () => (changes += 1), (callback) => frames.push(callback));
}

/** Runs the frames requested so far, as the browser would before the next repaint. */
function runFrames(): void {
  const due = frames;
  frames = [];
  due.forEach((frame) => frame());
}

beforeEach(() => {
  video = new FakeVideo();
  frames = [];
  changes = 0;
});

describe("followPlayback", () => {
  it("shows the position at once, and asks for no frame while paused", () => {
    follow();
    expect(changes).toBe(1);
    expect(frames).toHaveLength(0);
  });

  it("follows every frame while the video plays", () => {
    follow();
    video.fire("playing", { paused: false });
    expect(changes).toBe(2);
    expect(frames).toHaveLength(1);
    runFrames();
    runFrames();
    expect(changes).toBe(4);
    expect(frames).toHaveLength(1);
  });

  it("asks for one frame at a time, however many events arrive while playing", () => {
    follow();
    video.fire("playing", { paused: false });
    video.fire("timeupdate");
    video.fire("timeupdate");
    expect(frames).toHaveLength(1);
  });

  it("stops asking for frames once paused, and goes on when played again", () => {
    follow();
    video.fire("playing", { paused: false });
    video.fire("pause", { paused: true });
    const before = changes;
    runFrames();
    expect(frames).toHaveLength(0);
    expect(changes).toBe(before + 1);
    video.fire("playing", { paused: false });
    expect(frames).toHaveLength(1);
  });

  it("shows a seek while paused at once", () => {
    follow();
    video.fire("seeking", { currentTime: 42 });
    video.fire("seeked");
    expect(changes).toBe(3);
    expect(frames).toHaveLength(0);
  });

  it("stops asking for frames at the end", () => {
    follow();
    video.fire("playing", { paused: false });
    video.fire("ended", { ended: true, paused: true });
    runFrames();
    expect(frames).toHaveLength(0);
  });

  it("starts following frames at once when the video already plays", () => {
    video.paused = false;
    follow();
    expect(frames).toHaveLength(1);
  });

  it("hears the events that change the position or the length", () => {
    follow();
    for (const event of FOLLOWED_VIDEO_EVENTS) {
      video.fire(event);
    }
    expect(changes).toBe(1 + FOLLOWED_VIDEO_EVENTS.length);
  });

  it("does nothing more once stopped, even for a frame already asked for", () => {
    const stop = follow();
    video.fire("playing", { paused: false });
    stop();
    const before = changes;
    video.fire("timeupdate");
    runFrames();
    expect(changes).toBe(before);
    expect(frames).toHaveLength(0);
  });
});
