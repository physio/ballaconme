import { describe, expect, it } from "vitest";

import { initialRoundState, type PlayerView } from "./round-state";
import { rankPlayers, winners } from "./ranking";

function withScores(scores: readonly number[]): PlayerView[] {
  const fresh = initialRoundState(scores.length).players;
  return fresh.map((player, index) => ({
    ...player,
    scorecard: { ...player.scorecard, score: scores[index] ?? 0 },
  }));
}

function summary(scores: readonly number[]): [number, number][] {
  return rankPlayers(withScores(scores)).map((ranked) => [ranked.place, ranked.index + 1]);
}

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

  it("is nobody with a single player or none", () => {
    expect(winners(withScores([500]))).toEqual([]);
    expect(winners([])).toEqual([]);
  });
});
