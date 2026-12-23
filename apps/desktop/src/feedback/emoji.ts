/**
 * How judgements look on the projector: big emoji instead of words, picked at random within
 * each level so that the round stays lively. Everything here is meant to be easy to edit.
 *
 * A miss is shown with gentle irony about the *move*, never about the player.
 */

import type { Judgement } from "../ipc/contract";

/** The emoji a judgement may be shown with, by level. Each list needs at least one emoji. */
export const JUDGEMENT_EMOJI: Readonly<Record<Judgement, readonly string[]>> = {
  perfect: ["🤩", "🔥", "🚀", "🏆", "🌟"],
  good: ["😎", "💪", "👍", "✨"],
  ok: ["🙂", "👌", "😅"],
  miss: ["🐢", "🦥", "🥔", "🧊", "🤖", "🙈"],
};

/** The emoji that stands for each level on the results screen. */
export const LEVEL_EMOJI: Readonly<Record<Judgement, string>> = {
  perfect: "🤩",
  good: "😎",
  ok: "🙂",
  miss: "🐢",
};

/** The levels from best to worst, as the results screen lists them. */
export const JUDGEMENT_LEVELS: readonly Judgement[] = ["perfect", "good", "ok", "miss"];

/** How many moves in a row a player must miss for the miss run emoji to show. */
export const MISS_RUN_LENGTH = 3;

/** Shown instead of a miss emoji when a player completes a miss run. */
export const MISS_RUN_EMOJI = "💩";

/** Shown next to the streak. */
export const STREAK_EMOJI = "🔥";

/** A source of random numbers in [0, 1), like `Math.random`. Injected so that tests are repeatable. */
export type Random = () => number;

/**
 * Picks one of `choices` at random, avoiding `previous` when there is anything else to pick.
 * An out-of-range random number is clamped, so a bad source cannot pick outside the list.
 */
export function pickEmoji(
  choices: readonly string[],
  previous: string | undefined,
  random: Random,
): string {
  const others = choices.filter((choice) => choice !== previous);
  const pool = others.length > 0 ? others : choices;
  if (pool.length === 0) {
    throw new Error("there is no emoji to pick from");
  }
  const drawn = random();
  const fraction = Number.isFinite(drawn) ? Math.min(Math.max(drawn, 0), 1) : 0;
  const index = Math.min(Math.floor(fraction * pool.length), pool.length - 1);
  return pool[index] as string;
}

/** What the feedback of one player remembers between judgements. */
export interface FeedbackMemory {
  /** The emoji shown last, so that it is not shown twice in a row. */
  readonly lastEmoji: string | undefined;
  /** The moves missed in a row since the last other judgement or completed miss run. */
  readonly missRun: number;
}

/** The memory of a player who has not been judged yet. */
export const FRESH_FEEDBACK_MEMORY: FeedbackMemory = { lastEmoji: undefined, missRun: 0 };

/** How a judgement is shown. */
export interface Feedback {
  readonly judgement: Judgement;
  readonly emoji: string;
  /** Whether this miss completed a miss run, and the miss run emoji is shown. */
  readonly missRunCompleted: boolean;
}

/** What can be changed about feedback; the defaults come from this module. */
export interface FeedbackOptions {
  readonly emoji: Readonly<Record<Judgement, readonly string[]>>;
  /** A whole number from 1; anything else never completes a miss run. */
  readonly missRunLength: number;
  readonly missRunEmoji: string;
}

/** The feedback options of this module. */
export const DEFAULT_FEEDBACK_OPTIONS: FeedbackOptions = {
  emoji: JUDGEMENT_EMOJI,
  missRunLength: MISS_RUN_LENGTH,
  missRunEmoji: MISS_RUN_EMOJI,
};

/**
 * The feedback for `judgement`, and the memory to keep for the next one.
 *
 * Every miss adds to the miss run; any other judgement ends it. When the miss run reaches the
 * miss run length, the miss run emoji is shown and the miss run starts again from zero, so that
 * it shows again after as many more misses.
 */
export function judgementFeedback(
  memory: FeedbackMemory,
  judgement: Judgement,
  random: Random,
  options: FeedbackOptions = DEFAULT_FEEDBACK_OPTIONS,
): { feedback: Feedback; memory: FeedbackMemory } {
  const missRun = judgement === "miss" ? memory.missRun + 1 : 0;
  const length = options.missRunLength;
  const missRunCompleted =
    judgement === "miss" && Number.isInteger(length) && length >= 1 && missRun >= length;
  const emoji = missRunCompleted
    ? options.missRunEmoji
    : pickEmoji(options.emoji[judgement], memory.lastEmoji, random);
  return {
    feedback: { judgement, emoji, missRunCompleted },
    memory: { lastEmoji: emoji, missRun: missRunCompleted ? 0 : missRun },
  };
}
