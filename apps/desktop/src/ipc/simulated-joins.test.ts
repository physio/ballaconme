import { describe, expect, it } from "vitest";

import type { Candidate } from "./contract";
import { SimulatedJoins } from "./simulated-joins";

/** A candidate `trackId` on screen for `screenTimeSecs`, brief when `hidden`. */
function candidate(trackId: number, screenTimeSecs: number, hidden = false): Candidate {
  return {
    trackId,
    screenTimeSecs,
    proposed: false,
    hidden,
    poses: [],
    parts: [],
    automaticJoin: false,
    stagePosition: null,
    danceSegments: [],
  };
}

/** Candidates 3 (60 s), 0 (40 s), 5 (4 s, brief) and 7 (2 s, brief), ranked. */
function candidates(): Candidate[] {
  return [
    { ...candidate(3, 60), proposed: true },
    candidate(0, 40),
    candidate(5, 4, true),
    candidate(7, 2, true),
  ];
}

describe("SimulatedJoins", () => {
  it("joins two candidates into the smallest id, in the place of its best part, adding up their screen times", () => {
    const joins = new SimulatedJoins();
    const joined = joins.join(candidates(), [5, 0], 3)!;
    expect(joined.candidates.map((c) => [c.trackId, c.screenTimeSecs, c.parts])).toEqual([
      [3, 60, []],
      [0, 44, [0, 5]],
      [7, 2, []],
    ]);
    expect(joined.candidates.find((c) => c.trackId === 0)!.hidden).toBe(false);
    expect(joined.referenceDancer).toBe(3);
  });

  it("proposes the first candidate, and a joined reference dancer becomes the joined one", () => {
    const joins = new SimulatedJoins();
    const joined = joins.join(candidates(), [7, 0, 5], 7)!;
    expect(joined.candidates.map((c) => [c.trackId, c.proposed])).toEqual([
      [3, true],
      [0, false],
    ]);
    const all = joins.join(joined.candidates, [0, 3], 0)!;
    expect(all.candidates.map((c) => [c.trackId, c.proposed])).toEqual([[0, true]]);
    expect(joined.candidates[1]!.parts).toEqual([0, 5, 7]);
    expect(joined.candidates[1]!.screenTimeSecs).toBe(46);
    expect(joined.referenceDancer).toBe(0);
  });

  it("keeps a candidate brief only when every part was, and counts the same id once", () => {
    const joins = new SimulatedJoins();
    const joined = joins.join(candidates(), [5, 7, 7], 3)!;
    expect(joined.candidates.at(-1)).toMatchObject({ trackId: 5, hidden: true, parts: [5, 7] });
  });

  it("joins a joined candidate with another into all their parts", () => {
    const joins = new SimulatedJoins();
    const first = joins.join(candidates(), [5, 7], 3)!;
    const second = joins.join(first.candidates, [5, 3], 3)!;
    expect(second.candidates[0]).toMatchObject({ trackId: 3, parts: [3, 5, 7], screenTimeSecs: 66 });
    const separated = joins.separate(second.candidates, 3, second.referenceDancer)!;
    expect(separated.candidates.map((c) => c.trackId)).toEqual([3, 0, 5, 7]);
  });

  it("makes the teacher's join of a candidate re-linking joined", () => {
    const joins = new SimulatedJoins();
    const relinked = [{ ...candidate(3, 60), proposed: true, parts: [3, 9], automaticJoin: true }, candidate(0, 40)];
    const joined = joins.join(relinked, [3, 0], 3)!;
    expect(joined.candidates[0]).toMatchObject({ trackId: 0, automaticJoin: false });
  });

  it("refuses fewer than two candidates and unknown ones", () => {
    const joins = new SimulatedJoins();
    expect(joins.join(candidates(), [3], 3)).toBeUndefined();
    expect(joins.join(candidates(), [3, 3], 3)).toBeUndefined();
    expect(joins.join(candidates(), [], 3)).toBeUndefined();
    expect(joins.join(candidates(), [3, 42], 3)).toBeUndefined();
    expect(joins.join([], [1, 2], 1)).toBeUndefined();
  });

  it("separates a joined candidate back into the candidates it was", () => {
    const joins = new SimulatedJoins();
    const joined = joins.join(candidates(), [0, 5], 0)!;
    const separated = joins.separate(joined.candidates, 0, joined.referenceDancer)!;
    expect(separated.candidates).toEqual(candidates());
    expect(separated.referenceDancer).toBe(0);
  });

  it("separates nothing that was not joined, nor twice, nor after forgetting", () => {
    const joins = new SimulatedJoins();
    expect(joins.separate(candidates(), 3, 3)).toBeUndefined();
    const joined = joins.join(candidates(), [0, 5], 3)!;
    const separated = joins.separate(joined.candidates, 0, 3)!;
    expect(joins.separate(separated.candidates, 0, 3)).toBeUndefined();
    const again = joins.join(candidates(), [0, 5], 3)!;
    joins.clear();
    expect(joins.separate(again.candidates, 0, 3)).toBeUndefined();
  });
});
