/**
 * What the teacher chooses on the ready screen, and the `start_round` request it makes.
 */

import { MAX_PLAYERS, type DanceTrim, type StartRoundRequest } from "../ipc/contract";

/** The choices of the ready screen, as typed. */
export interface RoundChoice {
  /** A camera index from `list_cameras`, or `null` for the engine's default. */
  readonly cameraIndex: number | null;
  /** How many players dance, from 1 to `MAX_PLAYERS`, each in their own zone. */
  readonly players: number;
  /** The dance trim start as typed (`m:ss`, `h:mm:ss` or seconds), or `""`. */
  readonly trimStart: string;
  /** The dance trim end as typed, or `""`. */
  readonly trimEnd: string;
  /** Whether players copy the reference like a mirror. */
  readonly mirrored: boolean;
}

/** The choices before the teacher changes anything. */
export const DEFAULT_ROUND_CHOICE: RoundChoice = {
  cameraIndex: null,
  players: 1,
  trimStart: "",
  trimEnd: "",
  mirrored: false,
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

/** The `start_round` request for `choice`, or `undefined` when a typed time cannot be read. */
export function startRoundRequest(choice: RoundChoice): StartRoundRequest | undefined {
  const startSecs = parseTime(choice.trimStart);
  const endSecs = parseTime(choice.trimEnd);
  if (startSecs === undefined || endSecs === undefined) {
    return undefined;
  }
  const request: StartRoundRequest = {
    players: playerCount(choice.players),
    settings: { mirroring: choice.mirrored ? "mirrored" : "asIs" },
  };
  if (choice.cameraIndex !== null) {
    request.cameraIndex = choice.cameraIndex;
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
