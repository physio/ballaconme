import { describe, expect, it } from "vitest";

import { initialRoundState, type PlayerView } from "./round-state";
import { isAbsent, rankPlayers, winners } from "./ranking";

function withScores(scores: readonly number[]): PlayerView[] {
  const fresh = initialRoundState(scores.length).players;
  return fresh.map((player, index) => ({
    ...player,
    scorecard: { ...player.scorecard, score: scores[index] ?? 0 },
  }));
}

/** Players with `scores`, of whom those at `absent` indices were never seen. */
function withAbsent(scores: readonly number[], absent: readonly number[]): PlayerView[] {
  return withScores(scores).map((player, index) => ({
    ...player,
    scorecard: absent.includes(index)
      ? { ...player.scorecard, judgedMoves: 0, unseenMoves: 24 }
      : { ...player.scorecard, judgedMoves: 20, unseenMoves: 4 },
  }));
}

function summary(scores: readonly number[]): [number | null, number][] {
  return rankPlayers(withScores(scores)).map((ranked) => [ranked.place, ranked.index + 1]);
}

describe("isAbsent", () => {
  it("is a player with unseen moves only", () => {
    expect(isAbsent({ judgedMoves: 0, unseenMoves: 3 })).toBe(true);
  });

  it("is not a player seen for one move or more", () => {
    expect(isAbsent({ judgedMoves: 1, unseenMoves: 23 })).toBe(false);
    expect(isAbsent({ judgedMoves: 24, unseenMoves: 0 })).toBe(false);
  });

  it("is not a player without any move at all", () => {
    expect(isAbsent({ judgedMoves: 0, unseenMoves: 0 })).toBe(false);
  });
});

describe("rankPlayers", () => {
  it("orders the players by score, best first", () => {
    expect(summary([300, 900, 100, 600])).toEqual([
      [1, 2],
      [2, 4],
      [3, 1],
      [4, 3],
    ]);
  });

  it("gives equal scores the same place, player 1 first, and skips the places they share", () => {
    expect(summary([500, 700, 700, 100])).toEqual([
      [1, 2],
      [1, 3],
      [3, 1],
      [4, 4],
    ]);
  });

  it("puts everyone first when nobody scored", () => {
    expect(summary([0, 0, 0])).toEqual([
      [1, 1],
      [1, 2],
      [1, 3],
    ]);
  });

  it("ranks a single player first and nobody when there is nobody", () => {
    expect(summary([40])).toEqual([[1, 1]]);
    expect(rankPlayers([])).toEqual([]);
  });

  it("leaves absent players out of the ranking, after it and without a place", () => {
    const ranked = rankPlayers(withAbsent([0, 300, 0, 100], [0, 2]));
    expect(ranked.map((entry) => [entry.place, entry.index + 1])).toEqual([
      [1, 2],
      [2, 4],
      [null, 1],
      [null, 3],
    ]);
  });

  it("never ranks an absent player last with 0 behind a player who scored 0", () => {
    const ranked = rankPlayers(withAbsent([0, 0], [1]));
    expect(ranked.map((entry) => entry.place)).toEqual([1, null]);
  });

  it("leaves resting players out of the ranking, never last with nothing danced", () => {
    // Player 2 rested all round: no move, no points, but no MISS either.
    const ranked = rankPlayers(withScores([300, 0, 100]), [1]);
    expect(ranked.map((entry) => [entry.place, entry.index + 1])).toEqual([
      [1, 1],
      [2, 3],
      [null, 2],
    ]);
  });

  it("lists resting and absent players after the ranking, in player order", () => {
    const ranked = rankPlayers(withAbsent([0, 300, 0, 100], [2]), [0]);
    expect(ranked.map((entry) => [entry.place, entry.index + 1])).toEqual([
      [1, 2],
      [2, 4],
      [null, 1],
      [null, 3],
    ]);
  });

  it("ranks nobody when every player rested, and ignores indices of nobody", () => {
    expect(rankPlayers(withScores([0, 0]), [0, 1]).map((entry) => entry.place)).toEqual([null, null]);
    expect(summary([50, 20])).toEqual(
      rankPlayers(withScores([50, 20]), [5, -1]).map((ranked) => [ranked.place, ranked.index + 1]),
    );
  });

  it("keeps each player's own view", () => {
    const players = withScores([10, 20]);
    const ranked = rankPlayers(players);
    expect(ranked[0]!.player).toBe(players[1]);
    expect(ranked[1]!.player).toBe(players[0]);
  });
});

describe("winners", () => {
  it("is the player with the best score", () => {
    expect(winners(withScores([300, 900, 100]))).toEqual([1]);
  });

  it("is every player sharing the best score, player 1 first", () => {
    expect(winners(withScores([700, 200, 700, 700]))).toEqual([0, 2, 3]);
  });

  it("is everybody when nobody scored", () => {
    expect(winners(withScores([0, 0]))).toEqual([0, 1]);
  });

  it("is nobody when only one player played", () => {
    expect(winners(withAbsent([200, 0, 0, 0], [1, 2, 3]))).toEqual([]);
    expect(winners(withAbsent([0, 0, 0], [0, 1, 2]))).toEqual([]);
  });

  it("is among the players who played only", () => {
    expect(winners(withAbsent([0, 100, 300], [2]))).toEqual([1]);
  });

  it("is among the players who did not rest only", () => {
    expect(winners(withScores([0, 0, 0]), [1])).toEqual([0, 2]);
    expect(winners(withScores([0, 900]), [1]), "one player left in the ranking").toEqual([]);
  });

  it("is nobody with a single player or none", () => {
    expect(winners(withScores([500]))).toEqual([]);
    expect(winners([])).toEqual([]);
  });
});
