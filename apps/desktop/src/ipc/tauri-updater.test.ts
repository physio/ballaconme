import { describe, expect, it } from "vitest";

import { commandSamples } from "./contract.fixtures";
import type { UpdateProgress } from "./contract";
import { EngineError, type TauriBindings } from "./engine";
import { TauriUpdater } from "./tauri-updater";

interface Invocation {
  command: string;
  args: Record<string, unknown>;
}

function fakeBindings(answer: (invocation: Invocation) => Promise<unknown>) {
  const invocations: Invocation[] = [];
  const bindings: TauriBindings = {
    invoke: (command, args) => {
      const invocation = { command, args };
      invocations.push(invocation);
      return answer(invocation);
    },
    channel<T>(onMessage: (message: T) => void) {
      return { deliver: (message: unknown) => onMessage(message as T) };
    },
  };
  return { bindings, invocations };
}

describe("TauriUpdater", () => {
  it("checks with check_for_update and answers what the engine found", async () => {
    const available = commandSamples.check_for_update.results.find((r) => r.type === "available")!;
    const { bindings, invocations } = fakeBindings(async () => available);
    expect(await new TauriUpdater(bindings).check()).toEqual(available);
    expect(invocations).toEqual([{ command: "check_for_update", args: {} }]);
  });

  it("installs with a progress channel and cancels with cancel_update", async () => {
    const progress: UpdateProgress[] = [];
    const { bindings, invocations } = fakeBindings(async ({ command, args }) => {
      if (command === "install_update") {
        const channel = args.onProgress as { deliver(message: unknown): void };
        channel.deliver({ type: "downloading", downloadedBytes: 5, totalBytes: 10 });
        channel.deliver({ type: "installing" });
      }
      return null;
    });
    const updater = new TauriUpdater(bindings);
    await updater.install((next) => progress.push(next));
    await updater.cancel();
    expect(progress).toEqual([
      { type: "downloading", downloadedBytes: 5, totalBytes: 10 },
      { type: "installing" },
    ]);
    expect(invocations.map((invocation) => invocation.command)).toEqual([
      "install_update",
      "cancel_update",
    ]);
  });

  it("rejects with the contract error, network and update failures alike", async () => {
    for (const code of ["network", "updateFailed", "cancelled"] as const) {
      const { bindings } = fakeBindings(async () => {
        throw { code, message: "no" };
      });
      const error = await new TauriUpdater(bindings).install(() => undefined).catch((e: unknown) => e);
      expect(error).toBeInstanceOf(EngineError);
      expect((error as EngineError).code).toBe(code);
    }
  });

  it("turns a missing command (an older engine) into an internal error", async () => {
    const { bindings } = fakeBindings(async () => {
      throw "command check_for_update not found";
    });
    const error = await new TauriUpdater(bindings).check().catch((e: unknown) => e);
    expect((error as EngineError).code).toBe("internal");
  });
});
