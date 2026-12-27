import { describe, expect, it } from "vitest";

import type { UpdateProgress } from "../ipc/contract";
import type { EngineError } from "../ipc/engine";
import type { DemoTimers } from "./demo-engine";
import {
  DEMO_INSTALLER_BYTES,
  DEMO_NEW_VERSION,
  DemoUpdater,
  demoUpdateScenario,
  type DemoUpdateScenario,
} from "./demo-updater";

/** Timers the test steps by hand. */
class ManualTimers implements DemoTimers {
  private readonly callbacks = new Map<number, () => void>();
  private next = 0;
  setInterval(callback: () => void): unknown {
    this.next += 1;
    this.callbacks.set(this.next, callback);
    return this.next;
  }
  clearInterval(handle: unknown): void {
    this.callbacks.delete(handle as number);
  }
  tick(times = 1): void {
    for (let i = 0; i < times; i += 1) {
      for (const callback of [...this.callbacks.values()]) {
        callback();
      }
    }
  }
  get running(): number {
    return this.callbacks.size;
  }
}

function updater(scenario: DemoUpdateScenario) {
  const timers = new ManualTimers();
  return { timers, updater: new DemoUpdater(scenario, timers, async () => undefined) };
}

describe("demoUpdateScenario", () => {
  it("reads the scenario from the address", () => {
    expect(demoUpdateScenario("?demo&update=available")).toBe("available");
    expect(demoUpdateScenario("?update=offline&demo")).toBe("offline");
  });

  it("pretends the newest version is installed without a known scenario", () => {
    expect(demoUpdateScenario("?demo")).toBe("none");
    expect(demoUpdateScenario("?demo&update=everything")).toBe("none");
    expect(demoUpdateScenario("")).toBe("none");
  });
});

describe("DemoUpdater", () => {
  it("offers a newer version with notes, downloads it step by step and installs it", async () => {
    const { timers, updater: demo } = updater("available");
    const check = await demo.check();
    expect(check).toMatchObject({ type: "available", version: DEMO_NEW_VERSION });
    const progress: UpdateProgress[] = [];
    const done = demo.install((next) => progress.push(next));
    timers.tick(20);
    await done;
    expect(progress.at(-2)).toEqual({
      type: "downloading",
      downloadedBytes: DEMO_INSTALLER_BYTES,
      totalBytes: DEMO_INSTALLER_BYTES,
    });
    expect(progress.at(-1)).toEqual({ type: "installing" });
    expect(timers.running).toBe(0);
  });

  it("answers up to date, or fails the check offline", async () => {
    expect(await updater("none").updater.check()).toEqual({
      type: "upToDate",
      currentVersion: "0.1.0-alpha.1",
    });
    const error = (await updater("offline").updater.check().catch((e: unknown) => e)) as EngineError;
    expect(error.code).toBe("network");
  });

  it("breaks the download off for lack of network, or refuses the signature at the end", async () => {
    const failing = updater("failing");
    const broken = failing.updater.install(() => undefined).catch((e: EngineError) => e.code);
    failing.timers.tick(20);
    expect(await broken).toBe("network");
    expect(failing.timers.running).toBe(0);

    const bad = updater("broken");
    const refused = bad.updater.install(() => undefined).catch((e: EngineError) => e.code);
    bad.timers.tick(20);
    expect(await refused).toBe("updateFailed");
  });

  it("cancels the download", async () => {
    const { timers, updater: demo } = updater("available");
    const done = demo.install(() => undefined).catch((e: EngineError) => e.code);
    timers.tick(3);
    await demo.cancel();
    expect(await done).toBe("cancelled");
    expect(timers.running).toBe(0);
    await demo.cancel();
  });
});
