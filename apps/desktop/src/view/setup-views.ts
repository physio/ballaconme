/**
 * The screens before a round, for the teacher: home (paste a URL) and preparation. The ready
 * screen (the lobby and its dance settings) is `ready-view.ts`; the results are
 * `results/results-view.ts`.
 */

import type { PreparedChoreography } from "../ipc/contract";
import { progressView } from "../i18n/format";
import type { Strings } from "../i18n/strings";
import type { Screen } from "../flow/app-flow";
import { pickerOrder } from "./candidate-picker";
import { button, el, setMessage } from "./dom";
import { onBack } from "./navigator";

type ScreenOf<N extends Screen["name"]> = Extract<Screen, { name: N }>;

function title(strings: Strings): HTMLHeadingElement {
  return el("h1", "app-title", strings.appName);
}

/** The home screen: paste a video URL, or pick a video of the library. */
export class HomeView {
  readonly root = el("section", "screen home-screen");
  /** Where the choreography library goes, under the URL field. */
  readonly librarySlot = el("div", "library-slot");
  private readonly input = el("input", "url-input");
  private readonly error = el("p", "error");

  constructor(
    strings: Strings,
    screen: ScreenOf<"home">,
    actions: { prepare(url: string): void; switchLanguage(): void },
  ) {
    const form = el("form", "url-form");
    const label = el("label", "field-label", strings.urlLabel);
    this.input.type = "url";
    this.input.id = "video-url";
    this.input.placeholder = strings.urlPlaceholder;
    this.input.value = screen.url;
    this.input.autocomplete = "off";
    this.input.spellcheck = false;
    this.input.dataset.navDefault = "";
    label.htmlFor = this.input.id;
    const submit = el("button", "primary", strings.prepare);
    submit.type = "submit";
    form.addEventListener("submit", (event) => {
      event.preventDefault();
      actions.prepare(this.input.value);
    });
    const row = el("div", "url-row");
    row.append(this.input, submit);
    form.append(label, row, this.error);
    const footer = el("footer", "screen-footer");
    footer.append(
      el("span", "hint", strings.fullscreenHint),
      button("link-button", strings.otherLanguage, () => actions.switchLanguage()),
    );
    this.root.append(
      title(strings),
      el("p", "tagline", strings.tagline),
      form,
      this.librarySlot,
      footer,
    );
    this.update(strings, screen);
  }

  update(strings: Strings, screen: ScreenOf<"home">): void {
    setMessage(this.error, screen.error === null ? "" : strings.errors[screen.error]);
  }

  /**
   * Selects the URL field, without typing in it yet: the arrow keys move on, Enter or a paste
   * starts typing.
   */
  focus(): void {
    this.input.focus();
  }
}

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
 * The name of the candidate `trackId` as the ready screen numbers them (`Person 2`), or `""` when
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
