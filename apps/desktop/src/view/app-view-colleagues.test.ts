// @vitest-environment happy-dom

// The colleagues' server in the whole UI (ADR 0033): the game menu's dialog with the keyboard and
// the mouse, the pasted invitation, the sharing switch, disconnecting, and the lobby's note.

import { beforeEach, describe, expect, it } from "vitest";

import { FakeEngine, sampleColleaguesServer, samplePreparedChoreography } from "../ipc/fake-engine";
import { stringsFor } from "../i18n/strings";
import { AppFlow, type VideoPort } from "../flow/app-flow";
import { AppView } from "./app-view";

const it_ = stringsFor("it");
const texts = it_.colleagues;

const INVITATION = "https://ballaconme.example.org/#BCM0-12345-6789A-BCDEF-GHJKM-NPQRS-T";

class SilentVideo implements VideoPort {
  paused = true;
  load(): void {}
  unload(): void {}
  rewind(): void {}
  playFromStart(): Promise<void> {
    this.paused = false;
    return Promise.resolve();
  }
  resume(): Promise<void> {
    this.paused = false;
    return Promise.resolve();
  }
  pause(): void {
    this.paused = true;
  }
}

let engine: FakeEngine;
let root: HTMLElement;
let view: AppView;

function create(withColleagues = true): void {
  engine = new FakeEngine();
  const flow = new AppFlow({
    engine,
    timers: { setTimeout: () => undefined, clearTimeout: () => undefined },
    video: new SilentVideo(),
    random: () => 0,
    videoSource: () => "",
    log: () => undefined,
  });
  root = document.createElement("main");
  document.body.replaceChildren(root);
  view = new AppView({
    root,
    flow,
    video: document.createElement("video"),
    language: "it",
    scheduleFrame: () => undefined,
    repeat: () => undefined,
    measure: (element) => {
      const all = [...document.querySelectorAll("*")];
      return { left: 0, top: all.indexOf(element) * 50, width: 100, height: 40 };
    },
    ...(withColleagues
      ? {
          colleagues: {
            get: () => engine.getColleaguesServer(),
            connect: (invitation: string) => engine.connectColleaguesServer({ invitation }),
            disconnect: () => engine.disconnectColleaguesServer(),
            setSharing: (sharing: boolean) => engine.setAnalysisSharing({ sharing }),
          },
        }
      : {}),
  });
}

beforeEach(() => create());

function $(selector: string): HTMLElement {
  const element = root.querySelector<HTMLElement>(selector);
  if (!element) {
    throw new Error(`nothing matches ${selector}`);
  }
  return element;
}

function shown(selector: string): boolean {
  const element = root.querySelector<HTMLElement>(selector);
  return element !== null && element.closest("[hidden]") === null;
}

function press(key: string): KeyboardEvent {
  const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true });
  view.handleKey(event);
  return event;
}

function selected(): string {
  const active = document.activeElement as HTMLElement | null;
  return active?.textContent || active?.className || "";
}

async function settle(): Promise<void> {
  for (let i = 0; i < 8; i += 1) {
    await Promise.resolve();
  }
}

/** Pastes `text` with the focus where it is, as Ctrl+V does. */
function paste(text: string): ClipboardEvent {
  const event = new Event("paste", { bubbles: true, cancelable: true }) as ClipboardEvent;
  Object.defineProperty(event, "clipboardData", {
    value: { getData: (type: string) => (type === "text" ? text : "") },
  });
  (document.activeElement ?? root).dispatchEvent(event);
  return event;
}

/** Opens the game menu and the colleagues' server's dialog in it, by the keys. */
async function openDialog(): Promise<void> {
  await settle();
  press("Escape");
  $(".game-menu-colleagues").focus();
  press("Enter");
  await settle();
}

describe("the colleagues' server's dialog", () => {
  it("is an entry of the game menu, before quitting the game", async () => {
    await settle();
    press("Escape");
    const entries = [...root.querySelectorAll(".game-menu-choices > button")].map((b) => b.className);
    expect(entries.indexOf("secondary game-menu-colleagues")).toBe(entries.length - 2);
    expect($(".game-menu-colleagues").textContent).toBe(texts.title);
  });

  it("is not offered without a colleagues' server to reach", async () => {
    create(false);
    await settle();
    press("Escape");
    expect(root.querySelector(".game-menu-colleagues")).toBeNull();
  });

  it("asks for the invitation without a server, the field selected", async () => {
    await openDialog();
    expect($(".game-menu .game-dialog-title").textContent).toBe(texts.title);
    expect(shown(".game-menu-choices")).toBe(false);
    expect($(".colleagues-status").textContent).toBe(texts.intro);
    expect(shown(".colleagues-form")).toBe(true);
    expect(shown(".colleagues-sharing")).toBe(false);
    expect(shown(".colleagues-disconnect")).toBe(false);
    expect(document.activeElement).toBe($(".colleagues-invitation"));
    expect(engine.calls.at(-1)).toEqual({ command: "get_colleagues_server" });
  });

  it("puts a pasted invitation in its field, never in the home screen's address", async () => {
    await openDialog();
    $(".colleagues-back").focus();
    const event = paste(`  ${INVITATION} `);
    expect(event.defaultPrevented).toBe(true);
    expect(($(".colleagues-invitation") as HTMLInputElement).value).toBe(INVITATION);
    expect(($("#video-url") as HTMLInputElement).value).toBe("");
    expect(selected()).toBe(texts.connect);
  });

  it("connects with the pasted invitation, then shows the server and the sharing switch, never the key", async () => {
    await openDialog();
    // Pasted with the selection on Indietro: the field fills, and Collega is selected.
    $(".colleagues-back").focus();
    paste(INVITATION);
    press("Enter");
    await settle();
    expect(engine.calls).toContainEqual({
      command: "connect_colleagues_server",
      request: { invitation: INVITATION },
    });
    const server = sampleColleaguesServer();
    expect($(".colleagues-status").textContent).toBe(
      `${texts.connected(server.host, server.label)} ${texts.statusReady}`,
    );
    expect(shown(".colleagues-form")).toBe(false);
    expect(($(".colleagues-invitation") as HTMLInputElement).value).toBe("");
    expect(root.textContent).not.toContain("BCM0");
    expect(shown(".colleagues-sharing")).toBe(true);
    expect($(".colleagues-sharing").textContent).toContain(it_.yes);
    expect(document.activeElement).toBe($(".colleagues-sharing"));
  });

  it("says, waiting, that it connects, and lets nothing else be pressed meanwhile", async () => {
    engine.holdConnections = true;
    await openDialog();
    ($(".colleagues-invitation") as HTMLInputElement).value = INVITATION;
    $(".colleagues-form").dispatchEvent(new Event("submit", { cancelable: true }));
    await settle();
    expect($(".colleagues-connect").textContent).toBe(texts.connecting);
    expect(($(".colleagues-connect") as HTMLButtonElement).disabled).toBe(true);
    press("Escape");
    expect(shown(".colleagues-panel")).toBe(true);
    engine.finishConnection();
    await settle();
    expect($(".colleagues-connect").textContent).toBe(texts.connect);
    expect(shown(".colleagues-sharing")).toBe(true);
  });

  it("explains honestly why it could not connect, and keeps the invitation to fix", async () => {
    const cases = [
      ["invalidInvitation", texts.invalidInvitation],
      ["network", texts.unreachable],
      ["accessKeyRefused", texts.keyRefused],
      ["serverIncompatible", texts.incompatible],
      ["storeUnavailable", texts.notSaved],
      ["internal", texts.failed],
    ] as const;
    await openDialog();
    for (const [code, text] of cases) {
      engine.failNext("connect_colleagues_server", code);
      ($(".colleagues-invitation") as HTMLInputElement).value = INVITATION;
      $(".colleagues-form").dispatchEvent(new Event("submit", { cancelable: true }));
      await settle();
      expect($(".colleagues-message").textContent, code).toBe(text);
      expect(($(".colleagues-invitation") as HTMLInputElement).value).toBe(INVITATION);
      expect(document.activeElement).toBe($(".colleagues-invitation"));
    }
    expect(engine.colleaguesServer).toEqual({ type: "notConnected" });
  });

  it("asks for an invitation when Collega is pressed with an empty field, without the engine", async () => {
    await openDialog();
    $(".colleagues-form").dispatchEvent(new Event("submit", { cancelable: true }));
    await settle();
    expect($(".colleagues-message").textContent).toBe(texts.invalidInvitation);
    expect(engine.calls.some((call) => call.command === "connect_colleagues_server")).toBe(false);
  });

  it("switches analysis sharing with the arrows, on by default", async () => {
    engine.colleaguesServer = sampleColleaguesServer();
    await openDialog();
    expect(document.activeElement).toBe($(".colleagues-sharing"));
    press("ArrowRight");
    await settle();
    expect(engine.calls.at(-1)).toEqual({ command: "set_analysis_sharing", request: { sharing: false } });
    expect($(".colleagues-sharing").textContent).toContain(it_.no);
    expect(document.activeElement).toBe($(".colleagues-sharing"));
  });

  it("shows the switch as it holds when switching fails", async () => {
    engine.colleaguesServer = sampleColleaguesServer();
    await openDialog();
    engine.failNext("set_analysis_sharing", "storeUnavailable");
    press("ArrowRight");
    await settle();
    expect($(".colleagues-sharing").textContent).toContain(it_.yes);
    expect($(".colleagues-message").textContent).toBe(texts.notSaved);
  });

  it("tells a server that failed lately or refuses the key, and asks again for an invitation then", async () => {
    engine.colleaguesServer = { ...sampleColleaguesServer(), status: "unreachable" };
    await openDialog();
    expect($(".colleagues-status").textContent).toContain(texts.statusUnreachable);
    expect(shown(".colleagues-form")).toBe(false);
    press("Escape");
    press("Escape");
    engine.colleaguesServer = { ...sampleColleaguesServer(), status: "keyRefused" };
    await openDialog();
    expect($(".colleagues-status").textContent).toContain(texts.statusKeyRefused);
    expect(shown(".colleagues-form")).toBe(true);
    expect(shown(".colleagues-disconnect")).toBe(true);
    expect(shown(".colleagues-sharing")).toBe(false);
  });

  it("asks before disconnecting, No selected, and Escape says no", async () => {
    engine.colleaguesServer = sampleColleaguesServer();
    await openDialog();
    $(".colleagues-disconnect").click();
    expect(shown(".colleagues-question")).toBe(true);
    expect(selected()).toBe(texts.disconnectNo);
    press("Escape");
    expect(shown(".colleagues-question")).toBe(false);
    expect(document.activeElement).toBe($(".colleagues-disconnect"));
    expect(shown(".colleagues-panel")).toBe(true);
    expect(engine.colleaguesServer.type).toBe("connected");
  });

  it("disconnects once confirmed, and asks for an invitation again", async () => {
    engine.colleaguesServer = sampleColleaguesServer();
    await openDialog();
    $(".colleagues-disconnect").click();
    $(".colleagues-confirm-disconnect").click();
    await settle();
    expect(engine.colleaguesServer).toEqual({ type: "notConnected" });
    expect($(".colleagues-message").textContent).toBe(texts.disconnected);
    expect(shown(".colleagues-form")).toBe(true);
    expect(document.activeElement).toBe($(".colleagues-invitation"));
  });

  it("goes back to the game menu's choices on its entry, then closes the menu", async () => {
    await openDialog();
    $(".colleagues-back").focus();
    press("Escape");
    expect(shown(".colleagues-panel")).toBe(false);
    expect(shown(".game-menu-choices")).toBe(true);
    expect($(".game-menu .game-dialog-title").textContent).toBe(it_.gameMenuTitle);
    expect(document.activeElement).toBe($(".game-menu-colleagues"));
    press("Escape");
    expect(shown(".game-menu")).toBe(false);
  });

  it("opens on the menu's choices again after closing from the dialog", async () => {
    await openDialog();
    $(".game-menu").click();
    expect(shown(".game-menu")).toBe(false);
    press("Escape");
    expect(shown(".game-menu-choices")).toBe(true);
    expect(shown(".colleagues-panel")).toBe(false);
  });

  it("leaves a paste over the open game menu alone, outside the dialog", async () => {
    await settle();
    press("Escape");
    paste("https://www.youtube.com/watch?v=abcdefghijk");
    expect(($("#video-url") as HTMLInputElement).value).toBe("");
    expect(shown(".game-menu")).toBe(true);
  });
});

describe("the lobby", () => {
  async function toReady(origin: "store" | "colleagues" | "extracted"): Promise<void> {
    await settle();
    ($("#video-url") as HTMLInputElement).value = "https://www.youtube.com/watch?v=abcdefghijk";
    $(".url-form").dispatchEvent(new Event("submit", { cancelable: true }));
    engine.finishPreparation({ ...samplePreparedChoreography(), analysisOrigin: origin });
    await settle();
  }

  it("notes that the moves came from a colleague, to check who we follow", async () => {
    await toReady("colleagues");
    expect(root.dataset.screen).toBe("ready");
    expect($(".video-info .from-colleagues").textContent).toBe(it_.fromColleagues);
  });

  it("notes nothing of the kind for moves learnt on this computer", async () => {
    await toReady("extracted");
    expect(root.querySelector(".from-colleagues")).toBeNull();
  });
});
