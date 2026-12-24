/**
 * The candidate snapshots of the ready screen: a small picture of each candidate, cut from the
 * prepared video when the screen asks for it, so that the teacher recognises who is who. They are
 * held in memory only, for the prepared video, and forgotten with it: never stored or logged. It
 * knows nothing about the DOM.
 */

import type { PreparedChoreography, SnapshotHighlight } from "../ipc/contract";
import type { Engine } from "../ipc/engine";

/** The candidate snapshot of a candidate, as the picker shows it. */
export interface ShownSnapshot {
  /** The picture, as a `data:` URL. */
  readonly dataUrl: string;
  /** Where the candidate is in it, when another candidate is close by, or `null`. */
  readonly highlight: SnapshotHighlight | null;
}

/** The candidate snapshots on show. */
export interface SnapshotsState {
  /** The `videoSourceId` of the video they are cut from, or `null` before the first load. */
  readonly videoSourceId: string | null;
  /**
   * The snapshots by `trackId`: `null` for a candidate without one (draw the skeleton), missing
   * while it has not been loaded.
   */
  readonly snapshots: ReadonlyMap<number, ShownSnapshot | null>;
}

/** No snapshot loaded. */
export const NO_SNAPSHOTS: SnapshotsState = { videoSourceId: null, snapshots: new Map() };

/** The candidate snapshots and their loading. Listeners hear every change. */
export class CandidateSnapshots {
  private readonly engine: Engine;
  private readonly log: (message: string, detail?: unknown) => void;
  private readonly listeners = new Set<(state: SnapshotsState) => void>();
  private current: SnapshotsState = NO_SNAPSHOTS;
  /** Changes with each load, stop and forget, so that a stopped load sends no more requests. */
  private loads = 0;

  constructor(engine: Engine, log: (message: string, detail?: unknown) => void) {
    this.engine = engine;
    this.log = log;
  }

  /** The snapshots on show. */
  get state(): SnapshotsState {
    return this.current;
  }

  /** Calls `listener` on every change; returns a function that stops it. */
  subscribe(listener: (state: SnapshotsState) => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  private show(state: SnapshotsState): void {
    this.current = state;
    for (const listener of this.listeners) {
      listener(state);
    }
  }

  /**
   * Loads the snapshot of every candidate of `prepared` not loaded yet, one at a time, so that
   * the computer stays responsive: the offered candidates first, best ranked first, then the
   * brief ones (`hidden`), shown only on request. Nothing is loaded for a single candidate, since
   * there is nobody to choose from. Snapshots of another video are forgotten first. A snapshot
   * that cannot be loaded counts as none.
   */
  async load(prepared: PreparedChoreography): Promise<void> {
    this.loads += 1;
    const load = this.loads;
    if (this.current.videoSourceId !== prepared.videoSourceId) {
      this.show({ videoSourceId: prepared.videoSourceId, snapshots: new Map() });
    }
    if (prepared.candidates.length < 2) {
      return;
    }
    const offeredFirst = [
      ...prepared.candidates.filter((candidate) => !candidate.hidden),
      ...prepared.candidates.filter((candidate) => candidate.hidden),
    ];
    for (const { trackId } of offeredFirst) {
      if (load !== this.loads) {
        return;
      }
      if (this.current.snapshots.has(trackId)) {
        continue;
      }
      let shown: ShownSnapshot | null = null;
      try {
        const snapshot = await this.engine.loadCandidateSnapshot({
          videoSourceId: prepared.videoSourceId,
          trackId,
        });
        if (snapshot.dataUrl !== null) {
          shown = { dataUrl: snapshot.dataUrl, highlight: snapshot.highlight };
        }
      } catch (reason) {
        this.log("candidate snapshot not loaded", reason);
      }
      if (load !== this.loads) {
        return;
      }
      const snapshots = new Map(this.current.snapshots);
      snapshots.set(trackId, shown);
      this.show({ ...this.current, snapshots });
    }
  }

  /**
   * Forgets the snapshots of `trackIds`, whose candidates changed (joined or separated), and loads
   * every missing snapshot of `prepared` again: the others stay.
   */
  async reload(prepared: PreparedChoreography, trackIds: readonly number[]): Promise<void> {
    this.loads += 1;
    if (this.current.videoSourceId === prepared.videoSourceId) {
      const snapshots = new Map(this.current.snapshots);
      for (const trackId of trackIds) {
        snapshots.delete(trackId);
      }
      this.show({ ...this.current, snapshots });
    }
    await this.load(prepared);
  }

  /** Stops loading, when the ready screen is left: what was loaded stays for the same video. */
  stop(): void {
    this.loads += 1;
  }

  /** Stops loading and forgets every snapshot, when the prepared video goes. */
  forget(): void {
    this.loads += 1;
    if (this.current !== NO_SNAPSHOTS) {
      this.show(NO_SNAPSHOTS);
    }
  }
}
