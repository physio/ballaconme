# ADR 0026 — Gamepads and presentation remotes drive the game

- **Status:** Accepted. The button prompts are drawn by the prompt bar of [ADR 0025](0025-prompt-bar-and-type-scale.md)
- **Date:** 2026-12-25

## Context

The game is played on a projector in a gym. Until now the teacher could drive it only with the
laptop's keyboard, mouse or touch screen, so they had to walk back to the laptop between kids to
start, pause or continue a round. Party games are driven with a gamepad from across the room, and
many teachers already own a presentation remote (a clicker), which sends PageDown and PageUp (some
send the arrows), F5 or Shift+F5 and Escape to start and stop a slide show, and B or "." to blank
the screen. Issue #118 (part of the game UX audit, #103) asks for both, mapped to the navigation
commands of ADR 0021 that every screen already understands, with the pause of ADR 0019 and the
results sequence of ADR 0023.

The desktop shell is Tauri v2. On Windows its webview is WebView2, which is Chromium: it has the
browser's Gamepad API (`navigator.getGamepads`, `gamepadconnected`, `gamepaddisconnected`) with no
flag or permission. Chromium exposes the API only to secure contexts, and Tauri's
`http://tauri.localhost` (like the development server on `localhost`) is one, since `localhost`
names count as trustworthy. The API has no button events: the pads must be read. Chromium lists a
pad only once one of its buttons was pressed while the page shows, and reports a pad with the
usual layout (four face buttons, a D-pad, two sticks, shoulder buttons and triggers, Back and
Start), such as the XInput pads most cheap wireless gamepads are on Windows, with the **standard
mapping**.

## Decision

1. **Gamepads are read on animation frames, only while one is connected.**
   `input/gamepad-input.ts` listens for `gamepadconnected` and `gamepaddisconnected` and reads the
   pads on `requestAnimationFrame` while the browser lists any; once the last pad is gone it asks
   for no more frames. Without the Gamepad API (`navigator.getGamepads` missing, or throwing) it
   does nothing. With no pad nothing runs, and with one a frame costs one `getGamepads()` call and
   a few comparisons, next to the round's own drawing; the frames stop with the window hidden, as
   all animation frames do.
2. **The gamepad mapping is pure** (`input/gamepad-mapping.ts`), following the standard layout:

   | Button (standard index) | Command |
   |---|---|
   | D-pad (12–15), left stick (axes 0, 1) | ← ↑ → ↓: move the selection, or change the value it is on |
   | Bottom face button (0) | Confirm |
   | Right face button (1), Back (8) | Back |
   | Left face button (2) | Options of the selection (the library tile's options menu) |
   | Left, right shoulder button (4, 5) | Previous, next page or tab |
   | Start (9) | During a round: pause, and resume from the pause menu; elsewhere: confirm |
   | Top face button (3), triggers (6, 7), stick presses (10, 11), home (16), right stick | Nothing (kept free) |

   The left stick holds a direction once it leans past a **dead zone** of 0.5 (of 1), on the axis
   that leans furthest (the vertical one on a tie); an axis that is not a number counts as centred.
   A held direction fires at once, again after **400 ms**, then every **150 ms**, as a held arrow
   key does; after a stalled frame it fires once, never a burst. One direction is held at a time:
   the one held already wins over one added to it (a thumb rolling across the D-pad), and of
   directions pressed together the first of up, down, left, right. Buttons fire once per press, in
   the order of their index, then the direction; their commands do not repeat. **A pad's first
   press only wakes it**: what a pad holds when first seen (the button that made the browser list
   it, or one held across a reconnection) fires nothing until let go, so that connecting a pad
   never presses anything. Every connected pad drives the menus and is read on its own, so that one
   pad holding a button never hides another's press. A pad disconnected in the middle of a press is
   forgotten with its repeat. Pads without the standard mapping are read with the same indices,
   best effort. Buttons are named by their position, never by a brand's letters or symbols.
3. **One place runs them.** `AppView.runGamepad(command)` turns the command into what the
   keyboard's key would do (`gamepadAction`, pure): in the menus the navigator's `run(command)`
   (ADR 0021), Start confirming as on a title screen, and back on the home screen opening the game
   menu as Escape does (ADR 0027); during a round Start and back act on the
   pause as Escape does (pause; resume from the menu; leave the quit question; stop the resume
   countdown) and the rest moves through the pause menu, doing nothing while the round plays; on
   "Fine!" Start, confirm and back skip it. A gamepad never reaches the engine: it drives the menus
   and the pause only, never the scoring, which watches the players' poses.
4. **A presentation remote is a keyboard**, so its keys are resolved in `view/keys.ts` and
   `view/navigation.ts` with the others:

   | Remote key | During a round | Elsewhere |
   |---|---|---|
   | PageDown ("next") | As Space: pause; on the pause menu press the selection | Next page or tab where the screen has them (the library grid, the settings tabs; the lobby opens the dance settings); otherwise, on the lobby and the results, confirm the selection |
   | PageUp ("previous") | As Escape: pause; resume from the menu; leave the quit question | Previous page or tab; otherwise, on the lobby and the results, go back |
   | F5, Shift+F5 ("start the slide show") | As Space | Confirm; the page never loads again (Ctrl+F5 still does, for developers) |
   | Escape ("stop the slide show") | Pause, resume (ADR 0019) | Back (ADR 0021); the game menu on the home screen (ADR 0027) |
   | B, "." ("blank screen") | As Escape: pause and resume | Nothing; typed in a text field |
   | ← → ↑ ↓ | As the arrow keys | As the arrow keys |

   All of them skip "Fine!". The library (home) and the preparation keep PageDown and PageUp for
   pages only: a stray "next" never starts preparing a video, nor asks to cancel one, and
   "previous" never opens the game menu. F11 stays the full-screen key. In a text
   field PageDown and PageUp never confirm or go back, and B and "." are typed. Held keys' repeats
   are ignored, as for Enter and Escape. So a remote with "next", "previous" and "start" can dance
   a video of the library (F5), start the round from the lobby (F5), pause and resume it
   (PageUp, B), go through the results (PageDown) and back to the library (PageUp).
5. **The current input device is observable.** `AppView.inputDevice` (`input/input-device.ts`)
   says whether the keyboard (remotes included) or a gamepad was used last, and tells its
   listeners when that changes; the root carries it as `data-input="keyboard|gamepad"`. The button
   prompts (#106) will show the keys or generic gamepad glyphs after it. The mouse and touch do
   not change it.

## Consequences

- A teacher with a cheap wireless gamepad can do everything the keyboard does on every screen,
  except typing text: a pad can select a text field and leave it (the D-pad moves on even while
  typing), but not type in it; names stay optional and the address can be pasted (#107).
- A remote with only "next" and "previous" can pause, resume and go through the results, but on
  the lobby "next" opens the dance settings (ADR 0022): starting the round from the lobby needs F5
  (most remotes have a slide-show key), Enter, a pad or the mouse. In the library "next" only turns
  pages.
- PageDown and PageUp now confirm and go back on the lobby, the pause menu and the results from the
  keyboard too; B and "." pause a round; F5 confirms instead of loading the page again, everywhere.
- No gamepad, no cost: no frames, no timers. The repeat timings are constants in the mapping.
- Not verified on hardware when this was decided: a real pad on WebView2 (that it is listed after
  the first press, its standard mapping, hot-plugging during a round) and real remotes' keys. A
  pad press may not count as a user activation for the browser's autoplay rule: should the round's
  video then wait for a tap, its "tap to play" button can be pressed with the mouse or the keyboard.
