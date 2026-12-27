// @vitest-environment happy-dom

import { beforeEach, describe, expect, it } from "vitest";

import type { UpdateCheck, UpdateProgress } from "../ipc/contract";
import { stringsFor } from "../i18n/strings";
import { UpdateFlow, type Updater } from "../update/update-flow";
import { UpdateView, downloadFraction } from "./update-view";
import { BACK_EVENT } from "./navigator";

/** Asks to go back from `from`, as the navigator does from the selection. */
function requestBack(from: HTMLElement): void {
  from.dispatchEvent(new CustomEvent(BACK_EVENT, { bubbles: true, cancelable: true }));
}

const it_ = stringsFor("it");

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

class FakeUpdater implements Updater {
  answer: UpdateCheck = {
    type: "available",
    currentVersion: "0.1.0-alpha.1",
    version: "0.1.0-alpha.2",
    notes: "## Novità\n- Il gioco ora si aggiorna da solo.\nhttps://example.org",
  };
  install$ = deferred<void>();
  onProgress: (progress: UpdateProgress) => void = () => undefined;
  cancels = 0;
  check(): Promise<UpdateCheck> {
    return Promise.resolve(this.answer);
  }
  install(onProgress: (progress: UpdateProgress) => void): Promise<void> {
    this.onProgress = onProgress;
    return this.install$.promise;
  }
  cancel(): Promise<void> {
    this.cancels += 1;
    this.install$.reject({ code: "cancelled", message: "" });
    return Promise.resolve();
  }
}

let updater: FakeUpdater;
let flow: UpdateFlow;
let screen: HTMLElement;
let before: HTMLButtonElement;
let blocked: boolean;
let fallbacks: number;
let view: UpdateView;
let skipped: string | null;

async function settle(): Promise<void> {
  for (let i = 0; i < 5; i += 1) {
    await Promise.resolve();
  }
}

beforeEach(() => {
  updater = new FakeUpdater();
  skipped = null;
  flow = new UpdateFlow({
    updater,
    skipped: { get: () => skipped, set: (version) => (skipped = version) },
    online: () => true,
    log: () => undefined,
  });
  flow.setAtHome(true);
  screen = document.createElement("section");
  before = document.createElement("button");
  before.textContent = "a tile";
  screen.append(before);
  document.body.replaceChildren(screen);
  before.focus();
  blocked = false;
  fallbacks = 0;
  view = new UpdateView(it_, flow, {
    blocked: () => blocked,
    fallback: () => {
      fallbacks += 1;
    },
  });
  screen.append(...view.parts);
});

function $(selector: string): HTMLElement {
  const element = screen.querySelector<HTMLElement>(selector);
  if (element === null) {
    throw new Error(`nothing matches ${selector}`);
  }
  return element;
}

function shown(selector: string): boolean {
  return $(selector).closest("[hidden]") === null;
}

async function offerAtStart(): Promise<void> {
  await flow.checkAtStart();
}

describe("UpdateView's offer", () => {
  it("shows nothing until an update is found", () => {
    expect(view.isOpen).toBe(false);
    expect(view.focus()).toBe(false);
    expect(view.parts.every((part) => part.hidden)).toBe(true);
  });

  it("offers the version with a summary of its notes, the question and three answers", async () => {
    await offerAtStart();
    expect(shown(".update-offer")).toBe(true);
    expect($(".update-offer-title").textContent).toBe("È disponibile la versione 0.1.0-alpha.2");
    expect($(".update-notes").textContent).toBe("Il gioco ora si aggiorna da solo.");
    expect($(".update-question").textContent).toContain("0.1.0-alpha.1");
    const answers = [...screen.querySelectorAll(".update-choices button")].map((b) => b.textContent);
    expect(answers).toEqual(["Sì, aggiorna", "Più tardi", "Salta questa versione"]);
    expect($(".update-offer").dataset.prompts).toBe("question");
    expect($(".update-offer .game-dialog").getAttribute("role")).toBe("alertdialog");
  });

  it("selects Più tardi when the game offers by itself, so that a stray Enter installs nothing", async () => {
    await offerAtStart();
    expect(document.activeElement?.textContent).toBe("Più tardi");
  });

  it("selects Sì, aggiorna when the teacher asked", async () => {
    await flow.checkByHand();
    expect(document.activeElement?.textContent).toBe("Sì, aggiorna");
  });

  it("hides the notes when there are none worth showing", async () => {
    updater.answer = { type: "available", currentVersion: "0.1.0", version: "0.2.0", notes: "https://x.org/r" };
    await offerAtStart();
    expect($(".update-notes").hidden).toBe(true);
  });

  it("says later with Più tardi, back or a click beside, selecting the tile again", async () => {
    for (const answer of ["button", "back", "beside"] as const) {
      before.focus();
      await flow.checkByHand();
      expect(view.isOpen).toBe(true);
      if (answer === "button") {
        $(".update-later").click();
      } else if (answer === "back") {
        requestBack(document.activeElement as HTMLElement);
      } else {
        $(".update-offer").click();
      }
      expect(view.isOpen, answer).toBe(false);
      expect(flow.state).toEqual({ name: "idle" });
      expect(document.activeElement).toBe(before);
    }
    expect(skipped).toBeNull();
  });

  it("skips the version with Salta questa versione", async () => {
    await offerAtStart();
    $(".update-skip").click();
    expect(skipped).toBe("0.1.0-alpha.2");
    expect(view.isOpen).toBe(false);
  });

  it("waits while another dialog is open, and shows once it closed", async () => {
    blocked = true;
    await offerAtStart();
    expect(flow.state.name).toBe("offered");
    expect(view.isOpen).toBe(false);
    blocked = false;
    view.refresh();
    expect(shown(".update-offer")).toBe(true);
    expect(document.activeElement?.textContent).toBe("Più tardi");
  });

  it("selects the screen's default when what was selected before is gone", async () => {
    await offerAtStart();
    before.remove();
    $(".update-later").click();
    expect(fallbacks).toBe(1);
  });

  it("stops following the flow once disposed", async () => {
    view.dispose();
    await offerAtStart();
    expect(view.isOpen).toBe(false);
  });
});

describe("UpdateView's progress", () => {
  async function accepted(): Promise<void> {
    await flow.checkByHand();
    $(".update-accept").click();
    await settle();
  }

  it("shows the download over the stage, with the megabytes and Annulla selected", async () => {
    await accepted();
    expect(shown(".update-progress")).toBe(true);
    expect(shown(".update-offer")).toBe(false);
    expect($(".update-progress-title").textContent).toBe("Scarico la versione 0.1.0-alpha.2…");
    expect($(".update-progress").dataset.prompts).toBe("updating");
    expect(document.activeElement?.textContent).toBe("Annulla");
    updater.onProgress({ type: "downloading", downloadedBytes: 50_000_000, totalBytes: 200_000_000 });
    expect($(".update-progress-detail").textContent).toBe("50 MB di 200 MB");
    expect($(".progress-track").getAttribute("aria-valuenow")).toBe("25");
    expect($(".progress-bar").style.transform).toBe("scaleX(0.25)");
    expect($(".progress-track").classList.contains("indeterminate")).toBe(false);
  });

  it("shimmers while the size of the installer is unknown", async () => {
    await accepted();
    updater.onProgress({ type: "downloading", downloadedBytes: 3_000_000, totalBytes: null });
    expect($(".update-progress-detail").textContent).toBe("3 MB");
    expect($(".progress-track").classList.contains("indeterminate")).toBe(true);
    expect($(".progress-track").hasAttribute("aria-valuenow")).toBe(false);
  });

  it("cancels with Annulla or back, back to the home screen with nothing installed", async () => {
    await accepted();
    requestBack(document.activeElement as HTMLElement);
    await settle();
    expect(updater.cancels).toBe(1);
    expect(view.isOpen).toBe(false);
    expect(document.activeElement).toBe(before);
  });

  it("offers no key and no button once installing", async () => {
    await accepted();
    updater.onProgress({ type: "installing" });
    expect($(".update-progress-title").textContent).toBe(it_.updates.installing);
    expect($(".update-cancel").hidden).toBe(true);
    expect($(".update-progress").dataset.prompts).toBe("none");
    expect($(".update-progress-hint").hidden).toBe(true);
    requestBack($(".update-progress-title"));
    expect(updater.cancels).toBe(0);
  });

  it("says kindly that the network failed, and that the installed version stays", async () => {
    await accepted();
    updater.install$.reject({ code: "network", message: "offline" });
    await settle();
    expect(shown(".update-failed")).toBe(true);
    expect($(".update-failed-text").textContent).toBe(it_.updates.failedNetwork("0.1.0-alpha.1"));
    expect(document.activeElement?.textContent).toBe("Ok");
    $(".update-failed-close").click();
    expect(view.isOpen).toBe(false);
    expect(flow.state).toEqual({ name: "idle" });
  });

  it("says kindly that the update could not be installed, and closes with back", async () => {
    await accepted();
    updater.install$.reject({ code: "updateFailed", message: "bad signature" });
    await settle();
    expect($(".update-failed-text").textContent).toContain("resta la versione 0.1.0-alpha.1");
    requestBack(document.activeElement as HTMLElement);
    expect(view.isOpen).toBe(false);
  });
});

describe("downloadFraction", () => {
  it("is the share downloaded, kept within 0 and 1", () => {
    expect(downloadFraction(25, 100)).toBe(0.25);
    expect(downloadFraction(150, 100)).toBe(1);
    expect(downloadFraction(-5, 100)).toBe(0);
  });

  it("is unknown without a size", () => {
    expect(downloadFraction(25, null)).toBeNull();
    expect(downloadFraction(25, 0)).toBeNull();
    expect(downloadFraction(Number.NaN, 100)).toBeNull();
  });
});
