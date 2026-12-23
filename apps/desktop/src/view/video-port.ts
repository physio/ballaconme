/**
 * The `<video>` element behind the flow's `VideoPort`.
 */

import type { VideoPort } from "../flow/app-flow";

/** What the port needs from the `<video>` element. */
export type VideoElement = Pick<
  HTMLVideoElement,
  "src" | "currentTime" | "paused" | "play" | "pause" | "load" | "removeAttribute"
>;

/** Plays the reference video in a `<video>` element. */
export class HtmlVideoPort implements VideoPort {
  constructor(private readonly video: VideoElement) {}

  get paused(): boolean {
    return this.video.paused;
  }

  load(src: string): void {
    this.video.src = src;
    this.video.load();
  }

  unload(): void {
    this.video.pause();
    this.video.removeAttribute("src");
    this.video.load();
  }

  rewind(): void {
    this.video.pause();
    if (this.video.currentTime !== 0) {
      this.video.currentTime = 0;
    }
  }

  playFromStart(): Promise<void> {
    // Seeking to where the video already is would still report a seek to the engine.
    if (this.video.currentTime !== 0) {
      this.video.currentTime = 0;
    }
    return this.video.play();
  }

  resume(): Promise<void> {
    return this.video.play();
  }

  pause(): void {
    this.video.pause();
  }
}
