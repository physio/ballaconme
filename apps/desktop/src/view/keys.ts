/**
 * Keys of the round screen. F11 (full screen) is in `fullscreen.ts`; during a round Escape
 * pauses, as in classic video games, and it never leaves full screen anywhere (ADR 0027).
 *
 * A presentation remote (a clicker) is a keyboard with a few keys: PageDown and PageUp (or the
 * arrows), often F5 or Shift+F5 and Escape (start and stop the slide show), and B or "." (blank
 * screen). They drive the game too (ADR 0026): PageDown and F5 act like Space, PageUp, B and "."
 * like Escape during a round; elsewhere PageDown and PageUp still switch pages and tabs, and where
 * a screen has none, PageDown confirms and PageUp goes back (`pageKeyFallback`).
 */

import type { PauseKey } from "../flow/pause-menu";
import type { Screen } from "../flow/app-flow";
import type { KeyPress } from "./navigation";

/** What a key press asks of a round, if anything: a pause key, or the developer overlay. */
export type RoundKeyCommand = PauseKey | "toggleDeveloperOverlay";

/**
 * The round command of a key press: Space and Escape act on the pause (see `pauseKeyAction`),
 * F3 shows or hides the developer overlay; anything else is ignored. A presentation remote's keys
 * act on the pause too: PageDown and F5 (its "next" and "start the slide show") as Space, PageUp
 * (its "previous") and B or "." (its "blank screen") as Escape, so that it pauses, resumes and
 * leaves the quit question.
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
    case "PageDown":
    case "F5":
      return "space";
    case "Escape":
    case "Esc":
    case "PageUp":
    case "b":
    case "B":
    case ".":
      return "escape";
    case "F3":
      return "toggleDeveloperOverlay";
    default:
      return undefined;
  }
}

/** The keys that skip "Fine!": Enter, Space, Escape, and a presentation remote's keys. */
const FINISH_KEYS = ["Enter", " ", "Spacebar", "Escape", "Esc", "PageDown", "PageUp", "F5", "b", "B", "."];

/**
 * Whether a key press skips "Fine!" at the end of a round (ADR 0023): Enter, Space or Escape, or
 * a presentation remote's PageDown, PageUp, F5, B or ".", without a modifier. A held key's repeats
 * do not, so that a key held at the end of the dance does not race through the results.
 */
export function skipsFinish(
  event: Pick<KeyboardEvent, "key" | "altKey" | "ctrlKey" | "metaKey" | "repeat">,
): boolean {
  if (event.altKey || event.ctrlKey || event.metaKey || event.repeat) {
    return false;
  }
  return FINISH_KEYS.includes(event.key);
}

/**
 * The screens where PageDown and PageUp, when nothing on the screen takes them as a page or a tab,
 * confirm and go back: the lobby, the round's pause menu and the results. Not the library, which
 * pages with them (a stray PageDown never starts preparing a video), nor the preparation.
 */
const PAGE_KEY_FALLBACK_SCREENS: ReadonlySet<Screen["name"]> = new Set(["ready", "round", "results"]);

/**
 * What PageDown and PageUp do on `screen` when the screen has no page or tab to switch to, so that
 * a presentation remote with only "next" and "previous" can go through the game: PageDown confirms
 * the selection and PageUp goes back, on the lobby, the pause menu and the results. Never in a text
 * field, never for a held key's repeats or with a modifier; `undefined` for any other key.
 */
export function pageKeyFallback(
  press: Pick<KeyPress, "key" | "altKey" | "ctrlKey" | "metaKey" | "shiftKey" | "repeat">,
  screen: Screen["name"],
  inTextField: boolean,
): "confirm" | "back" | undefined {
  if (press.altKey || press.ctrlKey || press.metaKey || press.shiftKey || press.repeat || inTextField) {
    return undefined;
  }
  if (!PAGE_KEY_FALLBACK_SCREENS.has(screen)) {
    return undefined;
  }
  switch (press.key) {
    case "PageDown":
      return "confirm";
    case "PageUp":
      return "back";
    default:
      return undefined;
  }
}

/**
 * Whether the game keeps a key press from the browser even when it did nothing with it: F5 and
 * Shift+F5, a presentation remote's "start the slide show", would otherwise load the page again
 * and throw the round away. Ctrl+F5 still does, for developers.
 */
export function keepsFromBrowser(press: Pick<KeyPress, "key" | "altKey" | "ctrlKey" | "metaKey">): boolean {
  return press.key === "F5" && !press.altKey && !press.ctrlKey && !press.metaKey;
}
