/**
 * Keys of the round screen. F11 (full screen) is in `fullscreen.ts`; during a round Escape
 * pauses instead of leaving full screen, as in classic video games.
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
