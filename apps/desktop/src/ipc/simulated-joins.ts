/**
 * What the engine does to the candidates when the teacher joins or separates them, simulated for
 * the fake engine of the tests and the demo engine, which have no poses to join: a joined
 * candidate takes the smallest track id of its parts, their screen times added up and the place
 * of its best ranked part, the first candidate is proposed, and separating gives the parts back
 * as they were, in their places. The real rule (overlapping parts, ranking again by screen time,
 * size and activity) lives in the engine.
 */

import type { Candidate } from "./contract";

/** The candidates and the reference dancer after a join or a separation. */
export interface SimulatedCandidates {
  readonly candidates: Candidate[];
  readonly referenceDancer: number;
}

/** Simulated joins, remembering the parts of each joined candidate to give them back. */
export class SimulatedJoins {
  /** The candidates each joined candidate was made of, by its track id. */
  private readonly parts = new Map<number, Candidate[]>();
  /** The place of each candidate the teacher saw first, by track id. */
  private readonly places = new Map<number, number>();

  /** Remembers the place of the candidates not seen yet. */
  private remember(candidates: readonly Candidate[]): void {
    for (const candidate of candidates) {
      if (!this.places.has(candidate.trackId)) {
        this.places.set(candidate.trackId, this.places.size);
      }
    }
  }

  /** The place of `candidate`: that of its best ranked part when joined. */
  private place(candidate: Candidate): number {
    const ids = this.parts.get(candidate.trackId)?.map((part) => part.trackId) ?? [candidate.trackId];
    return Math.min(...ids.map((id) => this.places.get(id) ?? Number.MAX_SAFE_INTEGER));
  }

  /** `candidates` in their places, the first proposed. */
  private ranked(candidates: readonly Candidate[]): Candidate[] {
    return [...candidates]
      .sort((a, b) => this.place(a) - this.place(b))
      .map((candidate, index) => ({ ...candidate, proposed: index === 0 }));
  }

  /**
   * `candidates` with those of `trackIds` joined, or `undefined` when fewer than two different
   * candidates are named or one is no candidate.
   */
  join(
    candidates: readonly Candidate[],
    trackIds: readonly number[],
    referenceDancer: number,
  ): SimulatedCandidates | undefined {
    this.remember(candidates);
    const ids = [...new Set(trackIds)];
    const joined = candidates.filter((candidate) => ids.includes(candidate.trackId));
    if (ids.length < 2 || joined.length !== ids.length) {
      return undefined;
    }
    const originals = joined.flatMap((candidate) => this.parts.get(candidate.trackId) ?? [candidate]);
    const trackId = Math.min(...originals.map((candidate) => candidate.trackId));
    for (const candidate of joined) {
      this.parts.delete(candidate.trackId);
    }
    this.parts.set(trackId, originals);
    const first = joined[0] as Candidate;
    const merged: Candidate = {
      ...first,
      trackId,
      screenTimeSecs: joined.reduce((sum, candidate) => sum + candidate.screenTimeSecs, 0),
      hidden: joined.every((candidate) => candidate.hidden),
      poses: joined.flatMap((candidate) => candidate.poses),
      parts: originals.map((candidate) => candidate.trackId).sort((a, b) => a - b),
      automaticJoin: false,
    };
    return {
      candidates: this.ranked([...candidates.filter((candidate) => !ids.includes(candidate.trackId)), merged]),
      referenceDancer: ids.includes(referenceDancer) ? trackId : referenceDancer,
    };
  }

  /** `candidates` with the joined candidate `trackId` separated, or `undefined` when it joins nothing. */
  separate(
    candidates: readonly Candidate[],
    trackId: number,
    referenceDancer: number,
  ): SimulatedCandidates | undefined {
    const originals = this.parts.get(trackId);
    if (originals === undefined || !candidates.some((candidate) => candidate.trackId === trackId)) {
      return undefined;
    }
    this.parts.delete(trackId);
    return {
      candidates: this.ranked([
        ...candidates.filter((candidate) => candidate.trackId !== trackId),
        ...originals,
      ]),
      referenceDancer,
    };
  }

  /** Forgets every join, for another video. */
  clear(): void {
    this.parts.clear();
    this.places.clear();
  }
}
