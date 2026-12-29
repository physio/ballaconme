/**
 * The colleagues' server's dialog (ADR 0033), inside the game menu: "Server dei colleghi" swaps
 * the menu's choices for it, as the question before freeing up space does, and back returns to
 * them, on the entry.
 *
 * Without a server, or with a key the server refuses, it asks for the invitation: pasting it
 * anywhere in the dialog (Ctrl+V) fills the field, and "Collega" connects, the server confirming
 * the key; the field is typed in too. Connected, it shows the server's host, the label of the key
 * and how the server fared lately, the "Condividi i passi studiati ◀ Sì ▶" switch (on by default)
 * and "Scollega questo computer", which asks first, in the dialog, with "No" selected. The keys,
 * the gamepad and the mouse work throughout; the access key never shows once connected, since
 * the engine never tells it. With a key the server refuses, the dialog asks for a new invitation
 * and offers "Scollega questo computer", without the sharing switch.
 */

import type { ColleaguesServer } from "../ipc/contract";
import { EngineError } from "../ipc/engine";
import type { ColleaguesStrings, Strings } from "../i18n/strings";
import { Cycler } from "./cycler";
import { button, el, setMessage } from "./dom";
import { onBack } from "./navigator";
import { settingRow } from "./settings-tabs";

/** The colleagues' server as the dialog sees it: the engine's four commands. */
export interface ColleaguesServerActions {
  get(): Promise<ColleaguesServer>;
  /** Connects with a pasted invitation; rejects with an `EngineError` and changes nothing. */
  connect(invitation: string): Promise<ColleaguesServer>;
  disconnect(): Promise<void>;
  setSharing(sharing: boolean): Promise<ColleaguesServer>;
}

/** What the dialog says when a command rejected with `error`. */
export function colleaguesErrorText(error: unknown, texts: ColleaguesStrings): string {
  switch (EngineError.from(error).code) {
    case "invalidInvitation":
      return texts.invalidInvitation;
    case "network":
      return texts.unreachable;
    case "accessKeyRefused":
      return texts.keyRefused;
    case "serverIncompatible":
      return texts.incompatible;
    case "storeUnavailable":
      return texts.notSaved;
    default:
      return texts.failed;
  }
}

/** What the dialog says of `server`: where it is connected, and how the server fared lately. */
export function colleaguesStatusText(server: ColleaguesServer, texts: ColleaguesStrings): string {
  if (server.type === "notConnected") {
    return texts.intro;
  }
  const status =
    server.status === "ready"
      ? texts.statusReady
      : server.status === "unreachable"
        ? texts.statusUnreachable
        : texts.statusKeyRefused;
  return `${texts.connected(server.host, server.label)} ${status}`;
}

/** Whether the dialog asks for an invitation: no server, or one that refuses the key. */
export function asksForInvitation(server: ColleaguesServer): boolean {
  return server.type === "notConnected" || server.status === "keyRefused";
}

/** The colleagues' server's dialog, hidden until the game menu opens it. */
export class ColleaguesPanel {
  readonly root = el("div", "colleagues-panel");
  private readonly texts: ColleaguesStrings;
  private readonly status = el("p", "game-dialog-text colleagues-status");
  private readonly form = el("form", "colleagues-form");
  private readonly input = el("input", "colleagues-invitation");
  private readonly connectButton: HTMLButtonElement;
  private readonly hint = el("p", "colleagues-hint");
  private readonly sharing: Cycler<boolean>;
  private readonly sharingRow: HTMLElement;
  private readonly sharingHint = el("p", "colleagues-hint");
  private readonly disconnectButton: HTMLButtonElement;
  private readonly backButton: HTMLButtonElement;
  /** What the dialog last did, or why it could not. */
  private readonly message = el("p", "game-dialog-text colleagues-message");
  private readonly question = el("div", "game-menu-question colleagues-question");
  private readonly keep: HTMLButtonElement;
  private readonly confirm: HTMLButtonElement;
  /** The server on show; `null` while it is read. */
  private server: ColleaguesServer | null = null;
  /** Whether a command runs: the controls wait. */
  private busy = false;
  /** Whether the dialog shows; a late answer after it closed only updates what it remembers. */
  private shown = false;

  constructor(
    strings: Strings,
    private readonly actions: ColleaguesServerActions,
    /** Back to the game menu's choices. */
    private readonly leave: () => void,
  ) {
    const texts = strings.colleagues;
    this.texts = texts;
    this.status.setAttribute("aria-live", "polite");
    this.message.setAttribute("aria-live", "polite");

    const label = el("label", "field-label", texts.invitationLabel);
    this.input.id = "colleagues-invitation";
    this.input.type = "text";
    this.input.placeholder = texts.invitationPlaceholder;
    this.input.autocomplete = "off";
    this.input.spellcheck = false;
    label.htmlFor = this.input.id;
    // Its own click, for the keys and the gamepad as for the mouse; Enter in the field submits.
    this.connectButton = button("primary colleagues-connect", texts.connect, () => void this.connect());
    const row = el("div", "url-row");
    row.append(this.input, this.connectButton);
    this.form.append(label, row, this.hint);
    this.hint.textContent = texts.pasteHint;
    this.form.addEventListener("submit", (event) => {
      event.preventDefault();
      void this.connect();
    });

    this.sharing = new Cycler<boolean>({
      className: "colleagues-sharing",
      label: texts.sharing,
      text: (on) => (on ? strings.yes : strings.no),
      choose: (on) => void this.switchSharing(on),
    });
    this.sharingRow = settingRow(texts.sharing, this.sharing.root);
    this.sharingHint.textContent = texts.sharingHint;
    this.disconnectButton = button("danger colleagues-disconnect", texts.disconnect, () =>
      this.askToDisconnect(),
    );
    this.backButton = button("secondary colleagues-back", strings.back, () => this.back());

    const choices = el("div", "colleagues-choices");
    choices.dataset.navWrap = "";
    choices.append(this.form, this.sharingRow, this.sharingHint, this.disconnectButton, this.backButton);

    this.keep = button("secondary colleagues-keep", texts.disconnectNo, () => this.cancelQuestion());
    this.confirm = button("danger colleagues-confirm-disconnect", texts.disconnectYes, () =>
      void this.confirmDisconnect(),
    );
    const answers = el("div", "button-row");
    answers.dataset.navWrap = "";
    answers.append(this.keep, this.confirm);
    this.question.append(el("p", "game-dialog-text", texts.disconnectQuestion), answers);
    this.question.setAttribute("role", "alertdialog");
    this.question.hidden = true;
    // A question with a safe answer, for the prompt bar: back says no.
    this.question.dataset.prompts = "question";

    this.root.append(this.status, choices, this.question, this.message);
    this.root.dataset.prompts = "menu";
    this.root.hidden = true;
    setMessage(this.message, "");
    // Back says no to the question, then returns to the game menu.
    onBack(this.root, () => this.back());
    // A pasted invitation goes into the field, wherever the selection is in the dialog: never
    // into the home screen's address field.
    this.root.addEventListener("paste", (event) => this.paste(event));
    this.render();
  }

  /** Whether the dialog shows. */
  get isOpen(): boolean {
    return !this.root.hidden;
  }

  /** Shows the dialog, reads the server of this computer, and selects what comes first. */
  async open(): Promise<void> {
    this.root.hidden = false;
    this.shown = true;
    setMessage(this.message, "");
    this.question.hidden = true;
    this.input.value = "";
    if (this.server === null) {
      this.render();
      this.backButton.focus();
    }
    try {
      this.server = await this.actions.get();
    } catch (error) {
      this.server = this.server ?? { type: "notConnected" };
      setMessage(this.message, colleaguesErrorText(error, this.texts));
    }
    if (!this.shown) {
      return;
    }
    this.render();
    this.focusFirst();
  }

  /** Hides the dialog. */
  close(): void {
    this.shown = false;
    this.root.hidden = true;
    this.question.hidden = true;
  }

  /** Back: says no to the question, or returns to the game menu, once no command runs. */
  back(): boolean {
    if (this.busy) {
      return true;
    }
    if (!this.question.hidden) {
      this.cancelQuestion();
      return true;
    }
    this.leave();
    return true;
  }

  /** The default selection: the field without a server, the sharing switch with one. */
  private focusFirst(): void {
    if (this.server !== null && !asksForInvitation(this.server)) {
      this.sharing.root.focus();
    } else if (this.server !== null) {
      this.input.focus();
    } else {
      this.backButton.focus();
    }
  }

  /** Shows the server on show, and the controls it allows. */
  private render(): void {
    const server = this.server;
    const busy = this.busy;
    this.status.textContent = server === null ? this.texts.reading : colleaguesStatusText(server, this.texts);
    const asks = server !== null && asksForInvitation(server);
    this.form.hidden = !asks;
    const connected = server?.type === "connected" ? server : null;
    // A refused key shares nothing: the switch waits for a new invitation.
    this.sharingRow.hidden = connected === null || asks;
    this.sharingHint.hidden = connected === null || asks;
    this.disconnectButton.hidden = connected === null;
    if (connected !== null) {
      this.sharing.show([true, false], connected.sharing);
    }
    this.input.disabled = busy;
    this.connectButton.disabled = busy;
    this.sharing.disabled = busy;
    this.disconnectButton.disabled = busy;
    this.keep.disabled = busy;
    this.confirm.disabled = busy;
    this.root.setAttribute("aria-busy", busy ? "true" : "false");
  }

  /** Runs `command`, the controls waiting meanwhile; says why it failed, if it did. */
  private async run(command: () => Promise<void>): Promise<boolean> {
    if (this.busy) {
      return false;
    }
    this.busy = true;
    setMessage(this.message, "");
    this.render();
    let done = true;
    try {
      await command();
    } catch (error) {
      setMessage(this.message, colleaguesErrorText(error, this.texts));
      done = false;
    }
    this.busy = false;
    this.render();
    return done;
  }

  /** Connects with the invitation in the field; an empty field says how to get one. */
  private async connect(): Promise<void> {
    const invitation = this.input.value.trim();
    if (invitation === "") {
      setMessage(this.message, this.texts.invalidInvitation);
      this.input.focus();
      return;
    }
    this.connectButton.textContent = this.texts.connecting;
    const connected = await this.run(async () => {
      this.server = await this.actions.connect(invitation);
    });
    this.connectButton.textContent = this.texts.connect;
    if (connected) {
      // The key never shows again.
      this.input.value = "";
      this.sharing.root.focus();
    } else {
      this.input.focus();
    }
  }

  /** Turns analysis sharing on or off; on failure the switch shows what holds. */
  private async switchSharing(on: boolean): Promise<void> {
    const done = await this.run(async () => {
      this.server = await this.actions.setSharing(on);
    });
    if (!done) {
      this.render();
    }
    this.sharing.root.focus();
  }

  /** Asks before disconnecting, with "No" selected. */
  private askToDisconnect(): void {
    if (this.busy) {
      return;
    }
    setMessage(this.message, "");
    this.question.hidden = false;
    this.keep.focus();
  }

  /** Says no: back on "Scollega questo computer". */
  private cancelQuestion(): void {
    this.question.hidden = true;
    this.disconnectButton.focus();
  }

  /** Disconnects, then asks for an invitation again. */
  private async confirmDisconnect(): Promise<void> {
    const done = await this.run(async () => {
      await this.actions.disconnect();
      this.server = { type: "notConnected" };
    });
    this.question.hidden = true;
    if (done) {
      setMessage(this.message, this.texts.disconnected);
      this.input.focus();
    } else {
      this.disconnectButton.focus();
    }
  }

  /** A paste anywhere in the dialog fills the invitation field, when it asks for one. */
  private paste(event: ClipboardEvent): void {
    event.stopPropagation();
    if (this.form.hidden || this.busy) {
      event.preventDefault();
      return;
    }
    if (event.target === this.input) {
      return;
    }
    event.preventDefault();
    const text = event.clipboardData?.getData("text") ?? "";
    if (text.trim() === "") {
      return;
    }
    this.input.value = text.trim();
    this.connectButton.focus();
  }
}
