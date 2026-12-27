# ADR 0027 — Start in full screen, keep Escape for back, hide the idle pointer

- **Status:** Accepted. The footer's "☰ Menu" button is replaced by the prompt bar's "Esc Menu" of [ADR 0025](0025-prompt-bar-and-type-scale.md); the game menu gains "Libera spazio" in [ADR 0028](0028-playback-cache.md) and the app version (decision 9)
- **Date:** 2026-12-25

## Context

The game UX audit (#103, #114) found the app behaving like a PC program on the projector. It
opened in a 1280×720 window, and the teacher had to know F11 (a footer hint said "F11 schermo
intero · Esc esci"). Escape left full screen on every screen but the round, so the most natural
"back" key of the navigation model (ADR 0021) threw the game out of full screen on the library,
and the home screen kept that meaning until this decision. The mouse pointer stayed over the
video and the screens wherever the teacher left it, often in the middle of the dancer.

Games start full screen and stay there; leaving full screen is an option, not the back key. The
pointer hides when nobody uses it. The reference machine is a school laptop with an integrated
GPU, wired to a projector that either duplicates its screen or extends the desktop, at any DPI.

## Decision

1. **The native window's full screen, never the page's Fullscreen API.** Full screen is Tauri's
   window full screen (`setFullscreen`, a borderless window over the monitor the window is on),
   as it was for F11. The page's Fullscreen API (`requestFullscreen`) was rejected: wry does not
   handle WebView2's full-screen element requests, so the element would only fill the window, not
   the monitor; and the browser leaves element full screen on Escape before the page can prevent
   it, which is the very behaviour this decision removes. With the window's full screen, Escape is
   an ordinary key that reaches the page.
2. **The window is created full screen** (`"fullscreen": true` in `tauri.conf.json`), so the
   common start shows no window first. The windowed size (1280×720, centred) stays as what the
   window falls back to.
3. **The teacher's choice is remembered on this computer only**: every switch (F11 or the game
   menu) stores `on` or `off` under `ballaconme.fullscreen` in the page's local storage, as the
   language is. At start `FullscreenControl.start` turns full screen off only when the stored
   choice is `off`; nothing stored, anything unknown or a storage that cannot be read means full
   screen. A switch the window refuses is not remembered. Changes are applied one after the other,
   so two quick F11 presses toggle twice. It is no player data: nothing about the players is stored.
4. **Multi-monitor and DPI.** Full screen covers the monitor the window is on. With the projector
   duplicating the laptop's screen (Windows+P "Duplica"), that is the projector. With an extended
   desktop, the window starts on the main screen: leave full screen (F11), move the window to the
   projector, and press F11 again (or move it with Windows+Shift+←/→). The window's size and
   position are not remembered yet. The UI is sized relative to the window (`vh`), so it follows the
   monitor's resolution and scale.
5. **Escape is back everywhere, and never leaves full screen.** `main.ts` gives every key to
   `AppView.handleKey` first; only F11 (no modifier, no repeat) reaches full screen
   (`isFullscreenKey`). During a round Escape pauses (ADR 0019); in the pause menu it resumes; on
   the other screens it goes back (ADR 0021).
6. **The home screen's back opens the game menu.** The home screen has no back destination. As on
   a console game's title screen, Escape or Backspace (outside the address field, once typing has
   stopped, and after the library's own menus, questions and search have taken their back) opens
   the **game menu**, a game dialog with "Continua" selected, "Schermo intero ◀ Sì ▶" (a cycler)
   and "Esci dal gioco". Doing nothing on Escape was rejected: the teacher would have no way to
   find full screen and quitting with the keyboard. A quit question was rejected: quitting from
   the home screen loses nothing (the library is stored), so one menu with a safe default is
   enough. Escape, "Continua" or a click beside it closes the menu on what was selected. The
   footer's "☰ Menu" button opens it for the mouse. The title screen (#107) may later take the
   menu's choices into its own main menu.
7. **Quitting.** "Esci dal gioco" closes the window (`close`, as Alt+F4, which keeps working); the
   app then shuts the engine down as on any close. The window's capability gains
   `core:window:allow-close` and nothing else: it may switch full screen and close itself.
8. **The idle pointer hides.** `pointer-idle.ts` puts the class `pointer-idle` on the root element,
   and the stylesheet sets `cursor: none` on every element under it. `PointerIdle` decides with the
   time given to it: the pointer hides after **2.5 s** without mouse movement on every screen, and
   at once when a round's countdown starts (each new round); the first movement or button press
   shows it again. It never hides while a mouse button is held, and never starts hiding while the
   teacher types in a text field (a hidden pointer stays hidden while typing). Pointer events at the
   place the pointer already is (sent when the page changes under it) are no movement; touch and
   pen are ignored, having no pointer. Losing the window releases the buttons, since their release
   outside it is never seen. One timer at a time, set again only when it fires early: moving the
   mouse costs no timer. Mouse hover still moves the selection (ADR 0021), and hover only happens
   after a movement, which shows the pointer.
9. **The app version at the menu's foot** (#143, added later). Testers reporting a problem must
   say which version they run, and the game showed it nowhere. The game menu shows it under its
   choices, "Versione 0.1.0", in the smallest text (`--text-min`, 3 stage units) and the muted
   colour, never selected. It is the version the app was built with, as Tauri tells it
   (`getVersion`), read once (`app-version.ts`) and given to the menu as
   `GameMenuActions.version`, beside full screen and quitting. An IPC command was rejected: the
   version is the window's business, like full screen, not the engine's, and it would have added
   a command, a DTO and a fixture for a string Tauri already has. The window's capability gains
   `core:app:allow-version` and nothing else. When the version cannot be read, nothing shows and
   the menu works as before. The demo (`?demo`) shows a fixed `0.1.0-demo`.

## Consequences

- The game opens full screen on the projector and stays so; the footer's "F11 schermo intero ·
  Esc esci" hint is gone.
- A teacher who prefers a window gets one at every start, after a brief full-screen frame.
- With an extended desktop the teacher moves the window to the projector at each start; a later
  issue can remember the window's monitor, size and position.
- On the home screen a stray Escape opens a menu whose default changes nothing.
- The full-screen state and the pointer live in the UI only; nothing reaches the engine.
- Checked only with the real window and projector: the start in full screen and the switch back to
  a window, F11 and Escape in WebView2, the pointer hiding over the `<video>` element, and quitting.
