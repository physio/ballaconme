/**
 * The demo's pretend colleagues' server (ADR 0033), to try the game menu's dialog and the loading
 * screen in a browser: `?demo&colleagues=on` starts connected to a server that has a colleague's
 * analysis of every video, `offline` connected to one that cannot be reached, `refused` connected
 * with a key the server refuses. Without the parameter, the computer has no server, and any
 * plausible invitation connects to the `on` one.
 *
 * The `on` server's community library holds 19 made-up dances (3 pages of the 4 × 2 grid), the
 * most recently shared first, one of them the demo library's own video ("Già tuo"); the `offline`
 * one cannot be reached and the `refused` one refuses the key.
 */

import type { ColleaguesServer, CommunityDance, CommunityDances, ListCommunityDancesRequest } from "../ipc/contract";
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

/** How many dances a page of the community library holds: the 4 × 2 grid. */
const DEMO_PER_PAGE = 8;

/**
 * The titles of the pretend community library, the most recently shared first, and the days
 * before the newest each was shared. The demo library's own video is among them.
 */
const DEMO_COMMUNITY: readonly (readonly [string, string, number])[] = [
  ["dmcommunity01", "Riscaldamento a ritmo", 0],
  ["dmcommunity02", "Coreografia di Natale", 1],
  ["abcdefghijk", "Kids group dance — Level 2", 2],
  ["dmcommunity04", "Hip hop per principianti", 4],
  ["dmcommunity05", "Balli latini — Salsa base", 5],
  ["dmcommunity06", "Danza delle stagioni", 7],
  ["dmcommunity07", "Aerobica a tempo", 9],
  ["dmcommunity08", "Twist anni Sessanta", 12],
  ["dmcommunity09", "Danza popolare — Tarantella", 15],
  ["dmcommunity10", "Line dance per tutta la classe", 18],
  ["dmcommunity11", "Coreografia di fine anno con un titolo lungo che va a capo", 21],
  ["dmcommunity12", "Breakdance: i primi passi", 25],
  ["dmcommunity13", "Danza moderna — Onde", 30],
  ["dmcommunity14", "Valzer lento", 34],
  ["dmcommunity15", "Samba di classe", 40],
  ["dmcommunity16", "Freestyle a coppie", 47],
  ["dmcommunity17", "Charleston", 55],
  ["dmcommunity18", "Flash mob della scuola", 63],
  ["dmcommunity19", "Ballo di gruppo — Livello 1", 80],
];

/** The newest share of the pretend community library. */
const DEMO_NEWEST_SHARE = Date.UTC(2026, 11, 28);

/** `text` in lower case and without accents, as the server compares titles. */
function fold(text: string): string {
  return text.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase().trim();
}

/** The pretend community library, `inLibrary` telling the videos of the demo's own library. */
export function demoCommunity(inLibrary: (videoSourceId: string) => boolean): CommunityDance[] {
  return DEMO_COMMUNITY.map(([id, title, daysBefore], index) => {
    const videoSourceId = `youtube:${id}`;
    return {
      key: (index % 16).toString(16).repeat(64),
      videoSourceId,
      videoUrl: `https://www.youtube.com/watch?v=${id}`,
      title,
      durationSecs: 95 + ((index * 37) % 150),
      sharedOn: new Date(DEMO_NEWEST_SHARE - daysBefore * 86_400_000).toISOString().slice(0, 10),
      downloads: (index * 7) % 23,
      inLibrary: inLibrary(videoSourceId),
    };
  });
}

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
   * One page of the community library: `notConnected` without a server; `keyRefused` with a
   * refused key; `unreachable` when the scenario's server is offline (and it is left alone
   * afterwards, unless the teacher retries); otherwise the page of the dances whose titles hold
   * the search (2 characters at least), 8 a page.
   */
  browse(request: ListCommunityDancesRequest, inLibrary: (videoSourceId: string) => boolean): CommunityDances {
    if (this.server.type !== "connected") {
      return { type: "notConnected" };
    }
    if (this.server.status === "keyRefused") {
      return { type: "keyRefused" };
    }
    if (this.scenario === "offline") {
      this.server = { ...this.server, status: "unreachable" };
      return { type: "unreachable" };
    }
    const search = fold(request.search ?? "");
    const found = demoCommunity(inLibrary).filter(
      (dance) => [...search].length < 2 || fold(dance.title).includes(search),
    );
    const page = request.page ?? 1;
    return {
      type: "page",
      page,
      perPage: DEMO_PER_PAGE,
      total: found.length,
      pageCount: Math.max(1, Math.ceil(found.length / DEMO_PER_PAGE)),
      entries: found.slice((page - 1) * DEMO_PER_PAGE, page * DEMO_PER_PAGE),
    };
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
