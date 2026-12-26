# ADR 0022 — The ready screen as a lobby, with the dance settings on a tabbed screen

- **Status:** Accepted; the players' own dancers are on the cards by default since 2026-12-26 (#135)
- **Date:** 2026-12-25

## Context

The game UX audit (#103) found the ready screen built like a web form: one long column of nine
sections, the settings that rarely change folded under "Altre impostazioni", and a sticky action
bar so that "Si balla!" stayed in view while the page scrolled. The product owner: "The UX we
have is designed for a PC, not a video game. I have never seen a video game with vertical
scrolling. Mouse use is fine, but it is still a game: the arrow keys must work too."

Issues #109 (a lobby with one slot per player), #110 (the settings as a tabbed screen) and the
ready screen's part of #105 (no page scrolling: every screen fits a 16:9 stage) change the same
screen, so they are decided together. They build on the navigation model of ADR 0021. The pause
menu's settings (#96) and a live position check inside the lobby (#98) will reuse what is built
here.

## Decision

1. **Two screens inside the flow's ready screen.** The flow keeps one `ready` screen; the view
   (`view/ready-view.ts`) shows either the **lobby** or the **settings screen**, and holds what the
   teacher is choosing. No flow, IPC or engine change.
2. **The lobby** (see `docs/domain.md`) fits one 16:9 stage without scrolling: a grid of three
   bands, `auto minmax(0, 1fr) auto`, on a screen of `height: 100%` and `overflow: hidden`.
   - Top: "◀ Indietro", the video's picture, title, length and dance segments, and the **dance
     settings entry** with its one-line summary and attention badge.
   - Middle: four **player cards** in one row (`repeat(4, minmax(0, 1fr))`), in zone order from
     the left, whatever the number of players: the empty ones offer "+ Aggiungi". The player
     count is chosen by the cards ("+ Aggiungi" adds every player up to that card, "− Togli" on
     the last card removes it), not by a separate control.
   - Bottom: the **description band** and "Si balla!", the default selection.
3. **The settings screen** has a header (back button, title), a tab bar, one **settings tab**
   visible at a time and a description band. Only the tab on show is a navigation stop: ← and →
   on it switch tabs; PageUp and PageDown switch tabs anywhere (`navigation-page`); hovering
   another tab never switches to it, a click does. A tab with nothing to choose is hidden. Each
   tab is a few **setting rows** (label, control), short enough for 720 p. The candidate picker
   shows one row of at most six cards a page, with ◀ ▶ arrows to the others; it opens on the page
   of the reference dancer (its redesign as a grid is #111).
4. **Values are cyclers.** Every choice that used to be a radio group, a switch or a drop-down
   (mirror, identification, own dancers, webcam, each player's bib and dancer) is a **cycler**,
   one button "◀ value ▶". ← and → change it in place: the navigator sends a `navigation-adjust`
   event to the selection before moving, and the innermost part that handles it (`onAdjust`)
   keeps the selection where it is. A bib cycler steps only through the colours no other dancing
   player wears, so two players never share one and no colour is taken away silently. The trim
   times are **time steppers**: ← → move one second, five when the key is held (acceleration);
   PageUp/PageDown stay for tabs.
5. **Warnings become attention badges.** What used to unfold the folded settings now marks the
   entry and the tabs with a "!" badge and a "Da controllare: …" line: *check* for whom to follow
   on a new video with several people, or a choice a re-analysis lost (cleared once the teacher
   has seen the tab); *fix* for no webcam, nothing to dance, or an error only a setting fixes
   (cleared when fixed). The settings screen opens on the first badged tab, otherwise on the last
   one shown. The lobby still opens on "Si balla!": a library video starts with one key.
   Re-analysis warnings are notes on the "Chi seguiamo" tab; the dance segments and "no dance
   segment" are a note on "Inizio e fine" (and in the lobby's facts); the camera message is a note
   on "Webcam" and a line in the lobby.
6. **Back.** On the settings screen, Escape, Backspace (outside a text field) and its back button
   go back to the lobby, selecting the settings entry. In the lobby they ask first, in an in-app
   game dialog (a navigation scope, never a browser `confirm()`): "Tornare alla libreria?" with
   "No, resta" selected; Escape or No closes it and selects again what was selected; "Sì, torna
   alla libreria" goes back to the library on the video danced last. "Nuovo video" is gone from the
   lobby: its back button asks the same question. "Cambia giocatori" on the results opens the lobby
   with the first player's name selected.
7. **Descriptions instead of hints.** The hints under the controls (zones, bibs, mirror, own
   dancers, trim, candidates) move to the description band, which tells what the selected element
   does, as game menus do; screen readers hear it through `aria-live`.
8. **Reusable parts.** `view/cycler.ts`, `view/time-stepper.ts`, `view/settings-tabs.ts`
   (`SettingsScreen`, `settingRow`, `openingTab`), `view/description-band.ts` and
   `view/player-card.ts` carry no knowledge of the ready screen, so that the pause menu's settings
   (#96) and a position check in the player cards (#98) can use them.

## Consequences

- The ready screen never scrolls at 1280×720, 1520×783 and 1920×1080, with one to four players,
  by zone or by bib, with each player following their own dancer, on every tab. The other teacher
  screens keep their scrolling rule until their own issues.
- The sticky action bar and its `scroll-padding` are gone; `data-nav-sticky` stays in the
  navigator for later use but no screen uses it now.
- A stray Escape in the lobby no longer throws the downloaded video away: it costs one more key.
- Backspace never removes a player (as #109 suggested): it means back everywhere, and "− Togli"
  does it.
- The bib swatch picker of the previous ready screen (`view/bib-picker.ts`) is replaced by the bib
  cycler: colours are told by a big dot and their name, the wearer by the card's colour.
- Text that does not fit is clamped (summary, description band: two lines); the candidate picker
  pages instead of wrapping. A projector in 4:3 would get narrower cards, not a scroll.

## Note (2026-12-25, #127): the "Chi seguiamo" tab fills its place and no more

A hands-on test at about 1600×900 found the "Chi seguiamo" tab taller than the stage with three
candidates, two of them joined: narrow cards wrapped "Persona 1" and the join badge, "Separa" and
"È la stessa persona" stacked under the row, and the "Ognuno segue una persona diversa" switch,
last in the tab, was cut off. The demo measured for the no-scroll rule had skeletons and no joins.
The tab is now laid out from the top down, with one part that gives way:

- **The switch has a fixed place**: the tab's first row, above the cards, whatever they hold.
- **The row of cards takes what is left** of the tab's height, and only that: every box from the
  panels to the row has `min-height: 0`, and the pictures (3:4) are sized from the row's height
  with container query units, less the caption, "Separa" and room for the selection's 1.06 scale
  and outline. More notes, join mode or "Separa" make the pictures smaller, never the tab taller.
- **Cards keep their width** (10 em), so that their name, join badge and screen time stay on one
  line each (a longer text ends with "…"). "Consigliata" moved onto the picture, the badge of a
  card joined across camera cuts reads "🔗 N inquadrature unite", and "Separa" is a compact button
  under a joined card. The page shows as many cards as the row's width holds (`cardsPerPage`, at
  most six): five at 1280×720, 1520×783 and 1600×900, six at 1920×1080. The page arrows keep
  their place on a single page (as in the library, ADR 0024).
- **One line of actions** under the row: "È la stessa persona" (or "Unisci" and "Annulla" while
  picking), "Mostra tutti", the page and the status. The joining hint moved to the description
  band, which says it while the teacher picks the cards.

## Note (2026-12-26, #135): the dancer cyclers are on the cards by default

Each player now follows their own dancer by default when the video shows several dancers (ADR
0017, note of #135), so the lobby's player cards show a dancer cycler, "◀ Ballerino N ▶" with
its snapshot, from the start with two players or more, without a visit to the settings. The
"Chi seguiamo" tab keeps the switch, renamed "Ognuno segue un ballerino diverso", as the place
to let everyone follow the same dancer; its description says so. The lobby layout is unchanged:
the cards already fitted a dancer cycler with four players, and the lobby still never scrolls at
1280×720 and 1920×1080 with four players and their dancers.
