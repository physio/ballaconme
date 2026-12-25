/**
 * Keys of the round screen. F11 (full screen) is in `fullscreen.ts`; during a round Escape
 * pauses, as in classic video games, and it never leaves full screen anywhere (ADR 0027).
 */

import type { PauseKey } from "../flow/pause-menu";

/** What a key press asks of a round, if anything: a pause key, or the developer overlay. */
export type RoundKeyCommand = PauseKey | "toggleDeveloperOverlay";

/**
 * The round command of a key press: Space and Escape act on the pause (see `pauseKeyAction`),
 * F3 shows or hides the developer overlay; anything else is ignored.
 */
export function roundKeyCommand(
  event: Pick<KeyboardEvent, "key" | "altKey" | "ctrlKey" | "metaKey" | "repeat">,
): RoundKeyCommand | undefined {
  if (event.altKey || event.ctrlKey || event.metaKey || event.repeat) {
    return undefined;
  }
  switch (event.key) {
    case " ":
    case "Spacebar":
      return "space";
    case "Escape":
    case "Esc":
      return "escape";
    case "F3":
      return "toggleDeveloperOverlay";
    default:
      return undefined;
  }
}

/**
 * Whether a key press skips "Fine!" at the end of a round (ADR 0023): Enter, Space or Escape,
 * without a modifier. A held key's repeats do not, so that a key held at the end of the dance
 * does not race through the results.
 */
export function skipsFinish(
  event: Pick<KeyboardEvent, "key" | "altKey" | "ctrlKey" | "metaKey" | "repeat">,
): boolean {
  if (event.altKey || event.ctrlKey || event.metaKey || event.repeat) {
    return false;
  }
  return ["Enter", " ", "Spacebar", "Escape", "Esc"].includes(event.key);
}
