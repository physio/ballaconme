/**
 * The demo's pretend colleagues' server (ADR 0033), to try the game menu's dialog and the loading
 * screen in a browser: `?demo&colleagues=on` starts connected to a server that has a colleague's
 * analysis of every video, `offline` connected to one that cannot be reached, `refused` connected
 * with a key the server refuses. Without the parameter, the computer has no server, and any
 * plausible invitation connects to the `on` one.
 */

import type { ColleaguesServer } from "../ipc/contract";
import { commandSamples } from "../ipc/contract.fixtures";
import { EngineError } from "../ipc/engine";

/** How the pretend server behaves. */
export type DemoColleaguesScenario = "none" | "on" | "offline" | "refused";

/** What a lookup of the pretend server finds while preparing a video. */
export type DemoLookup =
  /** A colleague shared the analysis: it downloads instead of being studied. */
  | "shared"
  /** The server was asked and had nothing, or could not be reached: the video is studied. */
  | "missing"
  /** The server is not asked: no server, a refused key, or a failure a moment ago. */
  | "skipped";

/** The scenario the address asks for with `colleagues=…`; `none` without it or for another value. */
export function demoColleaguesScenario(search: string): DemoColleaguesScenario {
  const asked = new URLSearchParams(search).get("colleagues");
  return asked === "on" || asked === "offline" || asked === "refused" ? asked : "none";
}

/** Whether `text` looks like an invitation: an `https://` address, then `#` and a key. */
export function looksLikeInvitation(text: string): boolean {
  return /^https:\/\/[^\s/#]+\/?#[\s\w-]{10,}$/i.test(text.trim());
}

/** The server the demo connects to, from the contract fixtures. */
function sampleServer(): Extract<ColleaguesServer, { type: "connected" }> {
  const sample = commandSamples.connect_colleagues_server.results[0];
  if (sample?.type !== "connected") {
    throw new Error("the contract fixtures lack a connected server");
  }
  return structuredClone(sample);
}

/** The pretend colleagues' server of the demo. */
export class DemoColleagues {
  private server: ColleaguesServer;

  constructor(private scenario: DemoColleaguesScenario = "none") {
    this.server =
      scenario === "none"
        ? { type: "notConnected" }
        : { ...sampleServer(), status: scenario === "refused" ? "keyRefused" : "ready" };
  }

  /** The server of this pretend computer. */
  get(): ColleaguesServer {
    return structuredClone(this.server);
  }

  /**
   * Connects with the invitation `text`. Throws `invalidInvitation` for a text that does not look
   * like one, `network` when the scenario's server is offline, `accessKeyRefused` when it refuses
   * keys; otherwise the server is ready, the sharing switch as it was.
   */
  connect(text: string): ColleaguesServer {
    if (!looksLikeInvitation(text)) {
      throw new EngineError("invalidInvitation", "the demo reads no invitation in this text");
    }
    if (this.scenario === "offline") {
      throw new EngineError("network", "the demo's colleagues' server cannot be reached");
    }
    if (this.scenario === "refused") {
      throw new EngineError("accessKeyRefused", "the demo's colleagues' server refuses the key");
    }
    const sharing = this.server.type === "connected" ? this.server.sharing : true;
    this.scenario = "on";
    this.server = { ...sampleServer(), sharing, status: "ready" };
    return this.get();
  }

  /** Forgets the server. */
  disconnect(): void {
    this.server = { type: "notConnected" };
    if (this.scenario === "on") {
      this.scenario = "none";
    }
  }

  /** Switches analysis sharing. Throws `invalidRequest` without a server. */
  setSharing(sharing: boolean): ColleaguesServer {
    if (this.server.type !== "connected") {
      throw new EngineError("invalidRequest", "the demo has no colleagues' server");
    }
    this.server = { ...this.server, sharing };
    return this.get();
  }

  /**
   * Looks a video never prepared up: a ready server of the `on` scenario has it; an `offline` one
   * fails, and is left alone afterwards; a refused key or a failure a moment ago is not asked.
   */
  lookup(): DemoLookup {
    if (this.server.type !== "connected" || this.server.status !== "ready") {
      return "skipped";
    }
    if (this.scenario === "offline") {
      this.server = { ...this.server, status: "unreachable" };
      return "missing";
    }
    return "shared";
  }
}
