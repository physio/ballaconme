/**
 * The app's own updates as the UI sees them (ADR 0031): checking for a newer version at start-up
 * and by hand, offering it in a game dialog on the home screen only, and installing it with a
 * progress screen.
 *
 * - At start-up the check runs once, and only when the computer says it is online. Any failure
 *   is silent: a gym often has no network, and the game must never complain about it.
 * - A check by hand (the game menu's "Cerca aggiornamenti") always answers: the newest version
 *   already, an update (offered even if skipped before: the teacher asked), or why it could
 *   not check.
 * - The **update offer** shows only on the home screen. One found during a preparation, a round
 *   or the results waits until the teacher is back home, and nothing installs anywhere else.
 * - "Più tardi" offers it again at the next start; "Salta questa versione" remembers the version
 *   on this computer, and only a newer one is offered at start-up from then on.
 * - Installing downloads the installer (it can be cancelled), the engine verifies its signature
 *   and runs it: the app closes and starts again in the new version. Any failure keeps the
 *   installed version, and says so kindly.
 */

import type { UpdateCheck, UpdateProgress } from "../ipc/contract";
import { isNewerVersion, parseVersion } from "./version";

/** A newer version, as the update dialog offers it. */
export interface UpdateOffer {
  readonly version: string;
  readonly currentVersion: string;
  /** The release notes, or `null`; the dialog shows a summary. */
  readonly notes: string | null;
}

/** Why a check or an installation failed, as the UI tells it. */
export type UpdateFailure = "network" | "failed";

/**
 * What the updates need from the engine, as a port: the Tauri commands in the app, a pretend
 * updater in the demo, fakes in the tests. Every method rejects with an error whose `code` is
 * one of the contract's (`network`, `updateFailed`, `cancelled`, …).
 */
export interface Updater {
  /** Asks the published manifest whether a newer version exists. */
  check(): Promise<UpdateCheck>;
  /**
   * Downloads and installs the update the last check found, telling `onProgress`. In the app it
   * never resolves: the app closes and starts again in the new version.
   */
  install(onProgress: (progress: UpdateProgress) => void): Promise<void>;
  /** Stops the download: `install` rejects with `cancelled`. */
  cancel(): Promise<void>;
}

/** Where the version the teacher skipped is kept: on this computer only. */
export interface SkippedVersionStore {
  get(): string | null;
  set(version: string): void;
}

/** The local storage key of the skipped version. */
export const SKIPPED_VERSION_KEY = "ballaconme.skippedUpdate";

/** A skipped-version store in `storage` (the page's local storage), forgiving a refusing one. */
export function storageSkippedVersion(storage: () => Storage): SkippedVersionStore {
  return {
    get: () => {
      try {
        return storage().getItem(SKIPPED_VERSION_KEY);
      } catch {
        return null;
      }
    },
    set: (version) => {
      try {
        storage().setItem(SKIPPED_VERSION_KEY, version);
      } catch {
        // Not remembering the skipped version only means it is offered again.
      }
    },
  };
}

/** What the updates are doing. */
export type UpdateState =
  | { readonly name: "idle" }
  | { readonly name: "checking"; readonly byHand: boolean }
  /** A newer version waits for the teacher's answer, shown on the home screen only. */
  | { readonly name: "offered"; readonly offer: UpdateOffer; readonly byHand: boolean }
  | {
      readonly name: "downloading";
      readonly offer: UpdateOffer;
      readonly downloadedBytes: number;
      readonly totalBytes: number | null;
    }
  /** Downloaded and verified: the installer runs and the app starts again. */
  | { readonly name: "installing"; readonly offer: UpdateOffer }
  /** The installation failed: the installed version stays. */
  | { readonly name: "failed"; readonly offer: UpdateOffer; readonly failure: UpdateFailure };

/** What a check by hand found, for the game menu to say. */
export type CheckOutcome = "offered" | "upToDate" | "offline" | "failed";

/** The answer of a check by hand that found nothing to offer. */
export interface CheckAnswer {
  readonly outcome: CheckOutcome;
  /** The installed version, when the engine told it. */
  readonly currentVersion: string | null;
}

/** What the update flow is made of. */
export interface UpdateFlowOptions {
  readonly updater: Updater;
  readonly skipped: SkippedVersionStore;
  /** Whether the computer says it is online (`navigator.onLine`): offline, nothing is asked. */
  readonly online: () => boolean;
  /** Where failures go, for the developers; `console.info` by default. */
  readonly log?: (message: string, reason: unknown) => void;
}

/** The error code of a rejection, if it has one. */
function codeOf(reason: unknown): string | null {
  if (typeof reason === "object" && reason !== null && "code" in reason) {
    const { code } = reason as { code: unknown };
    return typeof code === "string" ? code : null;
  }
  return null;
}

/** The updates of the app. */
export class UpdateFlow {
  private readonly updater: Updater;
  private readonly skipped: SkippedVersionStore;
  private readonly online: () => boolean;
  private readonly log: (message: string, reason: unknown) => void;
  private readonly listeners = new Set<(state: UpdateState) => void>();
  private current: UpdateState = { name: "idle" };
  private atHome = false;
  private startChecked = false;
  /** The check in progress, which a check by hand joins. */
  private checking: Promise<UpdateCheck> | null = null;

  constructor(options: UpdateFlowOptions) {
    this.updater = options.updater;
    this.skipped = options.skipped;
    this.online = options.online;
    this.log = options.log ?? ((message, reason) => console.info(message, reason));
  }

  get state(): UpdateState {
    return this.current;
  }

  /** The update the dialog offers now: one waiting for an answer, while the home screen shows. */
  get shownOffer(): UpdateOffer | null {
    return this.current.name === "offered" && this.atHome ? this.current.offer : null;
  }

  /** Calls `listener` on every change; returns a function that stops it. */
  subscribe(listener: (state: UpdateState) => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  /**
   * Tells whether the home screen shows: an offer found elsewhere shows when the teacher is back
   * home, and nothing installs anywhere else.
   */
  setAtHome(atHome: boolean): void {
    if (atHome === this.atHome) {
      return;
    }
    this.atHome = atHome;
    this.notify();
  }

  /**
   * The check at start-up: once per start, only when online, silent on any failure. A newer
   * version is offered unless the teacher skipped it (or a newer one).
   */
  async checkAtStart(): Promise<void> {
    if (this.startChecked) {
      return;
    }
    this.startChecked = true;
    if (!this.online()) {
      return;
    }
    let answer: UpdateCheck;
    try {
      answer = await this.runCheck(false);
    } catch (reason) {
      this.log("the check for updates at start-up failed", reason);
      this.settleCheck();
      return;
    }
    if (this.current.name !== "checking" || this.current.byHand) {
      // A check by hand joined this one, and answers it.
      return;
    }
    if (answer.type === "available" && this.isSkipped(answer.version)) {
      this.set({ name: "idle" });
      return;
    }
    this.answer(answer, false);
  }

  /**
   * The check by hand: offers any newer version (even a skipped one) and says what it found
   * otherwise. Joins a check already running.
   */
  async checkByHand(): Promise<CheckAnswer> {
    if (this.current.name === "offered") {
      // An update already waits: the dialog shows it again.
      this.set({ ...this.current, byHand: true });
      return { outcome: "offered", currentVersion: this.current.offer.currentVersion };
    }
    if (this.isInstalling()) {
      return { outcome: "offered", currentVersion: null };
    }
    if (!this.online()) {
      return { outcome: "offline", currentVersion: null };
    }
    try {
      const answer = await this.runCheck(true);
      this.answer(answer, true);
      return {
        outcome: answer.type === "available" ? "offered" : "upToDate",
        currentVersion: answer.currentVersion,
      };
    } catch (reason) {
      this.log("the check for updates failed", reason);
      this.settleCheck();
      return { outcome: codeOf(reason) === "network" ? "offline" : "failed", currentVersion: null };
    }
  }

  /** "Più tardi": the offer closes, and comes back at the next start. */
  later(): void {
    if (this.current.name === "offered") {
      this.set({ name: "idle" });
    }
  }

  /** "Salta questa versione": remembered on this computer; only a newer one is offered again. */
  skip(): void {
    if (this.current.name === "offered") {
      this.skipped.set(this.current.offer.version);
      this.set({ name: "idle" });
    }
  }

  /**
   * "Sì, aggiorna": downloads and installs the offered update, on the home screen only. Resolves
   * when the installation failed or was cancelled; in the app, success restarts it first.
   */
  async accept(): Promise<void> {
    if (this.current.name !== "offered" || !this.atHome) {
      return;
    }
    const offer = this.current.offer;
    this.set({ name: "downloading", offer, downloadedBytes: 0, totalBytes: null });
    try {
      await this.updater.install((progress) => this.progress(offer, progress));
    } catch (reason) {
      if (codeOf(reason) === "cancelled") {
        this.set({ name: "idle" });
        return;
      }
      this.log("the update failed", reason);
      this.set({
        name: "failed",
        offer,
        failure: codeOf(reason) === "network" ? "network" : "failed",
      });
    }
  }

  /** "Annulla" during the download: the installed version stays. */
  async cancel(): Promise<void> {
    if (this.current.name !== "downloading") {
      return;
    }
    try {
      await this.updater.cancel();
    } catch (reason) {
      this.log("the update could not be cancelled", reason);
    }
  }

  /** Closes the message of a failed installation. */
  dismiss(): void {
    if (this.current.name === "failed") {
      this.set({ name: "idle" });
    }
  }

  /** Whether the update is downloading or installing: nothing else may happen meanwhile. */
  isInstalling(): boolean {
    return this.current.name === "downloading" || this.current.name === "installing";
  }

  private runCheck(byHand: boolean): Promise<UpdateCheck> {
    if (this.checking === null) {
      this.set({ name: "checking", byHand });
      this.checking = this.updater.check().finally(() => {
        this.checking = null;
      });
    } else if (byHand && this.current.name === "checking") {
      this.set({ name: "checking", byHand: true });
    }
    return this.checking;
  }

  /** A failed check leaves nothing to show. */
  private settleCheck(): void {
    if (this.current.name === "checking") {
      this.set({ name: "idle" });
    }
  }

  private answer(answer: UpdateCheck, byHand: boolean): void {
    if (answer.type === "available") {
      const offer: UpdateOffer = {
        version: answer.version,
        currentVersion: answer.currentVersion,
        notes: answer.notes,
      };
      this.set({ name: "offered", offer, byHand });
    } else {
      this.settleCheck();
    }
  }

  private progress(offer: UpdateOffer, progress: UpdateProgress): void {
    if (!this.isInstalling()) {
      return;
    }
    if (progress.type === "installing") {
      this.set({ name: "installing", offer });
    } else {
      this.set({
        name: "downloading",
        offer,
        downloadedBytes: progress.downloadedBytes,
        totalBytes: progress.totalBytes,
      });
    }
  }

  /** Whether `version` is the skipped version, or older than it; nothing is, past a bad record. */
  private isSkipped(version: string): boolean {
    const skipped = this.skipped.get();
    return skipped !== null && parseVersion(skipped) !== null && !isNewerVersion(version, skipped);
  }

  private set(state: UpdateState): void {
    this.current = state;
    this.notify();
  }

  private notify(): void {
    for (const listener of [...this.listeners]) {
      listener(this.current);
    }
  }
}
