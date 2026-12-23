/**
 * What the round screen shows, reduced from the round events of the engine.
 *
 * The reducer is pure: the same state, event and random numbers always give the same result.
 * Parts that an event does not touch keep their identity, so that the view can skip them.
 */

import type {
  ErrorCode,
  Judgement,
  Person,
  RoundEvent,
  RoundStarted,
  Scorecard,
} from "../ipc/contract";
import {
  DEFAULT_FEEDBACK_OPTIONS,
  FRESH_FEEDBACK_MEMORY,
  judgementFeedback,
  type Feedback,
  type FeedbackMemory,
  type FeedbackOptions,
  type Random,
} from "../feedback/emoji";

/**
 * Where the round is, as the UI sees it: `starting` until the first round event, then the
 * round phases of the domain.
 */
export type RoundPhase = "starting" | "countdown" | "playing" | "paused" | "finished" | "stopped";

/** Whether the camera delivers frames. */
export type CameraStatus =
  | { readonly kind: "ok" }
  | { readonly kind: "stalled" }
  | { readonly kind: "failed"; readonly code: ErrorCode };

/** How many moves a player got at each level. */
export type JudgementCounts = Readonly<Record<Judgement, number>>;

/** The feedback on screen, with an id that changes each time, so that the view animates it. */
export interface ShownFeedback extends Feedback {
  readonly id: number;
}

/** What the round screen knows about one player. */
export interface PlayerView {
  readonly scorecard: Scorecard;
  readonly counts: JudgementCounts;
  readonly memory: FeedbackMemory;
  /** The last judgement, or `null` before the first. */
  readonly feedback: ShownFeedback | null;
}

/** What the round screen shows. */
export interface RoundState {
  readonly phase: RoundPhase;
  /** The seconds left of the countdown, or `null` when it is not counting down. */
  readonly secondsLeft: number | null;
  /** Counts the ends of countdown, so that the view shows "go" once for each. */
  readonly goCount: number;
  /** One entry per player, by player index. */
  readonly players: readonly PlayerView[];
  readonly camera: CameraStatus;
  /** The people of the last camera frame. */
  readonly people: readonly Person[];
  /** The round's moves once `start_round` answered, or `null` before. */
  readonly moveCount: number | null;
  /** The moves judged or skipped so far. */
  readonly movesDone: number;
  /** The id of the next feedback. */
  readonly nextFeedbackId: number;
}

/** No moves at any level. */
export const NO_JUDGEMENTS: JudgementCounts = { perfect: 0, good: 0, ok: 0, miss: 0 };

function freshPlayer(player: number): PlayerView {
  return {
    scorecard: { player, score: 0, streak: 0, bestStreak: 0 },
    counts: NO_JUDGEMENTS,
    memory: FRESH_FEEDBACK_MEMORY,
    feedback: null,
  };
}

/** A round that was just asked to start, with its first player. */
export function initialRoundState(): RoundState {
  return {
    phase: "starting",
    secondsLeft: null,
    goCount: 0,
    players: [freshPlayer(0)],
    camera: { kind: "ok" },
    people: [],
    moveCount: null,
    movesDone: 0,
    nextFeedbackId: 1,
  };
}

/** Whether the round is over: nothing changes it any more. */
export function isRoundOver(state: Pick<RoundState, "phase">): boolean {
  return state.phase === "finished" || state.phase === "stopped";
}

/** Records the answer of `start_round`. Its events may have arrived already. */
export function withRoundStarted(state: RoundState, started: RoundStarted): RoundState {
  const counting = state.phase === "starting" && started.countdownSecs > 0;
  return {
    ...state,
    phase: counting ? "countdown" : state.phase,
    secondsLeft: counting ? Math.ceil(started.countdownSecs) : state.secondsLeft,
    moveCount: started.moves.length,
  };
}

/** Puts `player` in the list, by player index, adding fresh players up to it. */
function withPlayer(
  players: readonly PlayerView[],
  player: number,
  update: (view: PlayerView) => PlayerView,
): readonly PlayerView[] {
  if (!Number.isInteger(player) || player < 0) {
    return players;
  }
  const next = [...players];
  for (let index = next.length; index <= player; index += 1) {
    next.push(freshPlayer(index));
  }
  next[player] = update(next[player] as PlayerView);
  return next;
}

/** Replaces each player's scorecard with the one in `scorecards`. */
function withScorecards(
  players: readonly PlayerView[],
  scorecards: readonly Scorecard[],
): readonly PlayerView[] {
  return scorecards.reduce(
    (current, scorecard) =>
      withPlayer(current, scorecard.player, (view) => ({ ...view, scorecard })),
    players,
  );
}

/** The state after `event`. Once the round is over, events change nothing. */
export function reduceRound(
  state: RoundState,
  event: RoundEvent,
  random: Random,
  options: FeedbackOptions = DEFAULT_FEEDBACK_OPTIONS,
): RoundState {
  if (isRoundOver(state)) {
    return state;
  }
  switch (event.type) {
    case "countdownTick":
      return { ...state, phase: "countdown", secondsLeft: event.secondsLeft };
    case "countdownFinished":
      return { ...state, phase: "playing", secondsLeft: null, goCount: state.goCount + 1 };
    case "moveJudged": {
      const id = state.nextFeedbackId;
      const players = withPlayer(state.players, event.scorecard.player, (view) => {
        const { feedback, memory } = judgementFeedback(
          view.memory,
          event.judgement,
          random,
          options,
        );
        return {
          scorecard: event.scorecard,
          counts: { ...view.counts, [event.judgement]: view.counts[event.judgement] + 1 },
          memory,
          feedback: { ...feedback, id },
        };
      });
      return { ...state, players, movesDone: state.movesDone + 1, nextFeedbackId: id + 1 };
    }
    case "moveSkipped":
      return { ...state, movesDone: state.movesDone + 1 };
    case "paused":
      return { ...state, phase: "paused" };
    case "resumed":
      return { ...state, phase: "playing" };
    case "finished":
      return {
        ...state,
        phase: "finished",
        secondsLeft: null,
        players: withScorecards(state.players, event.scorecards),
      };
    case "stopped":
      return {
        ...state,
        phase: "stopped",
        secondsLeft: null,
        players: withScorecards(state.players, event.scorecards),
      };
    case "livePoses":
      return { ...state, people: event.people };
    case "cameraStalled":
      return state.camera.kind === "failed" ? state : { ...state, camera: { kind: "stalled" } };
    case "cameraRecovered":
      return state.camera.kind === "failed" ? state : { ...state, camera: { kind: "ok" } };
    case "cameraFailed":
      return { ...state, camera: { kind: "failed", code: event.error.code }, people: [] };
  }
}
