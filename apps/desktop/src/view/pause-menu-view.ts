/**
 * The pause menu, drawn over the video when the teacher pauses a round: big enough to read from
 * the back of a gym, and used with the mouse, touch or the keyboard. "Riprendi" is selected; the
 * arrow keys move through the menu, wrapping around, and the selection stays in it (ADR 0021).
 * "Esci" asks first, in the menu itself, since the round's points are lost; saying no goes back
 * to the menu on "Esci". Then the resume countdown (3, 2, 1) before the video plays again.
 */

import type { PauseMenu } from "../flow/pause-menu";
import type { Strings } from "../i18n/strings";
import { button, el } from "./dom";

/** What the pause menu asks of the flow. */
export interface PauseMenuActions {
  resume(): void;
  restart(): void;
  askToQuit(): void;
  cancelQuit(): void;
  quit(): void;
}

/** What the pause menu shows. */
export interface PauseMenuState {
  readonly pause: PauseMenu | null;
  /** Whether the round is being stopped, to quit or restart: the buttons wait. */
  readonly stopping: boolean;
  readonly restarting: boolean;
}

/** Which part of the overlay is on show. */
type Shown = "none" | "menu" | "confirm" | "resuming";

function shownPart(pause: PauseMenu | null): Shown {
  if (pause === null) {
    return "none";
  }
  if (pause.kind === "resuming") {
    return "resuming";
  }
  return pause.confirmingQuit ? "confirm" : "menu";
}

/** The pause menu and the resume countdown, over the round screen. */
export class PauseMenuView {
  readonly root = el("div", "pause-overlay");
  private readonly menu = el("div", "pause-panel");
  private readonly menuButtons = el("div", "pause-buttons");
  private readonly confirm = el("div", "pause-panel quit-confirm");
  private readonly countdown = el("div", "resume-countdown");
  private readonly countdownSlot = el("div", "resume-slot");
  private readonly status = el("p", "pause-status");
  private readonly resumeButton: HTMLButtonElement;
  private readonly restartButton: HTMLButtonElement;
  private readonly quitButton: HTMLButtonElement;
  private readonly quitYes: HTMLButtonElement;
  private readonly quitNo: HTMLButtonElement;
  private shown: Shown = "none";
  private shownSeconds: number | null = null;

  constructor(
    private readonly strings: Strings,
    actions: PauseMenuActions,
  ) {
    this.resumeButton = button("pause-choice primary", strings.resume, () => actions.resume());
    this.restartButton = button("pause-choice secondary", strings.restart, () => actions.restart());
    this.quitButton = button("pause-choice secondary", strings.quit, () => actions.askToQuit());
    this.quitNo = button("pause-choice secondary", strings.quitNo, () => actions.cancelQuit());
    this.quitYes = button("pause-choice danger", strings.quitYes, () => actions.quit());
    this.resumeButton.dataset.navDefault = "";
    this.quitNo.dataset.navDefault = "";

    const title = el("h2", "pause-title", strings.roundPaused);
    title.id = "pause-title";
    this.menuButtons.append(this.resumeButton, this.restartButton, this.quitButton);
    // The keys are on the prompt bar, under the menu (ADR 0025).
    this.menu.append(title, this.menuButtons, this.status);

    const question = el("h2", "pause-title", strings.quitQuestion);
    question.id = "quit-title";
    const confirmButtons = el("div", "pause-buttons");
    confirmButtons.append(this.quitNo, this.quitYes);
    this.confirm.append(question, el("p", "quit-warning", strings.quitWarning), confirmButtons);

    this.countdown.append(el("p", "resume-label", strings.resuming), this.countdownSlot);
    this.countdown.setAttribute("aria-live", "assertive");

    this.root.setAttribute("role", "dialog");
    this.root.setAttribute("aria-modal", "true");
    // The selection stays in the menu while it is open, Tab included.
    this.root.dataset.navScope = "";
    this.root.append(this.menu, this.confirm, this.countdown);
    this.root.hidden = true;
    this.menu.hidden = true;
    this.confirm.hidden = true;
    this.countdown.hidden = true;
    this.status.hidden = true;
  }

  update(state: PauseMenuState): void {
    const part = shownPart(state.pause);
    const changed = part !== this.shown;
    const previous = this.shown;
    this.shown = part;
    this.root.hidden = part === "none";
    this.root.classList.toggle("counting", part === "resuming");
    this.menu.hidden = part !== "menu";
    this.confirm.hidden = part !== "confirm";
    this.countdown.hidden = part !== "resuming";
    this.root.setAttribute("aria-labelledby", part === "confirm" ? "quit-title" : "pause-title");
    for (const choice of [this.resumeButton, this.restartButton, this.quitButton, this.quitYes, this.quitNo]) {
      choice.disabled = state.stopping;
    }
    this.status.hidden = !state.restarting;
    this.status.textContent = state.restarting ? this.strings.restarting : "";
    if (state.pause?.kind === "resuming") {
      if (state.pause.secondsLeft !== this.shownSeconds || changed) {
        this.shownSeconds = state.pause.secondsLeft;
        // A new element, so that the tick animation plays again for each number.
        this.countdownSlot.replaceChildren(
          el("div", "countdown-number resume-number", String(state.pause.secondsLeft)),
        );
      }
    } else {
      this.shownSeconds = null;
    }
    if (changed) {
      this.focusDefault(part, previous);
    }
  }

  /**
   * "Riprendi" on the menu, "No" on the quit confirmation: the safe choice is selected. Back from
   * the quit confirmation, "Esci" is selected again, where the teacher was.
   */
  private focusDefault(part: Shown, previous: Shown): void {
    if (part === "menu") {
      (previous === "confirm" ? this.quitButton : this.resumeButton).focus();
    } else if (part === "confirm") {
      this.quitNo.focus();
    }
  }
}
