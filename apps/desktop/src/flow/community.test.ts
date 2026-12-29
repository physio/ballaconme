import { beforeEach, describe, expect, it } from "vitest";

import { FakeEngine, communityDances, sampleColleaguesServer, sampleThumbnailDataUrl } from "../ipc/fake-engine";
import type { FlowTimers } from "./app-flow";
import {
  COMMUNITY_PICTURES_KEPT,
  COMMUNITY_SEARCH_DELAY_MS,
  CommunityFlow,
  INITIAL_COMMUNITY_STATE,
  communitySearch,
} from "./community";

/** Timers run by hand: `advance` fires what is due. */
class ManualTimers implements FlowTimers {
  private now = 0;
  private pending: { at: number; callback: () => void; id: number }[] = [];
  private ids = 0;

  setTimeout(callback: () => void, ms: number): unknown {
    this.ids += 1;
    this.pending.push({ at: this.now + ms, callback, id: this.ids });
    return this.ids;
  }

  clearTimeout(handle: unknown): void {
    this.pending = this.pending.filter((timer) => timer.id !== handle);
  }

  advance(ms: number): void {
    this.now += ms;
    const due = this.pending.filter((timer) => timer.at <= this.now);
    this.pending = this.pending.filter((timer) => timer.at > this.now);
    for (const timer of due) {
      timer.callback();
    }
  }

  get waiting(): number {
    return this.pending.length;
  }
}

async function settle(): Promise<void> {
  for (let i = 0; i < 10; i += 1) {
    await Promise.resolve();
  }
}

let engine: FakeEngine;
let timers: ManualTimers;
let logged: string[];
let flow: CommunityFlow;

function listed(): { page?: number; search?: string; retry?: boolean }[] {
  return engine.calls.flatMap((call) => (call.command === "list_community_dances" ? [call.request] : []));
}

function pictured(): string[] {
  return engine.calls.flatMap((call) =>
    call.command === "load_community_thumbnail" ? [call.request.videoSourceId] : [],
  );
}

beforeEach(() => {
  engine = new FakeEngine();
  timers = new ManualTimers();
  logged = [];
  flow = new CommunityFlow(engine, (message) => logged.push(message), timers);
});

/** A computer with the shared data and `count` community dances, its tab open on page 1. */
async function openTab(count = 19, mine: number[] = []): Promise<void> {
  engine.colleaguesServer = sampleColleaguesServer();
  engine.community = communityDances(count, mine);
  await flow.refresh();
  flow.selectTab("community");
  await settle();
}

describe("communitySearch", () => {
  it("sends the query trimmed from 2 characters", () => {
    expect(communitySearch("  ballo ")).toBe("ballo");
    expect(communitySearch("ab")).toBe("ab");
  });

  it("sends nothing for an empty, blank or one-character query", () => {
    expect(communitySearch("")).toBeUndefined();
    expect(communitySearch("   ")).toBeUndefined();
    expect(communitySearch(" à ")).toBeUndefined();
  });

  it("counts characters, not the halves of an emoji", () => {
    expect(communitySearch("💃")).toBeUndefined();
    expect(communitySearch("💃💃")).toBe("💃💃");
  });
});

describe("CommunityFlow tabs", () => {
  it("shows no tabs and asks no server without the shared data", async () => {
    await flow.refresh();
    expect(flow.state).toEqual(INITIAL_COMMUNITY_STATE);
    expect(flow.selectTab("community")).toBe(false);
    expect(flow.switchTab(1)).toBe(false);
    expect(listed()).toEqual([]);
  });

  it("shows the tabs with the shared data, and asks the server only once its tab opens", async () => {
    engine.colleaguesServer = sampleColleaguesServer();
    await flow.refresh();
    expect(flow.state).toMatchObject({ connected: true, tab: "mine", status: "idle" });
    expect(listed()).toEqual([]);
    expect(flow.selectTab("community")).toBe(true);
    expect(flow.state.status).toBe("loading");
    await settle();
    expect(flow.state).toMatchObject({ status: "page", page: 1, pageCount: 1, total: 0 });
    expect(listed()[0]).toEqual({ page: 1 });
  });

  it("switches between the two tabs both ways, wrapping around", async () => {
    await openTab();
    expect(flow.switchTab(1)).toBe(true);
    expect(flow.state.tab).toBe("mine");
    expect(flow.switchTab(-1)).toBe(true);
    expect(flow.state.tab).toBe("community");
    expect(flow.selectTab("community")).toBe(false);
  });

  it("keeps the page on show when the tab comes back, without asking again", async () => {
    await openTab();
    const asked = listed().length;
    flow.selectTab("mine");
    flow.selectTab("community");
    expect(flow.state.status).toBe("page");
    expect(listed()).toHaveLength(asked);
  });

  it("hides the tabs when the shared data are removed, back on the teacher's own dances", async () => {
    await openTab();
    flow.connectionChanged({ type: "notConnected" });
    expect(flow.state).toMatchObject({ connected: false, tab: "mine", status: "idle", entries: [] });
  });

  it("hides the tabs when the engine says the shared data are gone", async () => {
    await openTab();
    engine.colleaguesServer = { type: "notConnected" };
    flow.showPage(3);
    await settle();
    expect(flow.state).toMatchObject({ connected: false, tab: "mine" });
  });

  it("lists afresh each time the home screen shows, a dance prepared meanwhile now in the library", async () => {
    await openTab(3);
    expect(flow.state.entries.map((dance) => dance.inLibrary)).toEqual([false, false, false]);
    engine.community = communityDances(3, [2]);
    await flow.refresh();
    await settle();
    expect(flow.state.entries.map((dance) => dance.inLibrary)).toEqual([false, true, false]);
  });

  it("keeps the tabs as they were when the shared data cannot be read", async () => {
    await openTab();
    engine.failNext("get_colleagues_server", "storeUnavailable");
    await flow.refresh();
    expect(flow.state).toMatchObject({ connected: true, tab: "community" });
    expect(logged).toContain("the shared data could not be read");
  });
});

describe("CommunityFlow pages", () => {
  it("shows a page of 8, then asks for the next one ahead with the pictures", async () => {
    engine.communityThumbnails.set("youtube:community01", sampleThumbnailDataUrl());
    await openTab(19);
    expect(flow.state).toMatchObject({ status: "page", page: 1, pageCount: 3, total: 19 });
    expect(flow.state.entries.map((dance) => dance.title)).toEqual(communityDances(8).map((dance) => dance.title));
    expect(listed()).toEqual([{ page: 1 }, { page: 2 }]);
    expect(pictured()).toHaveLength(16);
    expect(flow.state.thumbnails["youtube:community01"]).toBe(sampleThumbnailDataUrl());
    expect(flow.state.thumbnails["youtube:community02"]).toBeNull();
  });

  it("turns to the page asked ahead at once, then asks for the one after", async () => {
    await openTab(19);
    expect(flow.showPage(2)).toBe(true);
    expect(flow.state).toMatchObject({ status: "page", page: 2 });
    expect(flow.state.entries[0]?.title).toBe("Ballo 9");
    await settle();
    expect(listed()).toEqual([{ page: 1 }, { page: 2 }, { page: 3 }]);
    expect(flow.showPage(3)).toBe(true);
    expect(flow.state.entries.map((dance) => dance.title)).toEqual(["Ballo 17", "Ballo 18", "Ballo 19"]);
    await settle();
    expect(listed()).toHaveLength(3);
  });

  it("asks for a page not asked ahead, the old one staying meanwhile", async () => {
    await openTab(30);
    expect(flow.showPage(4)).toBe(true);
    expect(flow.state).toMatchObject({ status: "loading", page: 4 });
    expect(flow.state.entries[0]?.title).toBe("Ballo 1");
    await settle();
    expect(flow.state.entries.map((dance) => dance.title)).toEqual(["Ballo 25", "Ballo 26", "Ballo 27", "Ballo 28", "Ballo 29", "Ballo 30"]);
  });

  it("refuses a page that is not there, or the one on show", async () => {
    await openTab(19);
    for (const page of [0, -1, 4, 1.5, Number.NaN, 1]) {
      expect(flow.showPage(page)).toBe(false);
    }
  });

  it("never turns a page while none shows", async () => {
    engine.colleaguesServer = sampleColleaguesServer();
    await flow.refresh();
    expect(flow.showPage(2)).toBe(false);
  });

  it("shows only the newest answer when pages are asked quickly", async () => {
    await openTab(40);
    engine.holdCommunity = true;
    flow.showPage(4);
    flow.showPage(5);
    engine.finishCommunity();
    await settle();
    expect(flow.state).toMatchObject({ status: "page", page: 5 });
    expect(flow.state.entries[0]?.title).toBe("Ballo 33");
  });

  it("loads each picture once", async () => {
    await openTab(19);
    const before = pictured().length;
    flow.showPage(2);
    flow.showPage(1);
    await settle();
    expect(pictured().slice(before)).toEqual(communityDances(19).slice(16).map((dance) => dance.videoSourceId));
  });

  it("keeps a picture that failed as none", async () => {
    engine.colleaguesServer = sampleColleaguesServer();
    engine.community = communityDances(2);
    engine.communityThumbnails.set("youtube:community02", sampleThumbnailDataUrl());
    await flow.refresh();
    engine.failNext("load_community_thumbnail", "network");
    flow.selectTab("community");
    await settle();
    expect(flow.state.thumbnails).toEqual({
      "youtube:community01": null,
      "youtube:community02": sampleThumbnailDataUrl(),
    });
    expect(logged).toContain("a published picture was not loaded");
  });

  it("keeps at most a few pages of pictures in memory, never forgetting the page on show", async () => {
    await openTab(COMMUNITY_PICTURES_KEPT + 40);
    for (let page = 2; page <= 17; page += 1) {
      flow.showPage(page);
      await settle();
    }
    expect(Object.keys(flow.state.thumbnails).length).toBeLessThanOrEqual(COMMUNITY_PICTURES_KEPT);
    for (const dance of flow.state.entries) {
      expect(flow.state.thumbnails).toHaveProperty([dance.videoSourceId]);
    }
    expect(flow.state.thumbnails).not.toHaveProperty(["youtube:community01"]);
  });
});

describe("CommunityFlow search", () => {
  it("asks the server 300 ms after the last key, on the first page", async () => {
    await openTab(19);
    flow.showPage(2);
    flow.setQuery("ba");
    flow.setQuery("ballo 1");
    expect(flow.state.query).toBe("ballo 1");
    timers.advance(COMMUNITY_SEARCH_DELAY_MS - 1);
    expect(listed().some((request) => request.search !== undefined)).toBe(false);
    timers.advance(1);
    await settle();
    expect(listed().filter((request) => request.search !== undefined)).toEqual([
      { page: 1, search: "ballo 1" },
      { page: 2, search: "ballo 1" },
    ]);
    expect(flow.state).toMatchObject({ status: "page", page: 1, total: 11, pageCount: 2 });
  });

  it("never asks for one character, and lists everything again once the search is emptied", async () => {
    await openTab(19);
    const asked = listed().length;
    flow.setQuery("b");
    timers.advance(COMMUNITY_SEARCH_DELAY_MS);
    expect(listed()).toHaveLength(asked);
    flow.setQuery("ballo 2");
    timers.advance(COMMUNITY_SEARCH_DELAY_MS);
    await settle();
    expect(flow.state.total).toBe(1);
    flow.setQuery("");
    timers.advance(COMMUNITY_SEARCH_DELAY_MS);
    await settle();
    expect(flow.state.total).toBe(19);
    expect(listed().at(-2)).toEqual({ page: 1 });
  });

  it("cancels a search typed back to the one on show", async () => {
    await openTab(19);
    const asked = listed().length;
    flow.setQuery("ballo");
    flow.setQuery("");
    expect(timers.waiting).toBe(0);
    timers.advance(COMMUNITY_SEARCH_DELAY_MS);
    expect(listed()).toHaveLength(asked);
  });

  it("says nothing was found, the pages gone", async () => {
    await openTab(19);
    flow.setQuery("salsa");
    timers.advance(COMMUNITY_SEARCH_DELAY_MS);
    await settle();
    expect(flow.state).toMatchObject({ status: "page", total: 0, pageCount: 1, entries: [] });
  });

  it("keeps a search typed on the other tab for when the community tab opens", async () => {
    engine.colleaguesServer = sampleColleaguesServer();
    engine.community = communityDances(19);
    await flow.refresh();
    flow.setQuery("ballo 1");
    timers.advance(COMMUNITY_SEARCH_DELAY_MS);
    expect(listed()).toEqual([]);
    flow.selectTab("community");
    await settle();
    expect(listed()[0]).toEqual({ page: 1, search: "ballo 1" });
  });

  it("stops a search waiting for its delay when the screen goes", async () => {
    await openTab(19);
    flow.setQuery("ballo");
    flow.cancelSearch();
    expect(timers.waiting).toBe(0);
  });
});

describe("CommunityFlow failures", () => {
  it("says the server is out of reach, and asks again when the teacher retries", async () => {
    engine.communityState = "unreachable";
    await openTab(19);
    expect(flow.state).toMatchObject({ status: "unreachable", entries: [] });
    engine.communityState = "page";
    flow.retry();
    await settle();
    expect(listed().at(-2)).toEqual({ page: 1, retry: true });
    expect(flow.state).toMatchObject({ status: "page", total: 19 });
  });

  it("says the key is refused, and asks again only when the teacher retries", async () => {
    engine.communityState = "keyRefused";
    await openTab(19);
    expect(flow.state.status).toBe("keyRefused");
    flow.retry();
    await settle();
    expect(listed().at(-1)).toEqual({ page: 1, retry: true });
    expect(flow.state.status).toBe("keyRefused");
  });

  it("retries nothing while a page shows, or without the shared data", async () => {
    await openTab(19);
    const asked = listed().length;
    flow.retry();
    flow.connectionChanged({ type: "notConnected" });
    flow.retry();
    expect(listed()).toHaveLength(asked);
  });

  it("counts an engine failure as the server out of reach", async () => {
    engine.colleaguesServer = sampleColleaguesServer();
    await flow.refresh();
    engine.failNext("list_community_dances", "internal");
    flow.selectTab("community");
    await settle();
    expect(flow.state.status).toBe("unreachable");
    expect(logged).toContain("the community library could not be listed");
  });

  it("forgets a page asked ahead that failed, asking for it when the teacher turns to it", async () => {
    engine.colleaguesServer = sampleColleaguesServer();
    engine.community = communityDances(19);
    await flow.refresh();
    engine.holdCommunity = true;
    flow.selectTab("community");
    engine.failNext("list_community_dances", "network");
    engine.finishCommunity();
    await settle();
    // Page 1 shows; page 2, asked ahead, fails.
    engine.finishCommunity();
    await settle();
    engine.holdCommunity = false;
    expect(flow.showPage(2)).toBe(true);
    expect(flow.state.status).toBe("loading");
    await settle();
    expect(flow.state).toMatchObject({ status: "page", page: 2 });
  });

  it("lists afresh with a new key from the game menu", async () => {
    engine.communityState = "keyRefused";
    await openTab(19);
    engine.communityState = "page";
    flow.connectionChanged(sampleColleaguesServer());
    await settle();
    expect(flow.state).toMatchObject({ status: "page", total: 19 });
  });
});
