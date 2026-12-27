/**
 * The app version, shown at the foot of the game menu so that a teacher reporting a problem can
 * tell which version they run (#143). It is the version the app was built with, as Tauri tells it
 * (`getVersion`, the `core:app:allow-version` permission); the demo has a fixed one. It is no
 * engine command: like full screen and closing the window, it is the window's own business, so
 * the UI asks Tauri directly, behind this function, and the game menu only sees `version()`.
 */

/**
 * The app version as the game menu asks for it: `read` is called once, at the first ask, and its
 * answer kept for every time the menu is drawn again. The answer is trimmed; an empty one, or a
 * failure to read it (reported to `warn`), is `null`: the menu then shows none.
 */
export function appVersion(
  read: () => Promise<string>,
  warn: (reason: unknown) => void,
): () => Promise<string | null> {
  let told: Promise<string | null> | null = null;
  return () => {
    told ??= Promise.resolve()
      .then(read)
      .then(
        (version) => (typeof version === "string" && version.trim() !== "" ? version.trim() : null),
        (reason: unknown) => {
          warn(reason);
          return null;
        },
      );
    return told;
  };
}
