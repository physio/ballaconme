import { describe, expect, it } from "vitest";

import { commandSamples, roundEventSamples } from "./contract.fixtures";
import type { PlaybackReport, PreparationProgress, RoundEvent } from "./contract";
import { EngineError, TauriEngine, videoSource, type TauriBindings } from "./engine";

interface Invocation {
  command: string;
  args: Record<string, unknown>;
}

/** A fake channel: the UI's callback, as the bindings received it. */
interface FakeChannel {
  deliver(message: unknown): void;
}

/** Bindings that record invocations and answer from `answer`. */
function fakeBindings(answer: (invocation: Invocation) => Promise<unknown>) {
  const invocations: Invocation[] = [];
  const bindings: TauriBindings = {
    invoke: (command, args) => {
      const invocation = { command, args };
      invocations.push(invocation);
      return answer(invocation);
    },
    channel<T>(onMessage: (message: T) => void): FakeChannel {
      return { deliver: (message) => onMessage(message as T) };
    },
  };
  return { bindings, invocations };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

describe("EngineError", () => {
  it("keeps the code and message of a contract error", () => {
    const error = EngineError.from({ code: "invalidUrl", message: "the video address is empty" });
    expect(error).toBeInstanceOf(Error);
    expect(error.code).toBe("invalidUrl");
    expect(error.message).toBe("the video address is empty");
    expect(error.name).toBe("EngineError");
  });

  it("turns anything else into an internal error", () => {
    expect(EngineError.from("command not found").code).toBe("internal");
    expect(EngineError.from("command not found").message).toBe("command not found");
    expect(EngineError.from(new TypeError("boom")).message).toBe("boom");
    expect(EngineError.from(null).code).toBe("internal");
    expect(EngineError.from({ code: "unknownCode", message: "x" }).code).toBe("internal");
    expect(EngineError.from({ code: "busy" }).code).toBe("internal");
  });

  it("passes an engine error through unchanged", () => {
    const error = new EngineError("busy", "busy");
    expect(EngineError.from(error)).toBe(error);
  });
});

describe("TauriEngine", () => {
  it("prepares a choreography with the request and a progress channel", async () => {
    const prepared = commandSamples.prepare_choreography.results[0];
    let channel: FakeChannel | undefined;
    const { bindings, invocations } = fakeBindings(async ({ args }) => {
      channel = args.onProgress as FakeChannel;
      channel.deliver({ type: "preparingPoseModels" });
      return prepared;
    });
    const progress: PreparationProgress[] = [];
    const result = await new TauriEngine(bindings).prepareChoreography(
      { url: "https://youtu.be/abc" },
      (update) => progress.push(update),
    );
    expect(result).toEqual(prepared);
    expect(invocations[0]?.command).toBe("prepare_choreography");
    expect(invocations[0]?.args.request).toEqual({ url: "https://youtu.be/abc" });
    expect(progress).toEqual([{ type: "preparingPoseModels" }]);
  });

  it("analyses a library entry again and passes its progress to the listener", async () => {
    const reanalysed = commandSamples.reanalyse_choreography.results[0];
    const { bindings, invocations } = fakeBindings(async ({ args }) => {
      (args.onProgress as FakeChannel).deliver({ type: "preparingPoseModels" });
      return reanalysed;
    });
    const progress: PreparationProgress[] = [];
    const result = await new TauriEngine(bindings).reanalyseChoreography(
      { videoSourceId: "youtube:abcdefghijk" },
      (update) => progress.push(update),
    );
    expect(result).toEqual(reanalysed);
    expect(result.carriedOver).toEqual({ referenceDancer: true, joinsKept: 1, joinsDropped: 0, playerDancersDropped: 0 });
    expect(invocations[0]?.command).toBe("reanalyse_choreography");
    expect(invocations[0]?.args.request).toEqual({ videoSourceId: "youtube:abcdefghijk" });
    expect(progress).toEqual([{ type: "preparingPoseModels" }]);
  });

  it("starts a round and passes its events to the listener", async () => {
    const { bindings, invocations } = fakeBindings(async ({ args }) => {
      const channel = args.onEvent as FakeChannel;
      channel.deliver(roundEventSamples.countdownTick[0]);
      return commandSamples.start_round.results[0];
    });
    const events: RoundEvent[] = [];
    const started = await new TauriEngine(bindings).startRound({ cameraIndex: 1 }, (event) =>
      events.push(event),
    );
    expect(started.moves.length).toBeGreaterThan(0);
    expect(invocations[0]?.command).toBe("start_round");
    expect(invocations[0]?.args.request).toEqual({ cameraIndex: 1 });
    expect(events).toEqual([roundEventSamples.countdownTick[0]]);
  });

  it("selects the reference mirroring with the request", async () => {
    const answer = commandSamples.select_reference_mirroring.results[0];
    const { bindings, invocations } = fakeBindings(async () => answer);
    const selected = await new TauriEngine(bindings).selectReferenceMirroring({ mirroring: "asIs" });
    expect(selected).toEqual(answer);
    expect(invocations).toEqual([
      { command: "select_reference_mirroring", args: { request: { mirroring: "asIs" } } },
    ]);
  });

  it("rejects a refused reference mirroring with the engine's error", async () => {
    const { bindings } = fakeBindings(() =>
      Promise.reject({ code: "noChoreography", message: "nothing is prepared" }),
    );
    const rejection = new TauriEngine(bindings).selectReferenceMirroring({ mirroring: "mirrored" });
    await expect(rejection).rejects.toMatchObject({ code: "noChoreography" });
  });

  it("joins candidates with the request", async () => {
    const answer = commandSamples.join_candidates.results[0];
    const { bindings, invocations } = fakeBindings(async () => answer);
    const request = { videoSourceId: "youtube:abcdefghijk", trackIds: [3, 5] };
    expect(await new TauriEngine(bindings).joinCandidates(request)).toEqual(answer);
    expect(invocations).toEqual([{ command: "join_candidates", args: { request } }]);
  });

  it("separates a joined candidate with the request", async () => {
    const answer = commandSamples.separate_candidate.results[0];
    const { bindings, invocations } = fakeBindings(async () => answer);
    const request = { videoSourceId: "youtube:abcdefghijk", trackId: 3 };
    expect(await new TauriEngine(bindings).separateCandidate(request)).toEqual(answer);
    expect(invocations).toEqual([{ command: "separate_candidate", args: { request } }]);
  });

  it("rejects a refused join with the engine's error", async () => {
    const { bindings } = fakeBindings(() =>
      Promise.reject({ code: "busy", message: "a round runs" }),
    );
    const rejection = new TauriEngine(bindings).joinCandidates({
      videoSourceId: "youtube:abcdefghijk",
      trackIds: [3, 5],
    });
    await expect(rejection).rejects.toMatchObject({ code: "busy" });
  });

  it("lists the choreography library", async () => {
    const answer = commandSamples.list_choreographies.results[0];
    const { bindings, invocations } = fakeBindings(async () => answer);
    expect(await new TauriEngine(bindings).listChoreographies()).toEqual(answer);
    expect(invocations).toEqual([{ command: "list_choreographies", args: {} }]);
  });

  it("loads the video thumbnail of a library entry", async () => {
    const answer = commandSamples.load_video_thumbnail.results[0];
    const { bindings, invocations } = fakeBindings(async () => answer);
    const thumbnail = await new TauriEngine(bindings).loadVideoThumbnail({
      videoSourceId: "youtube:abcdefghijk",
    });
    expect(thumbnail).toEqual(answer);
    expect(invocations).toEqual([
      { command: "load_video_thumbnail", args: { request: { videoSourceId: "youtube:abcdefghijk" } } },
    ]);
  });

  it("loads the snapshot of a candidate", async () => {
    const answer = commandSamples.load_candidate_snapshot.results[0];
    const { bindings, invocations } = fakeBindings(async () => answer);
    const request = { videoSourceId: "youtube:abcdefghijk", trackId: 4 };
    const snapshot = await new TauriEngine(bindings).loadCandidateSnapshot(request);
    expect(snapshot).toEqual(answer);
    expect(invocations).toEqual([{ command: "load_candidate_snapshot", args: { request } }]);
  });

  it("rejects a snapshot of no candidate with the engine's error", async () => {
    const { bindings } = fakeBindings(() =>
      Promise.reject({ code: "invalidRequest", message: "track 9 is not a candidate" }),
    );
    const rejection = new TauriEngine(bindings).loadCandidateSnapshot({
      videoSourceId: "youtube:abcdefghijk",
      trackId: 9,
    });
    await expect(rejection).rejects.toMatchObject({ code: "invalidRequest" });
  });

  it("deletes a library entry with the request and resolves to nothing", async () => {
    const { bindings, invocations } = fakeBindings(async () => null);
    const deleted = await new TauriEngine(bindings).deleteChoreography({
      videoSourceId: "youtube:abcdefghijk",
    });
    expect(deleted).toBeUndefined();
    expect(invocations).toEqual([
      { command: "delete_choreography", args: { request: { videoSourceId: "youtube:abcdefghijk" } } },
    ]);
  });

  it("rejects a library entry that cannot be deleted with the engine's error", async () => {
    const { bindings } = fakeBindings(() =>
      Promise.reject({ code: "storeUnavailable", message: "read-only" }),
    );
    const rejection = new TauriEngine(bindings).deleteChoreography({ videoSourceId: "youtube:x" });
    await expect(rejection).rejects.toMatchObject({ code: "storeUnavailable" });
  });

  it("empties the playback cache without arguments and resolves to the space freed", async () => {
    const { bindings, invocations } = fakeBindings(async () => ({ freedBytes: 1_234_567_890 }));
    await expect(new TauriEngine(bindings).emptyPlaybackCache()).resolves.toEqual({ freedBytes: 1_234_567_890 });
    expect(invocations).toEqual([{ command: "empty_playback_cache", args: {} }]);
  });

  it("rejects emptying the playback cache during a round with the engine's error", async () => {
    const { bindings } = fakeBindings(() => Promise.reject({ code: "busy", message: "a round runs" }));
    await expect(new TauriEngine(bindings).emptyPlaybackCache()).rejects.toMatchObject({ code: "busy" });
  });

  it("reads and disconnects the colleagues' server without arguments", async () => {
    const server = commandSamples.get_colleagues_server.results[0]!;
    const { bindings, invocations } = fakeBindings(async ({ command }) =>
      command === "get_colleagues_server" ? server : null,
    );
    const engine = new TauriEngine(bindings);
    expect(await engine.getColleaguesServer()).toEqual(server);
    expect(await engine.disconnectColleaguesServer()).toBeUndefined();
    expect(invocations).toEqual([
      { command: "get_colleagues_server", args: {} },
      { command: "disconnect_colleagues_server", args: {} },
    ]);
  });

  it("connects to a colleagues' server and switches sharing with the request", async () => {
    const connected = commandSamples.connect_colleagues_server.results[0]!;
    const { bindings, invocations } = fakeBindings(async () => connected);
    const engine = new TauriEngine(bindings);
    const invitation = "https://host.example/#BCM0-00000-00000-00000-00000-00000-0";
    expect(await engine.connectColleaguesServer({ invitation })).toEqual(connected);
    expect(await engine.setAnalysisSharing({ sharing: false })).toEqual(connected);
    expect(invocations).toEqual([
      { command: "connect_colleagues_server", args: { request: { invitation } } },
      { command: "set_analysis_sharing", args: { request: { sharing: false } } },
    ]);
  });

  it("lists a page of the community library and loads a published picture with the request", async () => {
    const page = commandSamples.list_community_dances.results[0]!;
    const picture = commandSamples.load_community_thumbnail.results[0]!;
    const { bindings, invocations } = fakeBindings(async ({ command }) =>
      command === "list_community_dances" ? page : picture,
    );
    const engine = new TauriEngine(bindings);
    expect(await engine.listCommunityDances({ page: 2, search: "kids", retry: true })).toEqual(page);
    expect(await engine.loadCommunityThumbnail({ videoSourceId: "youtube:bcdefghijkl" })).toEqual(picture);
    expect(invocations).toEqual([
      { command: "list_community_dances", args: { request: { page: 2, search: "kids", retry: true } } },
      { command: "load_community_thumbnail", args: { request: { videoSourceId: "youtube:bcdefghijkl" } } },
    ]);
  });

  it("rejects a community page the engine refuses with its error", async () => {
    const { bindings } = fakeBindings(() => Promise.reject({ code: "invalidRequest", message: "page 0" }));
    await expect(new TauriEngine(bindings).listCommunityDances({ page: 0 })).rejects.toMatchObject({
      code: "invalidRequest",
    });
  });

  it("rejects a refused invitation with the engine's error", async () => {
    const { bindings } = fakeBindings(() =>
      Promise.reject({ code: "accessKeyRefused", message: "the server refused the access key" }),
    );
    const rejection = new TauriEngine(bindings).connectColleaguesServer({ invitation: "x" });
    await expect(rejection).rejects.toMatchObject({ code: "accessKeyRefused" });
  });

  it("invokes the commands without arguments with an empty object", async () => {
    const { bindings, invocations } = fakeBindings(async ({ command }) =>
      command === "list_cameras" ? [] : null,
    );
    const engine = new TauriEngine(bindings);
    await engine.cancelPreparation();
    await engine.discardChoreography();
    expect(await engine.listCameras()).toEqual([]);
    await engine.stopRound();
    expect(invocations).toEqual([
      { command: "cancel_preparation", args: {} },
      { command: "discard_choreography", args: {} },
      { command: "list_cameras", args: {} },
      { command: "stop_round", args: {} },
    ]);
  });

  it("rejects with the engine's error", async () => {
    const { bindings } = fakeBindings(() =>
      Promise.reject({ code: "notImplemented", message: "not yet" }),
    );
    const rejection = new TauriEngine(bindings).listCameras();
    await expect(rejection).rejects.toBeInstanceOf(EngineError);
    await expect(rejection).rejects.toMatchObject({ code: "notImplemented" });
  });

  it("sends playback reports one at a time, in order", async () => {
    const answers: ReturnType<typeof deferred<null>>[] = [];
    const { bindings, invocations } = fakeBindings(() => {
      const answer = deferred<null>();
      answers.push(answer);
      return answer.promise;
    });
    const engine = new TauriEngine(bindings);
    const playing: PlaybackReport = { type: "playing", positionSecs: 0 };
    const update: PlaybackReport = { type: "timeUpdate", positionSecs: 0.25 };
    const first = engine.reportPlayback(playing);
    const second = engine.reportPlayback(update);
    await Promise.resolve();
    expect(invocations.map(({ args }) => args.report)).toEqual([playing]);
    answers[0]?.resolve(null);
    await first;
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(invocations.map(({ args }) => args.report)).toEqual([playing, update]);
    answers[1]?.resolve(null);
    await expect(second).resolves.toBeUndefined();
  });

  it("keeps sending playback reports after one fails", async () => {
    let calls = 0;
    const { bindings, invocations } = fakeBindings(() => {
      calls += 1;
      return calls === 1
        ? Promise.reject({ code: "invalidRequest", message: "negative" })
        : Promise.resolve(null);
    });
    const engine = new TauriEngine(bindings);
    const failed = engine.reportPlayback({ type: "seeked", positionSecs: -1 });
    const next = engine.reportPlayback({ type: "seeked", positionSecs: 1 });
    await expect(failed).rejects.toMatchObject({ code: "invalidRequest" });
    await expect(next).resolves.toBeUndefined();
    expect(invocations).toHaveLength(2);
  });
});

describe("videoSource", () => {
  it("turns the local video path into an asset URL", () => {
    const prepared = commandSamples.prepare_choreography.results[0];
    const convert = (path: string) => `http://asset.localhost/${encodeURIComponent(path)}`;
    expect(videoSource({ videoPath: prepared?.videoPath ?? "" }, convert)).toBe(
      `http://asset.localhost/${encodeURIComponent(prepared?.videoPath ?? "")}`,
    );
  });

  it("passes an empty path to the converter as it is", () => {
    expect(videoSource({ videoPath: "" }, (path) => `[${path}]`)).toBe("[]");
  });
});
