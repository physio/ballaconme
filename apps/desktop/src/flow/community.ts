/**
 * The community library on the home screen (ADR 0033): the dances colleagues already studied, as
 * the shared data list them, next to the teacher's own library in its tabs ("I miei balli", "Dai
 * colleghi"). The tabs show only on a computer with the shared data; the community library is
 * asked for only once its tab opens, one page of 8 at a time (the 4 × 2 grid) and the next one
 * ahead, searched on the server from 2 characters, 300 ms after the last key. The published
 * pictures of its videos are kept in memory only, never on disk. It knows nothing about the DOM.
 */

import type { ColleaguesServer, CommunityDance, CommunityDances } from "../ipc/contract";
import type { Engine } from "../ipc/engine";
import type { FlowTimers } from "./app-flow";

/** The tabs of the library: the teacher's own dances, and the community library. */
export type LibraryTab = "mine" | "community";

/** The tabs in their order, left to right. */
export const LIBRARY_TABS: readonly LibraryTab[] = ["mine", "community"];

/** How many characters a search needs before the server is asked for it. */
export const COMMUNITY_SEARCH_MIN_CHARS = 2;

/** How long after the last key the search is sent, in milliseconds. */
export const COMMUNITY_SEARCH_DELAY_MS = 300;

/**
 * How many published pictures stay in memory at most: about 12 pages, a few megabytes. The
 * oldest go first, never those of the page on show.
 */
export const COMMUNITY_PICTURES_KEPT = 96;

/**
 * Where the community library is: not asked yet, being asked, a page on show, the server out of
 * reach (with "Riprova"), or the access key refused (a new one goes in from the game menu).
 */
export type CommunityStatus = "idle" | "loading" | "page" | "unreachable" | "keyRefused";

/** What the community library shows. */
export interface CommunityState {
  /** Whether this computer has the shared data: the tabs show only then. */
  readonly connected: boolean;
  /** The tab on show. Always `mine` without the shared data. */
  readonly tab: LibraryTab;
  readonly status: CommunityStatus;
  /** What the teacher typed in the search field. */
  readonly query: string;
  /** The page on show, from 1. */
  readonly page: number;
  /** How many pages the dances found fill, at least 1. */
  readonly pageCount: number;
  /** How many dances were found, on every page together. */
  readonly total: number;
  /** The dances of the page on show, the most recently shared first. */
  readonly entries: readonly CommunityDance[];
  /**
   * The published pictures of the dances, as data URLs by `videoSourceId`: `null` for a video
   * without one, missing while it has not been loaded yet.
   */
  readonly thumbnails: Readonly<Record<string, string | null>>;
}

/** The community library before anything is known. */
export const INITIAL_COMMUNITY_STATE: CommunityState = {
  connected: false,
  tab: "mine",
  status: "idle",
  query: "",
  page: 1,
  pageCount: 1,
  total: 0,
  entries: [],
  thumbnails: {},
};

/** The page of the community library, once the server answered with one. */
type CommunityPage = Extract<CommunityDances, { type: "page" }>;

/**
 * What a search sends to the server: the query trimmed, or nothing under 2 characters, so that
 * one letter lists everything and typing it never asks the server.
 */
export function communitySearch(query: string): string | undefined {
  const trimmed = query.trim();
  return [...trimmed].length >= COMMUNITY_SEARCH_MIN_CHARS ? trimmed : undefined;
}

/** The community library's state and the teacher's actions on it. Listeners hear every change. */
export class CommunityFlow {
  private readonly listeners = new Set<(state: CommunityState) => void>();
  private current: CommunityState = INITIAL_COMMUNITY_STATE;
  /** The pages answered for the search on show, by page. */
  private pages = new Map<number, CommunityPage>();
  /** The pictures loaded or being loaded, in memory only, oldest first. */
  private readonly pictures = new Map<string, string | null>();
  private readonly loadingPictures = new Set<string>();
  /** The search the pages are of. */
  private search: string | undefined = undefined;
  /** Changes with each load and each new search, so that an older answer never replaces a newer one. */
  private loads = 0;
  private searchTimer: unknown = undefined;

  constructor(
    private readonly engine: Engine,
    private readonly log: (message: string, detail?: unknown) => void,
    private readonly timers: FlowTimers,
  ) {}

  /** What the community library shows. */
  get state(): CommunityState {
    return this.current;
  }

  /** Calls `listener` on every change; returns a function that stops it. */
  subscribe(listener: (state: CommunityState) => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  private show(state: CommunityState): void {
    this.current = state;
    for (const listener of this.listeners) {
      listener(state);
    }
  }

  /**
   * Reads again whether this computer has the shared data, without asking the server, and lists
   * the page on show again when its tab is open: each time the home screen shows, since a dance
   * prepared meanwhile is now "Già tuo".
   */
  async refresh(): Promise<void> {
    let server: ColleaguesServer;
    try {
      server = await this.engine.getColleaguesServer();
    } catch (reason) {
      this.log("the shared data could not be read", reason);
      return;
    }
    this.connectionChanged(server);
  }

  /**
   * The shared data of this computer, as the game menu's dialog just left them: the tabs show or
   * hide, and the community library is listed afresh when its tab is open.
   */
  connectionChanged(server: ColleaguesServer): void {
    const connected = server.type === "connected";
    this.forgetPages();
    if (!connected) {
      this.show({ ...INITIAL_COMMUNITY_STATE, query: this.current.query, thumbnails: this.current.thumbnails });
      return;
    }
    this.show({ ...this.current, connected, status: "idle" });
    if (this.current.tab === "community") {
      void this.load(this.current.page, false);
    }
  }

  /** Shows the tab `tab`; the community library is asked for the first time it opens. */
  selectTab(tab: LibraryTab): boolean {
    if (tab === this.current.tab || (tab === "community" && !this.current.connected)) {
      return false;
    }
    this.show({ ...this.current, tab });
    if (tab === "community" && this.current.status === "idle") {
      void this.load(this.current.page, false);
    }
    return true;
  }

  /** Switches to the previous (`-1`) or next (`1`) tab, wrapping around; `false` without tabs. */
  switchTab(step: -1 | 1): boolean {
    if (!this.current.connected) {
      return false;
    }
    const at = LIBRARY_TABS.indexOf(this.current.tab);
    const next = LIBRARY_TABS[(at + step + LIBRARY_TABS.length) % LIBRARY_TABS.length];
    return next !== undefined && this.selectTab(next);
  }

  /**
   * Shows the page `page` (from 1, within the pages found): at once when it came ahead. Also while
   * another page loads, whose answer is then left aside.
   */
  showPage(page: number): boolean {
    const { status, pageCount } = this.current;
    if ((status !== "page" && status !== "loading") || !Number.isInteger(page) || page < 1 || page > pageCount || page === this.current.page) {
      return false;
    }
    const known = this.pages.get(page);
    if (known === undefined) {
      void this.load(page, false);
    } else {
      this.showAnswer(known);
    }
    return true;
  }

  /**
   * Searches the titles for `query`, on the server, 300 ms after the last key; under 2
   * characters lists every dance again. The query shows at once.
   */
  setQuery(query: string): void {
    if (query === this.current.query) {
      return;
    }
    this.show({ ...this.current, query });
    this.cancelSearch();
    const search = communitySearch(query);
    if (search === this.search) {
      return;
    }
    this.searchTimer = this.timers.setTimeout(() => {
      this.searchTimer = undefined;
      this.search = search;
      this.forgetPages();
      if (this.current.connected && this.current.tab === "community") {
        void this.load(1, false);
      } else {
        this.show({ ...this.current, status: "idle", page: 1 });
      }
    }, COMMUNITY_SEARCH_DELAY_MS);
  }

  /** "Riprova": asks the server again, even if it failed a moment ago. */
  retry(): void {
    if (this.current.connected && (this.current.status === "unreachable" || this.current.status === "keyRefused")) {
      void this.load(this.current.page, true);
    }
  }

  /** Stops the search waiting for its delay: the screen is gone. */
  cancelSearch(): void {
    if (this.searchTimer !== undefined) {
      this.timers.clearTimeout(this.searchTimer);
      this.searchTimer = undefined;
    }
  }

  /** Forgets the pages answered, so that the next ones are asked afresh. */
  private forgetPages(): void {
    this.loads += 1;
    this.pages = new Map();
  }

  /** Asks the server for `page`, the dances of the page on show staying meanwhile. */
  private async load(page: number, retry: boolean): Promise<void> {
    this.loads += 1;
    const load = this.loads;
    this.show({ ...this.current, status: "loading", page });
    let answer: CommunityDances;
    try {
      answer = await this.engine.listCommunityDances(this.request(page, retry));
    } catch (reason) {
      if (load === this.loads) {
        this.log("the community library could not be listed", reason);
        this.show({ ...this.current, status: "unreachable", entries: [] });
      }
      return;
    }
    if (load !== this.loads) {
      return;
    }
    switch (answer.type) {
      case "page":
        this.pages.set(answer.page, answer);
        this.showAnswer(answer);
        return;
      case "notConnected":
        // The shared data were removed meanwhile: no tabs any more.
        this.connectionChanged({ type: "notConnected" });
        return;
      case "unreachable":
      case "keyRefused":
        this.show({ ...this.current, status: answer.type, entries: [], total: 0, pageCount: 1 });
        return;
    }
  }

  /** What the engine is asked for `page`. */
  private request(page: number, retry: boolean): { page: number; search?: string; retry?: boolean } {
    return {
      page,
      ...(this.search === undefined ? {} : { search: this.search }),
      ...(retry ? { retry } : {}),
    };
  }

  /** Shows a page the server answered, then its pictures, then asks for the next page ahead. */
  private showAnswer(answer: CommunityPage): void {
    this.show({
      ...this.current,
      status: "page",
      page: answer.page,
      pageCount: answer.pageCount,
      total: answer.total,
      entries: answer.entries,
    });
    this.loadPictures(answer.entries);
    void this.prefetch(answer.page + 1, answer.pageCount);
  }

  /** Asks for `page` ahead, quietly, with its pictures, when there is one and it is not known. */
  private async prefetch(page: number, pageCount: number): Promise<void> {
    if (page > pageCount || this.pages.has(page)) {
      return;
    }
    const load = this.loads;
    try {
      const answer = await this.engine.listCommunityDances(this.request(page, false));
      if (load === this.loads && answer.type === "page" && answer.page === page) {
        this.pages.set(page, answer);
        this.loadPictures(answer.entries);
      }
    } catch (reason) {
      // The page is asked again when the teacher turns to it.
      this.log("a community page was not loaded ahead", reason);
    }
  }

  /** Loads the published pictures of `entries` not loaded yet, into memory. */
  private loadPictures(entries: readonly CommunityDance[]): void {
    const missing = entries
      .map((entry) => entry.videoSourceId)
      .filter((id) => !this.pictures.has(id) && !this.loadingPictures.has(id));
    for (const videoSourceId of missing) {
      this.loadingPictures.add(videoSourceId);
      void this.engine
        .loadCommunityThumbnail({ videoSourceId })
        .then(
          (thumbnail) => thumbnail.dataUrl,
          (reason: unknown) => {
            this.log("a published picture was not loaded", reason);
            return null;
          },
        )
        .then((picture) => {
          this.loadingPictures.delete(videoSourceId);
          this.keepPicture(videoSourceId, picture);
        });
    }
  }

  /** Keeps `picture` in memory, forgetting the oldest beyond the limit, and shows it. */
  private keepPicture(videoSourceId: string, picture: string | null): void {
    this.pictures.set(videoSourceId, picture);
    const onShow = new Set(this.current.entries.map((entry) => entry.videoSourceId));
    for (const id of this.pictures.keys()) {
      if (this.pictures.size <= COMMUNITY_PICTURES_KEPT) {
        break;
      }
      if (!onShow.has(id)) {
        this.pictures.delete(id);
      }
    }
    this.show({ ...this.current, thumbnails: Object.fromEntries(this.pictures) });
  }
}
