# ADR 0019 — A pause menu instead of a Stop button

- **Status:** Accepted. The Pause button and the "Spazio o Esc" hints are replaced by the prompt bar of [ADR 0025](0025-prompt-bar-and-type-scale.md)
- **Date:** 2026-12-25

## Context

The round screen had a Stop button in a corner and Space to pause and resume. In a hands-on test
the product owner asked for the controls of classic video games: during a round there is no Stop
button, only Pause, and the decision to quit is made in a pause menu. A Stop button within reach
of a hurried click, or of a child near the laptop, throws a whole round's scores away.

The teacher drives the round from a laptop wired to a projector, from a distance, with kids
around: the menu must be readable from the back of a gym and work with the mouse, touch and the
keyboard.

Pausing must also be fair. The engine follows the `<video>` element through the playback reports
(ADR 0003, ADR 0007): a `paused` report pauses the playback clock and the round, so camera frames
captured during the pause have no timestamp and are never scored, and a paused round still judges
the moves whose poses were captured before the pause, as they come out of the live pose pipeline.

## Decision

1. **Pause is the only control of a running round.** A Pause button, Space or Escape pause the
   round. During a round Escape no longer leaves full screen (F11 still toggles it). Pausing is
   allowed during the countdown as well, so that the teacher can quit or restart before the dance
   starts; the video then starts only when the teacher resumes.
2. **Pausing is pausing the video.** The UI pauses the `<video>` element and the engine follows
   it as before: no new command, no change to the IPC contract. Moves judged while paused (from
   poses captured before the pause) count, but show no judgement emoji, only their cue, under the
   menu.
3. **The pause menu** opens over the video with three big buttons: **Riprendi** (focused),
   **Ricomincia** and **Esci**. Escape on the menu resumes; Space presses the focused button; Tab
   stays inside the menu. It is a modal dialog for assistive technologies.
4. **Riprendi** counts down 3, 2, 1 (the **resume countdown**), with the video still paused, then
   plays the video from where it paused; the round resumes with the `playing` report. A pause key
   during the resume countdown goes back to the menu. When the round was paused during the
   engine's own countdown, the end of that countdown starts the video, as usual.
5. **Ricomincia** stops the round (`stop_round`) and starts a new one with the same choices,
   straight from the round screen, which is drawn afresh. The engine's `stopped` event may arrive
   before or after `stop_round` answers; either way the new round starts once both happened.
6. **Esci** asks in the menu itself, never with a browser `confirm()`, since the round's scores are
   lost: "No, torna al menu" has the focus and Escape means no; "Sì, esci" stops the round and
   goes back to the ready screen.
7. The pause menu lives in the UI flow (`flow/pause-menu.ts`, `AppFlow`): pure state and key
   handling, tested without a DOM. Its timers are injected.

## Consequences

- A round can no longer be thrown away by one click: quitting takes Pause, Esci, then Sì.
- The engine and the IPC contract are unchanged: pausing, resuming and restarting are built from
  `report_playback`, `stop_round` and `start_round`.
- The demo engine now follows the playback reports like the engine, so that the pause menu can be
  tried in a browser.
- ADR 0003 said Escape leaves full screen: it still does, except during a round. Since ADR 0027
  Escape never leaves full screen.
- Players who wander off during the pause are judged as usual once the video plays again; the
  resume countdown gives them three seconds to get back.
