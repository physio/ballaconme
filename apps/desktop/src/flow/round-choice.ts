/**
 * What the teacher chooses on the ready screen for each round, and the `start_round` request it
 * makes. The reference mirroring is not here: it belongs to the choreography, and the engine
 * keeps it (`select_reference_mirroring`).
 */

import {
  BIB_COLOURS,
  MAX_PLAYERS,
  type BibColour,
  type DanceTrim,
  type StartRoundRequest,
} from "../ipc/contract";

/** How the players are told apart: by the column they dance in, or by the colour of their bib. */
export type Identification = "zones" | "bibs";

/**
 * Whom the players follow, as the teacher chose: each their own dancer, by a dancer line-up (the
 * `trackId` of the candidate each player follows, from player 1); everyone the reference dancer
 * (`"same"`); or `null`, not chosen, so that each player follows their own dancer, as proposed,
 * when the video shows several dancers and several players dance (see `followsOwnDancers`).
 */
export type DancerChoice = readonly number[] | "same" | null;

/** The choices of the ready screen, as typed. */
export interface RoundChoice {
  /** A camera index from `list_cameras`, or `null` for the engine's default. */
  readonly cameraIndex: number | null;
  /** How many players dance, from 1 to `MAX_PLAYERS`, each in their own zone. */
  readonly players: number;
  /** How the players are told apart. */
  readonly identification: Identification;
  /**
   * The bib colour of each possible player, from player 1: `MAX_PLAYERS` different colours, of
   * which the first `players` are used when the players are told apart by bib.
   */
  readonly bibs: readonly BibColour[];
  /**
   * The player name typed for each possible player, from player 1: `MAX_PLAYERS` texts, of which
   * the first `players` are used; `""` for a player without one. Kept in memory only, and never
   * part of the `start_round` request.
   */
  readonly names: readonly string[];
  /**
   * Whom the players follow: the dancer line-up when each player follows their own dancer, at
   * least one per player who dances; `"same"` when the teacher chose that everyone follows the
   * reference dancer; `null` when they did not choose.
   */
  readonly dancers: DancerChoice;
  /** The dance trim start as typed (`m:ss`, `h:mm:ss` or seconds), or `""`. */
  readonly trimStart: string;
  /** The dance trim end as typed, or `""`. */
  readonly trimEnd: string;
}

/** The choices before the teacher changes anything. */
export const DEFAULT_ROUND_CHOICE: RoundChoice = {
  cameraIndex: null,
  players: 1,
  identification: "zones",
  bibs: ["red", "blue", "yellow", "green"],
  names: ["", "", "", ""],
  dancers: null,
  trimStart: "",
  trimEnd: "",
};

/**
 * A typed time in seconds: `90`, `1:30`, `1:30.5` or `1:01:30`; a decimal comma is accepted.
 * `null` when empty, `undefined` when it cannot be read.
 */
export function parseTime(text: string): number | null | undefined {
  const trimmed = text.trim().replace(",", ".");
  if (trimmed === "") {
    return null;
  }
  const parts = trimmed.split(":");
  if (parts.length > 3) {
    return undefined;
  }
  const last = parts.length - 1;
  let seconds = 0;
  for (const [index, part] of parts.entries()) {
    const pattern = index === last ? /^\d+(\.\d+)?$/ : /^\d+$/;
    if (!pattern.test(part)) {
      return undefined;
    }
    const value = Number(part);
    if (index > 0 && value >= 60) {
      return undefined;
    }
    seconds = seconds * 60 + value;
  }
  return seconds;
}

/** The numbers of players to choose from: 1 to `MAX_PLAYERS`. */
export const PLAYER_COUNTS: readonly number[] = Array.from({ length: MAX_PLAYERS }, (_, index) => index + 1);

/** `players` as a number of players: a whole number from 1 to `MAX_PLAYERS`, else 1. */
export function playerCount(players: number): number {
  return Number.isInteger(players) && players >= 1 && players <= MAX_PLAYERS ? players : 1;
}

/**
 * `bibs` made valid: `MAX_PLAYERS` different bib colours, keeping each colour in its place the
 * first time it appears and filling the rest with the unused colours in palette order.
 */
export function bibColours(bibs: readonly string[]): BibColour[] {
  const kept: (BibColour | null)[] = Array.from({ length: MAX_PLAYERS }, (_, index) => {
    const colour = bibs[index];
    const known = BIB_COLOURS.find((bib) => bib === colour);
    return known !== undefined && bibs.indexOf(known) === index ? known : null;
  });
  const unused = BIB_COLOURS.filter((colour) => !kept.includes(colour));
  return kept.map((colour) => colour ?? (unused.shift() as BibColour));
}

/**
 * The bib colours with `colour` given to the player at `index`. The player who wore it before
 * gets the colour `index` had, so that every player keeps a colour of their own.
 */
export function withBib(bibs: readonly BibColour[], index: number, colour: BibColour): BibColour[] {
  const valid = bibColours(bibs);
  if (!Number.isInteger(index) || index < 0 || index >= valid.length) {
    return valid;
  }
  const previous = valid[index] as BibColour;
  return valid.map((bib, at) => (at === index ? colour : bib === colour ? previous : bib));
}

/**
 * The bib colours the player at `index` may step to, in palette order: their own, and those no
 * other of the first `players` players wears. Stepping through them never takes a colour away from
 * another player who dances; the colour of a player who does not dance is free (`withBib` gives
 * them the one left). Empty for a player who does not exist.
 */
export function freeBibs(bibs: readonly BibColour[], index: number, players: number): BibColour[] {
  const valid = bibColours(bibs);
  if (!Number.isInteger(index) || index < 0 || index >= valid.length) {
    return [];
  }
  const dancing = valid.slice(0, Math.max(playerCount(players), index + 1));
  return BIB_COLOURS.filter((colour) => colour === valid[index] || !dancing.includes(colour));
}

/**
 * The `start_round` request for `choice`, or `undefined` when a typed time cannot be read.
 * Player names are never part of it: the engine knows players by number. The dancer line-up is,
 * for two players or more, even when every player follows one dancer, so that the engine keeps
 * that choice: `"same"` gives every player `referenceDancer`. Without one (not chosen), the engine
 * forgets the line-up it kept.
 */
export function startRoundRequest(
  choice: RoundChoice,
  referenceDancer?: number,
): StartRoundRequest | undefined {
  const startSecs = parseTime(choice.trimStart);
  const endSecs = parseTime(choice.trimEnd);
  if (startSecs === undefined || endSecs === undefined) {
    return undefined;
  }
  const players = playerCount(choice.players);
  const request: StartRoundRequest = { players };
  if (choice.identification === "bibs") {
    request.bibs = bibColours(choice.bibs).slice(0, players);
  }
  if (choice.cameraIndex !== null) {
    request.cameraIndex = choice.cameraIndex;
  }
  const dancers =
    choice.dancers === "same"
      ? referenceDancer === undefined
        ? undefined
        : Array.from({ length: players }, () => referenceDancer)
      : choice.dancers?.slice(0, players);
  if (dancers !== undefined && players >= 2 && dancers.length === players) {
    request.dancers = dancers;
  }
  if (startSecs !== null || endSecs !== null) {
    const trim: DanceTrim = {};
    if (startSecs !== null) {
      trim.startSecs = startSecs;
    }
    if (endSecs !== null) {
      trim.endSecs = endSecs;
    }
    request.trim = trim;
  }
  return request;
}
