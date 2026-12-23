// @vitest-environment happy-dom

import { afterEach, describe, expect, it, vi } from "vitest";

import { stringsFor } from "../i18n/strings";
import { samplePreparedChoreography } from "../ipc/fake-engine";
import { CandidatePicker, browserRepeat } from "./candidate-picker";

const strings = stringsFor("it");

afterEach(() => {
  vi.useRealTimers();
});

describe("browserRepeat", () => {
  it("ticks every interval until the tick says to stop", () => {
    vi.useFakeTimers();
    let ticks = 0;
    browserRepeat(100, () => {
      ticks += 1;
      return ticks < 3;
    });
    vi.advanceTimersByTime(99);
    expect(ticks).toBe(0);
    vi.advanceTimersByTime(1000);
    expect(ticks).toBe(3);
  });
});

describe("CandidatePicker", () => {
  function picker(): { picker: CandidatePicker; chosen: number[]; tick: () => boolean } {
    const chosen: number[] = [];
    let tick: () => boolean = () => true;
    const created = new CandidatePicker(
      strings,
      (trackId) => chosen.push(trackId),
      (_ms, next) => {
        tick = next;
      },
    );
    return { picker: created, chosen, tick: () => tick() };
  }

  it("lists the candidates in the engine's order and reports clicks", () => {
    const { picker: shown, chosen } = picker();
    shown.update(samplePreparedChoreography(), null);
    expect(shown.trackIds).toEqual([3, 0]);
    shown.root.querySelectorAll<HTMLButtonElement>("button")[1]!.click();
    expect(chosen).toEqual([0]);
  });

  it("keeps its cards while the candidates stay the same", () => {
    const { picker: shown } = picker();
    const prepared = samplePreparedChoreography();
    shown.update(prepared, null);
    const first = shown.root.querySelector("button");
    shown.update({ ...prepared, referenceDancer: 0 }, null);
    expect(shown.root.querySelector("button")).toBe(first);
  });

  it("hides itself for a single candidate, and shows nothing for none", () => {
    const { picker: shown } = picker();
    const prepared = samplePreparedChoreography();
    shown.update({ ...prepared, candidates: prepared.candidates.slice(0, 1) }, null);
    expect(shown.root.hidden).toBe(true);
    shown.update({ ...prepared, candidates: [] }, null);
    expect(shown.root.hidden).toBe(true);
    expect(shown.trackIds).toEqual([]);
  });

  it("keeps animating until it has been on the page and left it", () => {
    const { picker: shown, tick } = picker();
    shown.update(samplePreparedChoreography(), null);
    expect(tick()).toBe(true);
    document.body.append(shown.root);
    expect(tick()).toBe(true);
    shown.root.remove();
    expect(tick()).toBe(false);
  });
});
