/**
 * The app's own updates on the home screen (ADR 0031), drawn from the update flow:
 *
 * - the **update offer**, a game dialog (ADR 0021, ADR 0025): "È disponibile la versione X.Y.Z",
 *   a short summary of the release notes, the question, and "Sì, aggiorna", "Più tardi",
 *   "Salta questa versione", one a line as in a game menu. "Più tardi" is selected when the game
 *   offers it by itself, so that a stray Enter installs nothing; "Sì, aggiorna" when the teacher
 *   asked (the game menu's "Cerca aggiornamenti"). Back, or a click beside it, says later. It
 *   waits while another dialog or menu of the home screen is open, and shows when it closes;
 * - the **update progress**, over the whole stage: the version, one bar, the megabytes and
 *   "Annulla" (back cancels too); once downloaded and verified, "installing" and no key at all;
 * - a failed installation: why, kindly, with the installed version that stays, and "Ok".
 */

import { formatSize } from "../i18n/format";
import type { Strings } from "../i18n/strings";
import { summarizeNotes } from "../update/release-notes";
import type { UpdateFlow, UpdateState } from "../update/update-flow";
import { button, el, setMessage } from "./dom";
import { onBack } from "./navigator";

/** The update offer, its progress and its failure, over the home screen. */
export class UpdateView {
  /** Everything the view adds to the home screen. */
  readonly parts: readonly HTMLElement[];
  private readonly strings: Strings;
  private readonly flow: UpdateFlow;
  /** Whether another dialog or menu of the screen is open: the offer waits for it. */
  private readonly blocked: () => boolean;
  /** Where the selection goes when a dialog closes and what was selected before is gone. */
  private readonly fallback: () => void;

  private readonly offer = el("div", "dialog-backdrop update-offer");
  private readonly offerTitle = el("h3", "game-dialog-title update-offer-title");
  private readonly offerNotes = el("p", "game-dialog-text update-notes");
  private readonly offerQuestion = el("p", "game-dialog-text update-question");
  private readonly accept: HTMLButtonElement;
  private readonly later: HTMLButtonElement;

  private readonly progress = el("div", "dialog-backdrop update-progress");
  private readonly progressTitle = el("h3", "game-dialog-title update-progress-title");
  private readonly track = el("div", "progress-track update-track");
  private readonly bar = el("div", "progress-bar");
  private readonly progressDetail = el("p", "game-dialog-text update-progress-detail");
  private readonly progressHint = el("p", "game-dialog-text update-progress-hint");
  private readonly cancel: HTMLButtonElement;

  private readonly failure = el("div", "dialog-backdrop update-failed");
  private readonly failureText = el("p", "game-dialog-text update-failed-text");
  private readonly close: HTMLButtonElement;

  /** What was selected before a dialog showed, selected again when the last one closes. */
  private before: HTMLElement | null = null;
  private readonly stop: () => void;

  constructor(
    strings: Strings,
    flow: UpdateFlow,
    options: { blocked?: () => boolean; fallback?: () => void } = {},
  ) {
    this.strings = strings;
    this.flow = flow;
    this.blocked = options.blocked ?? (() => false);
    this.fallback = options.fallback ?? (() => undefined);
    const texts = strings.updates;

    // The offer: a question with a safe answer, "Più tardi" (back says it).
    this.accept = button("primary update-accept", texts.accept, () => void flow.accept());
    this.later = button("secondary update-later", texts.later, () => flow.later());
    const skip = button("secondary update-skip", texts.skip, () => flow.skip());
    const choices = el("div", "update-choices");
    choices.dataset.navWrap = "";
    choices.append(this.accept, this.later, skip);
    this.offer.append(
      dialog("update-offer-title", "alertdialog", this.offerTitle, this.offerNotes, this.offerQuestion, choices),
    );
    this.offer.dataset.navScope = "";
    this.offer.dataset.prompts = "question";
    onBack(this.offer, () => {
      flow.later();
      return true;
    });
    this.offer.addEventListener("click", (event) => {
      if (event.target === this.offer) {
        flow.later();
      }
    });

    // The progress: over the whole stage; back cancels the download, and nothing else.
    this.cancel = button("secondary update-cancel", texts.cancel, () => void flow.cancel());
    this.cancel.dataset.navDefault = "";
    this.track.append(this.bar);
    this.track.setAttribute("role", "progressbar");
    this.track.setAttribute("aria-valuemin", "0");
    this.track.setAttribute("aria-valuemax", "100");
    this.progress.append(
      dialog(
        "update-progress-title",
        "dialog",
        this.progressTitle,
        this.track,
        this.progressDetail,
        this.progressHint,
        this.cancel,
      ),
    );
    this.progress.dataset.navScope = "";
    onBack(this.progress, () => {
      void flow.cancel();
      // Back never reaches the home screen meanwhile, which would open the game menu.
      return true;
    });

    // The failure: one answer, "Ok"; back closes it too.
    this.close = button("primary update-failed-close", texts.failedClose, () => flow.dismiss());
    this.close.dataset.navDefault = "";
    const failureTitle = el("h3", "game-dialog-title update-failed-title", texts.failedTitle);
    this.failure.append(dialog("update-failed-title", "alertdialog", failureTitle, this.failureText, this.close));
    this.failure.dataset.navScope = "";
    this.failure.dataset.prompts = "menu";
    onBack(this.failure, () => {
      flow.dismiss();
      return true;
    });

    this.parts = [this.offer, this.progress, this.failure];
    for (const part of this.parts) {
      part.hidden = true;
    }
    this.stop = flow.subscribe(() => this.refresh());
    this.refresh();
  }

  /** Whether one of the view's dialogs shows. */
  get isOpen(): boolean {
    return this.parts.some((part) => !part.hidden);
  }

  /** Selects the default of the dialog on show, if any. Returns whether one shows. */
  focus(): boolean {
    const shown = this.parts.find((part) => !part.hidden);
    if (shown === undefined) {
      return false;
    }
    this.defaultOf(shown)?.focus();
    return true;
  }

  /** Draws the flow's state again: an offer waiting for another dialog shows once it closed. */
  refresh(): void {
    const state = this.flow.state;
    const wasOpen = this.isOpen;
    const previous = this.parts.find((part) => !part.hidden) ?? null;
    const showOffer = this.flow.shownOffer !== null && !this.blocked();
    this.offer.hidden = !showOffer;
    this.progress.hidden = !(state.name === "downloading" || state.name === "installing");
    this.failure.hidden = state.name !== "failed";
    this.draw(state);
    const shown = this.parts.find((part) => !part.hidden) ?? null;
    if (shown === previous) {
      return;
    }
    if (shown !== null) {
      if (!wasOpen) {
        const active = document.activeElement;
        this.before = active instanceof HTMLElement && active !== document.body ? active : null;
      }
      this.defaultOf(shown)?.focus();
      return;
    }
    // The last dialog closed: back to what was selected before, or to the screen's default.
    const back = this.before;
    this.before = null;
    if (back !== null && back.isConnected && back.closest("[hidden]") === null) {
      back.focus();
    } else {
      this.fallback();
    }
  }

  /** Stops following the flow. */
  dispose(): void {
    this.stop();
  }

  /** The default selection of a dialog: the offer's depends on who asked. */
  private defaultOf(part: HTMLElement): HTMLElement | null {
    if (part === this.offer) {
      const state = this.flow.state;
      return state.name === "offered" && state.byHand ? this.accept : this.later;
    }
    if (part === this.progress) {
      return this.cancel.hidden ? null : this.cancel;
    }
    return this.close;
  }

  private draw(state: UpdateState): void {
    const texts = this.strings.updates;
    const offer = this.flow.shownOffer;
    if (offer !== null) {
      this.offerTitle.textContent = texts.offerTitle(offer.version);
      setMessage(this.offerNotes, summarizeNotes(offer.notes) ?? "");
      this.offerQuestion.textContent = texts.offerQuestion(offer.currentVersion);
    }
    if (state.name === "downloading" || state.name === "installing") {
      const installing = state.name === "installing";
      this.progressTitle.textContent = installing
        ? texts.installing
        : texts.downloadingTitle(state.offer.version);
      const fraction = installing ? 1 : downloadFraction(state.downloadedBytes, state.totalBytes);
      this.track.classList.toggle("indeterminate", installing || fraction === null);
      this.bar.style.transform = `scaleX(${Math.round((fraction ?? 0) * 1000) / 1000})`;
      if (fraction === null) {
        this.track.removeAttribute("aria-valuenow");
      } else {
        this.track.setAttribute("aria-valuenow", String(Math.round(fraction * 100)));
      }
      setMessage(
        this.progressDetail,
        installing ? "" : this.downloaded(state.downloadedBytes, state.totalBytes),
      );
      setMessage(this.progressHint, installing ? "" : texts.downloadingHint);
      // Once installing, nothing can be stopped: no button, no key.
      this.cancel.hidden = installing;
      this.progress.dataset.prompts = installing ? "none" : "updating";
      if (installing && document.activeElement === this.cancel) {
        this.cancel.blur();
      }
    }
    if (state.name === "failed") {
      const current = state.offer.currentVersion;
      this.failureText.textContent =
        state.failure === "network" ? texts.failedNetwork(current) : texts.failedOther(current);
    }
  }

  /** "12 MB di 134 MB", or only the megabytes when the size is unknown. */
  private downloaded(bytes: number, total: number | null): string {
    const got = formatSize(bytes, this.strings);
    return total === null || total <= 0 ? got : this.strings.downloadedOf(got, formatSize(total, this.strings));
  }
}

/** The fraction downloaded, in [0, 1], or `null` when the size is unknown. */
export function downloadFraction(bytes: number, total: number | null): number | null {
  if (total === null || !(total > 0) || !Number.isFinite(bytes)) {
    return null;
  }
  return Math.min(Math.max(bytes / total, 0), 1);
}

/** A game dialog labelled by its title (`titleId`), holding `children`. */
function dialog(titleId: string, role: string, ...children: HTMLElement[]): HTMLElement {
  const box = el("div", "game-dialog update-dialog");
  box.setAttribute("role", role);
  box.setAttribute("aria-modal", "true");
  const title = children[0];
  if (title !== undefined) {
    title.id = titleId;
    box.setAttribute("aria-labelledby", titleId);
  }
  box.append(...children);
  return box;
}
