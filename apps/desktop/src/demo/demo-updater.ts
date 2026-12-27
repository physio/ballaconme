/**
 * A pretend updater for trying the update dialog and the progress screen in a browser (ADR 0031):
 * `?demo&update=<scenario>` on the development server. It is only loaded in development builds.
 *
 * - `available`: a newer version with notes, downloaded in about four seconds, then installed
 *   (the demo stays on "installing": it has no app to start again);
 * - `failing`: a newer version whose download breaks off at 40 % for lack of network;
 * - `broken`: a newer version whose signature does not match once downloaded;
 * - `offline`: no network, the check fails;
 * - anything else, or nothing: the newest version is installed.
 */

import type { UpdateCheck, UpdateProgress } from "../ipc/contract";
import { EngineError } from "../ipc/engine";
import type { Updater } from "../update/update-flow";
import { BROWSER_TIMERS, DEMO_APP_VERSION, type DemoTimers } from "./demo-engine";

/** What the demo's updater pretends. */
export type DemoUpdateScenario = "none" | "available" | "failing" | "broken" | "offline";

/** The scenario named by `?update=` in the address `search`; `none` by default. */
export function demoUpdateScenario(search: string): DemoUpdateScenario {
  const value = new URLSearchParams(search).get("update");
  switch (value) {
    case "available":
    case "failing":
    case "broken":
    case "offline":
      return value;
    default:
      return "none";
  }
}

/** The installed version the demo pretends: the one the demo's game menu shows. */
export const DEMO_CURRENT_VERSION = DEMO_APP_VERSION;
/** The version the demo pretends is published. */
export const DEMO_NEW_VERSION = "0.2.0";
/** The size of the demo's pretend installer. */
export const DEMO_INSTALLER_BYTES = 134_217_728;

const NOTES =
  "## Novità\n- Il gioco ti chiede se aggiornarlo quando esce una nuova versione.\n" +
  "- Il menu mostra la versione installata.\n\nhttps://github.com/physio/ballaconme/releases";

/** How long the pretend check takes, and each step of the pretend download, in milliseconds. */
const CHECK_MS = 600;
const STEP_MS = 200;
const STEPS = 20;

/** The demo's updater. */
export class DemoUpdater implements Updater {
  private readonly scenario: DemoUpdateScenario;
  private readonly timers: DemoTimers;
  private readonly wait: (ms: number) => Promise<void>;
  private stopDownload: (() => void) | null = null;

  constructor(
    scenario: DemoUpdateScenario,
    timers: DemoTimers = BROWSER_TIMERS,
    wait: (ms: number) => Promise<void> = (ms) => new Promise((done) => setTimeout(done, ms)),
  ) {
    this.scenario = scenario;
    this.timers = timers;
    this.wait = wait;
  }

  async check(): Promise<UpdateCheck> {
    await this.wait(CHECK_MS);
    switch (this.scenario) {
      case "offline":
        throw new EngineError("network", "the demo pretends to be offline");
      case "none":
        return { type: "upToDate", currentVersion: DEMO_CURRENT_VERSION };
      default:
        return {
          type: "available",
          currentVersion: DEMO_CURRENT_VERSION,
          version: DEMO_NEW_VERSION,
          notes: NOTES,
        };
    }
  }

  install(onProgress: (progress: UpdateProgress) => void): Promise<void> {
    return new Promise((resolve, reject) => {
      let step = 0;
      const handle = this.timers.setInterval(() => {
        step += 1;
        if (this.scenario === "failing" && step > STEPS * 0.4) {
          stop();
          reject(new EngineError("network", "the demo's download broke off"));
          return;
        }
        onProgress({
          type: "downloading",
          downloadedBytes: Math.round((DEMO_INSTALLER_BYTES * step) / STEPS),
          totalBytes: DEMO_INSTALLER_BYTES,
        });
        if (step < STEPS) {
          return;
        }
        stop();
        if (this.scenario === "broken") {
          reject(new EngineError("updateFailed", "the demo's signature does not match"));
          return;
        }
        onProgress({ type: "installing" });
        console.info("the demo has no app to start again: it stays on installing");
        resolve();
      }, STEP_MS);
      const stop = (): void => {
        this.timers.clearInterval(handle);
        this.stopDownload = null;
      };
      this.stopDownload = () => {
        stop();
        reject(new EngineError("cancelled", "the demo's download was cancelled"));
      };
    });
  }

  async cancel(): Promise<void> {
    this.stopDownload?.();
  }
}
