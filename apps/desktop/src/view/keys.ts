/**
 * Keys of the round screen. F11 and Escape (full screen) are in `fullscreen.ts`.
 */

/** What a key press asks of a round, if anything. */
export type RoundKeyCommand = "togglePause";

/** The round command of a key press: Space pauses and resumes; anything else is ignored. */
export function roundKeyCommand(
  event: Pick<KeyboardEvent, "key" | "altKey" | "ctrlKey" | "metaKey" | "repeat">,
): RoundKeyCommand | undefined {
  if (event.altKey || event.ctrlKey || event.metaKey || event.repeat) {
    return undefined;
  }
  return event.key === " " || event.key === "Spacebar" ? "togglePause" : undefined;
}
