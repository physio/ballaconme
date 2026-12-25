# UX review of the whole app

Issue #75. The app was built feature by feature; this review looks at it as a whole, the way the
teacher uses it: in a gym, on a projector, from a distance, in a hurry, with kids around. It was
made by going through every screen in the browser with the demo engine (`npm run dev`, then
`http://localhost:5173/?demo`) at a laptop resolution (1520×783), and by reading the views and
their tests.

Each section lists what was found, what this change does about it, and what is left as a proposal
or a follow-up issue. The changes are in the pull request that closes #75; the pause model is
[ADR 0019](adr/0019-pause-menu.md).

## Principles

The whole app now follows the same few rules:

1. **One obvious next step per screen.** One primary (pink) button: Prepara, Si balla!, Riprendi,
   Balla ancora. Everything else is secondary, quieter, or folded away.
2. **Defaults that work.** A video from the library starts with one click on "Si balla!": the
   players, names, bibs, camera and line-up of the last round are kept, and the rarely changed
   settings are folded.
3. **Readable from the back of the gym.** One type scale (`--text-s` to `--text-xl`) that grows
   with the window height, high contrast on the dark background, and the round screen sized in
   `vh` for the projector.
4. **Mouse, touch and keyboard.** Every control is a real button or input; touch targets are at
   least `--touch` (2.75–3.75 rem) tall; one focus ring (`--focus-ring`, yellow) everywhere; the
   primary button takes the focus so that Enter does the obvious thing.
5. **Nothing is lost by one click.** Deleting a library entry, analysing it again and quitting a
   round all ask first, in the app.
6. **Calm when asked.** `prefers-reduced-motion` turns every animation into a fade, the
   countdowns included.

## Visual style

**Found.** Each screen had its own sizes: hints at three slightly different `clamp()` values,
labels at another, focus rings yellow on inputs but orange on toggles, buttons of different
heights, and fieldsets with their own copy of the same reset.

**Done.**

- Design tokens in `styles.css`: colours (`--surface`, `--line`, `--selected`, `--focus-ring`),
  the type scale (`--text-s/m/l/xl`), spacing (`--space-1/2/3`), corners (`--radius-s/m/l`), the
  touch size (`--touch`) and the content width. The teacher screens use them throughout.
- One selected state for every toggle (pink border on a pink tint), one focus ring, one hint
  style (`.hint`), one section style (`.setting`).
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

## Preparation

**Found.** Clear progress with stages, a cancel button. The video title was small (body size).

**Done.** The title uses the type scale.

**Proposed** (follow-up #99): show the video's picture and an estimate of the time left while
the moves are studied, which can take as long as the video.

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

**Proposed.**

- (follow-up #98) **Position check before the round:** a step, or a panel on the ready screen,
  that shows the players' skeletons and zones from the camera (poses only, never the image), so
  that the teacher can place the kids before pressing "Si balla!". Today this happens during the
  3-second countdown only.
- The ready screen could show the video's title and picture, like the library entry.
- The manual trim (#26) would be easier with a scrubber on the video than with typed times.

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
  "Spazio o Esc". Space and Escape pause.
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

**Proposed.** "Cambia giocatori" opens the whole ready screen, not only the players: "Impostazioni"
would be more honest, or the ready screen could scroll to the players.

## Readability on a projector

**Found.** The dark theme looks good on a laptop and in a dark room, but gyms are bright:
projectors wash dark greys and the muted text (`--muted`) out first.

**Done.** Hints and summaries use `--muted` only for secondary text; everything the players must
read is white on dark, large and bold.

**Proposed** (follow-up #100): a high-contrast projector theme, switchable on the home screen,
with a lighter background and stronger outlines, tried in a real gym (#29).

## Follow-up issues

| Issue | What |
|---|---|
| #96 | Pause menu settings: volume, mirror and the developer overlay without leaving the round |
| #97 | Library: tuck the rare actions of an entry into a menu |
| #98 | Check the players' positions on camera before the round |
| #99 | Preparation screen: the video's picture and the time left |
| #100 | High-contrast theme for washed-out projectors |
