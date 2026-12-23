/**
 * A pretend `<video>` for the demo, which has no video file: a clock that plays, pauses, seeks
 * and ends like the element and fires its events, so that the playback reports and the progress
 * bar can be tried in a browser. It is only loaded in development builds.
 */

import { commandSamples } from "../ipc/contract.fixtures";
import type { ProgressSource } from "../playback/follow-playback";
import type { VideoElement } from "../view/video-port";
import { BROWSER_TIMERS, DEMO_MOVES, type DemoTimers } from "./demo-engine";

/** How often a playing demo video fires `timeupdate`: about as often as browsers do. */
const TIME_UPDATE_MS = 250;

/** A pretend video of `duration` seconds, played `rate` times faster than real time. */
export class DemoVideo extends EventTarget implements VideoElement, ProgressSource {
  src = "";
  private position = 0;
  /** When the clock started, in milliseconds of `now`, or `null` while it does not run. */
  private startedAt: number | null = null;
  private timer: unknown = undefined;
  private hasEnded = false;

  constructor(
    readonly duration: number,
    private readonly rate = 1,
    private readonly now: () => number = () => performance.now(),
    private readonly timers: DemoTimers = BROWSER_TIMERS,
  ) {
    super();
  }

  get currentTime(): number {
    if (this.startedAt === null) {
      return this.position;
    }
    const played = ((this.now() - this.startedAt) / 1000) * this.rate;
    return Math.min(this.position + played, this.duration);
  }

  set currentTime(secs: number) {
    this.position = Math.min(Math.max(Number.isFinite(secs) ? secs : 0, 0), this.duration);
    this.hasEnded = false;
    if (this.startedAt !== null) {
      this.startedAt = this.now();
    }
    this.fire("seeking");
    this.fire("seeked");
  }

  get paused(): boolean {
    return this.startedAt === null;
  }

  get ended(): boolean {
    return this.hasEnded;
  }

  play(): Promise<void> {
    if (this.startedAt !== null) {
      return Promise.resolve();
    }
    if (this.hasEnded) {
      this.position = 0;
      this.hasEnded = false;
    }
    this.startedAt = this.now();
    this.timer = this.timers.setInterval(() => this.tick(), TIME_UPDATE_MS);
    this.fire("play");
    this.fire("playing");
    return Promise.resolve();
  }

  pause(): void {
    if (this.startedAt === null) {
      return;
    }
    this.halt();
    this.fire("pause");
  }

  load(): void {
    this.halt();
    this.position = 0;
    this.hasEnded = false;
    this.fire("emptied");
  }

  removeAttribute(name: string): void {
    if (name === "src") {
      this.src = "";
    }
  }

  private tick(): void {
    if (this.currentTime < this.duration) {
      this.fire("timeupdate");
      return;
    }
    // At the end the element pauses, then says it ended.
    this.halt();
    this.position = this.duration;
    this.hasEnded = true;
    this.fire("timeupdate");
    this.fire("pause");
    this.fire("ended");
  }

  private halt(): void {
    this.position = this.currentTime;
    this.startedAt = null;
    this.timers.clearInterval(this.timer);
    this.timer = undefined;
  }

  private fire(type: string): void {
    this.dispatchEvent(new Event(type));
  }
}

/**
 * The video of the demo: as long as the demo's prepared video, and fast enough to reach its end
 * two seconds before the last move of the demo round, so that the whole bar can be seen.
 */
export function demoVideo(
  now: () => number = () => performance.now(),
  timers: DemoTimers = BROWSER_TIMERS,
): DemoVideo {
  const duration = commandSamples.prepare_choreography.results[0]?.durationSecs ?? DEMO_MOVES;
  return new DemoVideo(duration, duration / (DEMO_MOVES - 2), now, timers);
}
