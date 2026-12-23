/**
 * Keys of the round screen. F11 and Escape (full screen) are in `fullscreen.ts`.
 */

/** What a key press asks of a round, if anything. */
export type RoundKeyCommand = "togglePause" | "toggleDeveloperOverlay";

/**
 * The round command of a key press: Space pauses and resumes, F3 shows or hides the developer
 * overlay; anything else is ignored.
 */
export function roundKeyCommand(
  event: Pick<KeyboardEvent, "key" | "altKey" | "ctrlKey" | "metaKey" | "repeat">,
): RoundKeyCommand | undefined {
  if (event.altKey || event.ctrlKey || event.metaKey || event.repeat) {
    return undefined;
  }
  if (event.key === " " || event.key === "Spacebar") {
    return "togglePause";
  }
  return event.key === "F3" ? "toggleDeveloperOverlay" : undefined;
}
