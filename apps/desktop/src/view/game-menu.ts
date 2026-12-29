/**
 * The game menu (ADR 0027): what Escape or Backspace opens on the home screen, where there is
 * nothing to go back to, as on a console game's title screen. It holds what a game keeps out of
 * the way: full screen ("Schermo intero ◀ Sì ▶"), freeing up the space of the playback cache
 * ("Libera spazio (1,2 GB)", ADR 0028) and quitting the game. "Continua" is selected, so that a
 * stray Escape costs nothing; Escape again, or "Continua", closes it. The prompt bar's "Esc Menu"
 * opens it for the mouse and touch (ADR 0025).
 *
 * "Libera spazio" asks first, in the menu itself, with the size and "No" selected; Escape says no.
 * Once the space is freed, the menu says how much, and stays open on "Libera spazio". With nothing
 * cached it says so at once, without asking.
 *
 * At its foot the menu shows the app version ("Versione 0.1.0"), small and never selected, so that
 * a teacher reporting a problem can tell which version they run (#143). When the version cannot be
 * told, nothing shows.
 *
 * "Cerca aggiornamenti" checks for a newer version of the app by hand (ADR 0031): the menu says
 * that the newest version is installed, or why it could not check, and stays open on it; when an
 * update is found, the menu closes and the update dialog offers it.
 *
 * "Server dei colleghi" opens the colleagues' server's dialog in the menu (ADR 0033,
 * `colleagues-panel.ts`); back returns to the choices, on the entry.
 */

import { formatSize } from "../i18n/format";
import type { Strings } from "../i18n/strings";
import type { CheckAnswer } from "../update/update-flow";
import { Cycler } from "./cycler";
import { ColleaguesPanel, type ColleaguesServerActions } from "./colleagues-panel";
import { button, el, setMessage } from "./dom";
import { onBack } from "./navigator";
import { settingRow } from "./settings-tabs";

/** Full screen as the game menu sees it: what it is, switching it, and hearing of its changes. */
export interface FullscreenSwitch {
  readonly fullscreen: boolean;
  set(fullscreen: boolean): void;
  subscribe(listener: (fullscreen: boolean) => void): () => void;
}

/** What the game menu asks of the app. */
export interface GameMenuActions {
  readonly fullscreen: FullscreenSwitch;
  /** Closes the game, as Alt+F4 does. */
  quit(): void;
  /**
   * The app version, such as "0.1.0", for the menu's foot. `null`, an empty text or a rejection
   * when it cannot be told: the menu then shows none.
   */
  version(): Promise<string | null>;
}

/** The playback cache as the game menu sees it: its size, hearing of its changes, emptying it. */
export interface PlaybackCacheSpace {
  /** How many bytes the playback cache takes now. */
  bytes(): number;
  /** Calls `listener` when the size may have changed; returns a function that stops it. */
  subscribe(listener: () => void): () => void;
  /** Empties the cache: resolves with the bytes freed, or `null` when it could not. */
  free(): Promise<number | null>;
}

/** The check for updates by hand, as the game menu sees it (ADR 0031). */
export interface UpdateCheckAction {
  /** Checks; an update found is offered by the update dialog once the menu closes. */
  check(): Promise<CheckAnswer>;
}

/** The game menu of the home screen, hidden until it opens. */
export class GameMenu {
  readonly root = el("div", "dialog-backdrop game-menu");
  private readonly resume: HTMLButtonElement;
  private readonly fullscreen: Cycler<boolean>;
  private readonly stopListening: () => void;
  private readonly strings: Strings;
  private readonly space: PlaybackCacheSpace | undefined;
  private readonly choices = el("div", "game-menu-choices");
  private readonly freeSpace: HTMLButtonElement | null = null;
  /** What the menu last did, under its choices: the space freed, or why not. */
  private readonly status = el("p", "game-dialog-text game-menu-status");
  /** The app version, at the menu's foot: text only, never selected. */
  private readonly version = el("p", "game-menu-version");
  /** Whether the menu was disposed of: a version told late is not shown. */
  private disposed = false;
  /** The question before freeing up space, in place of the choices. */
  private readonly question = el("div", "game-menu-question");
  private readonly questionText = el("p", "game-dialog-text game-menu-question-text");
  private readonly keep: HTMLButtonElement;
  private readonly confirm: HTMLButtonElement;
  /** Whether the cache is being emptied: the answers wait. */
  private freeing = false;
  /** "Cerca aggiornamenti", when the app can update itself. */
  private readonly checkUpdates: HTMLButtonElement | null = null;
  /** Whether a check by hand runs: a second press waits for it. */
  private checking = false;
  /** What was selected when the menu opened, selected again when it closes. */
  private before: HTMLElement | null = null;
  private readonly title: HTMLElement;
  /** "Server dei colleghi" and its dialog, when the app has a colleagues' server to offer. */
  private readonly colleaguesEntry: HTMLButtonElement | null = null;
  private readonly colleagues: ColleaguesPanel | null = null;

  constructor(
    strings: Strings,
    actions: GameMenuActions,
    space?: PlaybackCacheSpace,
    private readonly updates?: UpdateCheckAction,
    colleagues?: ColleaguesServerActions,
  ) {
    this.strings = strings;
    this.space = space;
    const box = el("div", "game-dialog");
    box.setAttribute("role", "dialog");
    box.setAttribute("aria-modal", "true");
    const title = el("h3", "game-dialog-title", strings.gameMenuTitle);
    title.id = "game-menu-title";
    this.title = title;
    box.setAttribute("aria-labelledby", title.id);

    this.resume = button("secondary game-menu-resume", strings.gameMenuResume, () => this.close());
    this.resume.dataset.navDefault = "";
    this.fullscreen = new Cycler<boolean>({
      className: "game-menu-fullscreen",
      label: strings.fullscreenSetting,
      text: (on) => (on ? strings.yes : strings.no),
      choose: (on) => actions.fullscreen.set(on),
    });
    this.fullscreen.show([true, false], actions.fullscreen.fullscreen);
    this.stopListening = actions.fullscreen.subscribe((on) => this.fullscreen.show([true, false], on));
    const quit = button("danger game-menu-quit", strings.quitGame, () => actions.quit());

    this.choices.dataset.navWrap = "";
    this.choices.append(this.resume, settingRow(strings.fullscreenSetting, this.fullscreen.root));
    let stopSpace = (): void => undefined;
    if (space !== undefined) {
      this.freeSpace = button("secondary game-menu-free-space", "", () => this.askToFreeSpace());
      this.choices.append(this.freeSpace);
      stopSpace = space.subscribe(() => this.showSpace());
    }
    // Right after "Libera spazio" (ADR 0033).
    if (colleagues !== undefined) {
      this.colleaguesEntry = button("secondary game-menu-colleagues", strings.colleagues.title, () =>
        this.openColleagues(),
      );
      this.colleagues = new ColleaguesPanel(strings, colleagues, () => this.closeColleagues());
      this.choices.append(this.colleaguesEntry);
    }
    if (updates !== undefined) {
      this.checkUpdates = button("secondary game-menu-check-updates", strings.updates.check, () =>
        void this.checkForUpdates(),
      );
      this.choices.append(this.checkUpdates);
    }
    this.choices.append(quit);

    this.keep = button("secondary game-menu-keep", strings.freeSpaceNo, () => this.cancelQuestion());
    this.keep.dataset.navDefault = "";
    this.confirm = button("danger game-menu-confirm-free", strings.freeSpaceYes, () => void this.confirmFreeSpace());
    const answers = el("div", "button-row");
    answers.dataset.navWrap = "";
    answers.append(this.keep, this.confirm);
    this.question.append(this.questionText, answers);
    this.question.hidden = true;
    this.question.setAttribute("role", "alertdialog");
    this.question.setAttribute("aria-labelledby", title.id);

    this.status.setAttribute("aria-live", "polite");
    setMessage(this.status, "");
    this.version.hidden = true;
    box.append(title, this.choices, this.question);
    if (this.colleagues !== null) {
      box.append(this.colleagues.root);
    }
    box.append(this.status, this.version);
    this.root.append(box);
    this.root.dataset.navScope = "";
    // A menu over the home screen, for the prompt bar: back closes it (ADR 0025).
    this.root.dataset.prompts = "menu";
    this.root.hidden = true;
    const stopFullscreen = this.stopListening;
    this.stopListening = () => {
      stopFullscreen();
      stopSpace();
    };
    this.showSpace();
    void this.showVersion(actions);
    // Back says no to the question, then closes the menu.
    onBack(this.root, () => {
      if (!this.question.hidden) {
        this.cancelQuestion();
        return true;
      }
      return this.close();
    });
    // A click beside the menu closes it, as Escape does.
    this.root.addEventListener("click", (event) => {
      if (event.target === this.root) {
        this.close();
      }
    });
  }

  /** Whether the menu shows. */
  get isOpen(): boolean {
    return !this.root.hidden;
  }

  /** Opens the menu with "Continua" selected. Returns whether it opened (it was closed). */
  open(): boolean {
    if (this.isOpen) {
      return false;
    }
    const active = document.activeElement;
    this.before = active instanceof HTMLElement && active !== document.body ? active : null;
    setMessage(this.status, "");
    this.showChoices();
    this.root.hidden = false;
    this.resume.focus();
    return true;
  }

  /** Closes the menu, on what was selected before it. Returns whether it was open. */
  close(): boolean {
    if (!this.isOpen || this.freeing) {
      return false;
    }
    this.showChoices();
    this.root.hidden = true;
    const back = this.before;
    this.before = null;
    if (back !== null && back.isConnected && back.closest("[hidden]") === null) {
      back.focus();
    }
    return true;
  }

  /** Stops following full screen and the playback cache. */
  dispose(): void {
    this.disposed = true;
    this.stopListening();
  }

  /** Shows the app version at the menu's foot once it is told; nothing when it cannot be. */
  private async showVersion(actions: GameMenuActions): Promise<void> {
    let version: string | null;
    try {
      version = await actions.version();
    } catch {
      version = null;
    }
    const shown = version?.trim() ?? "";
    if (this.disposed || shown === "") {
      return;
    }
    this.version.textContent = this.strings.appVersion(shown);
    this.version.hidden = false;
  }

  /** The size of the playback cache, on "Libera spazio": none when it is empty. */
  private showSpace(): void {
    if (this.freeSpace === null || this.space === undefined) {
      return;
    }
    const bytes = this.space.bytes();
    this.freeSpace.textContent = this.strings.freeSpace(bytes > 0 ? formatSize(bytes, this.strings) : null);
  }

  /** The menu's choices, the question and the colleagues' server's dialog hidden. */
  private showChoices(): void {
    this.question.hidden = true;
    this.colleagues?.close();
    this.title.textContent = this.strings.gameMenuTitle;
    this.choices.hidden = false;
    this.root.dataset.prompts = "menu";
  }

  /** Whether the colleagues' server's dialog shows. */
  get colleaguesOpen(): boolean {
    return this.colleagues?.isOpen === true;
  }

  /** Opens the colleagues' server's dialog in place of the choices. */
  private openColleagues(): void {
    if (this.colleagues === null) {
      return;
    }
    setMessage(this.status, "");
    this.choices.hidden = true;
    this.title.textContent = this.strings.colleagues.title;
    void this.colleagues.open();
  }

  /** Back from the colleagues' server's dialog: the choices, on its entry. */
  private closeColleagues(): void {
    this.showChoices();
    this.colleaguesEntry?.focus();
  }

  /**
   * Checks for updates by hand, the entry saying so meanwhile; then says what it found, or closes
   * for the update dialog.
   */
  private async checkForUpdates(): Promise<void> {
    if (this.updates === undefined || this.checkUpdates === null || this.checking) {
      return;
    }
    const texts = this.strings.updates;
    this.checking = true;
    this.checkUpdates.textContent = texts.checking;
    this.checkUpdates.setAttribute("aria-busy", "true");
    setMessage(this.status, "");
    const answer = await this.updates.check();
    this.checking = false;
    this.checkUpdates.textContent = texts.check;
    this.checkUpdates.removeAttribute("aria-busy");
    switch (answer.outcome) {
      case "offered":
        // The update dialog offers it, over the home screen.
        this.close();
        return;
      case "upToDate":
        setMessage(this.status, texts.upToDate(answer.currentVersion));
        return;
      case "offline":
        setMessage(this.status, texts.offline);
        return;
      case "failed":
        setMessage(this.status, texts.checkFailed);
        return;
    }
  }

  /** Asks before freeing up space, with the size; says at once that nothing is cached. */
  private askToFreeSpace(): void {
    if (this.space === undefined) {
      return;
    }
    const bytes = this.space.bytes();
    if (bytes <= 0) {
      setMessage(this.status, this.strings.freeSpaceNothing);
      return;
    }
    setMessage(this.status, "");
    this.questionText.textContent = this.strings.freeSpaceQuestion(formatSize(bytes, this.strings));
    this.confirm.textContent = this.strings.freeSpaceYes;
    this.choices.hidden = true;
    this.question.hidden = false;
    // A question with a safe answer, for the prompt bar: back says no.
    this.root.dataset.prompts = "question";
    this.keep.focus();
  }

  /** Says no: back to the choices, on "Libera spazio". */
  private cancelQuestion(): void {
    if (this.freeing) {
      return;
    }
    this.showChoices();
    this.freeSpace?.focus();
  }

  /** Empties the cache, the answers waiting meanwhile, then says how much was freed. */
  private async confirmFreeSpace(): Promise<void> {
    if (this.space === undefined || this.freeing) {
      return;
    }
    this.freeing = true;
    this.keep.disabled = true;
    this.confirm.disabled = true;
    this.confirm.textContent = this.strings.freeSpaceWorking;
    const freed = await this.space.free();
    this.freeing = false;
    this.keep.disabled = false;
    this.confirm.disabled = false;
    setMessage(
      this.status,
      freed === null ? this.strings.freeSpaceFailed : this.strings.freeSpaceDone(formatSize(freed, this.strings)),
    );
    this.showSpace();
    if (this.isOpen) {
      this.showChoices();
      this.freeSpace?.focus();
    }
  }
}
