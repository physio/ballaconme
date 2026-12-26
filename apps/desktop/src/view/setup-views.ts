/**
 * The screen before a round, for the teacher: the preparation. The home screen (the new video's
 * address and the library grid) is `home-view.ts`, the ready screen (the lobby and its dance
 * settings) `ready-view.ts`, the results `results/results-view.ts`.
 */

import type { PreparedChoreography } from "../ipc/contract";
import { progressView } from "../i18n/format";
import type { Strings } from "../i18n/strings";
import type { Screen } from "../flow/app-flow";
import { pickerOrder } from "./candidate-picker";
import { button, el, setMessage } from "./dom";
import { onBack } from "./navigator";

type ScreenOf<N extends Screen["name"]> = Extract<Screen, { name: N }>;

/**
 * The preparation screen: progress and cancel. Cancelling asks first, in the app (never with a
 * browser dialog), since preparing again takes as long: "No, continua" is selected.
 */
export class PreparingView {
  readonly root = el("section", "screen preparing-screen");
  private readonly label = el("p", "progress-label");
  private readonly detail = el("p", "progress-detail");
  private readonly track = el("div", "progress-track");
  private readonly bar = el("div", "progress-bar");
  private readonly cancel: HTMLButtonElement;
  private readonly confirm = el("div", "cancel-confirm");
  private readonly keepGoing: HTMLButtonElement;
  private readonly stop: HTMLButtonElement;

  constructor(strings: Strings, screen: ScreenOf<"preparing">, actions: { cancel(): void }) {
    this.cancel = button("secondary", strings.cancel, () => this.askToCancel());
    this.cancel.dataset.navDefault = "";
    this.track.append(this.bar);
    const question = el("h3", "cancel-confirm-title", strings.cancelPreparationQuestion);
    question.id = "cancel-preparation-title";
    this.keepGoing = button("secondary", strings.cancelPreparationNo, () => this.closeConfirm());
    this.keepGoing.dataset.navDefault = "";
    this.stop = button("danger", strings.cancelPreparationYes, () => actions.cancel());
    const buttons = el("div", "button-row");
    buttons.dataset.navWrap = "";
    buttons.append(this.keepGoing, this.stop);
    this.confirm.append(question, el("p", "cancel-confirm-warning", strings.cancelPreparationWarning), buttons);
    this.confirm.setAttribute("role", "alertdialog");
    this.confirm.setAttribute("aria-modal", "true");
    this.confirm.setAttribute("aria-labelledby", question.id);
    this.confirm.dataset.navScope = "";
    this.confirm.dataset.prompts = "question";
    this.confirm.hidden = true;
    onBack(this.confirm, () => this.closeConfirm());
    this.root.append(
      el("h2", "screen-title", screen.reanalysis ? strings.reanalysingTitle : strings.preparingTitle),
      el("p", "url-echo", screen.title ?? screen.url),
      this.label,
      this.track,
      this.detail,
      this.cancel,
      this.confirm,
    );
    this.update(strings, screen);
  }

  update(strings: Strings, screen: ScreenOf<"preparing">): void {
    const view = progressView(screen.progress, strings);
    this.label.textContent = view.label;
    setMessage(this.detail, view.detail);
    this.track.classList.toggle("indeterminate", view.fraction === null);
    this.bar.style.transform = view.fraction === null ? "" : `scaleX(${view.fraction})`;
    this.track.setAttribute("role", "progressbar");
    if (view.fraction === null) {
      this.track.removeAttribute("aria-valuenow");
    } else {
      this.track.setAttribute("aria-valuenow", String(Math.round(view.fraction * 100)));
    }
    this.cancel.disabled = screen.cancelling;
    // While it cancels, no key does anything more.
    this.root.dataset.prompts = screen.cancelling ? "none" : "preparing";
    this.cancel.textContent = screen.cancelling ? strings.cancelling : strings.cancel;
    if (screen.cancelling) {
      this.confirm.hidden = true;
    }
  }

  /** Selects "Annulla", so that Enter (or Escape) asks to cancel. */
  focus(): void {
    this.cancel.focus();
  }

  /** Asks to confirm cancelling, with "No, continua" selected. Returns whether it asked. */
  askToCancel(): boolean {
    if (this.cancel.disabled || !this.confirm.hidden) {
      return false;
    }
    this.confirm.hidden = false;
    this.keepGoing.focus();
    return true;
  }

  /** Closes the confirmation, back on "Annulla". Returns whether it was open. */
  private closeConfirm(): boolean {
    if (this.confirm.hidden) {
      return false;
    }
    this.confirm.hidden = true;
    if (!this.cancel.disabled) {
      this.cancel.focus();
    }
    return true;
  }
}

/**
 * The name of the candidate `trackId` as the ready screen numbers them (`Dancer 2`), or `""` when
 * it is no candidate.
 */
export function dancerName(
  strings: Strings,
  prepared: PreparedChoreography,
  trackId: number,
): string {
  const index = pickerOrder(prepared.candidates).findIndex((c) => c.trackId === trackId);
  return index < 0 ? "" : strings.candidate(index + 1);
}
