/**
 * Full screen for the projector: F11 toggles it, Escape leaves it.
 */

/** What full screen needs from the app window. */
export interface FullscreenWindow {
  isFullscreen(): Promise<boolean>;
  setFullscreen(fullscreen: boolean): Promise<void>;
}

/** What a key press asks of full screen, if anything. */
export type FullscreenCommand = "toggle" | "leave";

/** The full-screen command of a key press: F11 toggles, Escape leaves, anything else is ignored. */
export function fullscreenCommand(
  event: Pick<KeyboardEvent, "key" | "altKey" | "ctrlKey" | "metaKey" | "shiftKey">,
): FullscreenCommand | undefined {
  if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) {
    return undefined;
  }
  switch (event.key) {
    case "F11":
      return "toggle";
    case "Escape":
      return "leave";
    default:
      return undefined;
  }
}

/** Applies `command` to `window` and returns whether it is now full screen. */
export async function applyFullscreen(
  window: FullscreenWindow,
  command: FullscreenCommand,
): Promise<boolean> {
  const isFullscreen = await window.isFullscreen();
  const wanted = command === "toggle" ? !isFullscreen : false;
  if (wanted !== isFullscreen) {
    await window.setFullscreen(wanted);
  }
  return wanted;
}
