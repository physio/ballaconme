// @vitest-environment happy-dom

// The community library in the whole UI (ADR 0033): the library's tabs with the keyboard, a
// gamepad and the mouse, the pages of 8, the search on the server, the states, and choosing a tile.

import { beforeEach, describe, expect, it } from "vitest";

import {
  FakeEngine,
  communityDances,
  sampleColleaguesServer,
  sampleCommunityDances,
  sampleThumbnailDataUrl,
} from "../ipc/fake-engine";
import { stringsFor } from "../i18n/strings";
import { AppFlow, type FlowTimers, type VideoPort } from "../flow/app-flow";
import { COMMUNITY_SEARCH_DELAY_MS } from "../flow/community";
import { AppView } from "./app-view";

const it_ = stringsFor("it");
const en = stringsFor("en");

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

/** Timers run by hand: `advance` fires the ones due. */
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
    due.forEach((timer) => timer.callback());
  }
}

let engine: FakeEngine;
let timers: ManualTimers;
let flow: AppFlow;
let root: HTMLElement;
let view: AppView;

async function settle(): Promise<void> {
  for (let i = 0; i < 12; i += 1) {
    await Promise.resolve();
  }
}

/** The app on its home screen, with the shared data when `connected`, and `count` community dances. */
async function create(connected = true, count = 19, language: "it" | "en" = "it"): Promise<void> {
  engine = new FakeEngine();
  if (connected) {
    engine.colleaguesServer = sampleColleaguesServer();
  }
  engine.community = communityDances(count);
  timers = new ManualTimers();
  flow = new AppFlow({
    engine,
    timers,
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
    language,
    scheduleFrame: () => undefined,
    repeat: () => undefined,
    measure: (element) => {
      const all = [...document.querySelectorAll("*")];
      return { left: 0, top: all.indexOf(element) * 50, width: 100, height: 40 };
    },
    colleagues: {
      get: () => engine.getColleaguesServer(),
      connect: (invitation: string) => engine.connectColleaguesServer({ invitation }),
      disconnect: () => engine.disconnectColleaguesServer(),
      setSharing: (sharing: boolean) => engine.setAnalysisSharing({ sharing }),
    },
  });
  await settle();
}

beforeEach(() => create());

function $(selector: string): HTMLElement {
  const element = root.querySelector<HTMLElement>(selector);
  if (!element) {
    throw new Error(`nothing matches ${selector}`);
  }
  return element;
}

function shown(selector: string): boolean {
  const element = root.querySelector<HTMLElement>(selector);
  return element !== null && element.closest("[hidden]") === null;
}

function press(key: string): KeyboardEvent {
  const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true });
  view.handleKey(event);
  return event;
}

/** The prompt bar as the players read it. */
function promptBar(): string {
  const bar = $(".prompt-bar");
  if (bar.hidden) {
    return "";
  }
  return [...bar.children]
    .map((prompt) => {
      const keys = [...prompt.querySelectorAll(".keycap")].map((key) => key.textContent).join(" ");
      return `${keys} ${prompt.querySelector(".prompt-label")?.textContent ?? ""}`;
    })
    .join(" · ");
}

/** The titles of the community tiles on show. */
function communityTitles(): string[] {
  return [...root.querySelectorAll(".community-library .library-tile-title")].map((title) => title.textContent ?? "");
}

function selectedTab(): string | undefined {
  const active = document.activeElement as HTMLElement | null;
  return active?.classList.contains("library-tab") === true ? active.dataset.tab : undefined;
}

function selectedTitle(): string | undefined {
  return document.activeElement?.closest(".library-tile")?.querySelector(".library-tile-title")?.textContent ?? undefined;
}

function listed(): { page?: number; search?: string; retry?: boolean }[] {
  return engine.calls.flatMap((call) => (call.command === "list_community_dances" ? [call.request] : []));
}

/** Opens "Dai colleghi" with a click, and waits for its first page. */
async function openCommunity(): Promise<void> {
  $('.library:not(.community-library) .library-tab[data-tab="community"]').click();
  await settle();
}

describe("the library's tabs", () => {
  it("never show without the shared data: the library is as before", async () => {
    await create(false);
    expect(shown(".library-tabs")).toBe(false);
    expect(shown(".library-title")).toBe(true);
    expect(shown(".community-library")).toBe(false);
    expect(root.querySelector(".home-screen")?.hasAttribute("data-prompt-tabs")).toBe(false);
    expect(listed()).toEqual([]);
    view.runGamepad("nextTab");
    expect(shown(".community-library")).toBe(false);
    expect(promptBar()).not.toContain(it_.prompts.dances);
  });

  it("show in place of the title with the shared data, on the teacher's own dances", () => {
    expect(shown(".library:not(.community-library) .library-tabs")).toBe(true);
    expect(shown(".library-title")).toBe(false);
    expect($(".library:not(.community-library) .library-tabs").getAttribute("aria-label")).toBe(it_.libraryTitle);
    const tabs = [...root.querySelectorAll<HTMLElement>(".library:not(.community-library) .library-tab")];
    expect(tabs.map((tab) => tab.textContent)).toEqual([it_.libraryTabMine, it_.libraryTabCommunity]);
    expect(tabs.map((tab) => tab.getAttribute("aria-selected"))).toEqual(["true", "false"]);
    // Only the tab on show is a stop of the selection.
    expect(tabs.map((tab) => tab.tabIndex)).toEqual([0, -1]);
    expect(tabs[1]?.hasAttribute("data-nav-skip")).toBe(true);
    expect(listed()).toEqual([]);
  });

  it("are reached with ↑ from the grid's top row, and switched with → and ←", async () => {
    root.querySelector<HTMLElement>(".library:not(.community-library) .library-tile-button")?.focus();
    press("ArrowUp");
    expect(selectedTab()).toBe("mine");
    expect(promptBar()).toContain(`← → ${it_.prompts.tab}`);
    expect(press("ArrowRight").defaultPrevented).toBe(true);
    await settle();
    expect(shown(".community-library")).toBe(true);
    expect(shown(".library:not(.community-library)")).toBe(false);
    expect(selectedTab()).toBe("community");
    expect(communityTitles()).toHaveLength(8);
    press("ArrowLeft");
    expect(shown(".community-library")).toBe(false);
    expect(selectedTab()).toBe("mine");
    // → on the last tab wraps around to the first, as the settings tabs do.
    press("ArrowLeft");
    expect(selectedTab()).toBe("community");
  });

  it("switch with a click, the community library asked for the first time it opens", async () => {
    await openCommunity();
    expect(listed()[0]).toEqual({ page: 1 });
    expect(shown(".community-library")).toBe(true);
    $('.community-library .library-tab[data-tab="mine"]').click();
    expect(shown(".community-library")).toBe(false);
    expect(shown(".library:not(.community-library) .library-grid")).toBe(true);
  });

  it("switch with a gamepad's triggers from anywhere on the home screen, as the prompt bar says", async () => {
    $("#video-url").focus();
    view.runGamepad("nextTab");
    await settle();
    expect(shown(".community-library")).toBe(true);
    expect(promptBar()).toContain(`L2 R2 ${it_.prompts.dances}`);
    root.querySelector<HTMLElement>(".community-library .library-tile-button")?.focus();
    expect(view.runGamepad("previousTab")).toBe(true);
    expect(shown(".community-library")).toBe(false);
    expect(selectedTab()).toBe("mine");
  });

  it("are not promised on a keyboard, which has no triggers", () => {
    press("ArrowDown");
    expect(promptBar()).not.toContain(it_.prompts.dances);
    expect(promptBar()).not.toContain("L2");
  });

  it("show at once when the game menu connects, and go when it disconnects", async () => {
    await create(false);
    expect(shown(".library-tabs")).toBe(false);
    engine.colleaguesServer = sampleColleaguesServer();
    flow.community.connectionChanged(sampleColleaguesServer());
    expect(shown(".library:not(.community-library) .library-tabs")).toBe(true);
    await openCommunity();
    flow.community.connectionChanged({ type: "notConnected" });
    expect(shown(".library-tabs")).toBe(false);
    expect(shown(".community-library")).toBe(false);
    expect(shown(".library:not(.community-library) .library-grid")).toBe(true);
  });

  it("are written in English too", async () => {
    await create(true, 19, "en");
    const tabs = [...root.querySelectorAll<HTMLElement>(".library:not(.community-library) .library-tab")];
    expect(tabs.map((tab) => tab.textContent)).toEqual(["My dances", "From colleagues"]);
  });
});

describe("the community library's pages", () => {
  beforeEach(openCommunity);

  it("shows a page of 8 tiles with the length, the title and the page's name", () => {
    expect(communityTitles()).toEqual(communityDances(8).map((dance) => dance.title));
    expect($(".community-library .library-page").textContent).toBe(it_.libraryPage(1, 3));
    expect($(".community-library .library-tile-length").textContent).toBe("2:01");
    expect(root.querySelector(".community-library .library-tile-options")).toBeNull();
  });

  it("turns the page with → off a row's last tile, keeping the row", async () => {
    const tiles = [...root.querySelectorAll<HTMLElement>(".community-library .library-tile-button")];
    tiles[3]?.focus();
    press("ArrowRight");
    await settle();
    expect($(".community-library .library-page").textContent).toBe(it_.libraryPage(2, 3));
    expect(selectedTitle()).toBe("Ballo 9");
    press("ArrowLeft");
    await settle();
    expect(selectedTitle()).toBe("Ballo 4");
  });

  it("turns the page with PageDown and PageUp, wrapping around, and with ◀ ▶", async () => {
    root.querySelector<HTMLElement>(".community-library .library-tile-button")?.focus();
    expect(promptBar()).toContain(it_.prompts.page);
    expect(press("PageDown").defaultPrevented).toBe(true);
    await settle();
    expect(selectedTitle()).toBe("Ballo 9");
    press("PageUp");
    press("PageUp");
    await settle();
    expect(selectedTitle()).toBe("Ballo 17");
    $(".community-library .library-page-arrow.next").click();
    await settle();
    expect(communityTitles()[0]).toBe("Ballo 1");
  });

  it("prompts Enter to dance a tile, and no options", () => {
    root.querySelector<HTMLElement>(".community-library .library-tile-button")?.focus();
    expect(promptBar()).toContain(`↵ ${it_.prompts.dance}`);
    expect(promptBar()).not.toContain(it_.prompts.options);
  });

  it("shows the selected tile's facts, never who shared it", () => {
    root.querySelector<HTMLElement>(".community-library .library-tile-button")?.focus();
    expect($(".community-library .library-details-title").textContent).toBe("Ballo 1");
    expect($(".community-library .library-details-facts").textContent).toBe(
      "Condiviso il 12 dicembre · scaricato 1 volta",
    );
  });

  it("searches the titles on the server 300 ms after the last key", async () => {
    const search = $(".community-library .library-search") as HTMLInputElement;
    expect(shown(".community-library .library-search")).toBe(true);
    search.value = "ballo 1";
    search.dispatchEvent(new Event("input", { bubbles: true }));
    expect(listed().some((request) => request.search !== undefined)).toBe(false);
    timers.advance(COMMUNITY_SEARCH_DELAY_MS);
    await settle();
    expect(listed()).toContainEqual({ page: 1, search: "ballo 1" });
    expect(communityTitles()).toEqual(["Ballo 1", "Ballo 10", "Ballo 11", "Ballo 12", "Ballo 13", "Ballo 14", "Ballo 15", "Ballo 16"]);
    search.value = "salsa";
    search.dispatchEvent(new Event("input", { bubbles: true }));
    timers.advance(COMMUNITY_SEARCH_DELAY_MS);
    await settle();
    expect(communityTitles()).toEqual([]);
    expect($(".community-library .library-status").textContent).toBe(it_.libraryNoMatch);
  });
});

describe("the community library's states", () => {
  it("says it is loading until the first page comes", async () => {
    engine.holdCommunity = true;
    $('.library:not(.community-library) .library-tab[data-tab="community"]').click();
    expect($(".community-library .library-status").textContent).toBe(it_.communityLoading);
    expect($(".community-library").getAttribute("aria-busy")).toBe("true");
    engine.finishCommunity();
    await settle();
    expect(shown(".community-library .library-status")).toBe(false);
  });

  it("says the shared data are out of reach, and asks again with Riprova", async () => {
    engine.communityState = "unreachable";
    await openCommunity();
    expect($(".community-library .library-status").textContent).toBe(it_.communityUnreachable);
    expect(shown(".community-library .library-search")).toBe(false);
    const retry = $(".community-retry");
    expect(retry.textContent).toBe(it_.communityRetry);
    engine.communityState = "page";
    retry.click();
    await settle();
    expect(listed()).toContainEqual({ page: 1, retry: true });
    expect(communityTitles()).toHaveLength(8);
    expect(shown(".community-retry")).toBe(false);
  });

  it("points to the game menu when the key is refused, with no Riprova", async () => {
    engine.communityState = "keyRefused";
    await openCommunity();
    expect($(".community-library .library-status").textContent).toBe(it_.communityKeyRefused);
    expect(it_.communityKeyRefused).toContain(it_.colleagues.title);
    expect(en.communityKeyRefused).toContain(en.colleagues.title);
    expect(shown(".community-retry")).toBe(false);
  });

  it("says nothing was shared yet, without a search field", async () => {
    await create(true, 0);
    await openCommunity();
    expect($(".community-library .library-status").textContent).toBe(it_.communityEmpty);
    expect(shown(".community-library .library-search")).toBe(false);
    expect(shown(".community-library .library-page")).toBe(false);
  });
});

describe("choosing a community tile", () => {
  it("prepares its address as a community dance, a short load with its title and picture", async () => {
    engine.communityThumbnails.set("youtube:community02", sampleThumbnailDataUrl());
    await openCommunity();
    const tile = root.querySelectorAll<HTMLElement>(".community-library .library-tile-button")[1];
    expect(tile?.querySelector("img")?.getAttribute("src")).toBe(sampleThumbnailDataUrl());
    tile?.focus();
    press("Enter");
    await settle();
    expect(engine.calls).toContainEqual({
      command: "prepare_choreography",
      request: { url: "https://www.youtube.com/watch?v=community02" },
    });
    expect($(".loading-screen .screen-title").textContent).toBe(it_.loadingCommunityTitle);
    expect($(".loading-video-title").textContent).toBe("Ballo 2");
    expect($(".loading-screen").dataset.kind).toBe("communityDance");
  });

  it("opens the teacher's own dance for a tile already theirs", async () => {
    engine.community = sampleCommunityDances().entries;
    await openCommunity();
    const mine = root.querySelector<HTMLElement>(".community-library .library-tile-button");
    // The sample video is in the playback cache: "Pronto" wins over "Già tuo".
    expect(mine?.querySelector(".library-tile-ready")?.textContent).toBe(it_.libraryReady);
    mine?.click();
    await settle();
    expect($(".loading-screen").dataset.kind).toBe("libraryDance");
    expect($(".loading-screen .screen-title").textContent).toBe(it_.loadingLibraryTitle);
  });

  it("marks a dance already theirs \"Già tuo\" when its video is not cached", async () => {
    await create(true, 0);
    engine.community = sampleCommunityDances().entries;
    engine.library = {
      ...engine.library,
      entries: engine.library.entries.map((entry) => ({ ...entry, cachedBytes: null })),
    };
    await flow.library.refresh();
    await openCommunity();
    const marks = [...root.querySelectorAll(".community-library .library-tile-ready")].map((mark) => mark.textContent);
    expect(marks).toEqual([it_.communityMine]);
    expect(root.querySelector(".community-library .library-tile-button")?.getAttribute("aria-label")).toBe(
      `${it_.libraryDance}: Kids group dance — Level 2, ${it_.communityMine}`,
    );
  });

  it("comes back from a dance on the teacher's own dances, on the video danced", async () => {
    await openCommunity();
    root.querySelector<HTMLElement>(".community-library .library-tile-button")?.click();
    await settle();
    engine.finishPreparation();
    await settle();
    expect(flow.screen.name).toBe("ready");
    await flow.newVideo();
    await settle();
    expect(flow.screen.name).toBe("home");
    expect(shown(".community-library")).toBe(false);
    expect(shown(".library:not(.community-library) .library-tabs")).toBe(true);
    expect(flow.community.state.tab).toBe("mine");
  });
});
