/**
 * When the round screen shows a judgement emoji. An emoji on every move of every player stops
 * meaning anything, so only **notable moments** get one, at the **emoji pace**; every other
 * judgement gets a light judgement cue instead (see `view/round-view.ts`).
 *
 * Notable moments, from the most to the least important:
 *
 * - `streakMilestone`: the streak reached a streak milestone (5, 10, 20);
 * - `comeback`: a GOOD or better right after `COMEBACK_AFTER_MISSES` misses in a row or more;
 * - `missRun`: the `MISS_RUN_LENGTH`-th miss in a row, shown with the 💩, once per miss run;
 * - `perfect`: a PERFECT.
 *
 * The emoji pace:
 *
 * - a player gets an emoji at least `MIN_EMOJI_GAP_SECS` of playback after their last one,
 *   measured at the end of the moves; streak milestones are rare and earned, so they skip it;
 * - at most `maxEmojiPerMove(players)` lanes show an emoji on the same move, first come, first
 *   served in player order, so that the lanes never burst all at once.
 *
 * A player the camera does not see gets no judgement at all (the move is unseen), so never an
 * emoji or a 💩; an unseen move also ends their miss run, so a player who comes back starts
 * afresh. The policy is pure: the same inputs and random numbers give the same result.
 */

import type { Judgement } from "../ipc/contract";
import { COMEBACK_EMOJI, JUDGEMENT_EMOJI, MISS_RUN_EMOJI, pickEmoji, type Random } from "./emoji";
import { reachedStreakMilestone } from "./streak";

/** A judgement worth an emoji. */
export type NotableMoment = "streakMilestone" | "comeback" | "missRun" | "perfect";

/** The notable moments, from the most to the least important. */
export const NOTABLE_MOMENTS: readonly NotableMoment[] = [
  "streakMilestone",
  "comeback",
  "missRun",
  "perfect",
];

/** How many moves in a row a player must miss for the miss run emoji to show. */
export const MISS_RUN_LENGTH = 3;

/** How many misses in a row a GOOD or better must follow to be a comeback. */
export const COMEBACK_AFTER_MISSES = 2;

/** The least playback, in seconds, between two emoji of the same player. */
export const MIN_EMOJI_GAP_SECS = 3;

/**
 * The most lanes that show an emoji on the same move: half the players, rounded up. One player
 * alone, or one of two, never has to share; three or four players never all burst at once.
 */
export function maxEmojiPerMove(players: number): number {
  if (!Number.isFinite(players) || players <= 1) {
    return 1;
  }
  return Math.ceil(Math.min(players, 4) / 2);
}

/** What the feedback of one player remembers between judgements. */
export interface FeedbackMemory {
  /** The emoji shown last, so that it is not shown twice in a row. */
  readonly lastEmoji: string | undefined;
  /** When the last emoji was shown: the end of its move, in seconds of the video. */
  readonly lastEmojiAtSecs: number | null;
  /** The moves missed in a row since the last other judgement or unseen move. */
  readonly missRun: number;
  /** Whether the current miss run already showed the miss run emoji. */
  readonly missRunShown: boolean;
}

/** The memory of a player who has not been judged yet. */
export const FRESH_FEEDBACK_MEMORY: FeedbackMemory = {
  lastEmoji: undefined,
  lastEmojiAtSecs: null,
  missRun: 0,
  missRunShown: false,
};

/** A judged move, as the feedback sees it. */
export interface JudgedMove {
  readonly judgement: Judgement;
  /** The end of the move, in seconds of the video: where the emoji pace is measured. */
  readonly endSecs: number;
  /** The player's streak before the move. */
  readonly previousStreak: number;
  /** The player's streak with the move. */
  readonly streak: number;
}

/** A judgement emoji to show. */
export interface Feedback {
  readonly judgement: Judgement;
  readonly emoji: string;
  /** Why it is shown. */
  readonly moment: NotableMoment;
}

/** What can be changed about the policy; the defaults come from this module. */
export interface FeedbackOptions {
  readonly emoji: Readonly<Record<Judgement, readonly string[]>>;
  readonly comebackEmoji: readonly string[];
  /** A whole number from 1; anything else never completes a miss run. */
  readonly missRunLength: number;
  readonly missRunEmoji: string;
  /** A whole number from 1; anything else never makes a comeback. */
  readonly comebackAfterMisses: number;
  readonly minEmojiGapSecs: number;
}

/** The feedback options of this module. */
export const DEFAULT_FEEDBACK_OPTIONS: FeedbackOptions = {
  emoji: JUDGEMENT_EMOJI,
  comebackEmoji: COMEBACK_EMOJI,
  missRunLength: MISS_RUN_LENGTH,
  missRunEmoji: MISS_RUN_EMOJI,
  comebackAfterMisses: COMEBACK_AFTER_MISSES,
  minEmojiGapSecs: MIN_EMOJI_GAP_SECS,
};

/** Whether `count` is a whole number from 1 that `reached` has reached. */
function reaches(reached: number, count: number): boolean {
  return Number.isInteger(count) && count >= 1 && reached >= count;
}

/**
 * The notable moment of `move` for a player who remembers `memory`, the most important one
 * when there are several, or `null` for an ordinary judgement.
 */
export function notableMoment(
  memory: FeedbackMemory,
  move: JudgedMove,
  options: FeedbackOptions = DEFAULT_FEEDBACK_OPTIONS,
): NotableMoment | null {
  const { judgement } = move;
  if (reachedStreakMilestone(move.previousStreak, move.streak) !== null) {
    return "streakMilestone";
  }
  const goodOrBetter = judgement === "perfect" || judgement === "good";
  if (goodOrBetter && reaches(memory.missRun, options.comebackAfterMisses)) {
    return "comeback";
  }
  if (
    judgement === "miss" &&
    !memory.missRunShown &&
    reaches(memory.missRun + 1, options.missRunLength)
  ) {
    return "missRun";
  }
  return judgement === "perfect" ? "perfect" : null;
}

/** Whether the emoji pace lets the player show the emoji of `moment` at `endSecs`. */
export function withinPace(
  memory: FeedbackMemory,
  moment: NotableMoment,
  endSecs: number,
  options: FeedbackOptions = DEFAULT_FEEDBACK_OPTIONS,
): boolean {
  if (moment === "streakMilestone" || memory.lastEmojiAtSecs === null) {
    return true;
  }
  // Not a number (a garbled move) never passes, so it never shows an emoji.
  return endSecs - memory.lastEmojiAtSecs >= options.minEmojiGapSecs;
}

/** The emoji of `moment`, avoiding the one shown last. */
function emojiOf(
  moment: NotableMoment,
  judgement: Judgement,
  memory: FeedbackMemory,
  random: Random,
  options: FeedbackOptions,
): string {
  switch (moment) {
    case "missRun":
      return options.missRunEmoji;
    case "comeback":
      return pickEmoji(options.comebackEmoji, memory.lastEmoji, random);
    case "streakMilestone":
    case "perfect":
      return pickEmoji(options.emoji[judgement], memory.lastEmoji, random);
  }
}

/**
 * The emoji to show for `move`, or `null`, and the memory to keep for the next judgement.
 *
 * `laneFree` tells whether fewer than `maxEmojiPerMove` lanes showed an emoji on this move so
 * far. A notable moment shows an emoji when the lane is free and the emoji pace allows it; a
 * miss run whose emoji could not show tries again on its next miss.
 */
export function judgementFeedback(
  memory: FeedbackMemory,
  move: JudgedMove,
  laneFree: boolean,
  random: Random,
  options: FeedbackOptions = DEFAULT_FEEDBACK_OPTIONS,
): { feedback: Feedback | null; memory: FeedbackMemory } {
  const missed = move.judgement === "miss";
  const missRun = missed ? memory.missRun + 1 : 0;
  const moment = notableMoment(memory, move, options);
  const shows = moment !== null && laneFree && withinPace(memory, moment, move.endSecs, options);
  const missRunShown = missed && (memory.missRunShown || (shows && moment === "missRun"));
  if (!shows) {
    return { feedback: null, memory: { ...memory, missRun, missRunShown } };
  }
  const emoji = emojiOf(moment, move.judgement, memory, random, options);
  return {
    feedback: { judgement: move.judgement, emoji, moment },
    memory: {
      lastEmoji: emoji,
      lastEmojiAtSecs: Number.isFinite(move.endSecs) ? move.endSecs : memory.lastEmojiAtSecs,
      missRun,
      missRunShown,
    },
  };
}

/** The memory after an unseen move: the miss run ends, the emoji pace goes on. */
export function afterUnseenMove(memory: FeedbackMemory): FeedbackMemory {
  return memory.missRun === 0 && !memory.missRunShown
    ? memory
    : { ...memory, missRun: 0, missRunShown: false };
}
