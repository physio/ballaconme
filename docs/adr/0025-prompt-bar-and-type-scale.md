# ADR 0025 — A prompt bar on every screen, and a type scale for projector distance

- **Status:** Accepted
- **Date:** 2026-12-25

## Context

The game UX audit (#103) found two problems on every screen.

**The keys were a guess.** Only a few screens said which keys worked, each in its own way and in
small grey type: a line of keys in the library's facts band, "Spazio o Esc" under the round's
Pause button and again in the pause menu, and "F11" in the home footer. The lobby, the settings
tabs, the dialogs and the results said nothing. A player at the keyboard had to guess that
PageDown opened the settings, that ← → switched tabs, or that Escape skipped the results. Console
games solve this with a bar of button prompts at the bottom of every screen (#106).

**The type was a laptop's.** Measured at 1280×720, much of the text was 13–18 px: the library's
facts, the candidates' captions, hints, the progress times and the results' details. From the back
of a gym on a washed-out projector that cannot be read. At 1920×1080 the screens kept a laptop's
content width and left the sides empty (#115).

The product owner: "The UX is designed for a PC, not a video game. Mouse is fine, but it is still
a game: the arrow keys must work too."

The two issues change the same pixels at the bottom of every screen and the same stylesheet, so
they are decided together. They build on the navigation model (ADR 0021), the lobby and settings
screen (ADR 0022), the results sequence (ADR 0023) and the library grid (ADR 0024). Gamepads
(#118, ADR 0026) and full screen and Escape on the home screen (#114, ADR 0027) were decided
apart, in parallel; this decision draws their buttons and their game menu on the prompt bar.

## Decision

### Prompt bar (#106)

1. **One bar, one place.** A `<nav class="prompt-bar">` outside the screens, along the bottom of
   the stage, in a band of its own (`--prompt-bar-height`, 7 stage units). The screens lay out
   above it (`.screen-layer { inset: 0 0 var(--prompt-bar-height) }`), so it never covers them.
   The prompts sit on the right, as in console games, in `--text-s` on the darkest background.
2. **Only the keys that work now.** The prompts are a pure function, `promptsFor(state)`
   (`view/prompts.ts`). The state is the **place** (a screen, a dialog over it, or a mode such as
   picking the cards to join), the kind of element **selected** (a control, a tile, a joined
   candidate card, a value, a tab bar, a text field selected or typed in) and what PageUp and
   PageDown do there. A key is prompted only where it does something, and it is labelled with what
   it does there:
   - Enter: "Balla" on a tile, "Scrivi" on a field, "Avanti" in the results sequence, "Invia" and
     "Fatto" while typing.
   - ← →: "Cambia" on a cycler, "Scheda" on the tab bar.
   - O: "Opzioni" on a tile, "Separa" on a joined candidate.
   - PageUp and PageDown: "Pagina" in the grid, "Scheda" in the settings, "PagGiù Impostazioni" in
     the lobby.
   - Escape: named after where back goes: "Annulla", "Indietro", "No", "Chiudi", "Riprendi",
     "Menu", "Salta", "Libreria". On home, where nothing goes back, "Esc Menu" opens the game menu
     (ADR 0027); a click on it does too, so the home screen needs no footer button for it.

   The order is always confirm, options, pages, back.
3. **Declared next to the keys.** The screens declare their place with `data-prompts`, and their
   pages, values and options with `data-prompt-pages`, `data-prompt-adjust` and
   `data-prompt-options`, on the elements whose handlers give those keys a meaning. The innermost
   place around the selection wins. `readPromptState` reads them from the navigator's scope and the
   selection. The round screen's place comes from the flow (`roundPromptPlace`). `AppView` refreshes
   the bar after every key, focus change and render, with a `MutationObserver` as a safety net for
   dialogs that open without a key. The bar is drawn again only when its prompts change.
4. **A click or a tap does what the key does.** Every keycap is a button that runs its command:
   through the navigator, or through the flow's pause keys during a round. It never takes the
   selection: `mousedown` is cancelled, `tabIndex` is −1, and the arrows never stop on it.
   `aria-keyshortcuts` lists every key of a command for assistive technologies.
5. **During the round, only what does not distract.** While the players dance, the bar shrinks to
   one translucent prompt, "Spazio Pausa", in the bottom-left corner above the progress band. It
   replaces the round's Pause button, so the dance shows nothing new and keeps a single control,
   which a click presses as before. The pause menu, its quit question and the resume countdown
   ("Esc Menu" only) get the full band over the veil. On "Fine!" and while a round stops, nothing
   works, so the bar hides.
6. **A glyph set per input device.** A `GlyphSet` draws a command's keycap and names its keys for
   `aria-keyshortcuts`:
   - the keyboard's: "↵", "Esc", "O", the arrows, and PageUp, PageDown and Space named in the
     language of the UI ("PagSu", "PagGiù", "Spazio"; "PgUp", "PgDn", "Space");
   - a gamepad's, by position as ADR 0026 names the buttons, never by a brand's letters or
     symbols: the face buttons as a diamond of four dots with the one to press filled (bottom:
     confirm, right: back, left: options; named "Pulsante in basso" and so on for assistive
     technologies), "L" and "R" for the shoulder buttons, the D-pad's arrows and "Start", which
     pauses a round.

   `AppView` follows `inputDevice` (ADR 0026): the bar switches to the gamepad's buttons at the
   pad's first command and back to the keys at the next key press.
7. **The scattered hints go.** The library's line of keys, "Spazio o Esc" under the Pause button
   and in the pause menu, and the home footer with "F11" and the tagline are removed. The language
   switch moves next to the title. The F11 hint does not come back: the game starts full screen
   (ADR 0027).

### Type scale (#115)

8. **Stage units.** `--su: min(1vh, 0.5625vw)` is 1 % of the height of the largest 16:9 stage the
   window holds: 7.2 px at 720p and 10.8 px at 1080p. Type, spacing and the widths that used to
   be in `rem` or fixed `px` are in stage units, so a screen looks the same on any projector and
   keeps fitting the stage. The content width cap is gone, so the screens use the full width at
   1080p.
9. **A few tokens.**

   | Token | Stage units |
   |---|---|
   | `--text-min`, `--text-s` | 3 (21.6 px at 720p) |
   | `--text-m` | 3.5 |
   | `--text-l` | 4.2 |
   | `--text-name` | 5 |
   | `--text-xl` | 6.5 |
   | `--text-display` | 9 |

   Every text in `styles.css`, `results.css` and `replay.css` uses a token, or an explicit size at
   least as large. Titles, player names, scores and "Si balla!" are 5 units or more. The one
   exception is the developers' latency overlay (F3), which players never see. `styles.test.ts`
   evaluates every `font-size` at 1280×720 and fails below the minimum.
10. **Less text, not smaller text.** Where a screen had more words than fit at the new sizes, it
    now shows fewer. A candidate's card shows their picture and name. A joined card shows a
    "🔗 N ✕" badge on its corner, which separates it (O does it on the selected card). Their parts
    and screen time go to the description band, with the hint. This frees the card's height for
    the picture: with seven candidates it measures 91×121 px at 1280×720 and 162×217 at 1920×1080.
11. **Ready for a high-contrast theme.** `--muted` is lighter (`#e2d9ee`), the description band
    and the prompt bar are white on dark, and the keycaps are light keys. The colours stay tokens
    (`--bg`, `--bg-deep`, `--text`, `--muted`, `--line`), so the high-contrast theme (#100) only has
    to set them again. It is not built here.

## Consequences

- Every screen says which keys work, in the same place and the same way. The screens no longer
  carry their own key hints, and a new screen gets prompts by declaring its place.
- Prompts can never drift from the keys. `promptsFor` and the attributes sit next to the handlers,
  and the unit tests check each place and selection against what the keys do (`prompts.test.ts`,
  `prompt-bar.test.ts`, and the app-view tests that click every kind of prompt).
- The bar takes 7 stage units off every screen but the round's. The library grid, the lobby, the
  settings and the results were checked in the demo at 1280×720, 1520×783, 1600×900 and 1920×1080:
  - none scrolls and nothing is cut;
  - the smallest text measures 21.6, 23.5, 27.0 and 32.4 px, which is 3 % of the stage;
  - the results with four players keep the replay at 111 px high at 720p.
- Fewer candidate cards fit on a page at 720p, five instead of six, since their names are larger.
  The pages and the arrows were already there.
- The pause button and its hint are gone from the round screen. The prompt bar's corner prompt is
  the control, so a click on it pauses.
- Not verified in the Tauri window itself: the bar and the sizes are plain CSS and DOM, the same as
  in the browser, but WebView2's font rendering and the real projector were not tried. Before #29,
  the minimum should be checked from the back of a real gym.
