import { describe, expect, it } from "vitest";

import type { UpdateCheck, UpdateProgress } from "../ipc/contract";
import {
  SKIPPED_VERSION_KEY,
  UpdateFlow,
  storageSkippedVersion,
  type SkippedVersionStore,
  type Updater,
} from "./update-flow";

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

const AVAILABLE: UpdateCheck = {
  type: "available",
  currentVersion: "0.1.0-alpha.1",
  version: "0.1.0-alpha.2",
  notes: "Novità",
};
const UP_TO_DATE: UpdateCheck = { type: "upToDate", currentVersion: "0.1.0-alpha.2" };

/** An updater that answers each check and installation when the test says so. */
class FakeUpdater implements Updater {
  checks: ReturnType<typeof deferred<UpdateCheck>>[] = [];
  installs: { done: ReturnType<typeof deferred<void>>; onProgress: (p: UpdateProgress) => void }[] = [];
  cancels = 0;

  check(): Promise<UpdateCheck> {
    const answer = deferred<UpdateCheck>();
    this.checks.push(answer);
    return answer.promise;
  }

  install(onProgress: (progress: UpdateProgress) => void): Promise<void> {
    const done = deferred<void>();
    this.installs.push({ done, onProgress });
    return done.promise;
  }

  cancel(): Promise<void> {
    this.cancels += 1;
    this.installs.at(-1)?.done.reject({ code: "cancelled", message: "cancelled" });
    return Promise.resolve();
  }
}

class MemoryStore implements SkippedVersionStore {
  constructor(public value: string | null = null) {}
  get(): string | null {
    return this.value;
  }
  set(version: string): void {
    this.value = version;
  }
}

function setUp(options: { online?: boolean; skipped?: string | null } = {}) {
  const updater = new FakeUpdater();
  const skipped = new MemoryStore(options.skipped ?? null);
  let online = options.online ?? true;
  const logged: string[] = [];
  const flow = new UpdateFlow({
    updater,
    skipped,
    online: () => online,
    log: (message) => logged.push(message),
  });
  return {
    updater,
    skipped,
    flow,
    logged,
    goOffline: () => {
      online = false;
    },
  };
}

async function settle(): Promise<void> {
  for (let i = 0; i < 5; i += 1) {
    await Promise.resolve();
  }
}

describe("UpdateFlow at start-up", () => {
  it("offers a newer version on the home screen", async () => {
    const { updater, flow } = setUp();
    flow.setAtHome(true);
    const check = flow.checkAtStart();
    expect(flow.state).toEqual({ name: "checking", byHand: false });
    updater.checks[0]!.resolve(AVAILABLE);
    await check;
    expect(flow.state).toMatchObject({ name: "offered", byHand: false });
    expect(flow.shownOffer).toEqual({
      version: "0.1.0-alpha.2",
      currentVersion: "0.1.0-alpha.1",
      notes: "Novità",
    });
  });

  it("checks at most once per start", async () => {
    const { updater, flow } = setUp();
    const first = flow.checkAtStart();
    void flow.checkAtStart();
    updater.checks[0]!.resolve(UP_TO_DATE);
    await first;
    await flow.checkAtStart();
    expect(updater.checks).toHaveLength(1);
    expect(flow.state).toEqual({ name: "idle" });
  });

  it("asks nothing while the computer is offline, and never again in that start", async () => {
    const { updater, flow, goOffline } = setUp({ online: false });
    await flow.checkAtStart();
    expect(updater.checks).toHaveLength(0);
    expect(flow.state).toEqual({ name: "idle" });
    goOffline();
    await flow.checkAtStart();
    expect(updater.checks).toHaveLength(0);
  });

  it("fails silently when the network or the manifest fails", async () => {
    for (const code of ["network", "updateFailed", "internal"]) {
      const { updater, flow, logged } = setUp();
      flow.setAtHome(true);
      const check = flow.checkAtStart();
      updater.checks[0]!.reject({ code, message: "no" });
      await check;
      expect(flow.state, code).toEqual({ name: "idle" });
      expect(flow.shownOffer).toBeNull();
      expect(logged).toHaveLength(1);
    }
  });

  it("does not offer the skipped version, nor an older one", async () => {
    for (const skipped of ["0.1.0-alpha.2", "0.1.0-alpha.3", "0.1.0"]) {
      const { updater, flow } = setUp({ skipped });
      const check = flow.checkAtStart();
      updater.checks[0]!.resolve(AVAILABLE);
      await check;
      expect(flow.state, skipped).toEqual({ name: "idle" });
    }
  });

  it("offers a version newer than the skipped one", async () => {
    const { updater, flow } = setUp({ skipped: "0.1.0-alpha.1" });
    const check = flow.checkAtStart();
    updater.checks[0]!.resolve(AVAILABLE);
    await check;
    expect(flow.state.name).toBe("offered");
  });

  it("ignores a skipped version that is no version", async () => {
    const { updater, flow } = setUp({ skipped: "garbage" });
    const check = flow.checkAtStart();
    updater.checks[0]!.resolve(AVAILABLE);
    await check;
    expect(flow.state.name).toBe("offered");
  });
});

describe("UpdateFlow away from home", () => {
  it("keeps an update found during a round until the teacher is back home", async () => {
    const { updater, flow } = setUp();
    const shown: (string | null)[] = [];
    flow.subscribe(() => shown.push(flow.shownOffer?.version ?? null));
    flow.setAtHome(false);
    const check = flow.checkAtStart();
    updater.checks[0]!.resolve(AVAILABLE);
    await check;
    expect(flow.state.name).toBe("offered");
    expect(flow.shownOffer).toBeNull();
    flow.setAtHome(true);
    expect(flow.shownOffer?.version).toBe("0.1.0-alpha.2");
    expect(shown.at(-1)).toBe("0.1.0-alpha.2");
    flow.setAtHome(false);
    expect(flow.shownOffer).toBeNull();
  });

  it("never installs away from the home screen", async () => {
    const { updater, flow } = setUp();
    const check = flow.checkAtStart();
    updater.checks[0]!.resolve(AVAILABLE);
    await check;
    await flow.accept();
    expect(updater.installs).toHaveLength(0);
    expect(flow.state.name).toBe("offered");
  });
});

describe("UpdateFlow answers", () => {
  async function offered() {
    const setup = setUp();
    setup.flow.setAtHome(true);
    const check = setup.flow.checkAtStart();
    setup.updater.checks[0]!.resolve(AVAILABLE);
    await check;
    return setup;
  }

  it("closes the offer for later, remembering nothing", async () => {
    const { flow, skipped } = await offered();
    flow.later();
    expect(flow.state).toEqual({ name: "idle" });
    expect(skipped.value).toBeNull();
  });

  it("remembers a skipped version", async () => {
    const { flow, skipped } = await offered();
    flow.skip();
    expect(flow.state).toEqual({ name: "idle" });
    expect(skipped.value).toBe("0.1.0-alpha.2");
  });

  it("downloads with progress, then installs", async () => {
    const { flow, updater } = await offered();
    void flow.accept();
    expect(flow.state).toMatchObject({ name: "downloading", downloadedBytes: 0, totalBytes: null });
    const install = updater.installs[0]!;
    install.onProgress({ type: "downloading", downloadedBytes: 10, totalBytes: 100 });
    expect(flow.state).toMatchObject({ name: "downloading", downloadedBytes: 10, totalBytes: 100 });
    expect(flow.isInstalling()).toBe(true);
    install.onProgress({ type: "installing" });
    expect(flow.state).toMatchObject({ name: "installing" });
    expect(flow.shownOffer).toBeNull();
  });

  it("keeps the current version and says why when the download fails", async () => {
    for (const [code, failure] of [
      ["network", "network"],
      ["updateFailed", "failed"],
      ["internal", "failed"],
    ] as const) {
      const { flow, updater } = await offered();
      const accepted = flow.accept();
      updater.installs[0]!.done.reject({ code, message: "no" });
      await accepted;
      expect(flow.state, code).toMatchObject({ name: "failed", failure });
      flow.dismiss();
      expect(flow.state).toEqual({ name: "idle" });
    }
  });

  it("cancels the download, back to the game with nothing installed", async () => {
    const { flow, updater } = await offered();
    const accepted = flow.accept();
    await flow.cancel();
    await accepted;
    expect(updater.cancels).toBe(1);
    expect(flow.state).toEqual({ name: "idle" });
  });

  it("ignores progress that comes after a failure, and answers that come at the wrong time", async () => {
    const { flow, updater, skipped } = await offered();
    const accepted = flow.accept();
    const install = updater.installs[0]!;
    install.done.reject({ code: "network", message: "no" });
    await accepted;
    install.onProgress({ type: "installing" });
    expect(flow.state.name).toBe("failed");
    flow.later();
    flow.skip();
    await flow.cancel();
    expect(flow.state.name).toBe("failed");
    expect(skipped.value).toBeNull();
    expect(updater.cancels).toBe(0);
  });
});

describe("UpdateFlow by hand", () => {
  it("offers a newer version, even a skipped one", async () => {
    const { updater, flow } = setUp({ skipped: "0.1.0-alpha.2" });
    const answer = flow.checkByHand();
    expect(flow.state).toEqual({ name: "checking", byHand: true });
    updater.checks[0]!.resolve(AVAILABLE);
    expect(await answer).toEqual({ outcome: "offered", currentVersion: "0.1.0-alpha.1" });
    expect(flow.state).toMatchObject({ name: "offered", byHand: true });
  });

  it("says the newest version is installed, with its number", async () => {
    const { updater, flow } = setUp();
    const answer = flow.checkByHand();
    updater.checks[0]!.resolve(UP_TO_DATE);
    expect(await answer).toEqual({ outcome: "upToDate", currentVersion: "0.1.0-alpha.2" });
    expect(flow.state).toEqual({ name: "idle" });
  });

  it("says the computer seems offline, without asking, or when the network fails", async () => {
    const offline = setUp({ online: false });
    expect(await offline.flow.checkByHand()).toEqual({ outcome: "offline", currentVersion: null });
    expect(offline.updater.checks).toHaveLength(0);

    const { updater, flow } = setUp();
    const answer = flow.checkByHand();
    updater.checks[0]!.reject({ code: "network", message: "offline" });
    expect(await answer).toEqual({ outcome: "offline", currentVersion: null });
    expect(flow.state).toEqual({ name: "idle" });
  });

  it("says it could not check for any other failure", async () => {
    const { updater, flow } = setUp();
    const answer = flow.checkByHand();
    updater.checks[0]!.reject(new Error("boom"));
    expect(await answer).toEqual({ outcome: "failed", currentVersion: null });
  });

  it("joins the check at start-up instead of asking twice, and offers even a skipped version", async () => {
    const { updater, flow } = setUp({ skipped: "0.1.0-alpha.2" });
    const atStart = flow.checkAtStart();
    const byHand = flow.checkByHand();
    expect(flow.state).toEqual({ name: "checking", byHand: true });
    updater.checks[0]!.resolve(AVAILABLE);
    await atStart;
    expect(await byHand).toMatchObject({ outcome: "offered" });
    expect(updater.checks).toHaveLength(1);
    expect(flow.state).toMatchObject({ name: "offered", byHand: true });
  });

  it("shows an offer still waiting again, without asking", async () => {
    const { updater, flow } = setUp();
    const atStart = flow.checkAtStart();
    updater.checks[0]!.resolve(AVAILABLE);
    await atStart;
    expect(await flow.checkByHand()).toEqual({ outcome: "offered", currentVersion: "0.1.0-alpha.1" });
    expect(updater.checks).toHaveLength(1);
    expect(flow.state).toMatchObject({ name: "offered", byHand: true });
  });

  it("checks again by hand after a check that failed", async () => {
    const { updater, flow } = setUp();
    const first = flow.checkByHand();
    updater.checks[0]!.reject({ code: "network", message: "offline" });
    await first;
    const second = flow.checkByHand();
    await settle();
    expect(updater.checks).toHaveLength(2);
    updater.checks[1]!.resolve(UP_TO_DATE);
    expect((await second).outcome).toBe("upToDate");
  });
});

describe("storageSkippedVersion", () => {
  it("keeps the skipped version in the page's storage, on this computer", () => {
    const values = new Map<string, string>();
    const storage = {
      getItem: (key: string) => values.get(key) ?? null,
      setItem: (key: string, value: string) => values.set(key, value),
    } as unknown as Storage;
    const store = storageSkippedVersion(() => storage);
    expect(store.get()).toBeNull();
    store.set("0.2.0");
    expect(values.get(SKIPPED_VERSION_KEY)).toBe("0.2.0");
    expect(store.get()).toBe("0.2.0");
  });

  it("forgives a storage that refuses", () => {
    const store = storageSkippedVersion(() => {
      throw new Error("denied");
    });
    expect(store.get()).toBeNull();
    expect(() => store.set("0.2.0")).not.toThrow();
  });
});
