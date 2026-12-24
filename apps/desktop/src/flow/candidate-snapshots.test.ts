import { beforeEach, describe, expect, it } from "vitest";

import type { PreparedChoreography } from "../ipc/contract";
import {
  FakeEngine,
  sampleCandidateSnapshot,
  samplePreparedChoreography,
} from "../ipc/fake-engine";
import { CandidateSnapshots, NO_SNAPSHOTS, type SnapshotsState } from "./candidate-snapshots";

let engine: FakeEngine;
let logged: string[];
let snapshots: CandidateSnapshots;
let heard: SnapshotsState[];

beforeEach(() => {
  engine = new FakeEngine();
  logged = [];
  snapshots = new CandidateSnapshots(engine, (message) => logged.push(message));
  heard = [];
  snapshots.subscribe((state) => heard.push(state));
});

async function settle(): Promise<void> {
  for (let i = 0; i < 5; i += 1) {
    await Promise.resolve();
  }
}

/** The track ids asked for, in order. */
function asked(): number[] {
  return engine.calls.flatMap((call) =>
    call.command === "load_candidate_snapshot" ? [call.request.trackId] : [],
  );
}

/** The sample prepared choreography (candidates 3 then 0), with another video source id. */
function otherVideo(): PreparedChoreography {
  return { ...samplePreparedChoreography(), videoSourceId: "url:https://example.org/other.mp4" };
}

describe("CandidateSnapshots", () => {
  it("loads the snapshot of every candidate, best ranked first, for the prepared video", async () => {
    expect(samplePreparedChoreography().candidates.map((c) => [c.trackId, c.hidden])).toEqual([
      [3, false],
      [0, false],
      [5, true],
    ]);
    const snapshot = sampleCandidateSnapshot();
    engine.snapshots.set(3, snapshot);
    await snapshots.load(samplePreparedChoreography());
    expect(engine.calls).toEqual([
      { command: "load_candidate_snapshot", request: { videoSourceId: "youtube:abcdefghijk", trackId: 3 } },
      { command: "load_candidate_snapshot", request: { videoSourceId: "youtube:abcdefghijk", trackId: 0 } },
      { command: "load_candidate_snapshot", request: { videoSourceId: "youtube:abcdefghijk", trackId: 5 } },
    ]);
    expect(snapshots.state.videoSourceId).toBe("youtube:abcdefghijk");
    expect(snapshots.state.snapshots.get(3)).toEqual({
      dataUrl: snapshot.dataUrl,
      highlight: snapshot.highlight,
    });
    expect(snapshots.state.snapshots.get(0)).toBeNull();
    expect(snapshots.state.snapshots.get(5)).toBeNull();
  });

  it("loads the brief candidates after the offered ones", async () => {
    const prepared = samplePreparedChoreography();
    const [first, second, brief] = prepared.candidates;
    await snapshots.load({ ...prepared, candidates: [brief!, first!, second!] });
    expect(asked()).toEqual([3, 0, 5]);
  });

  it("asks for one snapshot at a time, showing each as it comes", async () => {
    engine.holdSnapshots = true;
    engine.snapshots.set(3, sampleCandidateSnapshot());
    const loading = snapshots.load(samplePreparedChoreography());
    await settle();
    expect(engine.heldSnapshotCount).toBe(1);
    expect(snapshots.state.snapshots.has(3)).toBe(false);
    engine.finishSnapshot();
    await settle();
    expect(snapshots.state.snapshots.get(3)?.dataUrl).toBe(sampleCandidateSnapshot().dataUrl);
    expect(snapshots.state.snapshots.has(0)).toBe(false);
    expect(engine.heldSnapshotCount).toBe(1);
    engine.finishSnapshot();
    await settle();
    expect(snapshots.state.snapshots.get(0)).toBeNull();
    engine.finishSnapshot();
    await loading;
    expect(snapshots.state.snapshots.size).toBe(3);
    expect(heard.at(-1)).toBe(snapshots.state);
  });

  it("counts a snapshot that cannot be loaded as none, and goes on", async () => {
    engine.snapshots.set(0, sampleCandidateSnapshot());
    engine.failNext("load_candidate_snapshot", "internal");
    await snapshots.load(samplePreparedChoreography());
    expect(snapshots.state.snapshots.get(3)).toBeNull();
    expect(snapshots.state.snapshots.get(0)).not.toBeNull();
    expect(logged).toEqual(["candidate snapshot not loaded"]);
  });

  it("loads nothing for a single candidate", async () => {
    const prepared = samplePreparedChoreography();
    await snapshots.load({ ...prepared, candidates: prepared.candidates.slice(0, 1) });
    expect(asked()).toEqual([]);
    expect(snapshots.state.snapshots.size).toBe(0);
  });

  it("loads again only what is missing, for the same video", async () => {
    engine.holdSnapshots = true;
    const loading = snapshots.load(samplePreparedChoreography());
    await settle();
    engine.finishSnapshot();
    await settle();
    snapshots.stop();
    engine.finishSnapshot();
    await loading;
    expect(snapshots.state.snapshots.has(0)).toBe(false);
    engine.holdSnapshots = false;
    await snapshots.load(samplePreparedChoreography());
    expect(asked()).toEqual([3, 0, 0, 5]);
    expect(snapshots.state.snapshots.size).toBe(3);
  });

  it("loads again the snapshots of the candidates that changed, and keeps the others", async () => {
    const snapshot = sampleCandidateSnapshot();
    engine.snapshots.set(3, snapshot);
    await snapshots.load(samplePreparedChoreography());
    const joined: PreparedChoreography = {
      ...samplePreparedChoreography(),
      candidates: samplePreparedChoreography()
        .candidates.filter((candidate) => candidate.trackId !== 5)
        .map((candidate) => (candidate.trackId === 0 ? { ...candidate, parts: [0, 5] } : candidate)),
    };
    engine.snapshots.set(0, snapshot);
    await snapshots.reload(joined, [0, 5]);
    expect(asked()).toEqual([3, 0, 5, 0]);
    expect(snapshots.state.snapshots.get(0)?.dataUrl).toBe(snapshot.dataUrl);
    expect(snapshots.state.snapshots.get(3)?.dataUrl).toBe(snapshot.dataUrl);
    expect(snapshots.state.snapshots.has(5)).toBe(false);
  });

  it("stops the loading under way when candidates change, and ignores its late answer", async () => {
    engine.holdSnapshots = true;
    const loading = snapshots.load(samplePreparedChoreography());
    await settle();
    const reloading = snapshots.reload(samplePreparedChoreography(), [3]);
    await settle();
    engine.finishSnapshot();
    await loading;
    engine.holdSnapshots = false;
    engine.finishSnapshot();
    await reloading;
    expect(asked()).toEqual([3, 3, 0, 5]);
    expect(snapshots.state.snapshots.size).toBe(3);
  });

  it("reloads the snapshots of another video from nothing", async () => {
    await snapshots.load(samplePreparedChoreography());
    await snapshots.reload(otherVideo(), [3]);
    expect(snapshots.state.videoSourceId).toBe("url:https://example.org/other.mp4");
    expect(asked()).toEqual([3, 0, 5, 3, 0, 5]);
  });

  it("asks for nothing more once stopped, and ignores a late answer", async () => {
    engine.holdSnapshots = true;
    const loading = snapshots.load(samplePreparedChoreography());
    await settle();
    snapshots.stop();
    engine.finishSnapshot();
    await loading;
    expect(asked()).toEqual([3]);
    expect(snapshots.state.snapshots.size).toBe(0);
  });

  it("forgets the snapshots of another video", async () => {
    engine.snapshots.set(3, sampleCandidateSnapshot());
    await snapshots.load(samplePreparedChoreography());
    await snapshots.load(otherVideo());
    expect(snapshots.state.videoSourceId).toBe("url:https://example.org/other.mp4");
    expect(asked()).toEqual([3, 0, 5, 3, 0, 5]);
  });

  it("forgets everything when the video goes, even while loading", async () => {
    engine.holdSnapshots = true;
    const loading = snapshots.load(samplePreparedChoreography());
    await settle();
    snapshots.forget();
    expect(snapshots.state).toBe(NO_SNAPSHOTS);
    engine.finishSnapshot();
    await loading;
    expect(snapshots.state).toBe(NO_SNAPSHOTS);
    expect(asked()).toEqual([3]);
    const heardBefore = heard.length;
    snapshots.forget();
    expect(heard).toHaveLength(heardBefore);
  });
});
