/**
 * What the round screen shows, reduced from the round events of the engine.
 *
 * The reducer is pure: the same state, event and random numbers always give the same result.
 * Parts that an event does not touch keep their identity, so that the view can skip them.
 */

import {
  MAX_PLAYERS,
  type BibColour,
  type ErrorCode,
  type Judgement,
  type Move,
  type Person,
  type RoundEvent,
  type RoundStarted,
  type Scorecard,
} from "../ipc/contract";
import type { Random } from "../feedback/emoji";
import {
  DEFAULT_FEEDBACK_OPTIONS,
  FRESH_FEEDBACK_MEMORY,
  afterUnseenMove,
  judgementFeedback,
  maxEmojiPerMove,
  type Feedback,
  type FeedbackMemory,
  type FeedbackOptions,
} from "../feedback/emoji-policy";
import { NO_LATENCY, withLatency, type LatencyWindow } from "./latency";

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

/** The emoji on screen, with an id that changes each time, so that the view animates it. */
export interface ShownFeedback extends Feedback {
  readonly id: number;
}

/** The judgement cue of a judged move, with an id that changes each time. */
export interface JudgementCue {
  readonly judgement: Judgement;
  readonly id: number;
}

/** What the round screen knows about one player. */
export interface PlayerView {
  readonly scorecard: Scorecard;
  readonly counts: JudgementCounts;
  readonly memory: FeedbackMemory;
  /** The last emoji shown, or `null` before the first: only notable moments get one. */
  readonly feedback: ShownFeedback | null;
  /** The last judgement's cue, or `null` before the first judged move. */
  readonly cue: JudgementCue | null;
  /**
   * The player presence: whether the camera sees the player. `false` from the start of the
   * round until a camera frame assigns them a person, and again after an unseen move until they
   * are seen again.
   */
  readonly present: boolean;
}

/** How many emoji were shown on a move, for the emoji pace. */
export interface MoveEmojiTally {
  /** The move's index, or `null` before the first judged move. */
  readonly move: number | null;
  readonly shown: number;
}

/** What the round screen shows. */
export interface RoundState {
  readonly phase: RoundPhase;
  /** The seconds left of the countdown, or `null` when it is not counting down. */
  readonly secondsLeft: number | null;
  /** Counts the ends of countdown, so that the view shows "go" once for each. */
  readonly goCount: number;
  /** One entry per player, by player index: player 1 first. Never empty. */
  readonly players: readonly PlayerView[];
  /** The bib colour of each player, by player index, or `null` when they are told apart by zone. */
  readonly bibs: readonly BibColour[] | null;
  readonly camera: CameraStatus;
  /** The people of the last camera frame. */
  readonly people: readonly Person[];
  /** The capture-to-pose latency of the last live poses, for the developer overlay. */
  readonly latency: LatencyWindow;
  /** The round's moves once `start_round` answered, or `null` before. */
  readonly moveCount: number | null;
  /** The moves judged or skipped so far, each counted once however many players it judged. */
  readonly movesDone: number;
  /** The index of the last move judged or skipped, or `null` before the first. */
  readonly lastMove: number | null;
  /** The id of the next feedback or judgement cue. */
  readonly nextFeedbackId: number;
  /** The emoji shown on the last judged move, so that the lanes never burst all at once. */
  readonly emojiTally: MoveEmojiTally;
}

/** No moves at any level. */
export const NO_JUDGEMENTS: JudgementCounts = { perfect: 0, good: 0, ok: 0, miss: 0 };

function freshPlayer(player: number): PlayerView {
  return {
    scorecard: { player, score: 0, streak: 0, bestStreak: 0, judgedMoves: 0, unseenMoves: 0 },
    counts: NO_JUDGEMENTS,
    memory: FRESH_FEEDBACK_MEMORY,
    feedback: null,
    cue: null,
    present: false,
  };
}

/** `count` players at zero, from player 1: at least one, at most `MAX_PLAYERS`. */
function freshPlayers(count: number): PlayerView[] {
  const players = Number.isInteger(count) ? Math.min(Math.max(count, 1), MAX_PLAYERS) : 1;
  return Array.from({ length: players }, (_, player) => freshPlayer(player));
}

/**
 * A round of `players` players that was just asked to start, wearing `bibs` when they are told
 * apart by bib colour: one player by zone unless told otherwise.
 */
export function initialRoundState(players = 1, bibs: readonly BibColour[] | null = null): RoundState {
  return {
    phase: "starting",
    secondsLeft: null,
    goCount: 0,
    players: freshPlayers(players),
    bibs,
    camera: { kind: "ok" },
    people: [],
    latency: NO_LATENCY,
    moveCount: null,
    movesDone: 0,
    lastMove: null,
    nextFeedbackId: 1,
    emojiTally: { move: null, shown: 0 },
  };
}

/** Whether the round is over: nothing changes it any more. */
export function isRoundOver(state: Pick<RoundState, "phase">): boolean {
  return state.phase === "finished" || state.phase === "stopped";
}

/**
 * Records the answer of `start_round`, with a view for each of its players. Its events may have
 * arrived already.
 */
export function withRoundStarted(state: RoundState, started: RoundStarted): RoundState {
  const counting = state.phase === "starting" && started.countdownSecs > 0;
  const missing = freshPlayers(started.players).slice(state.players.length);
  return {
    ...state,
    phase: counting ? "countdown" : state.phase,
    secondsLeft: counting ? Math.ceil(started.countdownSecs) : state.secondsLeft,
    moveCount: started.moves.length,
    players: missing.length > 0 ? [...state.players, ...missing] : state.players,
    bibs: started.bibs,
  };
}

/** Counts `move` as done, once, however many players it judged. */
function withMoveDone(state: RoundState, move: Move): Pick<RoundState, "movesDone" | "lastMove"> {
  return move.index === state.lastMove
    ? { movesDone: state.movesDone, lastMove: state.lastMove }
    : { movesDone: state.movesDone + 1, lastMove: move.index };
}

/** Puts `player` in the list, by player index, adding fresh players up to it. */
function withPlayer(
  players: readonly PlayerView[],
  player: number,
  update: (view: PlayerView) => PlayerView,
): readonly PlayerView[] {
  if (!Number.isInteger(player) || player < 0 || player >= MAX_PLAYERS) {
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

/** The players with those the camera sees in `people` marked present. */
function withPeopleSeen(
  players: readonly PlayerView[],
  people: readonly Person[],
): readonly PlayerView[] {
  const seen = new Set(people.map((person) => person.player));
  if (players.every((view, index) => view.present || !seen.has(index))) {
    return players;
  }
  return players.map((view, index) =>
    !view.present && seen.has(index) ? { ...view, present: true } : view,
  );
}

/**
 * The state after a move was judged for one player: their scorecard, emoji and cue. While the
 * round is paused it shows no emoji, only the judgement cue.
 */
function withMoveJudged(
  state: RoundState,
  event: Extract<RoundEvent, { type: "moveJudged" }>,
  random: Random,
  options: FeedbackOptions,
): RoundState {
  const tally =
    state.emojiTally.move === event.move.index
      ? state.emojiTally
      : { move: event.move.index, shown: 0 };
  // A move judged while the round is paused (from poses captured before the pause, or during the
  // resume countdown) shows no emoji: the players are not dancing, and the pause menu is on show.
  const laneFree = state.phase !== "paused" && tally.shown < maxEmojiPerMove(state.players.length);
  const id = state.nextFeedbackId;
  let shown = false;
  const players = withPlayer(state.players, event.scorecard.player, (view) => {
    const { feedback, memory } = judgementFeedback(
      view.memory,
      {
        judgement: event.judgement,
        endSecs: event.move.endSecs,
        previousStreak: view.scorecard.streak,
        streak: event.scorecard.streak,
      },
      laneFree,
      random,
      options,
    );
    shown = feedback !== null;
    return {
      scorecard: event.scorecard,
      counts: { ...view.counts, [event.judgement]: view.counts[event.judgement] + 1 },
      memory,
      feedback: feedback === null ? view.feedback : { ...feedback, id },
      cue: { judgement: event.judgement, id },
      present: true,
    };
  });
  return {
    ...state,
    ...withMoveDone(state, event.move),
    players,
    nextFeedbackId: id + 1,
    emojiTally: shown ? { move: tally.move, shown: tally.shown + 1 } : tally,
  };
}

/**
 * The state after a move was unseen for one player: their scorecard, and their miss run ends.
 * They are waiting from now on, unless the last camera frame shows them already back.
 */
function withMoveUnseen(
  state: RoundState,
  event: Extract<RoundEvent, { type: "moveUnseen" }>,
): RoundState {
  const player = event.scorecard.player;
  const back = state.people.some((person) => person.player === player);
  const players = withPlayer(state.players, player, (view) => ({
    ...view,
    scorecard: event.scorecard,
    memory: afterUnseenMove(view.memory),
    present: back,
  }));
  return { ...state, ...withMoveDone(state, event.move), players };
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
    case "moveJudged":
      return withMoveJudged(state, event, random, options);
    case "moveUnseen":
      return withMoveUnseen(state, event);
    case "moveSkipped":
      return { ...state, ...withMoveDone(state, event.move) };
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
      return {
        ...state,
        people: event.people,
        latency: withLatency(state.latency, event.latencySecs),
        players: withPeopleSeen(state.players, event.people),
      };
    case "cameraStalled":
      return state.camera.kind === "failed" ? state : { ...state, camera: { kind: "stalled" } };
    case "cameraRecovered":
      return state.camera.kind === "failed" ? state : { ...state, camera: { kind: "ok" } };
    case "cameraFailed":
      return { ...state, camera: { kind: "failed", code: event.error.code }, people: [] };
  }
}
