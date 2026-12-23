/**
 * Player names: the name or nickname the teacher may type for each player before a round.
 *
 * The players are minors, so player names live in the UI's memory only: they are never stored,
 * logged or sent to the engine, which knows players by number.
 */

import { MAX_PLAYERS } from "../ipc/contract";

/** The most characters a player name holds, as people see them: an emoji counts as one. */
export const MAX_PLAYER_NAME_LENGTH = 20;

/** A valid player name: cleaned, from 1 to `MAX_PLAYER_NAME_LENGTH` characters. */
export type PlayerName = string & { readonly __brand: "PlayerName" };

/** Why typed text is not a player name. */
export type PlayerNameProblem = "empty" | "tooLong";

/** A player name read from typed text, or why it is not one. */
export type PlayerNameResult =
  | { readonly ok: true; readonly name: PlayerName }
  | { readonly ok: false; readonly problem: PlayerNameProblem };

/** The joiner that glues emoji sequences together, such as 👩‍💻: kept. */
const ZERO_WIDTH_JOINER = "\u200d";

/** Control and invisible formatting characters, such as tabs, newlines and direction overrides. */
const INVISIBLE = /[\p{Cc}\p{Cf}]/gu;

const segmenter = new Intl.Segmenter(undefined, { granularity: "grapheme" });

/** The characters of `text` as people see them: a flag or a family emoji is one. */
function characters(text: string): string[] {
  return Array.from(segmenter.segment(text), (segment) => segment.segment);
}

/**
 * `text` without invisible characters (except the emoji joiner), with every run of white space
 * made a single space and none at the ends.
 */
export function cleanPlayerName(text: string): string {
  return text
    .replace(/[\t\n\v\f\r]/g, " ")
    .replace(INVISIBLE, (character) => (character === ZERO_WIDTH_JOINER ? character : ""))
    .replace(/\s+/gu, " ")
    .trim();
}

/** How many characters `text` has, as people see them. */
export function playerNameLength(text: string): number {
  return characters(text).length;
}

/** Reads a player name from typed text, cleaning it first. */
export function parsePlayerName(text: string): PlayerNameResult {
  const cleaned = cleanPlayerName(text);
  if (cleaned === "") {
    return { ok: false, problem: "empty" };
  }
  if (playerNameLength(cleaned) > MAX_PLAYER_NAME_LENGTH) {
    return { ok: false, problem: "tooLong" };
  }
  return { ok: true, name: cleaned as PlayerName };
}

/**
 * `text` cut to the characters a player name may hold, counting only those that stay once it is
 * cleaned, so that the name field never holds more than fits while the teacher types. Spaces are
 * kept as typed, so that a space between two words can be typed.
 */
export function clipPlayerName(text: string): string {
  let clipped = "";
  for (const character of characters(text)) {
    const longer = clipped + character;
    if (playerNameLength(cleanPlayerName(longer)) > MAX_PLAYER_NAME_LENGTH) {
      break;
    }
    clipped = longer;
  }
  return clipped;
}

/**
 * The player names of a round of `players` players from the texts typed for each of them, by
 * player index: `null` for a player whose field is empty, who is then called "Player n".
 * `undefined` when a name is too long. Texts typed for players beyond `players` do not count.
 */
export function playerNames(
  typed: readonly string[],
  players: number,
): (PlayerName | null)[] | undefined {
  const count = Number.isInteger(players) ? Math.min(Math.max(players, 1), MAX_PLAYERS) : 1;
  const names: (PlayerName | null)[] = [];
  for (let index = 0; index < count; index += 1) {
    const result = parsePlayerName(typed[index] ?? "");
    if (result.ok) {
      names.push(result.name);
    } else if (result.problem === "empty") {
      names.push(null);
    } else {
      return undefined;
    }
  }
  return names;
}

/** What a player is called: their name, or `fallback` (such as "Player 2") without one. */
export function playerLabel(name: PlayerName | null | undefined, fallback: string): string {
  return name ?? fallback;
}
