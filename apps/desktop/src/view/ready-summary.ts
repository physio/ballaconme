/**
 * The ready screen keeps its rarely changed settings (whom to follow, the mirror, how players are
 * told apart, the webcam, the dance trim) folded under "Altre impostazioni", so that a round
 * starts with one click. This sums them up on the folded line, and tells when they need the
 * teacher's eye, so that the screen unfolds them by itself.
 */

import type { CameraInfo, Mirroring, PreparedChoreography } from "../ipc/contract";
import type { Identification } from "../flow/round-choice";
import type { Strings, UiErrorCode } from "../i18n/strings";
import { parsePlayerName } from "../round/player-name";

/** What the folded settings are set to. */
export interface FoldedSettings {
  /** The reference dancer's name as the ready screen numbers them, or `null` with one candidate. */
  readonly referenceName: string | null;
  /** Whether each player follows their own dancer. */
  readonly ownDancers: boolean;
  readonly mirroring: Mirroring;
  readonly identification: Identification;
  readonly trimStart: string;
  readonly trimEnd: string;
  /** The chosen webcam's name, or `null` when there is no choice to show. */
  readonly cameraName: string | null;
}

/**
 * The folded settings in a few words each, in the order the teacher meets them: whom the players
 * follow (only when the video shows several people), the mirror, how the players are told apart,
 * what is danced and the webcam.
 */
export function foldedSummary(strings: Strings, settings: FoldedSettings): string[] {
  const parts: string[] = [];
  if (settings.ownDancers) {
    parts.push(strings.ownDancers);
  } else if (settings.referenceName !== null && settings.referenceName !== "") {
    parts.push(strings.followsSummary(settings.referenceName));
  }
  parts.push(strings.libraryMirror(settings.mirroring === "mirrored"));
  parts.push(settings.identification === "bibs" ? strings.bibsSummary : strings.zonesSummary);
  const start = settings.trimStart.trim();
  const end = settings.trimEnd.trim();
  parts.push(start === "" && end === "" ? strings.wholeVideo : strings.trimSummary(start, end));
  if (settings.cameraName !== null && settings.cameraName.trim() !== "") {
    parts.push(settings.cameraName.trim());
  }
  return parts;
}

/** The errors that only a folded setting can fix: the dance trim or the webcam. */
const FOLDED_ERRORS: ReadonlySet<UiErrorCode> = new Set<UiErrorCode>([
  "trimText",
  "invalidTrim",
  "noDanceSegment",
  "cameraNotFound",
  "cameraUnavailable",
  "cameraFailed",
]);

/**
 * Whether the folded settings need the teacher's eye, so that the ready screen unfolds them:
 * - a video prepared for the first time that shows several people: whom to follow;
 * - choices a re-analysis could not carry over;
 * - no dance segment found: the dance trim must be set;
 * - resting players: the dance trim leaves some players' dancers without any dancing;
 * - no webcam found;
 * - an error that only a folded setting fixes.
 */
export function foldedNeedAttention(
  prepared: PreparedChoreography,
  cameras: readonly CameraInfo[] | null,
  error: UiErrorCode | null,
  resting: readonly number[] = [],
): boolean {
  const carried = prepared.carriedOver;
  return (
    (!prepared.fromStore && carried === null && prepared.candidates.length >= 2) ||
    (carried !== null &&
      (!carried.referenceDancer || carried.joinsDropped > 0 || carried.playerDancersDropped > 0)) ||
    prepared.danceSegments.length === 0 ||
    resting.length > 0 ||
    cameras?.length === 0 ||
    (error !== null && FOLDED_ERRORS.has(error))
  );
}

/**
 * The warning for the teacher when the round would have resting players (the players at the
 * `resting` indices, from 0, see `restingPlayers`), each called by the name typed for them in
 * `typedNames` or else "Player n"; `""` when there are none.
 */
export function restingWarning(
  strings: Strings,
  resting: readonly number[],
  typedNames: readonly string[],
): string {
  if (resting.length === 0) {
    return "";
  }
  const names = resting.map((index) => {
    const typed = parsePlayerName(typedNames[index] ?? "");
    return typed.ok ? typed.name : strings.player(index + 1);
  });
  return strings.restingPlayersWarning(names);
}
