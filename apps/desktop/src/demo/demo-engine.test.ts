import { describe, expect, it } from "vitest";

import type { PreparationProgress, RoundEvent } from "../ipc/contract";
import { commandSamples } from "../ipc/contract.fixtures";
import { EngineError } from "../ipc/engine";
import {
  DEMO_APP_VERSION,
  DEMO_MOVES,
  DemoEngine,
  demoBestMoments,
  demoJudgement,
  demoSeen,
  nextScorecard,
  unseenScorecard,
  wavingPeople,
  type DemoTimers,
} from "./demo-engine";
import { DemoColleagues } from "./demo-colleagues";

/** Timers that run only when the test says so. */
class ManualTimers implements DemoTimers {
  private readonly callbacks = new Map<number, () => void>();
  private next = 1;

  setInterval(callback: () => void): unknown {
    const handle = this.next++;
    this.callbacks.set(handle, callback);
    return handle;
  }

  clearInterval(handle: unknown): void {
    this.callbacks.delete(handle as number);
  }

  get running(): number {
    return this.callbacks.size;
  }

  /** Runs every interval `times` times. */
  run(times: number): void {
    for (let i = 0; i < times; i += 1) {
      for (const callback of [...this.callbacks.values()]) {
        callback();
      }
    }
  }
}

describe("demoJudgement", () => {
  it("covers every level across the random range", () => {
    expect([0, 0.4, 0.7, 0.9].map(demoJudgement)).toEqual(["perfect", "good", "ok", "miss"]);
  });
});

describe("nextScorecard", () => {
  const start = { player: 0, score: 0, streak: 0, bestStreak: 0, judgedMoves: 0, unseenMoves: 0 };

  it("adds points and grows the streak on good moves", () => {
    const card = nextScorecard(nextScorecard(start, "perfect"), "good");
    expect(card).toEqual({ ...start, score: 170, streak: 2, bestStreak: 2, judgedMoves: 2 });
  });

  it("breaks the streak on an ok or a miss, keeping the best", () => {
    const card = nextScorecard(nextScorecard(start, "perfect"), "ok");
    expect(card).toEqual({ ...start, score: 140, streak: 0, bestStreak: 1, judgedMoves: 2 });
    expect(nextScorecard(card, "miss").score).toBe(140);
  });

  it("counts an unseen move without points and keeps the streak", () => {
    const card = unseenScorecard(nextScorecard(start, "good"));
    expect(card).toEqual({ ...start, score: 70, streak: 1, bestStreak: 1, judgedMoves: 1, unseenMoves: 1 });
  });
});

describe("demoSeen", () => {
  it("always sees player 1, sees player 2 except while away, and never players 3 and 4", () => {
    const moves = Array.from({ length: DEMO_MOVES }, (_, move) => move);
    expect(moves.every((move) => demoSeen(0, move))).toBe(true);
    expect(moves.filter((move) => !demoSeen(1, move))).toEqual([13, 14, 15, 16]);
    expect(demoSeen(1, -1)).toBe(true);
    expect([2, 3].some((player) => moves.some((move) => demoSeen(player, move)))).toBe(false);
  });
});

describe("wavingPeople", () => {
  it("moves the arms and keeps 17 keypoints per person", () => {
    const still = wavingPeople(0);
    const moved = wavingPeople(0.3);
    expect(still.every((person) => person.keypoints.length === 17)).toBe(true);
    expect(moved[0]!.keypoints[9]!.y).not.toBe(still[0]!.keypoints[9]!.y);
    expect(moved[0]!.keypoints[0]).toEqual(still[0]!.keypoints[0]);
  });

  it("shows two players and a bystander for a round of several players", () => {
    const players = wavingPeople(0, 3).map((person) => person.player);
    expect(players.filter((player) => player !== null).sort()).toEqual([0, 1]);
    expect(players).toContain(null);
    expect(wavingPeople(0, 1).map((person) => person.player)).toEqual([0, null]);
  });

  it("leaves out player 2 while they are away", () => {
    const players = wavingPeople(0, 2, 14).map((person) => person.player);
    expect(players).not.toContain(1);
    expect(players).toContain(0);
  });
});

describe("demoBestMoments", () => {
  const card = (player: number, judgedMoves: number) => ({
    player,
    score: 0,
    streak: 0,
    bestStreak: 0,
    judgedMoves,
    unseenMoves: 0,
  });

  it("gives every judged player a best move of waving poses, theirs a little late", () => {
    const [first, second] = demoBestMoments([card(0, 3), card(1, 2)]);
    expect(first?.player).toBe(0);
    expect(second?.player).toBe(1);
    for (const moment of [first!, second!]) {
      expect(moment.referencePoses.length).toBeGreaterThan(0);
      expect(moment.playerPoses.length).toBeGreaterThan(moment.referencePoses.length);
      for (const pose of [...moment.referencePoses, ...moment.playerPoses]) {
        expect(pose.keypoints).toHaveLength(17);
      }
    }
  });

  it("gives no best move to a player never judged", () => {
    expect(demoBestMoments([card(0, 0), card(1, 0)])).toEqual([]);
    expect(demoBestMoments([])).toEqual([]);
  });
});

describe("DemoEngine", () => {
  it("prepares a video through every stage", async () => {
    const timers = new ManualTimers();
    const engine = new DemoEngine(() => 0, timers);
    const progress: PreparationProgress["type"][] = [];
    const prepared = engine.prepareChoreography({ url: "x" }, (p) => progress.push(p.type));
    timers.run(80);
    const result = await prepared;
    expect([...new Set(progress)]).toEqual(["downloading", "videoFetched", "preparingPoseModels", "extracting"]);
    expect(progress.filter((type) => type === "videoFetched")).toHaveLength(1);
    expect(result.videoPath).toBe("");
    expect(result.fromStore).toBe(false);
    expect(timers.running).toBe(0);
  });

  it("studies the video for long enough that the loading screen tells the time left", () => {
    const timers = new ManualTimers();
    const engine = new DemoEngine(() => 0, timers);
    const studied: number[] = [];
    void engine.prepareChoreography({ url: "x" }, (p) => {
      if (p.type === "extracting") {
        studied.push(p.reachedSecs / p.durationSecs);
      }
    });
    timers.run(80);
    // 200 ms a step: over 3 s of study, ending at the end of the video.
    expect(studied.length * 200).toBeGreaterThan(3_000);
    expect(studied.at(-1)).toBe(1);
    expect(studied).toEqual([...studied].sort((a, b) => a - b));
  });

  it("loads a video of its library from the store: the download and the video fetched, with its title", async () => {
    const timers = new ManualTimers();
    const engine = new DemoEngine(() => 0, timers);
    const entry = commandSamples.list_choreographies.results[0]!.entries[1]!;
    expect(entry.cachedBytes).toBeNull();
    const progress: PreparationProgress[] = [];
    const prepared = engine.prepareChoreography({ url: ` ${entry.videoUrl} ` }, (p) => progress.push(p));
    timers.run(15);
    const result = await prepared;
    expect([...new Set(progress.map((p) => p.type))]).toEqual(["downloading", "videoFetched"]);
    expect(progress.find((p) => p.type === "videoFetched")).toEqual({
      type: "videoFetched",
      title: entry.title,
      thumbnail: null,
    });
    expect(result.fromStore).toBe(true);
    expect(timers.running).toBe(0);
  });

  it("loads a cached video of its library without any download: the video fetched at once", async () => {
    const timers = new ManualTimers();
    const engine = new DemoEngine(() => 0, timers);
    const entry = commandSamples.list_choreographies.results[0]!.entries[0]!;
    expect(entry.cachedBytes).not.toBeNull();
    const progress: PreparationProgress[] = [];
    const prepared = engine.prepareChoreography({ url: entry.videoUrl }, (p) => progress.push(p));
    timers.run(1);
    expect(progress).toEqual([{ type: "videoFetched", title: entry.title, thumbnail: null }]);
    timers.run(5);
    expect((await prepared).fromStore).toBe(true);
    expect(progress).toHaveLength(1);
    expect(timers.running).toBe(0);
  });

  it("analyses a library entry again through every stage, every choice carried over", async () => {
    const timers = new ManualTimers();
    const engine = new DemoEngine(() => 0, timers);
    // The second sample entry's video is not in the playback cache: it is downloaded again.
    const entry = commandSamples.list_choreographies.results[0]!.entries[1]!;
    expect(entry.cachedBytes).toBeNull();
    const progress: PreparationProgress["type"][] = [];
    const reanalysed = engine.reanalyseChoreography(
      { videoSourceId: entry.videoSourceId },
      (p) => progress.push(p.type),
    );
    timers.run(80);
    const result = await reanalysed;
    expect([...new Set(progress)]).toEqual(["downloading", "videoFetched", "preparingPoseModels", "extracting"]);
    expect(result.fromStore).toBe(false);
    expect(result.carriedOver).toEqual({ referenceDancer: true, joinsKept: 0, joinsDropped: 0, playerDancersDropped: 0 });
    expect(timers.running).toBe(0);
  });

  it("analyses a cached library entry again without downloading it", async () => {
    const timers = new ManualTimers();
    const engine = new DemoEngine(() => 0, timers);
    const entry = commandSamples.list_choreographies.results[0]!.entries[0]!;
    expect(entry.cachedBytes).not.toBeNull();
    const progress: PreparationProgress["type"][] = [];
    const reanalysed = engine.reanalyseChoreography({ videoSourceId: entry.videoSourceId }, (p) => progress.push(p.type));
    timers.run(80);
    await reanalysed;
    expect([...new Set(progress)]).toEqual(["videoFetched", "preparingPoseModels", "extracting"]);
  });

  it("analyses again only what is in the library, one preparation at a time", async () => {
    const engine = new DemoEngine(() => 0, new ManualTimers());
    await expect(
      engine.reanalyseChoreography({ videoSourceId: "youtube:zzzzzzzzzzz" }, () => undefined),
    ).rejects.toMatchObject({ code: "noChoreography" });
    void engine.prepareChoreography({ url: "x" }, () => undefined);
    const entry = commandSamples.list_choreographies.results[0]!.entries[0]!;
    await expect(
      engine.reanalyseChoreography({ videoSourceId: entry.videoSourceId }, () => undefined),
    ).rejects.toMatchObject({ code: "busy" });
  });

  it("answers a preparation without carried-over choices", async () => {
    const timers = new ManualTimers();
    const engine = new DemoEngine(() => 0, timers);
    const prepared = engine.prepareChoreography({ url: "x" }, () => undefined);
    timers.run(80);
    expect((await prepared).carriedOver).toBeNull();
  });

  it("joins candidates of the sample and separates them again", async () => {
    const engine = new DemoEngine(() => 0, new ManualTimers());
    const before = commandSamples.prepare_choreography.results[0]!.candidates;
    const [first, second] = before.map((candidate) => candidate.trackId);
    const joined = await engine.joinCandidates({ videoSourceId: "x", trackIds: [first!, second!] });
    const joinedId = Math.min(first!, second!);
    expect(joined.candidates.find((c) => c.trackId === joinedId)!.parts).toEqual(
      [first!, second!].sort((a, b) => a - b),
    );
    expect(joined.candidates).toHaveLength(before.length - 1);
    expect(joined.storeProblems).toEqual([]);
    const separated = await engine.separateCandidate({ videoSourceId: "x", trackId: joinedId });
    expect(separated.candidates).toHaveLength(before.length);
    await expect(engine.separateCandidate({ videoSourceId: "x", trackId: joinedId })).rejects.toBeInstanceOf(
      EngineError,
    );
    await expect(engine.joinCandidates({ videoSourceId: "x", trackIds: [first!] })).rejects.toBeInstanceOf(
      EngineError,
    );
  });

  it("downloads a colleague's analysis in place of the pose models and the study", async () => {
    const timers = new ManualTimers();
    const engine = new DemoEngine(() => 0, timers, undefined, new DemoColleagues("on"));
    const progress: PreparationProgress["type"][] = [];
    const prepared = engine.prepareChoreography({ url: "x" }, (p) => progress.push(p.type));
    timers.run(80);
    const result = await prepared;
    expect([...new Set(progress)]).toEqual([
      "downloading",
      "videoFetched",
      "lookingUpSharedAnalysis",
      "downloadingSharedAnalysis",
    ]);
    expect(result.analysisOrigin).toBe("colleagues");
    expect(result.fromStore).toBe(false);
    expect(timers.running).toBe(0);
  });

  it("studies the video after asking an offline server, and asks it no more", async () => {
    const timers = new ManualTimers();
    const engine = new DemoEngine(() => 0, timers, undefined, new DemoColleagues("offline"));
    const first: PreparationProgress["type"][] = [];
    const prepared = engine.prepareChoreography({ url: "x" }, (p) => first.push(p.type));
    timers.run(120);
    expect((await prepared).analysisOrigin).toBe("extracted");
    expect(first).toContain("lookingUpSharedAnalysis");
    expect(first).toContain("extracting");
    expect(first).not.toContain("downloadingSharedAnalysis");
    const second: PreparationProgress["type"][] = [];
    const again = engine.prepareChoreography({ url: "y" }, (p) => second.push(p.type));
    timers.run(120);
    await again;
    expect(second).not.toContain("lookingUpSharedAnalysis");
    expect((await engine.getColleaguesServer())).toMatchObject({ status: "unreachable" });
  });

  it("never asks the server without one, for a library dance or for a re-analysis", async () => {
    const timers = new ManualTimers();
    const alone = new DemoEngine(() => 0, timers);
    const progress: PreparationProgress["type"][] = [];
    const prepared = alone.prepareChoreography({ url: "x" }, (p) => progress.push(p.type));
    timers.run(120);
    expect((await prepared).analysisOrigin).toBe("extracted");
    expect(progress).not.toContain("lookingUpSharedAnalysis");

    const connected = new DemoEngine(() => 0, timers, undefined, new DemoColleagues("on"));
    const entry = commandSamples.list_choreographies.results[0]!.entries[1]!;
    const fromLibrary: PreparationProgress["type"][] = [];
    const library = connected.prepareChoreography({ url: entry.videoUrl }, (p) => fromLibrary.push(p.type));
    timers.run(30);
    expect((await library).analysisOrigin).toBe("store");
    const again: PreparationProgress["type"][] = [];
    const reanalysed = connected.reanalyseChoreography({ videoSourceId: entry.videoSourceId }, (p) => again.push(p.type));
    timers.run(120);
    expect((await reanalysed).analysisOrigin).toBe("extracted");
    expect([...fromLibrary, ...again]).not.toContain("lookingUpSharedAnalysis");
  });

  it("connects to the pretend server after a moment, and tells why it cannot", async () => {
    const timers = new ManualTimers();
    const engine = new DemoEngine(() => 0, timers);
    expect(await engine.getColleaguesServer()).toEqual({ type: "notConnected" });
    const connecting = engine.connectColleaguesServer({
      invitation: "https://ballaconme.example.org/#BCM0-12345-6789A-BCDEF-GHJKM-NPQRS-T",
    });
    timers.run(5);
    expect(await connecting).toMatchObject({ type: "connected", status: "ready", sharing: true });
    expect(await engine.setAnalysisSharing({ sharing: false })).toMatchObject({ sharing: false });
    await engine.disconnectColleaguesServer();
    await expect(engine.setAnalysisSharing({ sharing: true })).rejects.toMatchObject({ code: "invalidRequest" });
    const wrong = engine.connectColleaguesServer({ invitation: "nonsense" });
    timers.run(5);
    await expect(wrong).rejects.toMatchObject({ code: "invalidInvitation" });
    expect(timers.running).toBe(0);
  });

  it("cancels a preparation", async () => {
    const timers = new ManualTimers();
    const engine = new DemoEngine(() => 0, timers);
    const prepared = engine.prepareChoreography({ url: "x" }, () => undefined);
    await engine.cancelPreparation();
    await expect(prepared).rejects.toEqual(new EngineError("cancelled", "the demo preparation was cancelled"));
    expect(timers.running).toBe(0);
  });

  it("plays a round from countdown to results, with a miss run", async () => {
    const timers = new ManualTimers();
    const engine = new DemoEngine(() => 0, timers);
    const events: RoundEvent[] = [];
    await engine.startRound({}, (event) => events.push(event));
    await expect(engine.startRound({}, () => undefined)).rejects.toBeInstanceOf(EngineError);
    timers.run((4 + DEMO_MOVES) * 10 + 10);
    const types = events.filter((event) => event.type !== "livePoses").map((event) => event.type);
    expect(types.slice(0, 3)).toEqual(["countdownTick", "countdownTick", "countdownFinished"]);
    expect(types.filter((type) => type === "moveJudged")).toHaveLength(DEMO_MOVES);
    expect(events.at(-1)?.type).toBe("finished");
    const judgements = events.flatMap((event) => (event.type === "moveJudged" ? [event.judgement] : []));
    expect(judgements.slice(8, 11)).toEqual(["miss", "miss", "miss"]);
    expect(timers.running).toBe(0);
  });

  it("judges every player of a round of several on each move", async () => {
    const timers = new ManualTimers();
    const engine = new DemoEngine(() => 0, timers);
    const events: RoundEvent[] = [];
    const started = await engine.startRound({ players: 3 }, (event) => events.push(event));
    expect(started.players).toBe(3);
    timers.run((4 + DEMO_MOVES) * 10 + 10);
    const outcomes = events.flatMap((event) =>
      event.type === "moveJudged" || event.type === "moveUnseen" ? [event.scorecard.player] : [],
    );
    expect(outcomes).toHaveLength(3 * DEMO_MOVES);
    expect(outcomes.slice(0, 3)).toEqual([0, 1, 2]);
    const unseen = events.flatMap((event) => (event.type === "moveUnseen" ? [event.scorecard.player] : []));
    expect(unseen.filter((player) => player === 2)).toHaveLength(DEMO_MOVES);
    expect(unseen.filter((player) => player === 1)).toHaveLength(4);
    const last = events.at(-1);
    expect(last?.type === "finished" && last.scorecards.map((card) => card.player)).toEqual([0, 1, 2]);
    expect(last?.type === "finished" && last.scorecards[2]?.judgedMoves).toBe(0);
    // Player 3 never showed up: only players 1 and 2 have a best move to replay.
    expect(last?.type === "finished" && last.bestMoments.map((moment) => moment.player)).toEqual([0, 1]);
  });

  it("stops a round with the scorecard so far", async () => {
    const timers = new ManualTimers();
    const engine = new DemoEngine(() => 0, timers);
    const events: RoundEvent[] = [];
    await engine.startRound({}, (event) => events.push(event));
    // Three seconds of countdown, then a move judged at 4 s and at 5 s.
    timers.run(50);
    await engine.stopRound();
    expect(events.at(-1)).toEqual({
      type: "stopped",
      scorecards: [
        { player: 0, score: 200, streak: 2, bestStreak: 2, judgedMoves: 2, unseenMoves: 0 },
      ],
    });
    await engine.stopRound();
    expect(events.filter((event) => event.type === "stopped")).toHaveLength(1);
  });

  it("holds the moves back while the video is paused, and resumes with it", async () => {
    const timers = new ManualTimers();
    const engine = new DemoEngine(() => 0, timers);
    const events: RoundEvent[] = [];
    await engine.startRound({}, (event) => events.push(event));
    // The countdown, then one move judged at 4 s.
    timers.run(45);
    await engine.reportPlayback({ type: "paused", positionSecs: 1.5 });
    const judged = () => events.filter((event) => event.type === "moveJudged").length;
    expect(events.at(-1)).toEqual({ type: "paused" });
    expect(judged()).toBe(1);
    timers.run(50);
    expect(judged()).toBe(1);
    expect(events.at(-1)?.type).toBe("livePoses");
    // Pausing twice says it once.
    await engine.reportPlayback({ type: "paused", positionSecs: 1.5 });
    expect(events.filter((event) => event.type === "paused")).toHaveLength(1);
    await engine.reportPlayback({ type: "playing", positionSecs: 1.5 });
    expect(events.filter((event) => event.type !== "livePoses").at(-1)).toEqual({ type: "resumed" });
    timers.run(10);
    expect(judged()).toBe(2);
  });

  it("ignores playback reports during the countdown and without a round", async () => {
    const timers = new ManualTimers();
    const engine = new DemoEngine(() => 0, timers);
    await engine.reportPlayback({ type: "paused", positionSecs: 0 });
    const events: RoundEvent[] = [];
    await engine.startRound({}, (event) => events.push(event));
    timers.run(15);
    await engine.reportPlayback({ type: "paused", positionSecs: 0 });
    await engine.reportPlayback({ type: "playing", positionSecs: 0 });
    expect(events.some((event) => event.type === "paused" || event.type === "resumed")).toBe(false);
    timers.run(20);
    expect(events.some((event) => event.type === "countdownFinished")).toBe(true);
  });

  it("answers the other commands without doing anything", async () => {
    const engine = new DemoEngine(() => 0, new ManualTimers());
    await expect(engine.listCameras()).resolves.toHaveLength(2);
    await expect(engine.reportPlayback({ type: "playing", positionSecs: 0 })).resolves.toBeUndefined();
    await expect(engine.discardChoreography()).resolves.toBeUndefined();
    await expect(engine.cancelPreparation()).resolves.toBeUndefined();
  });

  it("shows a sample library and forgets the entries the teacher deletes", async () => {
    const engine = new DemoEngine(() => 0, new ManualTimers());
    const library = await engine.listChoreographies();
    expect(library.entries).toHaveLength(2);
    await engine.deleteChoreography({ videoSourceId: library.entries[0]!.videoSourceId });
    const after = await engine.listChoreographies();
    expect(after.entries.map((entry) => entry.videoSourceId)).toEqual([
      library.entries[1]!.videoSourceId,
    ]);
    await engine.deleteChoreography({ videoSourceId: "youtube:notthereatall" });
    expect((await engine.listChoreographies()).entries).toHaveLength(1);
  });

  it("dates the video of a round started and lists it first, as the engine does", async () => {
    const engine = new DemoEngine(() => 0, new ManualTimers(), () => 1_798_200_000_000);
    const before = await engine.listChoreographies();
    const danced = before.entries[0]!.videoSourceId;
    // The sample library lists the danced video first: delete it, so that the other comes first.
    const other = before.entries[1]!;
    await engine.deleteChoreography({ videoSourceId: danced });
    await engine.startRound({}, () => undefined);
    const after = await engine.listChoreographies();
    expect(after.entries).toEqual([other]);
    await engine.stopRound();

    const fresh = new DemoEngine(() => 0, new ManualTimers(), () => 1_798_200_000_000);
    const library = await fresh.listChoreographies();
    fresh["library"] = { ...library, entries: [library.entries[1]!, library.entries[0]!] };
    await fresh.startRound({}, () => undefined);
    const dated = await fresh.listChoreographies();
    expect(dated.entries.map((entry) => entry.videoSourceId)).toEqual([danced, other.videoSourceId]);
    expect(dated.entries[0]!.lastDancedAt).toBe(1_798_200_000_000);
    expect(dated.entries[1]!.lastDancedAt).toBe(other.lastDancedAt);
    await fresh.stopRound();
  });

  it("empties its playback cache, telling the space freed, and frees nothing the second time", async () => {
    const engine = new DemoEngine(() => 0, new ManualTimers());
    const before = await engine.listChoreographies();
    expect(before.playbackCacheBytes).toBeGreaterThan(0);
    await expect(engine.emptyPlaybackCache()).resolves.toEqual({ freedBytes: before.playbackCacheBytes });
    const after = await engine.listChoreographies();
    expect(after.playbackCacheBytes).toBe(0);
    expect(after.entries.map((entry) => entry.cachedBytes)).toEqual([null, null]);
    expect(after.entries).toHaveLength(before.entries.length);
    await expect(engine.emptyPlaybackCache()).resolves.toEqual({ freedBytes: 0 });
  });

  it("frees the cached video of an entry it deletes", async () => {
    const engine = new DemoEngine(() => 0, new ManualTimers());
    const before = await engine.listChoreographies();
    const cached = before.entries.find((entry) => entry.cachedBytes !== null)!;
    await engine.deleteChoreography({ videoSourceId: cached.videoSourceId });
    const after = await engine.listChoreographies();
    expect(after.playbackCacheBytes).toBe(before.playbackCacheBytes - cached.cachedBytes!);
  });

  it("puts the video of a round started in the playback cache", async () => {
    const engine = new DemoEngine(() => 0, new ManualTimers(), () => 1_798_200_000_000);
    await engine.emptyPlaybackCache();
    await engine.startRound({}, () => undefined);
    const library = await engine.listChoreographies();
    expect(library.entries[0]!.cachedBytes).toBe(73_400_320);
    expect(library.playbackCacheBytes).toBe(73_400_320);
    await engine.stopRound();
    // Danced again: counted once.
    await engine.startRound({}, () => undefined);
    expect((await engine.listChoreographies()).playbackCacheBytes).toBe(73_400_320);
    await engine.stopRound();
  });

  it("has no video thumbnails, so that the library draws the signature poses", async () => {
    const engine = new DemoEngine(() => 0, new ManualTimers());
    const library = await engine.listChoreographies();
    expect(library.entries.some((entry) => entry.signaturePose !== null)).toBe(true);
    for (const entry of library.entries) {
      await expect(engine.loadVideoThumbnail({ videoSourceId: entry.videoSourceId })).resolves.toEqual({
        dataUrl: null,
      });
    }
    await expect(engine.loadVideoThumbnail({ videoSourceId: "youtube:notthereatall" })).resolves.toEqual({
      dataUrl: null,
    });
  });

  it("has no candidate snapshots, so that the picker draws the skeletons", async () => {
    const engine = new DemoEngine(() => 0, new ManualTimers());
    await expect(
      engine.loadCandidateSnapshot({ videoSourceId: "youtube:abcdefghijk", trackId: 0 }),
    ).resolves.toEqual({ dataUrl: null, highlight: null });
  });

  it("takes any reference mirroring the teacher chooses", async () => {
    const engine = new DemoEngine(() => 0, new ManualTimers());
    await expect(engine.selectReferenceMirroring({ mirroring: "asIs" })).resolves.toEqual({
      mirroring: "asIs",
      storeProblems: [],
    });
    await expect(engine.selectReferenceMirroring({ mirroring: "mirrored" })).resolves.toMatchObject({
      mirroring: "mirrored",
    });
  });
});

describe("DEMO_APP_VERSION", () => {
  it("is a fixed version for the demo's game menu, plainly not a release's", () => {
    expect(DEMO_APP_VERSION).toBe("0.1.0-demo");
    expect(DEMO_APP_VERSION).toMatch(/^\d+\.\d+\.\d+-demo$/);
  });
});

describe("DemoEngine community library", () => {
  it("answers a page after a moment, the demo library's video marked as the teacher's", async () => {
    const timers = new ManualTimers();
    const engine = new DemoEngine(() => 0, timers, undefined, new DemoColleagues("on"));
    let answered = false;
    const listed = engine.listCommunityDances({ page: 1 }).then((page) => {
      answered = true;
      return page;
    });
    await Promise.resolve();
    expect(answered).toBe(false);
    timers.run(1);
    const page = await listed;
    expect(page).toMatchObject({ type: "page", total: 19 });
    const mine = page.type === "page" ? page.entries.filter((dance) => dance.inLibrary).map((d) => d.videoSourceId) : [];
    expect(mine).toEqual(["youtube:abcdefghijk"]);
    expect(timers.running).toBe(0);
  });

  it("has no community library without a server", async () => {
    const timers = new ManualTimers();
    const listed = new DemoEngine(() => 0, timers).listCommunityDances({});
    timers.run(1);
    expect(await listed).toEqual({ type: "notConnected" });
  });

  it("fetches no published picture, as it reaches no video site", async () => {
    const engine = new DemoEngine();
    expect(await engine.loadCommunityThumbnail({ videoSourceId: "youtube:dmcommunity01" })).toEqual({ dataUrl: null });
  });
});
