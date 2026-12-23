// @vitest-environment happy-dom

import { describe, expect, it } from "vitest";

import { stringsFor } from "../i18n/strings";
import type { PlaybackProgress } from "../playback/playback-progress";
import { ProgressBar } from "./progress-bar";

const it_ = stringsFor("it");

function progress(elapsedSecs: number, durationSecs = 200): PlaybackProgress {
  return {
    fraction: durationSecs > 0 ? elapsedSecs / durationSecs : 0,
    elapsedSecs,
    remainingSecs: durationSecs - elapsedSecs,
    durationSecs,
  };
}

function part(bar: ProgressBar, selector: string): HTMLElement {
  const element = bar.root.querySelector<HTMLElement>(selector);
  if (!element) {
    throw new Error(`nothing matches ${selector}`);
  }
  return element;
}

describe("ProgressBar", () => {
  it("starts empty, as a labelled progress bar", () => {
    const bar = new ProgressBar(it_);
    expect(bar.root.getAttribute("role")).toBe("progressbar");
    expect(bar.root.getAttribute("aria-label")).toBe(it_.playbackProgress);
    expect(bar.root.getAttribute("aria-valuenow")).toBe("0");
    expect(part(bar, ".progress-elapsed").textContent).toBe("0:00");
    expect(part(bar, ".progress-remaining").textContent).toBe("−0:00");
    expect(part(bar, ".progress-fill").style.transform).toBe("scaleX(0)");
  });

  it("shows the time gone, the time to go and how far the video is", () => {
    const bar = new ProgressBar(it_);
    bar.show(progress(50));
    expect(part(bar, ".progress-elapsed").textContent).toBe("0:50");
    expect(part(bar, ".progress-remaining").textContent).toBe("−2:30");
    expect(part(bar, ".progress-fill").style.transform).toBe("scaleX(0.25)");
    expect(part(bar, ".progress-head-rail").style.transform).toBe("translateX(25%)");
    expect(bar.root.getAttribute("aria-valuenow")).toBe("25");
    expect(bar.root.getAttribute("aria-valuetext")).toBe(it_.playbackPosition("0:50", "3:20"));
  });

  it("goes back after a seek backwards", () => {
    const bar = new ProgressBar(it_);
    bar.show(progress(150));
    bar.show(progress(20));
    expect(part(bar, ".progress-fill").style.transform).toBe("scaleX(0.1)");
    expect(part(bar, ".progress-elapsed").textContent).toBe("0:20");
  });

  it("is full at the end", () => {
    const bar = new ProgressBar(it_);
    bar.show(progress(199.9999));
    bar.show(progress(200));
    expect(part(bar, ".progress-fill").style.transform).toBe("scaleX(1)");
    expect(part(bar, ".progress-remaining").textContent).toBe("−0:00");
    expect(bar.root.getAttribute("aria-valuenow")).toBe("100");
  });

  it("keeps the bar within its track", () => {
    const bar = new ProgressBar(it_);
    bar.show({ fraction: 1.5, elapsedSecs: 300, remainingSecs: -100, durationSecs: 200 });
    expect(part(bar, ".progress-fill").style.transform).toBe("scaleX(1)");
    bar.show({ fraction: -0.5, elapsedSecs: 0, remainingSecs: 200, durationSecs: 200 });
    expect(part(bar, ".progress-fill").style.transform).toBe("scaleX(0)");
  });

  it("skips moves far smaller than a pixel, but not the text", () => {
    const bar = new ProgressBar(it_);
    bar.show(progress(100));
    bar.show(progress(100.01));
    expect(part(bar, ".progress-fill").style.transform).toBe("scaleX(0.5)");
    bar.show(progress(101));
    expect(part(bar, ".progress-fill").style.transform).toBe("scaleX(0.505)");
    expect(part(bar, ".progress-elapsed").textContent).toBe("1:41");
  });

  it("marks the dance segments and the rest", () => {
    const bar = new ProgressBar(it_);
    bar.setSpans([
      { kind: "rest", start: 0, width: 0.25 },
      { kind: "dance", start: 0.25, width: 0.5 },
      { kind: "rest", start: 0.75, width: 0.25 },
    ]);
    const spans = [...bar.root.querySelectorAll<HTMLElement>(".progress-span")];
    expect(spans.map((span) => span.className)).toEqual([
      "progress-span rest",
      "progress-span dance",
      "progress-span rest",
    ]);
    expect(spans.map((span) => [span.style.left, span.style.width])).toEqual([
      ["0%", "25%"],
      ["25%", "50%"],
      ["75%", "25%"],
    ]);
  });

  it("replaces the marks it showed, and shows none for no spans", () => {
    const bar = new ProgressBar(it_);
    bar.setSpans([{ kind: "dance", start: 0, width: 1 }]);
    bar.setSpans([]);
    expect(bar.root.querySelectorAll(".progress-span")).toHaveLength(0);
  });
});
