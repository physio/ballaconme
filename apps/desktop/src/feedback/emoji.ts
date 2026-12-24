/**
 * How judgements look on the projector: big emoji instead of words, picked at random within
 * each level so that the round stays lively. Everything here is meant to be easy to edit. When
 * an emoji shows at all is decided by `emoji-policy.ts`.
 *
 * A miss is shown with gentle irony about the *move*, never about the player.
 */

import type { Judgement } from "../ipc/contract";
import type { FunTitle } from "../round/fun-title";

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

/** Shown when a player completes a miss run (see `emoji-policy.ts`). */
export const MISS_RUN_EMOJI = "💩";

/** Shown when a player makes a comeback: a GOOD or better after a few misses. */
export const COMEBACK_EMOJI: readonly string[] = ["🙌", "🎉", "🦸", "💥"];

/** Shown, quietly, in the lane of a player the camera does not see. */
export const WAITING_EMOJI = "👀";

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

/**
 * How big the judgement emoji are, by the number of players: large with one or two players,
 * smaller with three and smaller still with four, so that each fits its lane and leaves the
 * dancer in view.
 */
export type JudgementSize = "large" | "medium" | "small";

/** The judgement emoji size for a round of `players` players. */
export function judgementSize(players: number): JudgementSize {
  if (!Number.isFinite(players) || players <= 2) {
    return "large";
  }
  return players === 3 ? "medium" : "small";
}

/** Shown with the winner, or the players who share the win. */
export const WINNER_EMOJI = "🏆";

/** The medals of the first three places in the ranking. */
export const PLACE_MEDALS: readonly string[] = ["🥇", "🥈", "🥉"];

/** The medal of `place`, from 1, or `undefined` from the fourth place on. */
export function placeMedal(place: number): string | undefined {
  return Number.isInteger(place) && place >= 1 ? PLACE_MEDALS[place - 1] : undefined;
}

/** The emoji shown with each fun title. */
export const FUN_TITLE_EMOJI: Readonly<Record<FunTitle, string>> = {
  flawless: "💎",
  onFire: "🔥",
  rhythmStar: "🌟",
  smoothMover: "😎",
  stepByStep: "👣",
  fullOfEnergy: "⚡",
  warmedUp: "🙌",
};
