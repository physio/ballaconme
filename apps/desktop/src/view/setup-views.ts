/**
 * The screen before a round, for the teacher: the preparation, shown as a game's loading screen
 * (ADR 0030). The home screen (the new video's address and the library grid) is `home-view.ts`,
 * the ready screen (the lobby and its dance settings) `ready-view.ts`, the results
 * `results/results-view.ts`.
 */

import type { PreparedChoreography } from "../ipc/contract";
import { formatTimeLeft, loadingText } from "../i18n/format";
import type { Strings } from "../i18n/strings";
import type { LoadingPicture, Screen } from "../flow/app-flow";
import { asksBeforeCancelling, tellsTimeLeft } from "../flow/loading";
import { observeProgress, secondsLeft, type TimeLeft } from "../flow/time-left";
import { pickerOrder } from "./candidate-picker";
import { button, el, setMessage } from "./dom";
import { loadingDancer } from "./loading-dancer";
import { onBack } from "./navigator";
import { skeletonFigure } from "./skeleton-figure";

type ScreenOf<N extends Screen["name"]> = Extract<Screen, { name: N }>;

/** What the loading screen needs besides the screen: its clock and a timer for the time left. */
export interface LoadingClock {
  /** The time now, in milliseconds. */
  now(): number;
  /** Calls `tick` every `ms` milliseconds until the returned function is called. */
  every(ms: number, tick: () => void): () => void;
}

/** How often the time left is told again between two progress events, in milliseconds. */
export const TIME_LEFT_TICK_MS = 1_000;

/** The browser's clock and timers. */
export const BROWSER_CLOCK: LoadingClock = {
  now: () => performance.now(),
  every: (ms, tick) => {
    const timer = window.setInterval(tick, ms);
    return () => window.clearInterval(timer);
  },
};

/**
 * The picture of the video on the loading screen: its video thumbnail, else the skeleton of its
 * signature pose, else an empty frame. Never a frame of the video.
 */
export function loadingPicture(picture: LoadingPicture): HTMLElement {
  const frame = el("div", "loading-picture");
  if (picture.thumbnail !== null) {
    const image = el("img", "loading-thumbnail");
    image.alt = "";
    image.decoding = "async";
    image.draggable = false;
    image.src = picture.thumbnail;
    frame.append(image);
    frame.dataset.picture = "thumbnail";
    return frame;
  }
  const figure = picture.signaturePose === null ? null : skeletonFigure(picture.signaturePose, "loading-skeleton");
  if (figure !== null) {
    frame.append(figure);
    frame.dataset.picture = "skeleton";
    return frame;
  }
  frame.dataset.picture = "none";
  return frame;
}

/**
 * The screen's title: what is being loaded, a library entry studied again or a short load turning
 * into a study becoming an analysis.
 */
function loadingTitle(strings: Strings, screen: ScreenOf<"preparing">): string {
  if (screen.kind === "reanalysis") {
    return strings.reanalysingTitle;
  }
  if (screen.kind === "communityDance" && screen.loading.plan === "short") {
    return strings.loadingCommunityTitle;
  }
  return screen.loading.plan === "short" ? strings.loadingLibraryTitle : strings.preparingTitle;
}

/**
 * The preparation as a game's loading screen, one 16:9 screen that never scrolls: the video's
 * picture and title next to a dancing stick figure, the phase in plain words, one bar for the
 * whole preparation, the time left, and what happens next time. "Annulla" is selected; once the
 * study is under way, cancelling asks first, in the app (never with a browser dialog), with
 * "No, continua" selected, since studying again takes as long.
 */
export class PreparingView {
  readonly root = el("section", "screen preparing-screen loading-screen");
  private readonly title = el("h2", "screen-title");
  private readonly pictureSlot = el("div", "loading-picture-slot");
  private readonly videoTitle = el("p", "loading-video-title");
  private readonly label = el("p", "progress-label");
  private readonly detail = el("span", "progress-detail");
  private readonly timeLeftLine = el("p", "loading-time-left");
  private readonly track = el("div", "progress-track");
  private readonly bar = el("div", "progress-bar");
  private readonly hint = el("p", "loading-hint");
  private readonly cancel: HTMLButtonElement;
  private readonly confirm = el("div", "dialog-backdrop cancel-preparation");
  private readonly keepGoing: HTMLButtonElement;
  private readonly stop: HTMLButtonElement;
  private readonly clock: LoadingClock;
  private readonly stopTicking: () => void;
  private picture: LoadingPicture | undefined;
  private timeLeft: TimeLeft | null = null;
  private screen: ScreenOf<"preparing">;
  private strings: Strings;

  constructor(
    strings: Strings,
    screen: ScreenOf<"preparing">,
    private readonly actions: { cancel(): void },
    clock: LoadingClock = BROWSER_CLOCK,
  ) {
    this.strings = strings;
    this.screen = screen;
    this.clock = clock;
    this.cancel = button("secondary loading-cancel", strings.cancel, () => this.askToCancel());
    this.cancel.dataset.navDefault = "";
    this.track.append(this.bar);
    this.track.setAttribute("role", "progressbar");
    this.track.setAttribute("aria-valuemin", "0");
    this.track.setAttribute("aria-valuemax", "100");
    this.timeLeftLine.setAttribute("aria-live", "polite");

    const dialog = el("div", "game-dialog cancel-confirm");
    const question = el("h3", "game-dialog-title cancel-confirm-title", strings.cancelPreparationQuestion);
    question.id = "cancel-preparation-title";
    this.keepGoing = button("secondary", strings.cancelPreparationNo, () => this.closeConfirm());
    this.keepGoing.dataset.navDefault = "";
    this.stop = button("danger", strings.cancelPreparationYes, () => actions.cancel());
    const buttons = el("div", "button-row");
    buttons.dataset.navWrap = "";
    buttons.append(this.keepGoing, this.stop);
    dialog.append(question, el("p", "game-dialog-text", strings.cancelPreparationWarning), buttons);
    dialog.setAttribute("role", "alertdialog");
    dialog.setAttribute("aria-modal", "true");
    dialog.setAttribute("aria-labelledby", question.id);
    this.confirm.append(dialog);
    this.confirm.dataset.navScope = "";
    this.confirm.dataset.prompts = "question";
    this.confirm.hidden = true;
    onBack(this.confirm, () => this.closeConfirm());

    const stage = el("div", "loading-stage");
    stage.append(this.pictureSlot, loadingDancer("loading-dancer"));
    const status = el("div", "loading-status");
    const phase = el("div", "loading-phase");
    phase.append(this.label, this.detail);
    status.append(phase, this.timeLeftLine);
    this.root.append(
      this.title,
      stage,
      this.videoTitle,
      status,
      this.track,
      this.hint,
      this.cancel,
      this.confirm,
    );
    this.update(strings, screen);
    // The time left counts down, and gives up on a stall, between two progress events.
    this.stopTicking = clock.every(TIME_LEFT_TICK_MS, () => this.showTimeLeft());
  }

  update(strings: Strings, screen: ScreenOf<"preparing">): void {
    this.strings = strings;
    this.screen = screen;
    const { loading } = screen;
    this.root.dataset.kind = screen.kind;
    this.root.dataset.phase = loading.phase;
    this.title.textContent = loadingTitle(strings, screen);
    if (this.picture !== screen.picture) {
      this.picture = screen.picture;
      this.pictureSlot.replaceChildren(loadingPicture(screen.picture));
    }
    this.videoTitle.textContent = screen.title ?? screen.url;
    const text = loadingText(loading, screen.progress, strings);
    this.label.textContent = text.label;
    setMessage(this.detail, text.detail);
    // A phase of unknown length shimmers over the bar, which stays where it got to.
    this.track.classList.toggle("indeterminate", loading.phaseFraction === null);
    // A thousandth is finer than any screen's pixels.
    this.bar.style.transform = `scaleX(${Math.round(loading.overall * 1000) / 1000})`;
    this.track.setAttribute("aria-valuenow", String(Math.round(loading.overall * 100)));
    this.timeLeft = tellsTimeLeft(loading)
      ? observeProgress(this.timeLeft, loading.phase, loading.phaseFraction, this.clock.now())
      : null;
    this.showTimeLeft();
    this.hint.textContent = loading.plan === "short" ? strings.loadingLibraryHint : strings.loadingLeaveOpen;
    this.cancel.disabled = screen.cancelling;
    // While it cancels, no key does anything more.
    this.root.dataset.prompts = screen.cancelling ? "none" : "preparing";
    this.cancel.textContent = screen.cancelling ? strings.cancelling : strings.cancel;
    if (screen.cancelling) {
      this.confirm.hidden = true;
    }
  }

  /** Tells the time left, in the phase that ends the preparation only; nothing before it. */
  private showTimeLeft(): void {
    if (!tellsTimeLeft(this.screen.loading)) {
      setMessage(this.timeLeftLine, "");
      return;
    }
    setMessage(this.timeLeftLine, formatTimeLeft(secondsLeft(this.timeLeft, this.clock.now()), this.strings));
  }

  /** Selects "Annulla", so that Enter (or Escape) cancels. */
  focus(): void {
    this.cancel.focus();
  }

  /** Stops telling the time left. */
  dispose(): void {
    this.stopTicking();
  }

  /**
   * Cancels: at once before the study, else after asking, with "No, continua" selected. Returns
   * whether it did either.
   */
  askToCancel(): boolean {
    if (this.cancel.disabled || !this.confirm.hidden) {
      return false;
    }
    if (!asksBeforeCancelling(this.screen.loading)) {
      this.actions.cancel();
      return true;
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
