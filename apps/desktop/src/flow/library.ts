/**
 * The choreography library on the home screen: the videos prepared before, so that the teacher
 * picks one instead of pasting its address again, searches them by title, and deletes the ones
 * no longer wanted (after confirming). It knows nothing about the DOM.
 */

import type { LibraryEntry } from "../ipc/contract";
import { EngineError, type Engine } from "../ipc/engine";
import type { UiErrorCode } from "../i18n/strings";

/** From how many entries the library shows a search field. */
export const LIBRARY_SEARCH_MIN_ENTRIES = 6;

/** What the library shows. */
export interface LibraryState {
  /** The entries, the most recently prepared first, or `null` until they are first loaded. */
  readonly entries: readonly LibraryEntry[] | null;
  /** Whether the entries are being loaded. */
  readonly loading: boolean;
  /** What the teacher typed in the search field. */
  readonly query: string;
  /** The `videoSourceId` of the entry the teacher is asked to confirm deleting, or `null`. */
  readonly confirming: string | null;
  /** The `videoSourceId` of the entry being deleted, or `null`. */
  readonly deleting: string | null;
  /** Why loading or deleting failed, or `null`. */
  readonly error: UiErrorCode | null;
}

/** The library before anything is loaded. */
export const INITIAL_LIBRARY_STATE: LibraryState = {
  entries: null,
  loading: false,
  query: "",
  confirming: null,
  deleting: null,
  error: null,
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
  private readonly listeners = new Set<(state: LibraryState) => void>();
  private current: LibraryState = INITIAL_LIBRARY_STATE;
  /** Changes with each load, so that an older answer never replaces a newer one. */
  private loads = 0;

  constructor(engine: Engine, log: (message: string, detail?: unknown) => void) {
    this.engine = engine;
    this.log = log;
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

  /** Loads the entries again, keeping the query. The old entries stay on show meanwhile. */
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
      const confirming = library.entries.some((entry) => entry.videoSourceId === this.current.confirming)
        ? this.current.confirming
        : null;
      this.show({ ...this.current, entries: library.entries, loading: false, confirming, error: null });
    } catch (reason) {
      if (load !== this.loads) {
        return;
      }
      this.show({ ...this.current, loading: false, error: EngineError.from(reason).code });
    }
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
    this.show({ ...this.current, confirming: videoSourceId, error: null });
  }

  /** Keeps the entry the teacher was asked about. */
  cancelDelete(): void {
    if (this.current.confirming !== null && this.current.deleting === null) {
      this.show({ ...this.current, confirming: null });
    }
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
