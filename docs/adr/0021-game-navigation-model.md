# ADR 0021 — One navigation model and one selection highlight for the whole game

- **Status:** Accepted
- **Date:** 2026-12-25

## Context

The game UX audit (#103) went through every screen with the keyboard only. The UI was built like
a web page: the arrow keys did nothing outside native radio groups, Escape and Backspace never
went back, the preparation screen had no focus at all, the home screen put the focus in the URL
field (so the arrows and Backspace edited text), Tab followed the page's order rather than the
layout and stopped on invisible scroll containers, and the mouse and the keyboard did not share
a cursor. Three looks competed for "this one": the pink gradient of primary buttons, the pink
tint of chosen toggles, and a thin yellow focus ring shown only with `:focus-visible`. In the
pause menu "Riprendi" looked selected while Enter pressed "Ricomincia".

The product owner: the mouse is fine, since it is a PC, but it is a game, so the arrow keys must
work too. The teacher drives the game from a laptop wired to a projector, from a few metres
away, in a bright gym. Issues #104 (navigation) and #113 (highlight) are the foundations of the
rest of the audit (no-scroll screens, prompt bar, tabbed settings, grids, gamepads).

## Decision

1. **One selection.** The focused element is the game's cursor, the **selection** (see
   `docs/domain.md`): exactly one element of the current screen, or of its open dialog, at any
   time. Every screen opens with a **default selection** and selects again, on the way back,
   what the players were on.
2. **Navigation commands, resolved once.** `view/navigation.ts` holds the model as pure
   functions: `navigationCommand` turns a key press into a **navigation command** (`up`, `down`,
   `left`, `right`, `confirm`, `back`, `previousPage`, `nextPage`, and `next`/`previous` for Tab);
   `nearestInDirection`, `wrapAround`, `readingOrder` and `stepThrough` choose where the selection
   goes from the elements' bounding boxes. `view/navigator.ts` applies them to the page. Any input
   can feed `Navigator.run(command)`: gamepads and presentation remotes (#118) will.

   | Key | Command |
   |---|---|
   | ← ↑ → ↓ | Move to the nearest element in that direction (spatial navigation); wrap around inside menus, rows of buttons and grids |
   | Enter, Space | Confirm: press the button, choose the radio button, toggle the switch, open the drop-down, start or stop typing in a text field |
   | Escape, Backspace | Back (Backspace only outside text fields, where it still deletes) |
   | PageUp, PageDown | Previous, next page or tab (an event screens can handle; none has pages yet, #108, #110) |
   | Tab, Shift+Tab | Next, previous element in reading order (rows from the top, each from the left), within the open dialog |
   | F11 | Full screen, as before (#114; Escape no longer leaves it, ADR 0027) |
   | Space, Escape during a round | Pause, as in ADR 0019; F3 the developer overlay |

3. **Spatial navigation.** An element lies in a direction when its centre is past the selection's
   and the two are not mostly side by side along that direction. The nearest one wins, a step
   aside weighing three steps ahead, then the one most in line. When nothing lies that way, the
   selection wraps around inside the nearest `data-nav-wrap` group (or the open dialog), to the
   furthest element of the same row or column; at the top or bottom of a screen, the screen
   scrolls to its edge, so that its title shows.
4. **Screens tell the navigator what it needs with attributes**: `data-nav-scope` (a dialog or menu
   the selection stays in), `data-nav-wrap`, `data-nav-default`, `data-nav-skip` (the round's
   Pause button, which Space and Escape press: the arrows never select it over the video) and
   `data-nav-sticky` (the ready screen's action bar, stuck over the scrolling content: reached only
   when nothing else lies that way, left only upwards, last for Tab). Disabled, hidden and folded
   elements are skipped; hidden radio buttons and switches are measured by their labels.
5. **Back is an event.** `back` first stops typing in a text field; otherwise it sends a
   `navigation-back` event from the selection up to the screen, and the innermost part that can go
   back does (`onBack`): a library confirmation or the preparation's cancel question closes
   (saying no), picking the cards to join stops, the folded settings fold. Then the screen's own
   **back destination**: the preparation asks to cancel, in the app (never a browser `confirm()`),
   with "No, continua" selected; the ready screen and the results go back to the library, which
   selects the video danced last; the pause menu resumes and its quit question goes back to the
   menu (ADR 0019). The home screen has no back destination: there Escape still leaves full screen,
   until #114. Since ADR 0027 back on the home screen opens the game menu, and Escape never leaves
   full screen.
6. **Text fields do not trap the keys.** A text field can be selected without being typed in (no
   caret): the arrows move on, Enter or Space starts typing, and typing, pasting or a click start
   it too. While typing, ← → move the caret, ↑ ↓ leave a single-line field, Enter submits the
   field's form (the video address) or stops typing, and Escape stops typing, keeping the text; a
   second Escape goes back. Backspace always deletes in a text field, so that it never throws a
   video away.
7. **The mouse moves the same selection.** Hovering a selectable element selects it (never while
   the teacher types in a field, never outside the open dialog, never for touch); a click on the
   background keeps the selection where it was. Scrolling screens and lists have `tabindex="-1"`:
   never an invisible stop.
8. **One selection highlight** (#113), the CSS tokens `--select-*`: a 4–6 px bright yellow outline
   (growing with the window height), an outer glow and `scale: 1.06` with a slow pulse of the
   scale, on `:focus` (not only `:focus-visible`), so that it stays after a click and follows the
   mouse. Hidden radio buttons and switches draw it on what shows them. Outline, box shadow and the
   `scale` property only, cheap on an integrated GPU; the pulse stops with
   `prefers-reduced-motion`. Unselected buttons look alike, with a neutral fill: the primary action
   is told by its size, its place and the default selection; a risky action keeps a red label and
   border, not a fill. A chosen value (the reference dancer, a player's bib, the player count, how
   players are told apart, a switch that is on) carries a ✓ badge, a different language from the
   cursor.

## Consequences

- Every screen and dialog can be used end to end with the arrows, Enter/Space and
  Escape/Backspace; the mouse and touch work as before.
- Keys are handled in one place: `main.ts` passes every key press to `AppView.handleKey`, which
  handles the round's pause keys first, then the navigation; only what it leaves (F11, Escape where
  nothing goes back) reaches full screen. Since ADR 0027 only F11 does. The pause menu no longer traps Tab itself: its dialog is
  a navigation scope.
- Escape on the ready screen now goes back to the library: the prepared choreography is kept in
  the library, but the video is downloaded again the next time. A stray Escape costs a download;
  the in-app question was kept for the preparation only, where it costs the whole preparation.
- Radio buttons no longer change with the arrows alone: the arrows move the selection over them,
  Enter or Space chooses. Their Tab stop is every option, in reading order.
- Bounding boxes are read at each key press (a few dozen elements per screen); nothing runs per
  frame. The highlight's pulse animates `scale`, composited like `transform`.
- The no-scroll layout (#105), the prompt bar (#106), the tabbed settings (#110) and the grids
  (#108, #111) plug into the same commands: pages and tabs through `navigation-page`, dialogs
  through `data-nav-scope`, modes through `onBack`.
