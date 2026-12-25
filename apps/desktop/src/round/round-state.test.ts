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
function judged(judgement: Judgement, player = 0, score = 0, streak = 0): RoundEvent {
  const index = nextMove++;
  return {
    type: "moveJudged",
    move: { index, startSecs: index, endSecs: index + 1 },
    judgement,
    points: 0,
    scorecard: { player, score, streak, bestStreak: streak, judgedMoves: 1, unseenMoves: 0 },
  };
}

function unseen(player = 0): RoundEvent {
  const index = nextMove++;
  return {
    type: "moveUnseen",
    move: { index, startSecs: index, endSecs: index + 1 },
    scorecard: { player, score: 0, streak: 0, bestStreak: 0, judgedMoves: 0, unseenMoves: 1 },
  };
}

/** One move judged for several players at once: `judgements[n]` for player n. */
function together(judgements: readonly Judgement[]): RoundEvent[] {
  const index = nextMove++;
  return judgements.map((judgement, player) => ({
    type: "moveJudged",
    move: { index, startSecs: index, endSecs: index + 1 },
    judgement,
    points: 0,
    scorecard: { player, score: 0, streak: 1, bestStreak: 1, judgedMoves: 1, unseenMoves: 0 },
  }));
}

/** A camera frame that sees the players of `players`. */
function seeing(...players: number[]): Extract<RoundEvent, { type: "livePoses" }> {
  const keypoints = roundEventSamples.livePoses[0]!.people[0]!.keypoints;
  return {
    type: "livePoses",
    timestampSecs: 1,
    latencySecs: 0.03,
    people: players.map((player) => ({ player, keypoints })),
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
    expect(state.players[0]?.scorecard).toEqual({
      player: 0,
      score: 0,
      streak: 0,
      bestStreak: 0,
      judgedMoves: 0,
      unseenMoves: 0,
    });
    expect(state.players[0]?.feedback).toBeNull();
    expect(state.players[0]?.cue).toBeNull();
    expect(state.players[0]?.present).toBe(false);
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

  it("cues every judgement, shows an emoji for the PERFECT only, and keeps the scorecard", () => {
    const state = reduceAll(roundEventSamples.moveJudged.filter((event) => event.scorecard.player === 0));
    const player = state.players[0]!;
    expect(player.scorecard).toEqual(roundEventSamples.moveJudged[3]!.scorecard);
    expect(player.counts).toEqual({ perfect: 1, good: 1, ok: 1, miss: 1 });
    expect(player.cue?.judgement).toBe("miss");
    expect(player.feedback?.judgement).toBe("perfect");
    expect(player.feedback?.moment).toBe("perfect");
    expect(JUDGEMENT_EMOJI.perfect).toContain(player.feedback?.emoji);
    expect(player.present).toBe(true);
    expect(state.movesDone).toBe(4);
  });

  it("judges each player on the same move and counts the move once", () => {
    const move = { index: 0, startSecs: 1, endSecs: 2 };
    const events: RoundEvent[] = [0, 1, 2].map((player) => ({
      type: "moveJudged",
      move,
      judgement: player === 1 ? "miss" : "perfect",
      points: player === 1 ? 0 : 100,
      scorecard: { player, score: player === 1 ? 0 : 100, streak: 0, bestStreak: 0, judgedMoves: 1, unseenMoves: 0 },
    }));
    const state = reduceAll(events, initialRoundState(3));
    expect(state.movesDone).toBe(1);
    expect(state.players.map((player) => player.scorecard.score)).toEqual([100, 0, 100]);
    expect(state.players.map((player) => player.cue?.judgement)).toEqual(["perfect", "miss", "perfect"]);
    const ids = state.players.map((player) => player.cue?.id);
    expect(new Set(ids).size).toBe(3);
    const skipped = reduceRound(state, { type: "moveSkipped", move: { index: 1, startSecs: 2, endSecs: 3 } }, random);
    expect(skipped.movesDone).toBe(2);
  });

  it("never lets every lane burst at once: half the players at most get an emoji on a move", () => {
    const state = reduceAll(together(["perfect", "perfect", "perfect", "perfect"]), initialRoundState(4));
    expect(state.players.map((player) => player.feedback !== null)).toEqual([true, true, false, false]);
    expect(state.players.every((player) => player.cue?.judgement === "perfect")).toBe(true);
    expect(state.emojiTally).toEqual({ move: nextMove - 1, shown: 2 });
    // The next move starts a new tally, and the players who had none are first in the pace.
    const next = reduceAll(together(["perfect", "perfect", "perfect", "perfect"]), state);
    expect(next.players.map((player, index) => player.feedback !== state.players[index]!.feedback)).toEqual([
      false,
      false,
      true,
      true,
    ]);
  });

  it("lets two players of two share no move: one emoji per move between them", () => {
    const state = reduceAll(together(["perfect", "perfect"]), initialRoundState(2));
    expect(state.players.map((player) => player.feedback !== null)).toEqual([true, false]);
  });

  it("waits a few seconds between the emoji of a player", () => {
    const first = reduceAll([judged("perfect")]);
    const second = reduceRound(first, judged("perfect"), random);
    expect(second.players[0]!.feedback).toBe(first.players[0]!.feedback);
    expect(second.players[0]!.cue!.id).toBeGreaterThan(first.players[0]!.cue!.id);
  });

  it("ignores a scorecard of a player beyond the fourth", () => {
    const state = reduceAll([judged("perfect", 4)], initialRoundState(2));
    expect(state.players).toHaveLength(2);
  });

  it("gives every judgement a new cue id, so that it flashes again", () => {
    const first = reduceAll([judged("good")]);
    const second = reduceRound(first, judged("good"), random);
    expect(second.players[0]!.cue!.id).toBeGreaterThan(first.players[0]!.cue!.id);
    expect(second.players[0]!.feedback).toBeNull();
  });

  it("shows the miss run emoji after three misses in a row, and a skipped move keeps the run", () => {
    const state = reduceAll([
      judged("miss"),
      judged("miss"),
      { type: "moveSkipped", move: { index: 99, startSecs: 0, endSecs: 1 } },
      judged("miss"),
    ]);
    expect(state.players[0]!.feedback!.emoji).toBe(MISS_RUN_EMOJI);
    expect(state.players[0]!.feedback!.moment).toBe("missRun");
    expect(state.movesDone).toBe(4);
  });

  it("keeps a miss run per player", () => {
    const state = reduceAll([judged("miss", 0), judged("miss", 1), judged("miss", 0), judged("miss", 1)]);
    expect(state.players).toHaveLength(2);
    expect(state.players[0]!.feedback).toBeNull();
    const third = reduceRound(state, judged("miss", 1), random);
    expect(third.players[1]!.feedback!.emoji).toBe(MISS_RUN_EMOJI);
    expect(third.players[0]).toBe(state.players[0]);
  });

  it("ignores a scorecard of an impossible player", () => {
    const state = reduceAll([judged("perfect", -1), judged("perfect", 0.5)]);
    expect(state.players).toHaveLength(1);
    expect(state.players[0]!.feedback).toBeNull();
    expect(state.players[0]!.cue).toBeNull();
  });

  it("records an unseen move without emoji or cue, and counts the move once", () => {
    const state = reduceAll([seeing(0), unseen(1)], initialRoundState(2));
    const absent = state.players[1]!;
    expect(absent.scorecard.unseenMoves).toBe(1);
    expect(absent.feedback).toBeNull();
    expect(absent.cue).toBeNull();
    expect(absent.present).toBe(false);
    expect(absent.counts).toEqual({ perfect: 0, good: 0, ok: 0, miss: 0 });
    expect(state.movesDone).toBe(1);
  });

  it("never shows an emoji or the miss run emoji for a slot nobody plays in", () => {
    const events = Array.from({ length: 12 }, () => unseen(1));
    const state = reduceAll(events, initialRoundState(2));
    expect(state.players[1]!.feedback).toBeNull();
    expect(state.players[1]!.present).toBe(false);
  });

  it("ends the miss run on an unseen move, so that a player who comes back starts afresh", () => {
    const state = reduceAll([judged("miss"), judged("miss"), unseen(0), judged("miss")]);
    expect(state.players[0]!.feedback).toBeNull();
    expect(state.players[0]!.memory.missRun).toBe(1);
  });

  it("marks a player present as soon as a camera frame shows them", () => {
    const state = reduceAll([seeing(1)], initialRoundState(3));
    expect(state.players.map((player) => player.present)).toEqual([false, true, false]);
    // The next frames change nothing about the players.
    const again = reduceRound(state, seeing(1), random);
    expect(again.players).toBe(state.players);
  });

  it("keeps a present player present while the detector misses them, until a move is unseen", () => {
    const here = reduceAll([seeing(0), judged("good")]);
    const lost = reduceAll([seeing(), seeing()], here);
    expect(lost.players[0]!.present).toBe(true);
    expect(reduceRound(lost, unseen(0), random).players[0]!.present).toBe(false);
  });

  it("keeps a player present when the last camera frame shows them back before the unseen move comes", () => {
    const state = reduceAll([judged("good"), seeing(0), unseen(0)]);
    expect(state.players[0]!.present).toBe(true);
  });

  it("welcomes back a player who left, as soon as they are seen or judged", () => {
    const away = reduceAll([judged("good"), seeing(), unseen(0)]);
    expect(away.players[0]!.present).toBe(false);
    expect(reduceRound(away, seeing(0), random).players[0]!.present).toBe(true);
    expect(reduceRound(away, judged("ok"), random).players[0]!.present).toBe(true);
  });

  it("ignores people who are no player for the presence", () => {
    const state = reduceAll([seeing()], initialRoundState(2));
    const bystander = reduceRound(
      state,
      { ...seeing(), people: [{ player: null, keypoints: [] }] },
      random,
    );
    expect(bystander.players).toBe(state.players);
  });

  it("follows pause and resume", () => {
    const paused = reduceAll([{ type: "countdownFinished" }, { type: "paused" }]);
    expect(paused.phase).toBe("paused");
    expect(reduceRound(paused, { type: "resumed" }, random).phase).toBe("playing");
  });

  it("scores a move judged while paused, with its cue but without an emoji", () => {
    const paused = reduceAll([{ type: "countdownFinished" }, { type: "paused" }]);
    const perfect = judged("perfect", 0, 100, 1);
    const state = reduceRound(paused, perfect, random);
    const player = state.players[0]!;
    expect(player.scorecard.score).toBe(100);
    expect(player.counts.perfect).toBe(1);
    expect(player.cue?.judgement).toBe("perfect");
    expect(player.feedback).toBeNull();
    expect(state.emojiTally.shown).toBe(0);
    expect(state.movesDone).toBe(1);
  });

  it("keeps a miss run going through a pause, and shows its emoji once the round plays again", () => {
    const paused = reduceAll([{ type: "countdownFinished" }, { type: "paused" }]);
    const quiet = reduceAll([judged("miss"), judged("miss"), judged("miss")], paused);
    expect(quiet.players[0]!.feedback).toBeNull();
    expect(quiet.players[0]!.memory.missRun).toBe(3);
    const resumed = reduceAll([{ type: "resumed" }, judged("miss")], quiet);
    expect(resumed.players[0]!.feedback?.moment).toBe("missRun");
    expect(resumed.players[0]!.feedback?.emoji).toBe(MISS_RUN_EMOJI);
  });

  it("shows the emoji of a PERFECT again as soon as the round resumes", () => {
    const resumed = reduceAll([{ type: "countdownFinished" }, { type: "paused" }, { type: "resumed" }]);
    const state = reduceRound(resumed, judged("perfect", 0, 100, 1), random);
    expect(state.players[0]!.feedback?.moment).toBe("perfect");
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

  it("keeps the people of the last camera frame", () => {
    const before = initialRoundState();
    const [poses, empty] = roundEventSamples.livePoses;
    const state = reduceRound(before, poses!, random);
    expect(state.people).toHaveLength(2);
    const cleared = reduceRound(state, empty!, random);
    expect(cleared.people).toEqual([]);
    expect(cleared.players).toBe(state.players);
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
