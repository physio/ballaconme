import { describe, expect, it } from "vitest";

import { roundEventSamples } from "./contract.fixtures";
import type { PreparationProgress, RoundEvent } from "./contract";
import { EngineError } from "./engine";
import {
  FakeEngine,
  communityDances,
  sampleCandidateSnapshot,
  sampleColleaguesServer,
  sampleCommunityDances,
  sampleThumbnailDataUrl,
  samplePreparedChoreography,
  sampleReanalysedChoreography,
  sampleRoundStarted,
} from "./fake-engine";

describe("FakeEngine preparation", () => {
  it("streams progress, then resolves with the sample choreography", async () => {
    const engine = new FakeEngine();
    const progress: PreparationProgress[] = [];
    const prepared = engine.prepareChoreography({ url: "https://youtu.be/abc" }, (update) =>
      progress.push(update),
    );
    expect(engine.isPreparing).toBe(true);
    engine.emitPreparationProgress({ type: "preparingPoseModels" });
    engine.finishPreparation();
    await expect(prepared).resolves.toEqual(samplePreparedChoreography());
    expect(progress).toEqual([{ type: "preparingPoseModels" }]);
    expect(engine.isPreparing).toBe(false);
    expect(engine.calls).toEqual([
      { command: "prepare_choreography", request: { url: "https://youtu.be/abc" } },
    ]);
  });

  it("fails the preparation with the chosen code", async () => {
    const engine = new FakeEngine();
    const prepared = engine.prepareChoreography({ url: "x" }, () => undefined);
    engine.failPreparation("noDancerFound");
    await expect(prepared).rejects.toMatchObject({ code: "noDancerFound" });
  });

  it("rejects a cancelled preparation with cancelled", async () => {
    const engine = new FakeEngine();
    const prepared = engine.prepareChoreography({ url: "x" }, () => undefined);
    await engine.cancelPreparation();
    await expect(prepared).rejects.toMatchObject({ code: "cancelled" });
  });

  it("cancels nothing when nothing is being prepared", async () => {
    const engine = new FakeEngine();
    await expect(engine.cancelPreparation()).resolves.toBeUndefined();
  });

  it("is busy while another preparation runs", async () => {
    const engine = new FakeEngine();
    void engine.prepareChoreography({ url: "x" }, () => undefined);
    await expect(engine.prepareChoreography({ url: "y" }, () => undefined)).rejects.toMatchObject({
      code: "busy",
    });
  });

  it("refuses progress when no preparation is in progress", () => {
    const engine = new FakeEngine();
    expect(() => engine.emitPreparationProgress({ type: "preparingPoseModels" })).toThrow();
    expect(() => engine.finishPreparation()).toThrow();
  });
});

describe("FakeEngine re-analysis", () => {
  it("analyses a library entry again like a preparation", async () => {
    const engine = new FakeEngine();
    const progress: PreparationProgress[] = [];
    const reanalysed = engine.reanalyseChoreography(
      { videoSourceId: "youtube:abcdefghijk" },
      (update) => progress.push(update),
    );
    expect(engine.isPreparing).toBe(true);
    engine.emitPreparationProgress({ type: "preparingPoseModels" });
    engine.finishPreparation(sampleReanalysedChoreography());
    await expect(reanalysed).resolves.toEqual(sampleReanalysedChoreography());
    expect(sampleReanalysedChoreography().carriedOver).not.toBeNull();
    expect(progress).toEqual([{ type: "preparingPoseModels" }]);
    expect(engine.calls).toEqual([
      { command: "reanalyse_choreography", request: { videoSourceId: "youtube:abcdefghijk" } },
    ]);
  });

  it("refuses an entry that is not in the library, a failure asked for, and a busy engine", async () => {
    const engine = new FakeEngine();
    await expect(
      engine.reanalyseChoreography({ videoSourceId: "youtube:zzzzzzzzzzz" }, () => undefined),
    ).rejects.toMatchObject({ code: "noChoreography" });
    engine.failNext("reanalyse_choreography", "downloadRefused");
    await expect(
      engine.reanalyseChoreography({ videoSourceId: "youtube:abcdefghijk" }, () => undefined),
    ).rejects.toMatchObject({ code: "downloadRefused" });
    expect(engine.isPreparing).toBe(false);
    void engine.prepareChoreography({ url: "x" }, () => undefined);
    await expect(
      engine.reanalyseChoreography({ videoSourceId: "youtube:abcdefghijk" }, () => undefined),
    ).rejects.toMatchObject({ code: "busy" });
  });
});

describe("FakeEngine round", () => {
  it("starts a round and delivers its events synchronously", async () => {
    const engine = new FakeEngine();
    const events: RoundEvent[] = [];
    const started = await engine.startRound({}, (event) => events.push(event));
    expect(started).toEqual(sampleRoundStarted());
    expect(engine.isRoundRunning).toBe(true);
    engine.emitRoundEvents([{ type: "countdownTick", secondsLeft: 3 }, { type: "countdownFinished" }]);
    expect(events.map((event) => event.type)).toEqual(["countdownTick", "countdownFinished"]);
  });

  it("ends the round on finished and refuses events after it", async () => {
    const engine = new FakeEngine();
    await engine.startRound({}, () => undefined);
    engine.emitRoundEvent(roundEventSamples.finished[0]!);
    expect(engine.isRoundRunning).toBe(false);
    expect(() => engine.emitRoundEvent({ type: "paused" })).toThrow();
  });

  it("stops the round with the latest scorecard", async () => {
    const engine = new FakeEngine();
    const events: RoundEvent[] = [];
    await engine.startRound({}, (event) => events.push(event));
    const judged = roundEventSamples.moveJudged[1]!;
    engine.emitRoundEvent(judged);
    await engine.stopRound();
    expect(events.at(-1)).toEqual({ type: "stopped", scorecards: [judged.scorecard] });
    expect(engine.isRoundRunning).toBe(false);
  });

  it("starts one player per bib colour and answers with the colours", async () => {
    const engine = new FakeEngine();
    const started = await engine.startRound({ bibs: ["green", "blue"] }, () => undefined);
    expect(started.players).toBe(2);
    expect(started.bibs).toEqual(["green", "blue"]);
    await engine.stopRound();
    const byZone = await engine.startRound({ players: 2 }, () => undefined);
    expect(byZone.bibs).toBeNull();
  });

  it("starts as many players as asked and stops with each of their scorecards", async () => {
    const engine = new FakeEngine();
    const events: RoundEvent[] = [];
    const started = await engine.startRound({ players: 3 }, (event) => events.push(event));
    expect(started.players).toBe(3);
    const second = roundEventSamples.moveJudged.find((event) => event.scorecard.player === 1)!;
    engine.emitRoundEvent(second);
    await engine.stopRound();
    const stopped = events.at(-1);
    expect(stopped?.type === "stopped" && stopped.scorecards.map((card) => card.score)).toEqual([
      0,
      second.scorecard.score,
      0,
    ]);
  });

  it("stops nothing when no round is running", async () => {
    const engine = new FakeEngine();
    await expect(engine.stopRound()).resolves.toBeUndefined();
    expect(engine.calls).toEqual([{ command: "stop_round" }]);
  });

  it("is busy while a round runs", async () => {
    const engine = new FakeEngine();
    await engine.startRound({}, () => undefined);
    await expect(engine.startRound({}, () => undefined)).rejects.toMatchObject({ code: "busy" });
    await expect(engine.prepareChoreography({ url: "x" }, () => undefined)).rejects.toMatchObject({
      code: "busy",
    });
  });

  it("records playback reports in order", async () => {
    const engine = new FakeEngine();
    await engine.reportPlayback({ type: "playing", positionSecs: 0 });
    await engine.reportPlayback({ type: "paused", positionSecs: 2 });
    expect(engine.playbackReports).toEqual([
      { type: "playing", positionSecs: 0 },
      { type: "paused", positionSecs: 2 },
    ]);
  });
});

describe("FakeEngine reference mirroring", () => {
  it("answers with the requested mirroring and records the call", async () => {
    const engine = new FakeEngine();
    await expect(engine.selectReferenceMirroring({ mirroring: "asIs" })).resolves.toMatchObject({
      mirroring: "asIs",
      storeProblems: [],
    });
    expect(engine.calls).toEqual([
      { command: "select_reference_mirroring", request: { mirroring: "asIs" } },
    ]);
  });

  it("holds the answer until the test finishes the selection", async () => {
    const engine = new FakeEngine();
    engine.holdSelections = true;
    let answered = false;
    const selecting = engine.selectReferenceMirroring({ mirroring: "mirrored" }).then((answer) => {
      answered = true;
      return answer;
    });
    await Promise.resolve();
    expect(answered).toBe(false);
    engine.finishSelection();
    await expect(selecting).resolves.toMatchObject({ mirroring: "mirrored" });
  });

  it("fails the next selection with the chosen code", async () => {
    const engine = new FakeEngine();
    engine.failNext("select_reference_mirroring", "busy");
    await expect(engine.selectReferenceMirroring({ mirroring: "asIs" })).rejects.toMatchObject({
      code: "busy",
    });
    await expect(engine.selectReferenceMirroring({ mirroring: "asIs" })).resolves.toBeDefined();
  });
});

describe("FakeEngine candidate joins", () => {
  async function prepared(engine: FakeEngine): Promise<void> {
    const preparing = engine.prepareChoreography({ url: "https://youtu.be/abc" }, () => undefined);
    engine.finishPreparation();
    await preparing;
  }

  it("joins candidates of the prepared choreography and separates them again", async () => {
    const engine = new FakeEngine();
    await prepared(engine);
    const joined = await engine.joinCandidates({ videoSourceId: "youtube:abc", trackIds: [5, 0] });
    expect(joined.candidates.map((c) => [c.trackId, c.parts, c.proposed])).toEqual([
      [3, [], true],
      [0, [0, 5], false],
    ]);
    expect(joined.referenceDancer).toBe(3);
    expect(joined.danceSegments).toEqual(samplePreparedChoreography().danceSegments);
    expect(joined.storeProblems).toEqual([]);
    const separated = await engine.separateCandidate({ videoSourceId: "youtube:abc", trackId: 0 });
    expect(separated.candidates).toEqual(samplePreparedChoreography().candidates);
    expect(engine.calls.slice(1)).toEqual([
      { command: "join_candidates", request: { videoSourceId: "youtube:abc", trackIds: [5, 0] } },
      { command: "separate_candidate", request: { videoSourceId: "youtube:abc", trackId: 0 } },
    ]);
  });

  it("follows the reference dancer chosen before joining", async () => {
    const engine = new FakeEngine();
    await prepared(engine);
    await engine.selectReferenceDancer({ trackId: 5 });
    const joined = await engine.joinCandidates({ videoSourceId: "youtube:abc", trackIds: [5, 3] });
    expect(joined.referenceDancer).toBe(3);
  });

  it("refuses to join without a choreography, or what cannot be joined or separated", async () => {
    const engine = new FakeEngine();
    await expect(engine.joinCandidates({ videoSourceId: "x", trackIds: [3, 0] })).rejects.toMatchObject({
      code: "invalidRequest",
    });
    await prepared(engine);
    await expect(engine.joinCandidates({ videoSourceId: "x", trackIds: [3] })).rejects.toMatchObject({
      code: "invalidRequest",
    });
    await expect(engine.separateCandidate({ videoSourceId: "x", trackId: 3 })).rejects.toMatchObject({
      code: "invalidRequest",
    });
  });

  it("fails the next join or separation with the chosen code, and holds answers when asked", async () => {
    const engine = new FakeEngine();
    await prepared(engine);
    engine.failNext("join_candidates", "busy");
    await expect(engine.joinCandidates({ videoSourceId: "x", trackIds: [3, 0] })).rejects.toMatchObject({
      code: "busy",
    });
    engine.failNext("separate_candidate", "noChoreography");
    await expect(engine.separateCandidate({ videoSourceId: "x", trackId: 0 })).rejects.toMatchObject({
      code: "noChoreography",
    });
    engine.holdSelections = true;
    let answered = false;
    const joining = engine.joinCandidates({ videoSourceId: "x", trackIds: [3, 0] }).then((answer) => {
      answered = true;
      return answer;
    });
    await Promise.resolve();
    expect(answered).toBe(false);
    engine.finishSelection();
    await expect(joining).resolves.toMatchObject({ referenceDancer: 0 });
  });

  it("forgets the joins of the last video when another is prepared", async () => {
    const engine = new FakeEngine();
    await prepared(engine);
    await engine.joinCandidates({ videoSourceId: "x", trackIds: [3, 0] });
    await prepared(engine);
    await expect(engine.separateCandidate({ videoSourceId: "x", trackId: 0 })).rejects.toMatchObject({
      code: "invalidRequest",
    });
  });
});

describe("FakeEngine choreography library", () => {
  it("lists the sample library and removes the entries it deletes", async () => {
    const engine = new FakeEngine();
    const library = await engine.listChoreographies();
    expect(library.entries).toHaveLength(2);
    const id = library.entries[0]!.videoSourceId;
    await engine.deleteChoreography({ videoSourceId: id });
    expect((await engine.listChoreographies()).entries.map((entry) => entry.videoSourceId)).not.toContain(id);
    expect(engine.calls).toEqual([
      { command: "list_choreographies" },
      { command: "delete_choreography", request: { videoSourceId: id } },
      { command: "list_choreographies" },
    ]);
  });

  it("keeps the entry when deleting fails", async () => {
    const engine = new FakeEngine();
    const id = engine.library.entries[0]!.videoSourceId;
    engine.failNext("delete_choreography", "storeUnavailable");
    await expect(engine.deleteChoreography({ videoSourceId: id })).rejects.toMatchObject({
      code: "storeUnavailable",
    });
    expect(engine.library.entries).toHaveLength(2);
  });

  it("lowers the playback cache's size by the cached video of an entry it deletes", async () => {
    const engine = new FakeEngine();
    const before = engine.library.playbackCacheBytes;
    const cached = engine.library.entries.find((entry) => entry.cachedBytes !== null)!;
    await engine.deleteChoreography({ videoSourceId: cached.videoSourceId });
    expect(engine.library.playbackCacheBytes).toBe(before - cached.cachedBytes!);
  });

  it("empties the playback cache, answering the space freed, and keeps the entries", async () => {
    const engine = new FakeEngine();
    const before = engine.library.playbackCacheBytes;
    expect(before).toBeGreaterThan(0);
    await expect(engine.emptyPlaybackCache()).resolves.toEqual({ freedBytes: before });
    expect(engine.library.playbackCacheBytes).toBe(0);
    expect(engine.library.entries.map((entry) => entry.cachedBytes)).toEqual([null, null]);
    await expect(engine.emptyPlaybackCache()).resolves.toEqual({ freedBytes: 0 });
    expect(engine.calls).toEqual([{ command: "empty_playback_cache" }, { command: "empty_playback_cache" }]);
  });

  it("keeps the playback cache when emptying it fails", async () => {
    const engine = new FakeEngine();
    const before = engine.library.playbackCacheBytes;
    engine.failNext("empty_playback_cache", "busy");
    await expect(engine.emptyPlaybackCache()).rejects.toMatchObject({ code: "busy" });
    expect(engine.library.playbackCacheBytes).toBe(before);
  });

  it("answers the sample thumbnail of the first entry and none for the others", async () => {
    const engine = new FakeEngine();
    const [first, second] = engine.library.entries;
    const shown = await engine.loadVideoThumbnail({ videoSourceId: first!.videoSourceId });
    expect(shown.dataUrl).toMatch(/^data:image\/jpeg;base64,/);
    await expect(engine.loadVideoThumbnail({ videoSourceId: second!.videoSourceId })).resolves.toEqual({
      dataUrl: null,
    });
    expect(engine.calls).toEqual([
      { command: "load_video_thumbnail", request: { videoSourceId: first!.videoSourceId } },
      { command: "load_video_thumbnail", request: { videoSourceId: second!.videoSourceId } },
    ]);
  });

  it("deletes the thumbnail with its entry, and fails a load when told to", async () => {
    const engine = new FakeEngine();
    const id = engine.library.entries[0]!.videoSourceId;
    engine.failNext("load_video_thumbnail", "internal");
    await expect(engine.loadVideoThumbnail({ videoSourceId: id })).rejects.toMatchObject({
      code: "internal",
    });
    await engine.deleteChoreography({ videoSourceId: id });
    await expect(engine.loadVideoThumbnail({ videoSourceId: id })).resolves.toEqual({ dataUrl: null });
  });

  it("answers the candidate snapshots it was given, and none for the other candidates", async () => {
    const engine = new FakeEngine();
    engine.snapshots.set(3, sampleCandidateSnapshot());
    const videoSourceId = "youtube:abcdefghijk";
    await expect(engine.loadCandidateSnapshot({ videoSourceId, trackId: 3 })).resolves.toEqual(
      sampleCandidateSnapshot(),
    );
    await expect(engine.loadCandidateSnapshot({ videoSourceId, trackId: 0 })).resolves.toEqual({
      dataUrl: null,
      highlight: null,
    });
    expect(engine.calls).toEqual([
      { command: "load_candidate_snapshot", request: { videoSourceId, trackId: 3 } },
      { command: "load_candidate_snapshot", request: { videoSourceId, trackId: 0 } },
    ]);
  });

  it("holds candidate snapshots back until told, oldest first, and fails one when told to", async () => {
    const engine = new FakeEngine();
    engine.snapshots.set(3, sampleCandidateSnapshot());
    engine.holdSnapshots = true;
    const videoSourceId = "youtube:abcdefghijk";
    const answers: (string | null)[] = [];
    void engine.loadCandidateSnapshot({ videoSourceId, trackId: 3 }).then((s) => answers.push(s.dataUrl));
    void engine.loadCandidateSnapshot({ videoSourceId, trackId: 0 }).then((s) => answers.push(s.dataUrl));
    await Promise.resolve();
    expect(engine.heldSnapshotCount).toBe(2);
    expect(answers).toEqual([]);
    engine.finishSnapshot();
    await Promise.resolve();
    await Promise.resolve();
    expect(answers).toEqual([sampleCandidateSnapshot().dataUrl]);
    engine.finishSnapshot();
    engine.finishSnapshot();
    await Promise.resolve();
    await Promise.resolve();
    expect(answers).toEqual([sampleCandidateSnapshot().dataUrl, null]);
    engine.failNext("load_candidate_snapshot", "internal");
    await expect(engine.loadCandidateSnapshot({ videoSourceId, trackId: 3 })).rejects.toMatchObject({
      code: "internal",
    });
  });

  it("answers with an empty library when told to", async () => {
    const engine = new FakeEngine();
    engine.library = { entries: [], storeProblems: [], playbackCacheBytes: 0 };
    await expect(engine.listChoreographies()).resolves.toEqual({ entries: [], storeProblems: [], playbackCacheBytes: 0 });
  });
});

describe("FakeEngine colleagues' server", () => {
  const invitation = "https://host.example/#BCM0-00000-00000-00000-00000-00000-0";

  it("starts without a server, connects with sharing on, and records the calls", async () => {
    const engine = new FakeEngine();
    expect(await engine.getColleaguesServer()).toEqual({ type: "notConnected" });
    expect(await engine.connectColleaguesServer({ invitation })).toEqual({
      ...sampleColleaguesServer(),
      sharing: true,
    });
    expect(engine.calls).toEqual([
      { command: "get_colleagues_server" },
      { command: "connect_colleagues_server", request: { invitation } },
    ]);
  });

  it("keeps the sharing switch across a new connection, and forgets the server when disconnected", async () => {
    const engine = new FakeEngine();
    engine.colleaguesServer = sampleColleaguesServer();
    expect(await engine.setAnalysisSharing({ sharing: false })).toMatchObject({ sharing: false });
    expect(await engine.connectColleaguesServer({ invitation })).toMatchObject({ sharing: false });
    await engine.disconnectColleaguesServer();
    expect(engine.colleaguesServer).toEqual({ type: "notConnected" });
  });

  it("refuses the sharing switch without a server, and fails a connection when told to", async () => {
    const engine = new FakeEngine();
    await expect(engine.setAnalysisSharing({ sharing: true })).rejects.toMatchObject({ code: "invalidRequest" });
    engine.failNext("connect_colleagues_server", "accessKeyRefused");
    await expect(engine.connectColleaguesServer({ invitation })).rejects.toMatchObject({ code: "accessKeyRefused" });
    expect(engine.colleaguesServer).toEqual({ type: "notConnected" });
  });

  it("holds a connection until the test finishes it, and finishes none it does not hold", async () => {
    const engine = new FakeEngine();
    engine.holdConnections = true;
    let answered = false;
    const connecting = engine.connectColleaguesServer({ invitation }).then(() => {
      answered = true;
    });
    await Promise.resolve();
    expect(answered).toBe(false);
    engine.finishConnection();
    await connecting;
    expect(answered).toBe(true);
    expect(() => engine.finishConnection()).toThrow("no connection is held");
  });

  it("answers with copies of the server", async () => {
    const engine = new FakeEngine();
    engine.colleaguesServer = sampleColleaguesServer();
    const server = await engine.getColleaguesServer();
    if (server.type === "connected") {
      server.label = "changed";
    }
    expect(engine.colleaguesServer).toEqual(sampleColleaguesServer());
  });
});

describe("FakeEngine failures", () => {
  it("fails only the next call of the chosen command", async () => {
    const engine = new FakeEngine();
    engine.failNext("list_cameras", "cameraFailed");
    const failed = engine.listCameras();
    await expect(failed).rejects.toBeInstanceOf(EngineError);
    await expect(failed).rejects.toMatchObject({ code: "cameraFailed" });
    await expect(engine.listCameras()).resolves.toEqual(engine.cameras);
  });

  it("fails a round start without starting the round", async () => {
    const engine = new FakeEngine();
    engine.failNext("start_round", "noDanceSegment");
    await expect(engine.startRound({}, () => undefined)).rejects.toMatchObject({
      code: "noDanceSegment",
    });
    expect(engine.isRoundRunning).toBe(false);
  });

  it("answers with copies, so that tests cannot change its samples", async () => {
    const engine = new FakeEngine();
    const cameras = await engine.listCameras();
    cameras.pop();
    expect(await engine.listCameras()).toHaveLength(engine.cameras.length);
  });
});

describe("FakeEngine community library", () => {
  it("has no community library without a server, and records the calls", async () => {
    const engine = new FakeEngine();
    engine.community = communityDances(3);
    expect(await engine.listCommunityDances({})).toEqual({ type: "notConnected" });
    expect(engine.calls).toEqual([{ command: "list_community_dances", request: {} }]);
  });

  it("pages and searches its dances, 8 a page, the ones asked for marked as the teacher's", async () => {
    const engine = new FakeEngine();
    engine.colleaguesServer = sampleColleaguesServer();
    engine.community = communityDances(10, [2]);
    const first = await engine.listCommunityDances({});
    expect(first).toMatchObject({ type: "page", page: 1, perPage: 8, total: 10, pageCount: 2 });
    expect(first.type === "page" ? first.entries.filter((d) => d.inLibrary).map((d) => d.title) : []).toEqual([
      "Ballo 2",
    ]);
    expect(await engine.listCommunityDances({ page: 2 })).toMatchObject({ entries: [{ title: "Ballo 9" }, { title: "Ballo 10" }] });
    expect(await engine.listCommunityDances({ search: "BALLÒ 1" })).toMatchObject({ total: 2 });
    expect(await engine.listCommunityDances({ search: "1" })).toMatchObject({ total: 10 });
    expect(await engine.listCommunityDances({ page: 5 })).toMatchObject({ total: 10, entries: [] });
  });

  it("answers the state it is told, holds pages when told, and fails when told", async () => {
    const engine = new FakeEngine();
    engine.colleaguesServer = sampleColleaguesServer();
    engine.communityState = "keyRefused";
    expect(await engine.listCommunityDances({})).toEqual({ type: "keyRefused" });
    engine.communityState = "page";
    engine.holdCommunity = true;
    const held = engine.listCommunityDances({});
    engine.finishCommunity();
    expect(await held).toMatchObject({ type: "page", total: 0 });
    expect(() => engine.finishCommunity()).toThrow();
    engine.holdCommunity = false;
    engine.failNext("list_community_dances", "network");
    await expect(engine.listCommunityDances({})).rejects.toMatchObject({ code: "network" });
  });

  it("gives the published pictures it is told, none for the rest", async () => {
    const engine = new FakeEngine();
    engine.communityThumbnails.set("youtube:community01", sampleThumbnailDataUrl());
    expect(await engine.loadCommunityThumbnail({ videoSourceId: "youtube:community01" })).toEqual({
      dataUrl: sampleThumbnailDataUrl(),
    });
    expect(await engine.loadCommunityThumbnail({ videoSourceId: "youtube:community02" })).toEqual({ dataUrl: null });
  });

  it("samples a page of the contract with a dance of the teacher's and one not", () => {
    const page = sampleCommunityDances();
    expect(page.entries.map((dance) => dance.inLibrary)).toEqual([true, false]);
  });
});
