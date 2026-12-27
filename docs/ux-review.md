# UX review of the whole app

Issue #75. The app was built feature by feature; this review looks at it as a whole, the way the
teacher uses it: in a gym, on a projector, from a distance, in a hurry, with kids around. It was
made by going through every screen in the browser with the demo engine (`npm run dev`, then
`http://localhost:5173/?demo`) at a laptop resolution (1520×783), and by reading the views and
their tests.

Each section lists what was found, what this change does about it, and what is left as a proposal
or a follow-up issue. The changes are in the pull request that closes #75; the pause model is
[ADR 0019](adr/0019-pause-menu.md).

The game UX audit (#103) since went through every screen again with the keyboard only. Its
foundations, the navigation model (#104) and the selection highlight (#113), are
[ADR 0021](adr/0021-game-navigation-model.md): see "Navigation and selection" below. The ready
screen then became a lobby with a tabbed settings screen (#109, #110, part of #105,
[ADR 0022](adr/0022-lobby-and-settings-screen.md)): see "Ready screen" below. The home screen's
library then became a paged grid of tiles with an options menu (#108, #97, part of #105,
[ADR 0024](adr/0024-library-grid.md)): see "Home and library" below. The end of a round
and the results became a game sequence on one screen (#112, part of #105,
[ADR 0023](adr/0023-results-sequence.md)): see "Results" below. Every screen then got a prompt
bar of the keys that work there (#106), and the whole app a type scale for projector distance
(#115), [ADR 0025](adr/0025-prompt-bar-and-type-scale.md): see "Prompt bar" and "Readability on
a projector" below.

## Principles

The whole app now follows the same few rules:

1. **One obvious next step per screen.** One primary action: Prepara, Si balla!, Riprendi,
   Balla ancora, told by its size, its place and by being selected when the screen opens.
   Everything else is secondary, quieter, or folded away.
2. **Defaults that work.** A video from the library starts with one click on "Si balla!": the
   players, names, bibs, camera and line-up of the last round are kept, and the rarely changed
   settings are folded.
3. **Readable from the back of the gym.** One type scale in stage units (`--text-min` to
   `--text-display`, ADR 0025), never under 3 % of the stage's height, high contrast on the dark
   background, and the round screen sized in `vh` for the projector.
4. **Mouse, touch and keyboard, like a game.** Every control is a real button or input; touch
   targets are at least `--touch` (2.75–3.75 rem) tall; one selection, moved by the arrow keys
   and the mouse, drawn with one selection highlight (`--select-*`) everywhere; Enter or Space
   confirms, Escape or Backspace goes back (ADR 0021). Each screen selects its primary action, so
   that Enter does the obvious thing, and the prompt bar shows the keys that work (ADR 0025).
5. **Nothing is lost by one click.** Deleting a library entry, analysing it again and quitting a
   round all ask first, in the app.
6. **Calm when asked.** `prefers-reduced-motion` turns every animation into a fade, the
   countdowns included.

## Visual style

**Found.** Each screen had its own sizes: hints at three slightly different `clamp()` values,
labels at another, focus rings yellow on inputs but orange on toggles, buttons of different
heights, and fieldsets with their own copy of the same reset.

**Done.**

- Design tokens in `styles.css`: colours (`--surface`, `--line`, `--selected`, the selection
  highlight `--select-*`, which replaced the focus ring `--focus-ring` in #113),
  the type scale (`--text-s/m/l/xl`), spacing (`--space-1/2/3`), corners (`--radius-s/m/l`), the
  touch size (`--touch`) and the content width. The teacher screens use them throughout.
- One chosen state for every toggle (pink border on a pink tint, and since #113 a ✓ badge), one
  selection highlight, one hint style (`.hint`), one section style (`.setting`).
- Buttons and inputs share a minimum height, so rows line up and are easy to hit.
- The library's quieter actions ("Analizza di nuovo", "Elimina") are outlined and muted, so that
  "Balla" stands out on each entry.
- The `safe center` scrolling rule of the teacher screens is kept (`styles.test.ts`).

## Home and library

**Found.**

- Clear: the title, one field, one button. The library lists past videos with a picture.
- Each library entry has four actions of similar weight (Balla, Analizza di nuovo, Elimina,
  Copia link); on a narrow window the details line is cut early.
- "Analizza di nuovo" and "Elimina" are rare and risky; they sit next to "Balla".

**Done.** The quieter style for the rare actions (above). Both already ask in the app first.

**Proposed** (follow-up #97): tuck the rare actions into a "⋯" menu per entry, give the details
line the room, and sort the library by last danced.

**Found** (#103, keyboard only): the home screen scrolled at 1280×720 and 1520×783 with two
entries, and with ten the list scrolled inside the scrolling page (`max-height: 42vh`), showing
about two and a half entries; the arrows did nothing on the list and Tab walked four stops per
entry.

**Done** (#108, #97, part of #105, [ADR 0024](adr/0024-library-grid.md)).

- The home screen is one 16:9 screen that never scrolls: the title and the address on top, the
  **library grid** under them. The footer is gone (#106): the language switch sits by the title
  and the keys are on the prompt bar.
- The library is pages of four columns of two rows of large **tiles** (picture or skeleton, length,
  title on two lines). The arrows move across tiles and pages (past a row's end or the bottom row
  to the next page, wrapping around), PageUp/PageDown flip pages keeping the row and the column,
  ◀ ▶ do it for the mouse and touch, and "Pagina 2 di 4" names the page.
- The selected tile's facts show whole, in large type, under the grid; the keys of the grid are on
  the prompt bar ("↵ Balla · O Opzioni · PagSu PagGiù Pagina", #106).
- Enter or a click on a tile dances it. The rare actions ("Copia link", "Analizza di nuovo",
  "Elimina") are in the tile's **options menu**: O or the context-menu key, the "⋯" on the tile, a
  right click or a long press. Analysing again and deleting ask in a game dialog with "No"
  selected; closing or saying no selects the tile again.
- Home opens on the video danced last, otherwise on the first tile; on the address field while the
  library is empty or after a failed preparation. A paste anywhere goes into the address field.

**Left**: sorting by last danced (#97) needs the store to remember it; the paste dialog and main
menu (#107); type-to-search; the prompt bar (#106).

## Preparation

**Found.** Clear progress with stages, a cancel button. The video title was small (body size).

**Done.** The title uses the type scale.

**Found again** (#103, as a game). Nothing had the focus, so Enter did nothing and Escape did not
cancel; "Annulla" threw minutes of study away at one click; a bare bar, restarting at each stage,
with no picture of the video and no time left; opening a library dance looked like a new analysis;
the ready screen came in with a cut.

**Done** (#99, [ADR 0030](adr/0030-loading-screen.md)). The preparation is a game's **loading
screen**, one 16:9 screen that never scrolls:

- the video's picture (its published thumbnail, else its signature pose, else an empty frame until
  the engine fetches the video and tells its title and thumbnail: the new `videoFetched` progress
  event) and title, with the **loading dancer**, a stick figure dancing a loop of four hand-drawn
  poses (still with reduced motion);
- the phase in plain words, one bar for the whole preparation that never goes back, and the **time
  left** of the study, worked out from its progress so far ("Mancano circa 3 minuti"), counted down
  between events and dropped while the study stalls;
- "Puoi lasciare l'app aperta e fare altro. La prossima volta il video sarà subito pronto nella
  libreria.";
- a library dance reads as a short load: "Carico il ballo…", its bar the download, "I passi sono già
  studiati: manca poco.";
- "Annulla" is selected; Escape and Backspace cancel at once before the study, and once the study
  is under way a game dialog asks first, "No, continua" selected;
- the lobby rises in when the loading is done (a fade only with reduced motion).

**Left**: the sounds of the finish (#117); an estimate of the whole preparation from its start,
which needs to know how fast this computer studies (see ADR 0030).

## Ready screen

**Found.**

- Everything was one long column of nine sections (whom to follow, mirror, players, how they are
  told apart, names, own dancers, webcam, trim, buttons): the "Si balla!" button was below the
  fold on a laptop, so every round needed a scroll.
- The settings that rarely change between rounds (whom to follow, mirror, identification, webcam,
  trim) had the same weight as those that change every round (how many players, who they are).
- **The bib colour picker** was a native drop-down per player ("horrible" in the hands-on test):
  small, text only, the colour visible only on a thin stripe, and nothing showed which colours the
  other players had.
- The "È la stessa persona" button sat apart from "Mostra tutti" under the candidates.
- The start button did not take the focus when the webcams were still being listed.

**Done.**

- **New layout.** The video facts on top; then "Quanti giocatori?" and a card per player ("Chi
  balla?"); then **Altre impostazioni**, folded, with a line that sums the folded settings up
  ("Segue: Persona 1 · Specchio acceso · Ognuno nella sua colonna · Tutto il video"); and the
  **action bar** with "Si balla!" and "Nuovo video", stuck to the bottom edge so it is always in
  view.
- **Folded settings unfold by themselves** when they need the teacher's eye (`foldedNeedAttention`):
  a video prepared for the first time that shows several people (whom to follow), choices a
  re-analysis could not carry over, nothing to dance (trim), no webcam, or an error only a folded
  setting fixes (trim, webcam). Otherwise a library video starts with one click.
- **New bib colour picker** (`view/bib-picker.ts`): in each player's card, the five colours as
  big round swatches. The player's own is ringed in white and ticked; a colour another player
  wears is dimmed and carries that player's number; choosing it swaps the two players' colours, so
  no two players ever share one. The swatches are a radio group: Tab reaches it, the arrow keys
  move through it, and each swatch tells its colour and its wearer to screen readers.
- The player cards show, in this order, the name, the bib (by bib only) and whom the player
  follows (when each follows their own dancer). The zone hint ("Player 1 is on the left") shows
  only with two players or more by zone; the bib hint only by bib.
- "Ognuno segue una persona diversa" moved next to "Chi seguiamo?", where it belongs.
- The candidates' two actions share one row.
- The start button takes the focus as soon as it can be pressed, unless the teacher already
  went elsewhere (typing a name).

**Then, as a game** (#109, #110, part of #105, [ADR 0022](adr/0022-lobby-and-settings-screen.md)).
The game UX audit found the layout above still a web form: it scrolled on a laptop, the action bar
stuck over the content, and the folded settings unfolded into a long column. The product owner:
no game scrolls vertically.

- **Lobby.** One 16:9 screen that never scrolls (measured at 1280×720, 1520×783 and 1920×1080, one
  to four players, by zone and by bib, each player following their own dancer): on top "◀
  Indietro", the video's picture, title, length and dance segments, and the **Impostazioni del
  ballo** entry with its one-line summary; in the middle four **player cards** in one row, in zone
  order, empty ones offering "+ Aggiungi"; at the bottom the description band and "Si balla!",
  selected.
- **Player cards** show the number, the name, the bib (by bib) and the player's dancer (own
  dancers), each value a **cycler** ("◀ value ▶", ← → change it). The bib cycler steps only
  through the colours nobody else wears. "+ Aggiungi" and "− Togli" set the number of players.
- **Settings screen** with five tabs, one visible at a time: Chi seguiamo, Specchio, Giocatori,
  Webcam, Inizio e fine. PageUp/PageDown switch tabs (PageDown also opens it from the lobby);
  ← → on the tab bar too. Escape or Backspace go back to the lobby, on the entry. The candidate
  picker shows six cards a page, with ◀ ▶ to the others.
- **Attention badges** replace the unfolding: "!" on the entry and the tab, and "Da controllare:
  …", for whom to follow on a new video with several people or a choice a re-analysis lost
  (until seen), and for no webcam, nothing to dance or a setting error (until fixed). The settings
  open on the first badged tab.
- **Leaving asks first**: Escape, Backspace or "◀ Indietro" in the lobby ask "Tornare alla
  libreria?" in an in-app dialog, "No, resta" selected; "Nuovo video" is gone from the lobby.
- **Trim** by time steppers: ← → one second, five when held; Enter types a time; empty is the
  whole video.
- **Description band** at the bottom says what the selected element does, instead of a hint under
  every control.

**Proposed.**

- (follow-up #98) **Position check before the round:** shown inside the player cards, from the
  camera's poses (never the image), so that the teacher can place the kids before pressing "Si
  balla!". Today this happens during the 3-second countdown only.
- The manual trim (#26) would be easier with a scrubber on the video than with times.
- The candidate picker as a grid of big cards (#111).

## Round screen

**Found.**

- The Stop button in the bottom-left corner threw a round's scores away with one click, with no
  confirmation. The product owner asked for classic game controls: only Pause during a round,
  quitting from a pause menu.
- The paused state was a small "⏸ Pausa" badge, with no way to restart and no clear way to resume
  but Space.
- Escape left full screen during a round, which on a projector is the opposite of what a hurried
  teacher wants.
- The judgement emoji could still pop under a paused screen, from moves judged after the pause
  (from poses captured before it).
- The HUD is otherwise readable: big scores, the streak, colours per player, the waiting sign,
  the zone guides during the countdown, the progress bar with the dance segments. The F3 latency
  overlay is small and for developers only, which is right.

**Done** ([ADR 0019](adr/0019-pause-menu.md)).

- **Only Pause during a round**: a Pause button in the corner where Stop was, with the hint
  "Spazio o Esc". Space and Escape pause. Since #106 the Pause control is the prompt bar shrunk
  to a corner, "Spazio Pausa", which a click or a tap presses too; the menu's keys are on the
  prompt bar instead of the "Spazio o Esc" hint.
- **The pause menu** over the video: "Pausa", then three big stacked buttons, readable from the
  back of a gym: **Riprendi** (focused, primary), **Ricomincia**, **Esci**. Escape resumes; Tab
  stays in the menu; it is a modal dialog.
- **Riprendi** shows a big 3, 2, 1 ("Pronti? Si riparte!") over a lighter veil, with the video
  still paused, then plays it. A pause key during it goes back to the menu.
- **Ricomincia** starts the round again from the start with the same choices, on a fresh screen.
- **Esci** asks in the menu: "Uscire dalla partita? I punti di questa partita andranno persi."
  with "No, torna al menu" focused and "Sì, esci". Escape means no.
- Moves judged while paused count, but show no emoji.
- The camera failure banner now says "Metti in pausa, esci e riprova".
- Pausing works during the countdown too; the video then starts when the teacher resumes.

**Proposed** (follow-up #96): settings in the pause menu ("Impostazioni"): the volume, the
mirror, the developer overlay, without leaving the round.

## Results

**Found.** Clear and festive: the winner, a card per player with a medal, a fun title, the score
and the moves per level. "Balla ancora" is primary. The focus was nowhere, so Enter did nothing.

**Done.** "Balla ancora" takes the focus, so that Enter dances again. The layout of the results
is otherwise unchanged here: the end-of-round replay (#89) adds its own section.

**Done** (#109). "Cambia giocatori" opens the lobby with the first player's name selected.

**Then, as a game** (#112, part of #105, [ADR 0023](adr/0023-results-sequence.md)). The audit
found the results a long page (1337 px at 1520×783 with two players, 1439 px at 1280×720 with
four) that opened scrolled to the bottom, so the class never saw the winner; no "finish" moment;
four cards wrapping 3 + 1; no count-up; arrows and Escape doing nothing.

- **Round finish**: "Fine!" over the last frame for 1.5 s, the HUDs staying; Enter, Space,
  Escape or a click skip it.
- **Results sequence** on one 16:9 stage that never scrolls (measured at 1280×720, 1520×783 and
  1920×1080 with one to four players, long names, a long tie, absent players and players
  following their own dancers): the cards rise in one row, in zone order, and their scores count
  up; the medals land from the last place to the first with the fun titles; the winner (or the
  tie) is announced with a burst; then the replay below the cards and the **results menu**.
  "Avanti" (Enter, Space, a click) moves on a step, "Salta" (Escape, Backspace) jumps to the menu.
- **Results menu**: "Balla ancora" selected, "Cambia giocatori" (lobby, first player card), "Altro
  ballo" (library, the video danced last selected); the arrows move between them and "Salta il
  replay"; Escape and Backspace go back to the library.
- **Less motion**: the results open at the menu, still, the replay as still frames.
- Left to their issues: the sounds of the finish and of the reveal (#117), the prompt bar (#106).

## Navigation and selection

**Found** (#103, keyboard only, in the demo at 1280×720, 1520×783 and 1920×1080). The arrow keys
did nothing outside native radio groups; Escape and Backspace never went back; the preparation
screen had no focus; the home screen put the focus in the URL field, where the arrows and
Backspace edit text; Tab followed the page's order ("Copia link" before "Balla") and stopped on
the scrolling screen itself; hovering did not move the focus, and the thin focus ring disappeared
after a click. In the pause menu "Riprendi" (pink) looked selected while Enter pressed the
focused "Ricomincia"; in the quit question "No" and "Sì, esci" were two warm fills.

**Done** (#104, #113, [ADR 0021](adr/0021-game-navigation-model.md)).

- **One selection, one navigation model** (`view/navigation.ts`, `view/navigator.ts`): the arrows
  move the selection to the nearest element in that direction, wrapping around in menus, rows and
  grids; Enter or Space confirm; Escape or Backspace go back; PageUp/PageDown are reserved for pages
  and tabs; Tab follows the reading order. Hovering selects; a click on the background keeps the
  selection.
- **Default selection and return**: home selects the video danced last when coming back to the
  library, otherwise the first tile, or the address field (without typing in it) while the library
  is empty (#108); the preparation selects "Annulla"; the
  lobby "Si balla!"; the results "Avanti", then "Balla ancora" (#112); the pause menu "Riprendi", and "Esci" again
  after saying no to quitting; questions select the safe answer; a closed library question or
  options menu selects the tile that opened it.
- **Back everywhere**: preparation → cancels, asking first in the app once the study is under way
  ("No, continua" selected, #99); lobby →
  asks to go back to the library ("No, resta" selected, #109); settings screen → lobby (#110);
  results → the results menu, then the library (#112); pause menu → resume; quit question, library menu and questions → close; join mode →
  cancel. Home has no back: Escape still leaves full
  screen there, until #114. Since #114 (ADR 0027) back on home opens the game menu (Continua,
  Schermo intero ◀ Sì ▶, Esci dal gioco), the game starts full screen and Escape never leaves it,
  and the idle pointer hides.
- **Text fields do not trap the keys**: selected without a caret, Enter or typing starts typing,
  ↑ ↓ leave, Escape stops typing and keeps the text, Backspace only ever deletes.
- **One selection highlight** (`--select-*`): a thick bright yellow outline, a glow and a slight
  scale with a slow pulse (none with reduced motion), on `:focus`. Primary buttons lost their pink
  gradient and "Sì, esci" its salmon fill: unselected buttons share one neutral fill, danger keeps
  a red label. Chosen values (players, how they are told apart, bibs, the reference dancer, a
  switch that is on) carry a ✓ badge.
- The lobby and the settings screen (#109, #110) never scroll: their action bar and its
  `scroll-padding` are gone. On a cycler, a time stepper or the tab bar, ← → change the value
  (`navigation-adjust`, ADR 0022) instead of moving.

- The results (#112) never scroll either: the end of the round and the results are a sequence of
  steps on one 16:9 stage (ADR 0023).

**Left to the rest of the audit**: no scrolling on the other screens (#105), the title screen
(#107), the candidate grid (#111), game dialogs (#116).

## Prompt bar

**Found** (#103). Only some screens said which keys worked, each its own way and in small grey
type: the library's facts band, "Spazio o Esc" under the Pause button and in the pause menu, the
home footer's "F11"; the lobby, the settings, the dialogs and the results said nothing, so a
player at the keyboard had to guess that PageDown opened the settings or that Escape skipped the
results.

**Done** (#106, [ADR 0025](adr/0025-prompt-bar-and-type-scale.md)).

- **One prompt bar on every screen**, in a band of its own along the bottom, as console games
  show their button prompts: home and library, preparation, lobby, settings tabs, the join mode,
  every dialog and question, the pause menu, the quit question, the resume countdown, the results
  sequence and the results menu.
- It shows **only the keys that work now**, labelled for what they do there: "↵ Balla" on a tile
  and "↵ Scrivi" on a text field, "↵ Invia · Esc Fatto" while typing the address, "← → Cambia" on
  a cycler, "← → Scheda" on the tab bar, "PagGiù Impostazioni" in the lobby, "O Separa" on a
  joined candidate, "Esc No" in a question, "Esc Salta" in the results sequence.
- **Clicking or tapping a prompt does what its key does**, and keeps the selection where it is.
- **During the dance** the bar shrinks to "Spazio Pausa" in the bottom-left corner, above the
  progress bar and translucent, as the round's only control: it replaces the Pause button, so the
  dance shows nothing new. On "Fine!" and while a round stops it hides.
- The prompts come from a pure function of the place and the selection (`view/prompts.ts`); the
  keys are drawn by the glyph set of the input device used last (ADR 0026): the keyboard's keys,
  or a gamepad's buttons by position (a diamond of four dots with the one to press filled, "L"
  and "R", "Start"), switching as soon as the other device is used.
- On home, back opens the game menu (#114): the bar says "Esc Menu", which a click opens too, so
  the footer's "☰ Menu" button is gone; the game menu has its own prompts.
- The scattered hints are gone: the library's key line, "Spazio o Esc" twice, the home footer
  with "F11" and the tagline.

## Readability on a projector

**Found.** The dark theme looks good on a laptop and in a dark room, but gyms are bright:
projectors wash dark greys and the muted text (`--muted`) out first.

**Done.** Hints and summaries use `--muted` only for secondary text; everything the players must
read is white on dark, large and bold.

**Found again** (#115). Measured at 1280×720, much of the text was 13–18 px: the library's facts
and keys, the candidates' captions, hints, the progress times, the results' details. From the back
of a gym on a washed-out projector that is unreadable; at 1920×1080 the screens kept a laptop's
content width and left the sides empty.

**Done** (#115, [ADR 0025](adr/0025-prompt-bar-and-type-scale.md)).

- **Stage units** (`--su`): 1 % of the height of the largest 16:9 stage the window holds. Every
  screen is lettered and laid out in them, so a screen looks the same at any size and keeps
  fitting the stage.
- **A type scale** of a few tokens: `--text-min`/`--text-s` 3 units (21.6 px at 720p, 32.4 px at
  1080p), `--text-m` 3.5, `--text-l` 4.2, `--text-name` 5, `--text-xl` 6.5 and `--text-display` 9.
  No text is under 3 units, in `styles.css`, `results.css` and `replay.css` alike, and titles,
  player names, scores and "Si balla!" are 5 or more: `styles.test.ts` checks every `font-size`.
- **Less text, not smaller text**: a candidate's card shows their picture and name, the "🔗 N ✕"
  badge of a joined card on its corner; their screen time and parts go to the description band.
- `--muted` is lighter (#e2d9ee), the description band white, the prompt bar's keycaps light keys
  on the dark band. The screens use the full width at 1080p.
- Checked in the demo at 1280×720, 1520×783, 1600×900 and 1920×1080 on every screen: no page
  scrolls, nothing is cut, and the smallest text measures 3 % of the stage.

**Proposed** (follow-up #100): a high-contrast projector theme, switchable on the home screen,
with a lighter background and stronger outlines, tried in a real gym (#29). The colours are
tokens (`--bg`, `--bg-deep`, `--text`, `--muted`, `--line`), so the theme only has to set them
again.

## Follow-up issues

| Issue | What |
|---|---|
| #96 | Pause menu settings: volume, mirror and the developer overlay without leaving the round |
| #97 | Library: tuck the rare actions of an entry into a menu |
| #98 | Check the players' positions on camera before the round |
| #99 | Preparation screen: the video's picture and the time left |
| #100 | High-contrast theme for washed-out projectors |
