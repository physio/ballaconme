/**
 * The pause menu of a round, as in classic video games: during a round the teacher can only
 * pause; resuming, restarting and quitting are chosen from the menu that pausing opens over the
 * video. See ADR 0019.
 *
 * Pausing pauses the `<video>` element: the engine follows it through the playback reports, so
 * that no paused time is judged. Resuming counts down first (the resume countdown), with the
 * video still paused, so that the players get back into position.
 */

/** How many seconds the resume countdown lasts: 3, 2, 1, then the video plays. */
export const RESUME_COUNTDOWN_SECS = 3;

/**
 * Where the pause menu is: open (asking to confirm quitting, or not), or counting down to resume.
 * A round that is not paused has none (`null`).
 */
export type PauseMenu =
  | { readonly kind: "menu"; readonly confirmingQuit: boolean }
  | { readonly kind: "resuming"; readonly secondsLeft: number };

/** The pause menu just opened: nothing asked yet. */
export const OPEN_PAUSE_MENU: PauseMenu = { kind: "menu", confirmingQuit: false };

/** A key of the round screen that acts on the pause: Space or Escape. */
export type PauseKey = "space" | "escape";

/** What a pause key asks for, given where the pause menu is. */
export type PauseKeyAction =
  /** Pause the round and open the menu. */
  | "pause"
  /** Close the menu and resume, after the resume countdown. */
  | "resume"
  /** Back to the menu: from the quit confirmation, or stopping the resume countdown. */
  | "backToMenu"
  /** Nothing: the focused button of the menu takes the key itself. */
  | "none";

/**
 * What `key` asks for when the pause menu is at `pause` (`null` while the round plays), with
 * `onButton` telling whether the focus is on a button, which Space presses by itself:
 * - while the round plays, both keys pause;
 * - on the menu, Escape resumes and Space presses the focused button (or resumes when no button
 *   has the focus);
 * - on the quit confirmation, Escape goes back to the menu, like "No";
 * - during the resume countdown, both keys go back to the menu.
 */
export function pauseKeyAction(pause: PauseMenu | null, key: PauseKey, onButton: boolean): PauseKeyAction {
  if (pause === null) {
    return "pause";
  }
  if (pause.kind === "resuming") {
    return "backToMenu";
  }
  if (key === "space" && onButton) {
    return "none";
  }
  if (pause.confirmingQuit) {
    return key === "escape" ? "backToMenu" : "none";
  }
  return "resume";
}

/** The resume countdown one second later, or `null` once it is over and the video plays. */
export function nextResumeStep(secondsLeft: number): PauseMenu | null {
  const next = Math.floor(secondsLeft) - 1;
  return Number.isFinite(next) && next >= 1 ? { kind: "resuming", secondsLeft: next } : null;
}
