import { describe, expect, it } from "vitest";

import type { Candidate, DanceSegment, StartRoundRequest } from "../ipc/contract";
import { restingPlayers, type RestingCheckPrepared } from "./resting-players";

/** A candidate `trackId` dancing from and to the given seconds. */
function candidate(trackId: number, spans: readonly [number, number][]): Candidate {
  const danceSegments: DanceSegment[] = spans.map(([startSecs, endSecs]) => ({ startSecs, endSecs }));
  return {
    trackId,
    screenTimeSecs: 60,
    proposed: trackId === 1,
    hidden: false,
    poses: [],
    parts: [],
    automaticJoin: false,
    stagePosition: null,
    danceSegments,
  };
}

/**
 * A 100 s video: the reference dancer 1 dances from 10 to 40 s, dancer 2 from 50 to 90 s, the
 * poster 3 never.
 */
const duo: RestingCheckPrepared = {
  durationSecs: 100,
  referenceDancer: 1,
  candidates: [candidate(1, [[10, 40]]), candidate(2, [[50, 90]]), candidate(3, [])],
};

function request(dancers: number[] | undefined, trim?: StartRoundRequest["trim"]): StartRoundRequest {
  const players = dancers?.length ?? 2;
  return { players, ...(dancers ? { dancers } : {}), ...(trim ? { trim } : {}) };
}

describe("restingPlayers", () => {
  it("rests a player whose dancer does not dance inside the trim", () => {
    expect(restingPlayers(duo, request([1, 2], { startSecs: 50, endSecs: 80 }))).toEqual([0]);
    expect(restingPlayers(duo, request([1, 2], { startSecs: 5, endSecs: 45 }))).toEqual([1]);
  });

  it("rests nobody when every player's dancer dances inside the trim", () => {
    expect(restingPlayers(duo, request([1, 2]))).toEqual([]);
    expect(restingPlayers(duo, request([1, 2], { startSecs: 30, endSecs: 60 }))).toEqual([]);
    expect(restingPlayers(duo, request(undefined, { startSecs: 20 }))).toEqual([]);
  });

  it("rests the players of the reference dancer like any other, and the others too", () => {
    expect(restingPlayers(duo, request([1, 2, 1], { startSecs: 60 }))).toEqual([0, 2]);
    expect(restingPlayers(duo, request([2, 1, 2], { endSecs: 45 }))).toEqual([0, 2]);
  });

  it("rests a player whose dancer never dances, with or without a trim", () => {
    expect(restingPlayers(duo, request([1, 3]))).toEqual([1]);
    expect(restingPlayers(duo, request([3, 2], { startSecs: 55, endSecs: 70 }))).toEqual([0]);
  });

  it("rests nobody when no player's dancer dances inside the trim: everyone dances the whole trim", () => {
    expect(restingPlayers(duo, request([1, 2], { startSecs: 92, endSecs: 99 }))).toEqual([]);
    expect(restingPlayers(duo, request([3, 3], { startSecs: 10, endSecs: 20 }))).toEqual([]);
  });

  it("rests nobody when nobody dances and there is no trim: the round cannot start anyway", () => {
    expect(restingPlayers(duo, request([3, 3]))).toEqual([]);
  });

  it("rests a player whose dancer's segment only touches the trim from outside", () => {
    // Dancer 1 stops at 40 s, where the trim starts; dancer 2 starts at 50 s, where it ends.
    expect(restingPlayers(duo, request([1, 2], { startSecs: 40, endSecs: 70 }))).toEqual([0]);
    expect(restingPlayers(duo, request([1, 2], { startSecs: 20, endSecs: 50 }))).toEqual([1]);
  });

  it("lets a player whose dancer's segment lies partly inside the trim dance", () => {
    expect(restingPlayers(duo, request([1, 2], { startSecs: 39.5, endSecs: 70 }))).toEqual([]);
    expect(restingPlayers(duo, request([1, 2], { startSecs: 20, endSecs: 50.5 }))).toEqual([]);
  });

  describe("with a dancer who enters late or leaves early", () => {
    // The engine's cases (`PlayerParts::trimmed`): a 60 s video trimmed from 5 to 55 s, dancer 1
    // on stage all along, dancer 2 entering 20 s after the trim's start, dancer 3 leaving at 40 s.
    const late: RestingCheckPrepared = {
      durationSecs: 60,
      referenceDancer: 1,
      candidates: [candidate(1, [[0, 60]]), candidate(2, [[25, 60]]), candidate(3, [[0, 40]])],
    };
    const trim = { startSecs: 5, endSecs: 55 };

    it("does not rest a player for the whole round when their dancer enters late", () => {
      expect(restingPlayers(late, request([1, 2], trim))).toEqual([]);
    });

    it("does not rest a player for the whole round when their dancer leaves early", () => {
      expect(restingPlayers(late, request([1, 3], trim))).toEqual([]);
    });

    it("rests nobody when every player follows the late dancer", () => {
      expect(restingPlayers(late, request([2, 2, 2], trim))).toEqual([]);
    });

    it("rests neither of two players on the same late dancer", () => {
      expect(restingPlayers(late, request([2, 1, 2], trim))).toEqual([]);
    });

    it("rests a player whose dancer enters exactly where the trim ends", () => {
      expect(restingPlayers(late, request([1, 2], { startSecs: 5, endSecs: 25 }))).toEqual([1]);
    });

    it("lets a player whose dancer enters exactly at the trim's start dance", () => {
      expect(restingPlayers(late, request([1, 2], { startSecs: 25, endSecs: 55 }))).toEqual([]);
    });
  });

  it("follows the reference dancer for every player without a line-up", () => {
    expect(restingPlayers(duo, { players: 3, trim: { startSecs: 50 } })).toEqual([]);
    expect(restingPlayers(duo, {})).toEqual([]);
  });

  it("foresees nothing for a round the engine would refuse", () => {
    for (const trim of [
      { startSecs: 60, endSecs: 50 },
      { startSecs: 100 },
      { endSecs: 101 },
      { startSecs: -1, endSecs: 50 },
      { startSecs: Number.NaN },
    ]) {
      expect(restingPlayers(duo, request([1, 2], trim)), JSON.stringify(trim)).toEqual([]);
    }
    expect(restingPlayers(duo, request([1, 7], { startSecs: 50 })), "no candidate 7").toEqual([]);
  });
});
