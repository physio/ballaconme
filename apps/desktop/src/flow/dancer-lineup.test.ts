import { describe, expect, it } from "vitest";

import type { Candidate } from "../ipc/contract";
import {
  fitLineup,
  followCandidates,
  keptLineup,
  offersSeveralDancers,
  proposeLineup,
  sameLineup,
} from "./dancer-lineup";

/** A candidate `trackId` standing at `stagePosition`, brief when `hidden`, joining `parts`. */
function candidate(
  trackId: number,
  stagePosition: number | null,
  hidden = false,
  parts: number[] = [],
): Candidate {
  return {
    trackId,
    screenTimeSecs: 60,
    proposed: false,
    hidden,
    poses: [],
    parts,
    automaticJoin: false,
    stagePosition,
    danceSegments: [],
  };
}

/** Three dancers, ranked 7 (middle), 2 (left), 9 (right), and a brief poster, 4, on the far left. */
const trio: Candidate[] = [
  candidate(7, 0.9),
  candidate(2, 0.3),
  candidate(9, 1.5),
  candidate(4, 0.1, true),
];

describe("proposeLineup", () => {
  it("lets the player on the left follow the dancer on the left when copying like a mirror", () => {
    expect(proposeLineup(trio, 7, 3, "mirrored")).toEqual([2, 7, 9]);
  });

  it("reverses the dancers when copying them as they are", () => {
    expect(proposeLineup(trio, 7, 3, "asIs")).toEqual([9, 7, 2]);
  });

  it("takes the reference dancer and the next offered candidates in ranking order", () => {
    // The reference dancer is 9: with two players, 7 joins them, not 2.
    expect(proposeLineup(trio, 9, 2, "mirrored")).toEqual([7, 9]);
    // The brief poster is never proposed, even with four players.
    expect(proposeLineup(trio, 7, 4, "mirrored")).not.toContain(4);
  });

  it("lets neighbours share a dancer when there are fewer dancers than players", () => {
    expect(proposeLineup(trio, 7, 4, "mirrored")).toEqual([2, 2, 7, 9]);
    expect(proposeLineup(trio.slice(0, 2), 7, 3, "mirrored")).toEqual([2, 2, 7]);
    expect(proposeLineup(trio.slice(0, 2), 7, 4, "asIs")).toEqual([7, 7, 2, 2]);
  });

  it("proposes the reference dancer alone to a single player", () => {
    expect(proposeLineup(trio, 2, 1, "mirrored")).toEqual([2]);
  });

  it("proposes a brief reference dancer, who is never hidden from the teacher's choice", () => {
    expect(proposeLineup(trio, 4, 2, "mirrored")).toEqual([4, 7]);
  });

  it("puts the dancers without a stage position last, both ways", () => {
    const unplaced = [candidate(7, null), candidate(2, 0.3), candidate(9, 1.5)];
    expect(proposeLineup(unplaced, 7, 3, "mirrored")).toEqual([2, 9, 7]);
    expect(proposeLineup(unplaced, 7, 3, "asIs")).toEqual([9, 2, 7]);
  });

  it("keeps the ranking order between dancers standing at the same place", () => {
    const together = [candidate(7, 0.5), candidate(2, 0.5)];
    expect(proposeLineup(together, 7, 2, "mirrored")).toEqual([7, 2]);
  });

  it("gives everyone the reference dancer when there are no candidates", () => {
    expect(proposeLineup([], 3, 2, "mirrored")).toEqual([3, 3]);
  });

  it("proposes to one player when the number of players is not one", () => {
    expect(proposeLineup(trio, 7, 0, "mirrored")).toEqual([7]);
    expect(proposeLineup(trio, 7, 9, "mirrored")).toEqual([7]);
    expect(proposeLineup(trio, 7, Number.NaN, "mirrored")).toEqual([7]);
  });
});

describe("fitLineup", () => {
  it("keeps each player's dancer and gives a new player the proposal's", () => {
    expect(fitLineup([9, 2], [2, 7, 9])).toEqual([9, 2, 9]);
  });

  it("keeps the dancers of players who no longer dance, for when they dance again", () => {
    expect(fitLineup([9, 2, 2, 7], [2, 9])).toEqual([9, 2, 2, 7]);
  });

  it("takes the proposal for an empty line-up", () => {
    expect(fitLineup([], [2, 7])).toEqual([2, 7]);
  });
});

describe("followCandidates", () => {
  it("keeps the dancers who are still candidates", () => {
    expect(followCandidates([2, 9], trio, 7)).toEqual([2, 9]);
  });

  it("lets a player whose dancer was joined follow the joined candidate", () => {
    const joined = [candidate(2, 0.6, false, [2, 9]), candidate(7, 0.9)];
    expect(followCandidates([9, 7, 2], joined, 7)).toEqual([2, 7, 2]);
  });

  it("lets a player whose dancer is gone follow the reference dancer", () => {
    expect(followCandidates([5, 2], trio, 7)).toEqual([7, 2]);
  });

  it("follows nobody in an empty line-up", () => {
    expect(followCandidates([], trio, 7)).toEqual([]);
  });
});

describe("keptLineup", () => {
  it("starts with the line-up the engine kept", () => {
    expect(keptLineup([9, 2], trio)).toEqual([9, 2]);
  });

  it("starts without a line-up when the engine kept none or an empty one", () => {
    expect(keptLineup(null, trio)).toBeNull();
    expect(keptLineup([], trio)).toBeNull();
  });

  it("starts without a line-up when one of its dancers is no candidate", () => {
    expect(keptLineup([9, 5], trio)).toBeNull();
  });
});

describe("sameLineup", () => {
  it("tells line-ups that give every player the same dancer", () => {
    expect(sameLineup([2, 7], [2, 7])).toBe(true);
    expect(sameLineup([], [])).toBe(true);
  });

  it("tells line-ups apart by dancer, order and length", () => {
    expect(sameLineup([2, 7], [7, 2])).toBe(false);
    expect(sameLineup([2, 7], [2, 7, 7])).toBe(false);
  });
});

describe("offersSeveralDancers", () => {
  it("offers a choice from two candidates up, brief ones included", () => {
    expect(offersSeveralDancers(trio)).toBe(true);
    expect(offersSeveralDancers([candidate(1, 0.5), candidate(2, 0.5, true)])).toBe(true);
  });

  it("offers no choice with one candidate or none", () => {
    expect(offersSeveralDancers([candidate(1, 0.5)])).toBe(false);
    expect(offersSeveralDancers([])).toBe(false);
  });
});
