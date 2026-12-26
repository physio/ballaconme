/**
 * The game menu (ADR 0027): what Escape or Backspace opens on the home screen, where there is
 * nothing to go back to, as on a console game's title screen. It holds what a game keeps out of
 * the way: full screen ("Schermo intero ◀ Sì ▶") and quitting the game. "Continua" is selected,
 * so that a stray Escape costs nothing; Escape again, or "Continua", closes it. The prompt bar's
 * "Esc Menu" opens it for the mouse and touch (ADR 0025).
 */

import type { Strings } from "../i18n/strings";
import { Cycler } from "./cycler";
import { button, el } from "./dom";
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
}

/** The game menu of the home screen, hidden until it opens. */
export class GameMenu {
  readonly root = el("div", "dialog-backdrop game-menu");
  private readonly resume: HTMLButtonElement;
  private readonly fullscreen: Cycler<boolean>;
  private readonly stopListening: () => void;
  /** What was selected when the menu opened, selected again when it closes. */
  private before: HTMLElement | null = null;

  constructor(strings: Strings, actions: GameMenuActions) {
    const box = el("div", "game-dialog");
    box.setAttribute("role", "dialog");
    box.setAttribute("aria-modal", "true");
    const title = el("h3", "game-dialog-title", strings.gameMenuTitle);
    title.id = "game-menu-title";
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

    const choices = el("div", "game-menu-choices");
    choices.dataset.navWrap = "";
    choices.append(this.resume, settingRow(strings.fullscreenSetting, this.fullscreen.root), quit);
    box.append(title, choices);
    this.root.append(box);
    this.root.dataset.navScope = "";
    // A menu over the home screen, for the prompt bar: back closes it (ADR 0025).
    this.root.dataset.prompts = "menu";
    this.root.hidden = true;
    onBack(this.root, () => this.close());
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
    this.root.hidden = false;
    this.resume.focus();
    return true;
  }

  /** Closes the menu, on what was selected before it. Returns whether it was open. */
  close(): boolean {
    if (!this.isOpen) {
      return false;
    }
    this.root.hidden = true;
    const back = this.before;
    this.before = null;
    if (back !== null && back.isConnected && back.closest("[hidden]") === null) {
      back.focus();
    }
    return true;
  }

  /** Stops following full screen. */
  dispose(): void {
    this.stopListening();
  }
}
