/**
 * The dance settings (whom to follow, the mirror, how players are told apart, the webcam, the
 * dance trim) live on their own tabbed screen, opened from the lobby, so that a round starts with
 * one key (ADR 0022). This sums them up on the lobby's settings entry, and tells which of their
 * tabs need the teacher's eye, so that the entry and those tabs carry a "!" badge and the settings
 * screen opens on the first of them.
 */

import type { CameraInfo, Mirroring, PreparedChoreography } from "../ipc/contract";
import type { Identification } from "../flow/round-choice";
import type { DanceSettingsTabName, Strings, UiErrorCode } from "../i18n/strings";
import { parsePlayerName } from "../round/player-name";

/** A tab of the dance settings screen. */
export type DanceSettingsTab = DanceSettingsTabName;

/** The tabs of the dance settings screen, in order. */
export const DANCE_SETTINGS_TABS: readonly DanceSettingsTab[] = ["follow", "mirror", "players", "webcam", "trim"];

/** What the dance settings are set to. */
export interface DanceSettings {
  /** The reference dancer's name as the settings number them, or `null` with one candidate. */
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
 * The dance settings in a few words each, in the order of their tabs: whom the players follow
 * (only when the video shows several people), the mirror, how the players are told apart, what is
 * danced and the webcam.
 */
export function settingsSummary(strings: Strings, settings: DanceSettings): string[] {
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

/** The errors that only the dance trim can fix. */
const TRIM_ERRORS: ReadonlySet<UiErrorCode> = new Set<UiErrorCode>(["trimText", "invalidTrim", "noDanceSegment"]);

/** The errors that only the choice of webcam can fix. */
const WEBCAM_ERRORS: ReadonlySet<UiErrorCode> = new Set<UiErrorCode>([
  "cameraNotFound",
  "cameraUnavailable",
  "cameraFailed",
]);

/**
 * Why a tab needs the teacher's eye: something to `check` once (a choice the game made for them),
 * which is enough to have seen, or something to `fix`, which stays until it is fixed.
 */
export type Attention = "check" | "fix";

/**
 * The tabs of the dance settings that need the teacher's eye, and why:
 * - whom to follow, to check: a video prepared for the first time that shows several people, or
 *   choices a re-analysis could not carry over;
 * - the dance trim, to fix: no dance segment found, or an error only the trim fixes;
 * - the dance trim, to check: `resting` players, at those indices from 0 (see
 *   `restingPlayers`), whose dancer does not dance inside the trim, so that they would rest for
 *   the whole round;
 * - the webcam, to fix: no webcam found, or an error only the webcam fixes.
 */
export function tabsNeedingAttention(
  prepared: PreparedChoreography,
  cameras: readonly CameraInfo[] | null,
  error: UiErrorCode | null,
  resting: readonly number[] = [],
): ReadonlyMap<DanceSettingsTab, Attention> {
  const attention = new Map<DanceSettingsTab, Attention>();
  const carried = prepared.carriedOver;
  if (
    (!prepared.fromStore && carried === null && prepared.candidates.length >= 2) ||
    (carried !== null &&
      (!carried.referenceDancer || carried.joinsDropped > 0 || carried.playerDancersDropped > 0))
  ) {
    attention.set("follow", "check");
  }
  if (cameras?.length === 0 || (error !== null && WEBCAM_ERRORS.has(error))) {
    attention.set("webcam", "fix");
  }
  if (prepared.danceSegments.length === 0 || (error !== null && TRIM_ERRORS.has(error))) {
    attention.set("trim", "fix");
  } else if (resting.length > 0) {
    attention.set("trim", "check");
  }
  return attention;
}

/**
 * The tabs that carry a "!" badge: those with something to fix, and those with something to check
 * that the teacher has not opened yet (`seen`).
 */
export function badgedTabs(
  attention: ReadonlyMap<DanceSettingsTab, Attention>,
  seen: ReadonlySet<DanceSettingsTab>,
): Set<DanceSettingsTab> {
  return new Set(
    [...attention].filter(([tab, why]) => why === "fix" || !seen.has(tab)).map(([tab]) => tab),
  );
}

/**
 * The warning for the teacher when the round would have resting players (the players at the
 * `resting` indices, from 0, see `restingPlayers`), each called by the name typed for them in
 * `typedNames` or else "Player n": in full for the note on the trim tab, or in one `short` line
 * for the lobby. `""` when there are none.
 */
export function restingWarning(
  strings: Strings,
  resting: readonly number[],
  typedNames: readonly string[],
  short = false,
): string {
  if (resting.length === 0) {
    return "";
  }
  const names = resting.map((index) => {
    const typed = parsePlayerName(typedNames[index] ?? "");
    return typed.ok ? typed.name : strings.player(index + 1);
  });
  return short ? strings.restingPlayersShort(names) : strings.restingPlayersWarning(names);
}
