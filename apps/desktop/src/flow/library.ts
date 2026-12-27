/**
 * The choreography library on the home screen: the videos prepared before, so that the teacher
 * picks one instead of pasting its address again, recognises them by their video thumbnail and
 * title, sees which are ready to dance without a download (in the playback cache), searches them
 * by title, copies the link of one, asks to analyse one again and deletes the ones no longer
 * wanted (both after confirming). It also empties the playback cache for the game menu's "Libera
 * spazio" (ADR 0028). It knows nothing about the DOM.
 */

import type { LibraryEntry } from "../ipc/contract";
import { EngineError, type Engine } from "../ipc/engine";
import type { UiErrorCode } from "../i18n/strings";

/** From how many entries the library shows a search field. */
export const LIBRARY_SEARCH_MIN_ENTRIES = 6;

/** What became of the teacher's request to copy the link of an entry. */
export interface CopiedLink {
  /** The `videoSourceId` of the entry. */
  readonly videoSourceId: string;
  /** Whether the link is on the clipboard; if not, the teacher copies it by hand. */
  readonly copied: boolean;
}

/** Puts `text` on the clipboard; rejects when it cannot. */
export type CopyText = (text: string) => Promise<void>;

/** The system clipboard of the web view. */
export const clipboardCopy: CopyText = async (text) => {
  if (typeof navigator === "undefined" || navigator.clipboard === undefined) {
    throw new Error("no clipboard");
  }
  await navigator.clipboard.writeText(text);
};

/** What the library shows. */
export interface LibraryState {
  /**
   * The entries in the library order (the last danced first, then the most recently prepared), or
   * `null` until they are first loaded.
   */
  readonly entries: readonly LibraryEntry[] | null;
  /**
   * The video thumbnails of the entries, as data URLs by `videoSourceId`: `null` for an entry
   * without one (draw its signature pose), missing while it has not been loaded yet.
   */
  readonly thumbnails: Readonly<Record<string, string | null>>;
  /** The last entry whose link the teacher asked to copy, or `null`. */
  readonly link: CopiedLink | null;
  /** Whether the entries are being loaded. */
  readonly loading: boolean;
  /** What the teacher typed in the search field. */
  readonly query: string;
  /** The `videoSourceId` of the entry the teacher is asked to confirm deleting, or `null`. */
  readonly confirming: string | null;
  /** The `videoSourceId` of the entry being deleted, or `null`. */
  readonly deleting: string | null;
  /**
   * The `videoSourceId` of the entry the teacher is asked to confirm analysing again, or `null`.
   * Never at the same time as `confirming`.
   */
  readonly confirmingReanalysis: string | null;
  /** Why loading or deleting failed, or `null`. */
  readonly error: UiErrorCode | null;
  /** How many bytes the playback cache takes, as last loaded: what freeing up space frees. */
  readonly cacheBytes: number;
}

/** The library before anything is loaded. */
export const INITIAL_LIBRARY_STATE: LibraryState = {
  entries: null,
  thumbnails: {},
  link: null,
  loading: false,
  query: "",
  confirming: null,
  deleting: null,
  confirmingReanalysis: null,
  error: null,
  cacheBytes: 0,
};

/** `text` in lower case and without accents, so that "Ballo" finds "BALLÒ". */
function normalise(text: string): string {
  return text.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();
}

/**
 * Whether `entry` matches `query`: every word of the query appears in its title or its address,
 * whatever the case and the accents. An empty query matches everything.
 */
export function matchesQuery(entry: LibraryEntry, query: string): boolean {
  const words = normalise(query).split(/\s+/).filter((word) => word !== "");
  const haystack = normalise(`${entry.title ?? ""} ${entry.videoUrl}`);
  return words.every((word) => haystack.includes(word));
}

/** The entries of `state` that match its query, in their order. Empty until loaded. */
export function visibleEntries(state: LibraryState): readonly LibraryEntry[] {
  return (state.entries ?? []).filter((entry) => matchesQuery(entry, state.query));
}

/** Whether the library is long enough to show its search field. */
export function showsSearch(state: LibraryState): boolean {
  return (state.entries?.length ?? 0) >= LIBRARY_SEARCH_MIN_ENTRIES;
}

/** The library's state and the teacher's actions on it. Listeners hear every change. */
export class LibraryFlow {
  private readonly engine: Engine;
  private readonly log: (message: string, detail?: unknown) => void;
  private readonly copyText: CopyText;
  private readonly listeners = new Set<(state: LibraryState) => void>();
  private current: LibraryState = INITIAL_LIBRARY_STATE;
  /** Changes with each load, so that an older answer never replaces a newer one. */
  private loads = 0;

  constructor(
    engine: Engine,
    log: (message: string, detail?: unknown) => void,
    copyText: CopyText = clipboardCopy,
  ) {
    this.engine = engine;
    this.log = log;
    this.copyText = copyText;
  }

  /** What the library shows. */
  get state(): LibraryState {
    return this.current;
  }

  /** Calls `listener` on every change; returns a function that stops it. */
  subscribe(listener: (state: LibraryState) => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  private show(state: LibraryState): void {
    this.current = state;
    for (const listener of this.listeners) {
      listener(state);
    }
  }

  /**
   * Loads the entries again, keeping the query, then their video thumbnails, all at once. The
   * old entries and thumbnails stay on show meanwhile. A thumbnail that cannot be loaded counts
   * as none.
   */
  async refresh(): Promise<void> {
    this.loads += 1;
    const load = this.loads;
    this.show({ ...this.current, loading: true });
    try {
      const library = await this.engine.listChoreographies();
      if (load !== this.loads) {
        return;
      }
      if (library.storeProblems.length > 0) {
        this.log("choreography library problems", library.storeProblems);
      }
      const listed = (videoSourceId: string | null) =>
        library.entries.some((entry) => entry.videoSourceId === videoSourceId) ? videoSourceId : null;
      const confirming = listed(this.current.confirming);
      const confirmingReanalysis = listed(this.current.confirmingReanalysis);
      const link = library.entries.some((entry) => entry.videoSourceId === this.current.link?.videoSourceId)
        ? this.current.link
        : null;
      this.show({
        ...this.current,
        entries: library.entries,
        loading: false,
        confirming,
        confirmingReanalysis,
        link,
        error: null,
        cacheBytes: library.playbackCacheBytes,
      });
    } catch (reason) {
      if (load !== this.loads) {
        return;
      }
      this.show({ ...this.current, loading: false, error: EngineError.from(reason).code });
      return;
    }
    await this.loadThumbnails(load);
  }

  /** Loads the video thumbnail of every entry, unless a newer load started meanwhile. */
  private async loadThumbnails(load: number): Promise<void> {
    const entries = this.current.entries ?? [];
    const loaded = await Promise.all(
      entries.map(async ({ videoSourceId }): Promise<[string, string | null]> => {
        try {
          const thumbnail = await this.engine.loadVideoThumbnail({ videoSourceId });
          return [videoSourceId, thumbnail.dataUrl];
        } catch (reason) {
          this.log("video thumbnail not loaded", reason);
          return [videoSourceId, null];
        }
      }),
    );
    if (load !== this.loads) {
      return;
    }
    this.show({ ...this.current, thumbnails: Object.fromEntries(loaded) });
  }

  /**
   * Copies the link of the entry `videoSourceId` to the clipboard. When it cannot, the link is
   * shown for the teacher to copy by hand.
   */
  async copyLink(videoSourceId: string): Promise<void> {
    const entry = (this.current.entries ?? []).find((shown) => shown.videoSourceId === videoSourceId);
    if (entry === undefined) {
      return;
    }
    let copied = true;
    try {
      await this.copyText(entry.videoUrl);
    } catch (reason) {
      this.log("link not copied", reason);
      copied = false;
    }
    this.show({ ...this.current, link: { videoSourceId, copied } });
  }

  /** Shows only the entries matching `query`. */
  setQuery(query: string): void {
    if (query !== this.current.query) {
      this.show({ ...this.current, query });
    }
  }

  /** Asks the teacher to confirm deleting the entry `videoSourceId`. */
  askToDelete(videoSourceId: string): void {
    if (
      this.current.deleting !== null ||
      !(this.current.entries ?? []).some((entry) => entry.videoSourceId === videoSourceId)
    ) {
      return;
    }
    this.show({ ...this.current, confirming: videoSourceId, confirmingReanalysis: null, error: null });
  }

  /** Keeps the entry the teacher was asked about. */
  cancelDelete(): void {
    if (this.current.confirming !== null && this.current.deleting === null) {
      this.show({ ...this.current, confirming: null });
    }
  }

  /**
   * Asks the teacher to confirm analysing the entry `videoSourceId` again: its video is taken
   * from the playback cache or downloaded again, and its choreography extracted again, which
   * takes about as long as the video.
   */
  askToReanalyse(videoSourceId: string): void {
    if (
      this.current.deleting !== null ||
      !(this.current.entries ?? []).some((entry) => entry.videoSourceId === videoSourceId)
    ) {
      return;
    }
    this.show({ ...this.current, confirmingReanalysis: videoSourceId, confirming: null, error: null });
  }

  /** Leaves the entry the teacher was asked to analyse again as it is. */
  cancelReanalyse(): void {
    if (this.current.confirmingReanalysis !== null) {
      this.show({ ...this.current, confirmingReanalysis: null });
    }
  }

  /**
   * The entry the teacher confirmed analysing again, no longer waiting for confirmation, or
   * `undefined` when none waits.
   */
  takeReanalysis(): LibraryEntry | undefined {
    const videoSourceId = this.current.confirmingReanalysis;
    const entry = (this.current.entries ?? []).find((shown) => shown.videoSourceId === videoSourceId);
    this.cancelReanalyse();
    return entry;
  }

  /**
   * Empties the playback cache, then loads the library again, its tiles no longer ready. Resolves
   * with the bytes freed, or `null` when the engine refused (busy, for example): the cache is then
   * as it was.
   */
  async freeSpace(): Promise<number | null> {
    let freed: number;
    try {
      freed = (await this.engine.emptyPlaybackCache()).freedBytes;
    } catch (reason) {
      this.log("the playback cache was not emptied", reason);
      return null;
    }
    this.show({
      ...this.current,
      entries: this.current.entries?.map((entry) => ({ ...entry, cachedBytes: null })) ?? null,
      cacheBytes: 0,
    });
    await this.refresh();
    return freed;
  }

  /** Deletes the entry the teacher confirmed, then loads the library again. */
  async confirmDelete(): Promise<void> {
    const videoSourceId = this.current.confirming;
    if (videoSourceId === null || this.current.deleting !== null) {
      return;
    }
    this.show({ ...this.current, deleting: videoSourceId, error: null });
    try {
      await this.engine.deleteChoreography({ videoSourceId });
      this.show({
        ...this.current,
        entries: (this.current.entries ?? []).filter((entry) => entry.videoSourceId !== videoSourceId),
        confirming: null,
        deleting: null,
      });
      await this.refresh();
    } catch (reason) {
      this.show({
        ...this.current,
        confirming: null,
        deleting: null,
        error: EngineError.from(reason).code,
      });
    }
  }
}
