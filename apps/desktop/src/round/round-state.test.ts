import { describe, expect, it } from "vitest";

import type { Judgement, RoundEvent } from "../ipc/contract";
import { roundEventSamples } from "../ipc/contract.fixtures";
import { sampleRoundStarted } from "../ipc/fake-engine";
import { JUDGEMENT_EMOJI, MISS_RUN_EMOJI } from "../feedback/emoji";
import {
  initialRoundState,
  isRoundOver,
  reduceRound,
  withRoundStarted,
  type RoundState,
} from "./round-state";

const random = () => 0;

function reduceAll(events: readonly RoundEvent[], state = initialRoundState()): RoundState {
  return events.reduce((current, event) => reduceRound(current, event, random), state);
}

let nextMove = 0;
function judged(judgement: Judgement, player = 0, score = 0): RoundEvent {
  const index = nextMove++;
  return {
    type: "moveJudged",
    move: { index, startSecs: index, endSecs: index + 1 },
    judgement,
    points: 0,
    scorecard: { player, score, streak: 0, bestStreak: 0 },
  };
}

describe("initialRoundState", () => {
  it("starts each of two to four players at zero, in order", () => {
    for (const count of [2, 3, 4]) {
      const state = initialRoundState(count);
      expect(state.players.map((player) => player.scorecard.player)).toEqual(
        Array.from({ length: count }, (_, index) => index),
      );
      expect(state.players.every((player) => player.scorecard.score === 0)).toBe(true);
    }
  });

  it("starts one player for a number of players that makes no sense", () => {
    expect(initialRoundState(0).players).toHaveLength(1);
    expect(initialRoundState(Number.NaN).players).toHaveLength(1);
    expect(initialRoundState(2.5).players).toHaveLength(1);
    expect(initialRoundState(9).players).toHaveLength(4);
  });

  it("knows the bib colours of players told apart by bib", () => {
    expect(initialRoundState(2, ["blue", "red"]).bibs).toEqual(["blue", "red"]);
    expect(initialRoundState(2).bibs).toBeNull();
  });

  it("starts with one player at zero and nothing on screen", () => {
    const state = initialRoundState();
    expect(state.phase).toBe("starting");
    expect(state.players).toHaveLength(1);
    expect(state.players[0]?.scorecard).toEqual({ player: 0, score: 0, streak: 0, bestStreak: 0 });
    expect(state.players[0]?.feedback).toBeNull();
    expect(state.people).toEqual([]);
    expect(state.latency.samplesSecs).toEqual([]);
    expect(state.camera).toEqual({ kind: "ok" });
  });
});

describe("withRoundStarted", () => {
  it("counts down from the countdown of the round", () => {
    const state = withRoundStarted(initialRoundState(), sampleRoundStarted());
    expect(state.phase).toBe("countdown");
    expect(state.secondsLeft).toBe(3);
    expect(state.moveCount).toBe(2);
  });

  it("keeps the phase reached by events that came before the answer", () => {
    const early = reduceAll([{ type: "countdownTick", secondsLeft: 2 }]);
    const state = withRoundStarted(early, sampleRoundStarted());
    expect(state.secondsLeft).toBe(2);
    const finished = reduceAll([{ type: "countdownFinished" }]);
    expect(withRoundStarted(finished, sampleRoundStarted()).phase).toBe("playing");
  });

  it("adds the players the engine announces, keeping those already shown", () => {
    const early = reduceAll([judged("good", 0)]);
    const state = withRoundStarted(early, { ...sampleRoundStarted(), players: 3 });
    expect(state.players).toHaveLength(3);
    expect(state.players[0]).toBe(early.players[0]);
    const same = withRoundStarted(initialRoundState(2), { ...sampleRoundStarted(), players: 2 });
    expect(same.players).toHaveLength(2);
  });

  it("takes the bib colours the engine answers with", () => {
    const state = withRoundStarted(initialRoundState(2, ["blue", "red"]), {
      ...sampleRoundStarted(),
      players: 2,
      bibs: ["blue", "red"],
    });
    expect(state.bibs).toEqual(["blue", "red"]);
    expect(withRoundStarted(initialRoundState(), sampleRoundStarted()).bibs).toBeNull();
  });

  it("waits for the end of countdown when there is no countdown", () => {
    const state = withRoundStarted(initialRoundState(), {
      ...sampleRoundStarted(),
      countdownSecs: 0,
    });
    expect(state.phase).toBe("starting");
    expect(state.secondsLeft).toBeNull();
  });
});

describe("reduceRound", () => {
  it("counts down, then plays and shows go once", () => {
    const ticks = reduceAll([
      { type: "countdownTick", secondsLeft: 3 },
      { type: "countdownTick", secondsLeft: 2 },
    ]);
    expect(ticks.phase).toBe("countdown");
    expect(ticks.secondsLeft).toBe(2);
    const playing = reduceRound(ticks, { type: "countdownFinished" }, random);
    expect(playing.phase).toBe("playing");
    expect(playing.secondsLeft).toBeNull();
    expect(playing.goCount).toBe(1);
  });

  it("shows each judgement with an emoji of its level and keeps the scorecard", () => {
    const state = reduceAll(roundEventSamples.moveJudged);
    const player = state.players[0]!;
    expect(player.scorecard).toEqual(roundEventSamples.moveJudged[3]!.scorecard);
    expect(player.counts).toEqual({ perfect: 1, good: 1, ok: 1, miss: 1 });
    expect(player.feedback?.judgement).toBe("miss");
    expect(JUDGEMENT_EMOJI.miss).toContain(player.feedback?.emoji);
    expect(state.movesDone).toBe(4);
  });

  it("judges each player on the same move and counts the move once", () => {
    const move = { index: 0, startSecs: 1, endSecs: 2 };
    const events: RoundEvent[] = [0, 1, 2].map((player) => ({
      type: "moveJudged",
      move,
      judgement: player === 1 ? "miss" : "perfect",
      points: player === 1 ? 0 : 100,
      scorecard: { player, score: player === 1 ? 0 : 100, streak: 0, bestStreak: 0 },
    }));
    const state = reduceAll(events, initialRoundState(3));
    expect(state.movesDone).toBe(1);
    expect(state.players.map((player) => player.scorecard.score)).toEqual([100, 0, 100]);
    expect(state.players.map((player) => player.feedback?.judgement)).toEqual(["perfect", "miss", "perfect"]);
    const ids = state.players.map((player) => player.feedback?.id);
    expect(new Set(ids).size).toBe(3);
    const skipped = reduceRound(state, { type: "moveSkipped", move: { index: 1, startSecs: 2, endSecs: 3 } }, random);
    expect(skipped.movesDone).toBe(2);
  });

  it("ignores a scorecard of a player beyond the fourth", () => {
    const state = reduceAll([judged("perfect", 4)], initialRoundState(2));
    expect(state.players).toHaveLength(2);
  });

  it("gives every judgement a new feedback id, so that it animates again", () => {
    const first = reduceAll([judged("good")]);
    const second = reduceRound(first, judged("good"), random);
    expect(second.players[0]!.feedback!.id).toBeGreaterThan(first.players[0]!.feedback!.id);
    expect(second.players[0]!.feedback!.emoji).not.toBe(first.players[0]!.feedback!.emoji);
  });

  it("shows the miss run emoji after three misses in a row, and a skipped move keeps the run", () => {
    const state = reduceAll([
      judged("miss"),
      judged("miss"),
      { type: "moveSkipped", move: { index: 99, startSecs: 0, endSecs: 1 } },
      judged("miss"),
    ]);
    expect(state.players[0]!.feedback!.emoji).toBe(MISS_RUN_EMOJI);
    expect(state.players[0]!.feedback!.missRunCompleted).toBe(true);
    expect(state.movesDone).toBe(4);
  });

  it("keeps a miss run per player", () => {
    const state = reduceAll([judged("miss", 0), judged("miss", 1), judged("miss", 0), judged("miss", 1)]);
    expect(state.players).toHaveLength(2);
    expect(state.players[0]!.feedback!.emoji).not.toBe(MISS_RUN_EMOJI);
    const third = reduceRound(state, judged("miss", 1), random);
    expect(third.players[1]!.feedback!.emoji).toBe(MISS_RUN_EMOJI);
    expect(third.players[0]).toBe(state.players[0]);
  });

  it("ignores a scorecard of an impossible player", () => {
    const state = reduceAll([judged("perfect", -1), judged("perfect", 0.5)]);
    expect(state.players).toHaveLength(1);
    expect(state.players[0]!.feedback).toBeNull();
  });

  it("follows pause and resume", () => {
    const paused = reduceAll([{ type: "countdownFinished" }, { type: "paused" }]);
    expect(paused.phase).toBe("paused");
    expect(reduceRound(paused, { type: "resumed" }, random).phase).toBe("playing");
  });

  it("keeps the final scorecards when the round finishes or stops", () => {
    const [finished] = roundEventSamples.finished;
    const state = reduceAll([judged("perfect"), finished!]);
    expect(state.phase).toBe("finished");
    expect(isRoundOver(state)).toBe(true);
    expect(state.players[0]!.scorecard).toEqual(finished!.scorecards[0]);
    expect(state.players[0]!.counts.perfect).toBe(1);
    const both = roundEventSamples.finished[1]!;
    const pair = reduceAll([both], initialRoundState(2));
    expect(pair.players.map((player) => player.scorecard)).toEqual(both.scorecards);
    const [stopped] = roundEventSamples.stopped;
    expect(reduceAll([stopped!]).phase).toBe("stopped");
  });

  it("changes nothing once the round is over", () => {
    const over = reduceAll([{ type: "stopped", scorecards: [] }]);
    expect(reduceRound(over, judged("perfect"), random)).toBe(over);
    expect(reduceRound(over, roundEventSamples.livePoses[0]!, random)).toBe(over);
  });

  it("keeps the people of the last camera frame, and leaves the players alone", () => {
    const before = initialRoundState();
    const [poses, empty] = roundEventSamples.livePoses;
    const state = reduceRound(before, poses!, random);
    expect(state.people).toHaveLength(2);
    expect(state.players).toBe(before.players);
    expect(reduceRound(state, empty!, random).people).toEqual([]);
  });

  it("keeps the capture-to-pose latency of the last live poses", () => {
    const [poses, empty] = roundEventSamples.livePoses;
    const state = reduceAll([poses!, empty!]);
    expect(state.latency.samplesSecs).toEqual([poses!.latencySecs, empty!.latencySecs]);
    const garbled = reduceRound(state, { ...poses!, latencySecs: Number.NaN }, random);
    expect(garbled.latency).toBe(state.latency);
  });

  it("tracks a camera stall and its recovery", () => {
    const stalled = reduceAll([{ type: "cameraStalled" }]);
    expect(stalled.camera).toEqual({ kind: "stalled" });
    expect(reduceRound(stalled, { type: "cameraRecovered" }, random).camera).toEqual({ kind: "ok" });
  });

  it("keeps a camera failure for good and clears the people", () => {
    const [failure] = roundEventSamples.cameraFailed;
    const failed = reduceAll([roundEventSamples.livePoses[0]!, failure!]);
    expect(failed.camera).toEqual({ kind: "failed", code: "cameraFailed" });
    expect(failed.people).toEqual([]);
    expect(reduceRound(failed, { type: "cameraRecovered" }, random).camera.kind).toBe("failed");
    expect(reduceRound(failed, { type: "cameraStalled" }, random).camera.kind).toBe("failed");
  });
});
