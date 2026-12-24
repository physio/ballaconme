// @vitest-environment happy-dom

import { afterEach, describe, expect, it, vi } from "vitest";

import { stringsFor } from "../i18n/strings";
import { samplePreparedChoreography } from "../ipc/fake-engine";
import type { Candidate, PreparedChoreography } from "../ipc/contract";
import { CandidatePicker, browserRepeat, pickerOrder } from "./candidate-picker";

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

/** A candidate `trackId`, brief when `hidden`. */
function candidate(trackId: number, hidden: boolean, proposed = false): Candidate {
  return { trackId, screenTimeSecs: hidden ? 4 : 120, proposed, hidden, poses: [] };
}

/** The sample preparation with `candidates`, the first being the reference dancer. */
function preparedWith(candidates: Candidate[], referenceDancer = candidates[0]!.trackId): PreparedChoreography {
  return { ...samplePreparedChoreography(), candidates, referenceDancer };
}

describe("pickerOrder", () => {
  it("puts the offered candidates first and the brief ones after, each in the engine's order", () => {
    const order = pickerOrder([
      candidate(4, false, true),
      candidate(7, true),
      candidate(2, false),
      candidate(9, true),
    ]);
    expect(order.map((shown) => shown.trackId)).toEqual([4, 2, 7, 9]);
  });

  it("keeps the engine's order when nobody is brief, and gives nothing for no candidates", () => {
    expect(pickerOrder([candidate(1, false, true), candidate(0, false)]).map((c) => c.trackId)).toEqual([
      1, 0,
    ]);
    expect(pickerOrder([])).toEqual([]);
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

  it("hides the brief candidates until the teacher asks to show everyone", () => {
    const { picker: shown, chosen } = picker();
    shown.update(samplePreparedChoreography(), null);
    const toggle = shown.root.querySelector<HTMLButtonElement>(".candidate-toggle")!;
    expect(shown.trackIds).toEqual([3, 0]);
    expect(toggle.hidden).toBe(false);
    expect(toggle.textContent).toBe(strings.showEveryoneCandidates(1));
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    expect(toggle.title).toBe(strings.briefCandidatesHint);

    toggle.click();
    expect(shown.trackIds).toEqual([3, 0, 5]);
    expect(toggle.textContent).toBe(strings.showFewerCandidates);
    expect(toggle.getAttribute("aria-expanded")).toBe("true");
    const revealed = shown.root.querySelector<HTMLButtonElement>('button[data-track-id="5"]')!;
    expect(revealed.textContent).toContain(strings.candidate(3));
    revealed.click();
    expect(chosen).toEqual([5]);

    toggle.click();
    expect(shown.trackIds).toEqual([3, 0]);
  });

  it("numbers the offered candidates first, whether everyone is shown or not", () => {
    const { picker: shown } = picker();
    shown.update(preparedWith([candidate(1, false, true), candidate(2, true), candidate(3, false)]), null);
    const name = (trackId: number) =>
      shown.root.querySelector(`button[data-track-id="${trackId}"] .candidate-name`)!.textContent;
    expect(shown.trackIds).toEqual([1, 3]);
    expect(name(1)).toBe(strings.candidate(1));
    expect(name(3)).toBe(strings.candidate(2));
    expect(name(2)).toBe(strings.candidate(3));
  });

  it("always shows the reference dancer, even a brief one, and offers no toggle without others", () => {
    const { picker: shown } = picker();
    const candidates = [candidate(1, false, true), candidate(2, true)];
    shown.update(preparedWith(candidates, 2), null);
    expect(shown.trackIds).toEqual([1, 2]);
    expect(shown.root.querySelector<HTMLButtonElement>(".candidate-toggle")!.hidden).toBe(true);
  });

  it("offers no toggle when nobody is brief", () => {
    const { picker: shown } = picker();
    shown.update(preparedWith([candidate(1, false, true), candidate(2, false)]), null);
    expect(shown.trackIds).toEqual([1, 2]);
    expect(shown.root.querySelector<HTMLButtonElement>(".candidate-toggle")!.hidden).toBe(true);
  });

  it("shows the picker with the toggle when everyone else is brief", () => {
    const { picker: shown } = picker();
    shown.update(preparedWith([candidate(1, false, true), candidate(2, true), candidate(3, true)]), null);
    expect(shown.root.hidden).toBe(false);
    expect(shown.trackIds).toEqual([1]);
    expect(shown.root.querySelector(".candidate-toggle")!.textContent).toBe(
      strings.showEveryoneCandidates(2),
    );
  });

  it("hides everyone brief again for another video", () => {
    const { picker: shown } = picker();
    shown.update(samplePreparedChoreography(), null);
    shown.root.querySelector<HTMLButtonElement>(".candidate-toggle")!.click();
    expect(shown.trackIds).toEqual([3, 0, 5]);
    shown.update(samplePreparedChoreography(), null);
    expect(shown.trackIds).toEqual([3, 0]);
  });

  it("keeps everyone shown while the teacher picks among them", () => {
    const { picker: shown } = picker();
    const prepared = samplePreparedChoreography();
    shown.update(prepared, null);
    shown.root.querySelector<HTMLButtonElement>(".candidate-toggle")!.click();
    shown.update(prepared, 5);
    shown.update({ ...prepared, referenceDancer: 5 }, null);
    expect(shown.trackIds).toEqual([3, 0, 5]);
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
