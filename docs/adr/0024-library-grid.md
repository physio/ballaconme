# ADR 0024 — The library as a paged grid of tiles, with an options menu

- **Status:** Accepted. The footer and the line of keys under the grid are replaced by the prompt bar of [ADR 0025](0025-prompt-bar-and-type-scale.md)
- **Date:** 2026-12-25

## Context

The game UX audit (#103) found the home screen built like a web page: a URL form and, under it,
the choreography library as a vertical list of wide rows, each with a picture, a long details line
cut with an ellipsis, a "Copia link" text link and three buttons ("Balla", "Analizza di nuovo",
"Elimina"). The list scrolled inside the page (`max-height: 42vh`) while the page scrolled too;
with ten entries about two and a half showed at 1520×783. The arrows did nothing on the list,
Tab walked four stops per entry, and the confirmations replaced the entry's buttons in place.

The product owner: "The UX is designed for a PC, not a video game. I have never seen a video game
with vertical scrolling. Mouse is fine, but the arrow keys must work too."

Issues #108 (the library as a grid), #97 (the rare actions behind a menu) and the home screen's
part of #105 (no page scrolling) change the same screen, so they are decided together. They build
on the navigation model of ADR 0021 and the no-scroll lobby of ADR 0022. The title screen and main
menu (#107) come later and will move the address field into a paste dialog; this decision keeps
the field on the home screen and does not block that.

## Decision

1. **One 16:9 screen.** The home screen is a grid of three bands, `auto minmax(0, 1fr) auto`, with
   `height: 100%` and `overflow: hidden`: the title and the new video's address on top, the
   **library grid** in the middle, the footer (full screen hint, language) at the bottom (since ADR 0027: language and the game
   menu). The
   library is itself four bands: its title with the page's name and the search field, an error
   line, the board (◀ tiles ▶), and the selected tile's facts with the keys of the grid. Nothing
   scrolls and nothing is cut: what does not fit goes on another page.
2. **Pages of four columns of two rows** (`view/library-grid.ts`, `LIBRARY_GRID`). Eight large
   tiles a page, sized from the stage (`repeat(4, minmax(0, 1fr))` by `repeat(2, minmax(0, 1fr))`):
   about 278×195 px at 1280×720, 334×215 at 1520×783 and 417×306 at 1920×1080. The shape is
   fixed, so that pages do not reshuffle when the window changes; a 4:3 projector gets narrower
   tiles. One or two entries keep the same tile size, and the ◀ ▶ arrows keep their place
   (hidden, not removed) on a single page.
3. **A tile** is one button: the video thumbnail (ADR 0011: only the picture the video site
   publishes, never a frame of the video, never sent anywhere), else the skeleton of the signature
   pose, else an empty frame; the length on the picture's corner, as video sites do; the title on
   two lines. Enter, Space or a click dances it, as "Balla" did. The whole facts line moved off the
   tile into a band under the grid, in large type and never cut by the tile's width (#97).
4. **Moving across pages** (pure functions, tested on their own):
   - ← → move along a row; past its end they flip to the next or previous page on the same row,
     wrapping around from the last page to the first. On a single page they wrap inside the row.
   - ↑ ↓ move along a column; past the bottom row ↓ flips to the next page's top row, past the top
     row ↑ to the previous page's bottom row. Above the first page and below the last, the
     selection leaves the grid for what lies that way (the search field or the address field above,
     the footer below), by the navigator's spatial navigation.
   - PageUp and PageDown flip pages keeping the row and the column, wrapping around, from anywhere
     on the home screen (with the selection outside the grid they flip the page only).
   - A move that would land past the end of a short last page lands on its last tile.
   - The page slides in from the side it was asked from (220 ms, `transform` and `opacity`), still
     with `prefers-reduced-motion`.
   The navigator gained one hook for this, `onMove` (`navigation-move`): sent after
   `navigation-adjust` and before the nearest element is looked for, so a part that lays its
   elements out in pages moves the selection itself. Tiles of other pages are not in the page, so
   spatial navigation never reaches them.
5. **The options menu** (#97). The rare actions of a tile, "Copia link", "Analizza di nuovo" and
   "Elimina", live in a game dialog with "Chiudi", opened by a new navigation command,
   **options**: the **O** key or the **context-menu key** (`navigation-options`, `onOptions`), never
   in a text field, where O is typed and the context-menu key keeps the field's own menu. The mouse
   and touch open it with the tile's "⋯" button, a right click or a long press (the `contextmenu`
   event, which Chromium also sends for Shift+F10), and the browser's own menu never shows over
   the grid. O was chosen over a typing search because a game's secondary key must work with one
   press and be shown in the key hints; gamepads (#118) can map Ⓨ to the same command. "Copia
   link" is selected first: it changes nothing. The "⋯" button and the page arrows are
   `data-nav-skip` and keep the selection where it is when clicked, so the arrows never stop on
   them.
6. **Questions are game dialogs.** "Analizza di nuovo" and "Elimina" ask in the same dialog, with
   "No" first and selected, the arrows between the answers, Escape, Backspace or a click beside it
   saying no (ADR 0008 and 0016 are unchanged: the question still says what is lost or how long it
   takes). Closing the menu or saying no selects the tile again; a deleted tile's place goes to the
   tile after it, or to the one before at the end, and to the address field once the library is
   empty. While a deletion runs both answers and the tiles wait.
7. **Default selection.** Coming back from a video, its tile, on its page (as before). Otherwise the
   first tile once the library is loaded, and the address field while it loads, while the library
   is empty, after a failed preparation (whose error shows under the field) and as soon as the
   teacher has done anything on the screen. A game's home selects what is played most, and a
   prepared video is danced far more often than a new one is pasted. So that a new video never
   needs the field selected first, a paste anywhere on the home screen goes into the address field,
   typing in it.
8. **Search stays a field**, in the library's title band, shown from six entries as before: typing
   filters the grid from its first page; back in the field empties it first. Type-to-search on the
   grid would take O away from the options menu.

## Consequences

- The home screen never scrolls at 1280×720, 1520×783 and 1920×1080 with 0, 1, 2 or 30 entries,
  long titles and missing thumbnails (measured in the demo: the content ends 14–22 px above the
  bottom edge, the footer's padding). The nested scroll container of the list is gone.
- Each library entry is one navigation stop instead of four; the rare actions are one key away
  and never sit next to "Balla".
- The key hints under the grid ("↵ Balla · O Opzioni · PagSu PagGiù Pagina") stand in for the
  prompt bar until #106.
- The list's inline confirmations and their CSS are gone; the dialog reuses `.dialog-backdrop` and
  `.game-dialog` of the lobby.
- Sorting the library by the last danced (#97) needed the store to remember when a video was
  danced; it came with #126, see *Addendum: the library order* below.
- `HomeView` moved to `view/home-view.ts`, which owns the default selection and the paste; the
  library view (`view/library-view.ts`) draws the grid and the dialog; `view/library-grid.ts` holds
  the page arithmetic.

## Addendum: the library order (#126)

The videos the class dances most must be on the grid's first page, so the library is listed in
the **library order** (`docs/domain.md`): the videos danced first, the last danced first; then the
videos never danced, the most recently extracted first, those without an extraction time last.
Ties go to the most recently extracted, then to the video source id, so the order never depends on
how the store lists the files.

- **Storage.** The cast keeps when the video was **last danced** (`LastDanced`, in `choreography`:
  whole seconds since 1970, at most the end of the year 9999), in an optional `last_danced_at`
  field of the cast file. The format stays version 2: a file without it reads as never danced, and
  a value out of range or of the wrong type makes the file corrupted, as for the other fields. It
  is a date per video only: nothing about the players.
- **Written when a round starts**, through the save path of the dancer line-up (ADR 0017): once the
  round has started, `start_round` reads the wall clock through the engine's `now` port (the core
  crates never read it), dates the cast and saves it outside the lock when the date or the line-up
  changed. A store failure goes into `RoundStarted.storeProblems` and never stops the round. A
  round that fails to start dates nothing. Track stitching, candidate joins and a re-analysis keep
  the date.
- **IPC, additive.** `LibraryEntry.lastDancedAt`, in milliseconds, or `null`.
- **UI.** The grid shows the entries in the engine's order. Coming back from a round, the home
  screen waits for the library to be loaded again before selecting the video's tile, so that the
  selection lands on the first page where the video now is, instead of on its old page and then
  jumping; the address field is selected meanwhile, as when the library first loads. The other
  default selections and the paging are unchanged. The selected tile's facts say when a video was
  last danced ("Ballato oggi", "ieri", "3 giorni fa", else "il 24 dicembre 2026") **in place of**
  when it was prepared, so that the one-line facts band stays as short and is never cut; a video
  never danced still says when it was prepared.

## Addendum: the library's tabs (#156)

With the shared data (ADR 0033, section 4) the library has two tabs, **"I miei balli"** (this
grid) and **"Dai colleghi"** (the community library), in its title band in place of the title,
left of the page's name and the search field. Without an access key nothing changes: no tabs, the
title, and this grid as before.

- **The tab bar** works as the settings tabs do (ADR 0022): one stop of the selection, the tab
  on show; ← and → on it switch, wrapping around; a click switches; the other tab is never a stop,
  so the mouse passing over it switches nothing. ↑ from the grid's top row reaches it, as it
  reaches the search field. Switching with the selection in the library selects the tab on show.
- **A gamepad's triggers** (buttons 6 and 7 of the standard layout, free in ADR 0026) switch the
  tabs from anywhere on the home screen, as the shoulder buttons flip the pages. The prompt bar
  shows them as "L2 R2 Balli" with a gamepad, and not at all with a keyboard, which has no key for
  them; a presentation remote reaches the tab bar with the arrows.
- **The community grid** is this grid: 4 × 2 tiles a page, the same arrows, PageUp and PageDown,
  ◀ ▶, the page's name and the facts band, with the server's pages. Its tiles have no options
  menu yet, so the prompt bar says only "↵ Balla" on them. In place of tiles it says what is
  going on: loading, the server out of reach (with "Riprova"), the key refused, nothing shared
  yet, nothing found.
- Every state fits the stage from 1280×720 to 1920×1080 without scrolling, its text at least
  3 su, as the rest of the home screen.
