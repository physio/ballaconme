# ADR 0024 — The library as a paged grid of tiles, with an options menu

- **Status:** Accepted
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
   **library grid** in the middle, the footer (full screen hint, language) at the bottom. The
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
- Sorting the library by the last danced (#97) needs the store to remember when a video was danced;
  it is left for a follow-up. The grid keeps the most recently extracted first.
- `HomeView` moved to `view/home-view.ts`, which owns the default selection and the paste; the
  library view (`view/library-view.ts`) draws the grid and the dialog; `view/library-grid.ts` holds
  the page arithmetic.
