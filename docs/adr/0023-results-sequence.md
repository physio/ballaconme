# ADR 0023 — The end of a round and the results as a game sequence on one screen

- **Status:** Accepted
- **Date:** 2026-12-25

## Context

The game UX audit (#103) found the end of a round built like a web page. When the engine said
`finished`, the round screen was replaced at once by the results: no "finish" moment. The results
were one long page (1337 px tall at 1520×783 with two players, 1439 px at 1280×720 with four):
the title, the winner, a card per player, the replay, then the buttons. "Balla ancora" took the
focus, so the browser scrolled the page to the bottom (`scrollTop` 679 at 1280×720) and the class
saw the buttons and the replay, never the winner. Four cards wrapped as 3 + 1, the scores showed
already final, the arrows did nothing and Escape did nothing.

The product owner: "The UX is designed for a PC, not a video game. I have never seen a video game
with vertical scrolling. Mouse is fine, but the arrow keys must work too." Party and dance games
reveal their results as a sequence, timed for the room to react, each step skippable, the last
one waiting. Issue #112 asks for that sequence; the results' part of #105 asks for one 16:9
screen without scrolling. Both build on the navigation model of ADR 0021 and keep the replay's
guarantees of ADR 0020.

## Decision

1. **A round finish.** On `finished` the flow keeps the round screen and gives it a `finish` (the
   best moments, held until the results take them): "Fine!" pops over the last frame of the
   paused video, the players' HUDs and scores staying, for 1.5 s (`FINISH_MS`, a flow timer like
   the resume countdown's). Enter, Space, Escape or a click on the screen skip it
   (`AppFlow.skipFinish`); a key held from the dance does not (its repeats are ignored). The pause
   menu closes and nothing can pause, restart or stop the round any more. The results then show
   as before: the flow's `results` screen and the IPC are unchanged.
2. **The results sequence** (`src/results/`): the results screen goes through three steps, a
   `data-step` of the screen that the stylesheet animates.

   | Step | What shows | Lasts |
   |---|---|---|
   | Scores | "Che ballo!"; the cards rise one after the other from the left (120 ms apart); each score counts up from 0 (from 0.4 s, for 1.5 s, slowing down at the end), then the best streak and the moves per level | 2.6 s |
   | Places | The medals land from the last place to the first, 550 ms apart, players who share a place together, each with the player's fun title; then the winner banner, or the tie, with a ring and ten confetti pieces, and the winner's card glows | 2.3–4 s (1.4 s for a lone player) |
   | End | The replay of the best moves below the cards, and the **results menu**: "Balla ancora" (selected), "Cambia giocatori", "Altro ballo" | until the teacher chooses |

   The timings are pure functions (`results-sequence.ts`); the view reads its clock on animation
   frames, only during the first two steps, and writes at most four numbers a frame. From
   "Fine!" to the menu takes about 7 s with two players and 8 s with four.
3. **Skippable, never in the way.** During the first two steps the bottom band holds "Avanti ▶"
   (selected) and "Salta ▶▶": Enter, Space, "Avanti" or a click on the stage finish the step on
   show at once and move on to the next one; Escape, Backspace or "Salta" jump to the end. At the
   end, Escape and Backspace go back to the library (on the video danced last), as before.
   "Cambia giocatori" opens the lobby on the first player card (ADR 0022); "Altro ballo" (was
   "Nuovo video") opens the library, the video danced last selected. With
   `prefers-reduced-motion` the results open at the end, the scores final, nothing animated, and
   the replay shows its still frames (ADR 0020); "Fine!" still shows, without its pop.
4. **One 16:9 stage that never scrolls**, from 1280×720 to 1920×1080: a grid of four bands
   (`auto auto minmax(0, 1fr) auto`, `overflow: hidden`): the headline (title, winner, "Avete
   ballato parti diverse"), one row of cards (`repeat(var(--cards), minmax(0, 1fr))`, 1 to 4, in
   zone order from the left as the players stand: the medals tell the ranking), the replay, which
   takes what is left, and the bottom band, where the sequence's keys and the menu share one cell so
   that nothing moves when they swap. During the first two steps (and when nobody has a replay)
   the bands sit together in the middle; at the end the replay's band opens below the cards. The
   replay lays its caption beside the skeletons, and its canvases take the band's height (22:28).
   What the places reveal keeps its room while hidden, so that nothing jumps. A long tie gets
   smaller type; with three or four players names are smaller.
5. **Kind, as before.** Absent and resting players keep their dimmed card in their zone, with
   their kind word and no place; a single player, or a single player who played, gets a fun title
   and no medal or winner; places and the winner are revealed, never a last place singled out
   (the last place lands first, quietly, and only the winner gets a burst).
6. **The replay's guarantees are unchanged.** It is made when the end shows, from the poses the
   results screen holds; skipping it or leaving the screen disposes of it and its poses; nothing
   is stored or sent. The results screen's stylesheet (`results/results.css`) and the replay's
   (`replay/replay.css`) animate only transform and opacity.

## Alternatives considered

- **The replay as its own step, the cards gone.** The issue suggested it; but the class would
  lose the scores and the medals while the teacher chooses, and the replay loops until skipped.
  Measured on the stage, the cards, the replay and the menu fit together (the skeletons are 153 px
  tall at 1280×720 with four players and every optional line, 213 px usually, 333–438 px at
  1080p), so the end shows everything.
- **Cards in ranking order**, as before. The count-up would give the winner away before the
  places, and the cards would not match where the players stand.
- **Enter jumps to the end**, like Escape. Two short steps make Enter as quick and let a teacher
  pace the reveal for the class; Escape stays the one-key way to the menu.
- **The "Fine!" moment in the results view**, over a copy of the scores. Keeping the round screen
  shows the real HUDs over the real last frame, and costs the flow one timer.
- **Sounds** (#117) and the prompt bar (#106) are left to their issues; the sequence has the hooks
  (the steps) they need.

## Consequences

- The results never scroll at 1280×720, 1520×783 and 1920×1080 with one to four players, ties,
  absent and resting players, names of 20 characters and players following their own dancers;
  1366×768 and 1024×768 still fit, with smaller skeletons.
- The results' styles moved from `styles.css` to `results/results.css`; `styles.test.ts` no
  longer keeps the results in the scrolling rule of the teacher screens, and
  `results/results-css.test.ts` guards the no-scroll stage.
- A round's end takes 1.5 s longer before the results unless skipped; the round screen has one
  more state (`finish`).
- `ResultsView` moved from `view/setup-views.ts` to `results/results-view.ts`.
