/**
 * The app's updates behind Tauri's IPC (ADR 0031): the `check_for_update`, `install_update` and
 * `cancel_update` commands of the contract. Every method rejects with an `EngineError`.
 */

import type { Commands, UpdateCheck, UpdateProgress } from "./contract";
import { EngineError, tauriBindings, type TauriBindings } from "./engine";
import type { Updater } from "../update/update-flow";

/** The commands of the app's updates. */
type UpdateCommand = "check_for_update" | "install_update" | "cancel_update";

/** The updater of the app. */
export class TauriUpdater implements Updater {
  private readonly bindings: TauriBindings;

  constructor(bindings: TauriBindings = tauriBindings) {
    this.bindings = bindings;
  }

  /** Invokes `command`; `args` may carry the channel of `install_update`. */
  private async call<K extends UpdateCommand>(
    command: K,
    args: Record<string, unknown>,
  ): Promise<Commands[K]["result"]> {
    try {
      return (await this.bindings.invoke(command, args)) as Commands[K]["result"];
    } catch (reason) {
      throw EngineError.from(reason);
    }
  }

  check(): Promise<UpdateCheck> {
    return this.call("check_for_update", {});
  }

  async install(onProgress: (progress: UpdateProgress) => void): Promise<void> {
    await this.call("install_update", { onProgress: this.bindings.channel(onProgress) });
  }

  async cancel(): Promise<void> {
    await this.call("cancel_update", {});
  }
}
