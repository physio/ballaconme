// @vitest-environment happy-dom

// The app's own updates in the whole UI (ADR 0031): offered on the home screen only, checked by
// hand from the game menu, never shown during a preparation, the lobby or a round.

import { beforeEach, describe, expect, it } from "vitest";

import type { UpdateCheck, UpdateProgress } from "../ipc/contract";
import { FakeEngine } from "../ipc/fake-engine";
import { stringsFor } from "../i18n/strings";
import { AppFlow, type VideoPort } from "../flow/app-flow";
import { UpdateFlow, type Updater } from "../update/update-flow";
import { AppView } from "./app-view";

const it_ = stringsFor("it");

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

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

/** An updater whose checks the tests answer by hand. */
class FakeUpdater implements Updater {
  checks: ReturnType<typeof deferred<UpdateCheck>>[] = [];
  installs = 0;
  check(): Promise<UpdateCheck> {
    const answer = deferred<UpdateCheck>();
    this.checks.push(answer);
    return answer.promise;
  }
  install(_onProgress: (progress: UpdateProgress) => void): Promise<void> {
    this.installs += 1;
    return new Promise(() => undefined);
  }
  cancel(): Promise<void> {
    return Promise.resolve();
  }
}

const AVAILABLE: UpdateCheck = {
  type: "available",
  currentVersion: "0.1.0-alpha.1",
  version: "0.1.0-alpha.2",
  notes: null,
};

let engine: FakeEngine;
let updater: FakeUpdater;
let updates: UpdateFlow;
let online: boolean;
let root: HTMLElement;
let view: AppView;

beforeEach(() => {
  engine = new FakeEngine();
  updater = new FakeUpdater();
  online = true;
  updates = new UpdateFlow({
    updater,
    skipped: { get: () => null, set: () => undefined },
    online: () => online,
    log: () => undefined,
  });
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
    updates,
  });
});

function $(selector: string): HTMLElement {
  const element = root.querySelector<HTMLElement>(selector);
  if (!element) {
    throw new Error(`nothing matches ${selector}`);
  }
  return element;
}

function offerShown(): boolean {
  const offer = root.querySelector<HTMLElement>(".update-offer");
  return offer !== null && offer.closest("[hidden]") === null;
}

function press(key: string): void {
  view.handleKey(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
}

function promptBar(): string {
  const bar = $(".prompt-bar");
  return [...bar.children]
    .map((prompt) => {
      const keys = [...prompt.querySelectorAll(".keycap")].map((key) => key.textContent).join(" ");
      return `${keys} ${prompt.querySelector(".prompt-label")?.textContent ?? ""}`;
    })
    .join(" · ");
}

async function settle(): Promise<void> {
  for (let i = 0; i < 8; i += 1) {
    await Promise.resolve();
  }
}

async function answerCheck(answer: UpdateCheck | Error): Promise<void> {
  const check = updater.checks.at(-1)!;
  if (answer instanceof Error) {
    check.reject(answer);
  } else {
    check.resolve(answer);
  }
  await settle();
}

async function toPreparing(): Promise<void> {
  ($("#video-url") as HTMLInputElement).value = "https://www.youtube.com/watch?v=abcdefghijk";
  $("form").dispatchEvent(new Event("submit", { cancelable: true }));
  await settle();
  expect(root.dataset.screen).toBe("preparing");
}

describe("the update offer in the app", () => {
  it("offers a newer version found at start-up over the home screen, with its prompts", async () => {
    const check = updates.checkAtStart();
    await answerCheck(AVAILABLE);
    await check;
    expect(offerShown()).toBe(true);
    expect(document.activeElement?.textContent).toBe(it_.updates.later);
    expect(promptBar()).toBe("↵ Conferma · Esc No");
    press("Escape");
    expect(offerShown()).toBe(false);
    // Back said later: the game menu did not open behind it.
    expect($(".game-menu").hidden).toBe(true);
  });

  it("keeps an update found during a preparation for the home screen", async () => {
    await toPreparing();
    void updates.checkAtStart();
    await answerCheck(AVAILABLE);
    expect(updates.state.name).toBe("offered");
    expect(offerShown()).toBe(false);
    // Cancelled before the study: back home at once, where the offer shows.
    press("Escape");
    await settle();
    expect(root.dataset.screen).toBe("home");
    expect(offerShown()).toBe(true);
    expect(document.activeElement?.textContent).toBe(it_.updates.later);
  });

  it("keeps an update found during a round for the home screen, installing nothing meanwhile", async () => {
    await toPreparing();
    engine.finishPreparation();
    await settle();
    $(".start-button, button.primary").click();
    await settle();
    expect(root.dataset.screen).toBe("round");
    void updates.checkAtStart();
    await answerCheck(AVAILABLE);
    expect(offerShown()).toBe(false);
    await updates.accept();
    expect(updater.installs).toBe(0);
  });

  it("waits for the game menu to close before offering", async () => {
    press("Escape");
    expect($(".game-menu").hidden).toBe(false);
    void updates.checkAtStart();
    await answerCheck(AVAILABLE);
    expect(offerShown()).toBe(false);
    $(".game-menu-resume").click();
    expect(offerShown()).toBe(true);
  });
});

describe("Cerca aggiornamenti in the game menu", () => {
  async function checkByHand(answer: UpdateCheck | Error): Promise<void> {
    press("Escape");
    // Selected with the arrows, then confirmed.
    $(".game-menu-check-updates").focus();
    press("Enter");
    expect($(".game-menu-check-updates").textContent).toBe(it_.updates.checking);
    await answerCheck(answer);
  }

  it("is in the game menu, before quitting the game", () => {
    const choices = [...root.querySelectorAll(".game-menu-choices > button")].map((b) => b.textContent);
    expect(choices.at(-2)).toBe(it_.updates.check);
    expect(choices.at(-1)).toBe(it_.quitGame);
  });

  it("says the newest version is installed, staying in the menu", async () => {
    await checkByHand({ type: "upToDate", currentVersion: "0.1.0-alpha.2" });
    expect($(".game-menu-status").textContent).toBe("Hai già l'ultima versione (0.1.0-alpha.2).");
    expect($(".game-menu").hidden).toBe(false);
    expect($(".game-menu-check-updates").textContent).toBe(it_.updates.check);
    expect(document.activeElement).toBe($(".game-menu-check-updates"));
  });

  it("asks whether the computer is offline when the network fails", async () => {
    await checkByHand(Object.assign(new Error("offline"), { code: "network" }));
    expect($(".game-menu-status").textContent).toBe("Non riesco a controllare: sei offline?");
  });

  it("says so without asking anything while the computer is offline", async () => {
    online = false;
    press("Escape");
    $(".game-menu-check-updates").click();
    await settle();
    expect(updater.checks).toHaveLength(0);
    expect($(".game-menu-status").textContent).toBe(it_.updates.offline);
  });

  it("says it could not check for any other failure", async () => {
    await checkByHand(new Error("no manifest"));
    expect($(".game-menu-status").textContent).toBe(it_.updates.checkFailed);
  });

  it("closes the menu for the offer, Sì, aggiorna selected since the teacher asked", async () => {
    await checkByHand(AVAILABLE);
    expect($(".game-menu").hidden).toBe(true);
    expect(offerShown()).toBe(true);
    expect(document.activeElement?.textContent).toBe(it_.updates.accept);
  });
});
