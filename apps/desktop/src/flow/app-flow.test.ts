import { beforeEach, describe, expect, it } from "vitest";

import type { Judgement, RoundEvent } from "../ipc/contract";
import { preparationProgressSamples, roundEventSamples } from "../ipc/contract.fixtures";
import {
  FakeEngine,
  sampleCandidateSnapshot,
  sampleChoreographyLibrary,
  samplePreparedChoreography,
  sampleReanalysedChoreography,
  sampleThumbnailDataUrl,
} from "../ipc/fake-engine";
import { NO_SNAPSHOTS } from "./candidate-snapshots";
import { JUDGEMENT_EMOJI, MISS_RUN_EMOJI } from "../feedback/emoji";
import { DEFAULT_ROUND_CHOICE } from "./round-choice";
import { AppFlow, RESUME_STEP_MS, type FlowTimers, type Screen, type VideoPort } from "./app-flow";
import { FINISH_MS } from "../results/results-sequence";

/** Lets pending promise callbacks run. */
async function settle(): Promise<void> {
  for (let i = 0; i < 5; i += 1) {
    await Promise.resolve();
  }
}

class FakeVideo implements VideoPort {
  readonly calls: string[] = [];
  paused = true;
  src = "";
  /** What the next `playFromStart` rejects with, if anything. */
  playFailure: unknown;

  load(src: string): void {
    this.calls.push(`load ${src}`);
    this.src = src;
  }
  unload(): void {
    this.calls.push("unload");
    this.src = "";
  }
  rewind(): void {
    this.calls.push("rewind");
    this.paused = true;
  }
  playFromStart(): Promise<void> {
    this.calls.push("playFromStart");
    const failure = this.playFailure;
    this.playFailure = undefined;
    if (failure) {
      return Promise.reject(failure);
    }
    this.paused = false;
    return Promise.resolve();
  }
  resume(): Promise<void> {
    this.calls.push("resume");
    this.paused = false;
    return Promise.resolve();
  }
  pause(): void {
    this.calls.push("pause");
    this.paused = true;
  }
}

/** Timers that run only when the test says so. */
class FakeTimers implements FlowTimers {
  private next = 1;
  readonly pending = new Map<number, { callback: () => void; ms: number }>();

  setTimeout(callback: () => void, ms: number): unknown {
    const handle = this.next++;
    this.pending.set(handle, { callback, ms });
    return handle;
  }

  clearTimeout(handle: unknown): void {
    this.pending.delete(handle as number);
  }

  /** Runs the timers pending now, in order. */
  runPending(): void {
    const due = [...this.pending.entries()];
    this.pending.clear();
    for (const [, { callback }] of due) {
      callback();
    }
  }
}

let engine: FakeEngine;
let timers: FakeTimers;
let video: FakeVideo;
let flow: AppFlow;
let logged: string[];
let screens: Screen["name"][];

function create(random = () => 0): void {
  engine = new FakeEngine();
  video = new FakeVideo();
  timers = new FakeTimers();
  logged = [];
  flow = new AppFlow({
    engine,
    video,
    random,
    timers,
    videoSource: (prepared) => `asset://${prepared.videoPath}`,
    log: (message) => logged.push(message),
  });
  screens = [];
  flow.subscribe((screen) => {
    if (screens.at(-1) !== screen.name) {
      screens.push(screen.name);
    }
  });
}

function screen<N extends Screen["name"]>(name: N): Extract<Screen, { name: N }> {
  expect(flow.screen.name).toBe(name);
  return flow.screen as Extract<Screen, { name: N }>;
}

/** Prepares the sample video and lists the cameras. */
async function prepared(): Promise<void> {
  const preparing = flow.prepare("https://www.youtube.com/watch?v=abcdefghijk");
  engine.finishPreparation();
  await preparing;
}

/** The engine finishes the round with `event`, and "Fine!" has had its moment: the results show. */
function finish(event: RoundEvent): void {
  engine.emitRoundEvent(event);
  timers.runPending();
}

/** Prepares and starts a round, answered by the engine. */
async function inRound(): Promise<void> {
  await prepared();
  await flow.startRound(DEFAULT_ROUND_CHOICE);
}

let moveIndex = 0;
function judged(judgement: Judgement, score = 0): RoundEvent {
  const index = moveIndex++;
  return {
    type: "moveJudged",
    move: { index, startSecs: index, endSecs: index + 1 },
    judgement,
    points: 0,
    scorecard: { player: 0, score, streak: 0, bestStreak: 0, judgedMoves: index + 1, unseenMoves: 0 },
  };
}

beforeEach(() => create());

describe("preparing a video of the library", () => {
  it("prepares the entry's address, showing its title while preparing", async () => {
    const [entry] = sampleChoreographyLibrary().entries;
    const preparing = flow.prepareFromLibrary(entry!);
    expect(screen("preparing").title).toBe(entry!.title);
    expect(screen("preparing").url).toBe(entry!.videoUrl);
    expect(screen("preparing").kind).toBe("libraryDance");
    expect(screen("preparing").loading.plan).toBe("short");
    expect(engine.calls).toEqual([
      { command: "prepare_choreography", request: { url: entry!.videoUrl } },
    ]);
    engine.emitPreparationProgress(preparationProgressSamples.downloading[0]!);
    engine.finishPreparation({ ...samplePreparedChoreography(), fromStore: true, mirroring: "asIs" });
    await preparing;
    const ready = screen("ready");
    expect(ready.setup.prepared.fromStore).toBe(true);
    expect(ready.setup.prepared.mirroring).toBe("asIs");
  });

  it("shows the entry's picture while it loads: its thumbnail once the library has it, else its signature pose", async () => {
    const [withThumbnail, withoutThumbnail] = sampleChoreographyLibrary().entries;
    // Before the library loaded its thumbnails: the signature pose.
    void flow.prepareFromLibrary(withThumbnail!);
    expect(screen("preparing").picture).toEqual({ thumbnail: null, signaturePose: withThumbnail!.signaturePose });
    create();
    await flow.library.refresh();
    void flow.prepareFromLibrary(withThumbnail!);
    expect(screen("preparing").picture.thumbnail).toBe(sampleThumbnailDataUrl());
    create();
    await flow.library.refresh();
    void flow.prepareFromLibrary(withoutThumbnail!);
    expect(screen("preparing").picture).toEqual({ thumbnail: null, signaturePose: withoutThumbnail!.signaturePose });
  });

  it("keeps the library's thumbnail and title when the fetched video has none", async () => {
    await flow.library.refresh();
    const [entry] = sampleChoreographyLibrary().entries;
    void flow.prepareFromLibrary(entry!);
    engine.emitPreparationProgress({ type: "videoFetched", title: null, thumbnail: null });
    expect(screen("preparing").title).toBe(entry!.title);
    expect(screen("preparing").picture.thumbnail).toBe(sampleThumbnailDataUrl());
  });

  it("shows the address of an entry without a title while preparing", () => {
    const untitled = sampleChoreographyLibrary().entries[1]!;
    expect(untitled.title).toBeNull();
    void flow.prepareFromLibrary(untitled);
    expect(screen("preparing").title).toBeNull();
    expect(screen("preparing").url).toBe(untitled.videoUrl);
  });

  it("goes back home with a friendly error when the video site refuses the download", async () => {
    const [entry] = sampleChoreographyLibrary().entries;
    const preparing = flow.prepareFromLibrary(entry!);
    engine.failPreparation("downloadRefused");
    await preparing;
    expect(screen("home")).toEqual({
      name: "home",
      url: entry!.videoUrl,
      error: "downloadRefused",
    });
  });

  it("prepares nothing from the library away from the home screen", async () => {
    await prepared();
    const calls = engine.calls.length;
    await flow.prepareFromLibrary(sampleChoreographyLibrary().entries[0]!);
    expect(engine.calls).toHaveLength(calls);
    expect(flow.screen.name).toBe("ready");
  });

  it("shares the engine with its library", async () => {
    await flow.library.refresh();
    expect(flow.library.state.entries).toEqual(sampleChoreographyLibrary().entries);
  });
});

describe("analysing a video of the library again", () => {
  /** Loads the library and asks to analyse its first entry again. */
  async function confirmedReanalysis() {
    await flow.library.refresh();
    const entry = flow.library.state.entries![0]!;
    flow.library.askToReanalyse(entry.videoSourceId);
    engine.calls.length = 0;
    return entry;
  }

  it("analyses the confirmed entry again, then shows what was carried over", async () => {
    const entry = await confirmedReanalysis();
    const reanalysing = flow.reanalyseConfirmed();
    expect(flow.library.state.confirmingReanalysis).toBeNull();
    const preparing = screen("preparing");
    expect(preparing.kind).toBe("reanalysis");
    expect(preparing.loading.plan).toBe("analysis");
    expect(preparing.picture).toEqual({
      thumbnail: sampleThumbnailDataUrl(),
      signaturePose: entry.signaturePose,
    });
    expect(preparing.title).toBe(entry.title);
    expect(preparing.url).toBe(entry.videoUrl);
    expect(engine.calls).toEqual([
      { command: "reanalyse_choreography", request: { videoSourceId: entry.videoSourceId } },
    ]);
    engine.emitPreparationProgress(preparationProgressSamples.extracting[0]!);
    expect(screen("preparing").progress).toEqual(preparationProgressSamples.extracting[0]);
    engine.finishPreparation(sampleReanalysedChoreography());
    await reanalysing;
    const ready = screen("ready");
    expect(ready.setup.prepared.carriedOver).toEqual(sampleReanalysedChoreography().carriedOver);
    expect(video.calls).toEqual([`load asset://${sampleReanalysedChoreography().videoPath}`]);
  });

  it("goes back home with why when analysing again fails, and nothing when cancelled", async () => {
    for (const code of ["downloadRefused", "cancelled"] as const) {
      create();
      const entry = await confirmedReanalysis();
      const reanalysing = flow.reanalyseConfirmed();
      engine.failPreparation(code);
      await reanalysing;
      expect(screen("home")).toEqual({
        name: "home",
        url: entry.videoUrl,
        error: code === "cancelled" ? null : code,
      });
    }
  });

  it("analyses nothing again without a confirmed entry or away from the home screen", async () => {
    await flow.reanalyseConfirmed();
    expect(engine.calls).toEqual([]);
    await prepared();
    await flow.library.refresh();
    flow.library.askToReanalyse(flow.library.state.entries![0]!.videoSourceId);
    const calls = engine.calls.length;
    await flow.reanalyseConfirmed();
    expect(engine.calls).toHaveLength(calls);
    expect(flow.screen.name).toBe("ready");
  });
});

describe("preparing a video", () => {
  it("starts on the home screen", () => {
    expect(screen("home")).toEqual({ name: "home", url: "", error: null });
  });

  it("asks for a URL before preparing", async () => {
    await flow.prepare("   ");
    expect(screen("home").error).toBe("emptyUrl");
    expect(engine.calls).toEqual([]);
  });

  it("shows progress, then the ready screen with the video loaded and the cameras", async () => {
    const preparing = flow.prepare("  https://www.youtube.com/watch?v=abcdefghijk ");
    expect(screen("preparing").progress).toBeNull();
    expect(screen("preparing").title).toBeNull();
    expect(engine.calls[0]).toEqual({
      command: "prepare_choreography",
      request: { url: "https://www.youtube.com/watch?v=abcdefghijk" },
    });
    expect(screen("preparing").kind).toBe("newVideo");
    expect(screen("preparing").picture).toEqual({ thumbnail: null, signaturePose: null });
    expect(screen("preparing").loading).toMatchObject({ phase: "starting", overall: 0 });
    for (const progress of [
      ...preparationProgressSamples.downloading,
      ...preparationProgressSamples.videoFetched,
      ...preparationProgressSamples.preparingPoseModels,
      ...preparationProgressSamples.extracting,
    ]) {
      engine.emitPreparationProgress(progress);
      expect(screen("preparing").progress).toEqual(progress);
    }
    expect(screen("preparing").loading.phase).toBe("studying");
    engine.finishPreparation();
    await preparing;
    const ready = screen("ready");
    expect(ready.setup.prepared).toEqual(samplePreparedChoreography());
    expect(ready.setup.cameras).toEqual(engine.cameras);
    expect(ready.setup.choice.cameraIndex).toBe(0);
    expect(ready.camerasLoading).toBe(false);
    expect(video.calls).toEqual([`load asset://${samplePreparedChoreography().videoPath}`]);
    expect(screens).toEqual(["preparing", "ready"]);
  });

  it("shows the title and the thumbnail of the fetched video, and keeps them when told of none", () => {
    void flow.prepare("https://www.youtube.com/watch?v=abcdefghijk");
    const [named, unnamed] = preparationProgressSamples.videoFetched;
    engine.emitPreparationProgress(named!);
    const fetched = named as Extract<typeof named, { type: "videoFetched" }>;
    expect(screen("preparing").title).toBe(fetched.title);
    expect(screen("preparing").picture.thumbnail).toBe(fetched.thumbnail);
    engine.emitPreparationProgress(unnamed!);
    expect(screen("preparing").title).toBe(fetched.title);
    expect(screen("preparing").picture.thumbnail).toBe(fetched.thumbnail);
  });

  it("moves the loading bar with the progress, never back", () => {
    void flow.prepare("https://example.org/x");
    engine.emitPreparationProgress({ type: "downloading", downloadedBytes: 100, totalBytes: 100 });
    expect(screen("preparing").loading.overall).toBe(0.15);
    engine.emitPreparationProgress({ type: "downloading", downloadedBytes: 1, totalBytes: 100 });
    expect(screen("preparing").loading.overall).toBe(0.15);
    engine.emitPreparationProgress({ type: "extracting", reachedSecs: 180, durationSecs: 180 });
    expect(screen("preparing").loading.overall).toBe(1);
  });

  it("goes back home with the URL and a friendly error code when preparation fails", async () => {
    for (const code of ["invalidUrl", "videoUnavailable", "network", "noDancerFound"] as const) {
      create();
      const preparing = flow.prepare("https://example.org/x");
      engine.failPreparation(code);
      await preparing;
      expect(screen("home")).toEqual({ name: "home", url: "https://example.org/x", error: code });
      expect(video.calls).toEqual([]);
    }
  });

  it("goes back home without an error when cancelled", async () => {
    const preparing = flow.prepare("https://example.org/x");
    const cancelling = flow.cancelPreparation();
    expect(screen("preparing").cancelling).toBe(true);
    await cancelling;
    await preparing;
    expect(screen("home").error).toBeNull();
    expect(engine.calls.map((call) => call.command)).toEqual(["prepare_choreography", "cancel_preparation"]);
  });

  it("lets the teacher cancel again when cancelling failed", async () => {
    const preparing = flow.prepare("https://example.org/x");
    // The fake engine cancels the preparation even when the command fails: make it fail alone.
    const original = engine.cancelPreparation.bind(engine);
    engine.cancelPreparation = () => {
      engine.calls.push({ command: "cancel_preparation" });
      return Promise.reject(new Error("boom"));
    };
    await flow.cancelPreparation();
    expect(screen("preparing").cancelling).toBe(false);
    expect(logged).toContain("cancelling the preparation failed");
    engine.cancelPreparation = original;
    engine.finishPreparation();
    await preparing;
  });

  it("logs choreography store problems without bothering the teacher", async () => {
    const preparing = flow.prepare("https://example.org/x");
    engine.finishPreparation({ ...samplePreparedChoreography(), storeProblems: ["disk full"] });
    await preparing;
    expect(screen("ready").error).toBeNull();
    expect(logged).toContain("choreography store problems");
  });

  it("ignores preparing again while a preparation runs", async () => {
    const preparing = flow.prepare("https://example.org/x");
    await flow.prepare("https://example.org/y");
    expect(engine.calls).toHaveLength(1);
    engine.finishPreparation();
    await preparing;
  });
});

describe("the ready screen", () => {
  it("shows a camera error and no camera choice when cameras cannot be listed", async () => {
    engine.failNext("list_cameras", "cameraFailed");
    await prepared();
    const ready = screen("ready");
    expect(ready.error).toBe("cameraFailed");
    expect(ready.setup.cameras).toBeNull();
    expect(ready.setup.choice.cameraIndex).toBeNull();
  });

  it("chooses no camera when none is plugged in", async () => {
    engine.cameras = [];
    await prepared();
    expect(screen("ready").setup.cameras).toEqual([]);
    expect(screen("ready").setup.choice.cameraIndex).toBeNull();
  });

  it("keeps the chosen camera when looking again, or picks the first one when it is gone", async () => {
    await prepared();
    await flow.startRound({ ...DEFAULT_ROUND_CHOICE, cameraIndex: 1 });
    await flow.stopRound();
    await flow.reloadCameras();
    expect(screen("ready").setup.choice.cameraIndex).toBe(1);
    engine.cameras = [{ index: 4, name: "Other" }];
    await flow.reloadCameras();
    expect(screen("ready").setup.choice.cameraIndex).toBe(4);
  });

  it("refuses times it cannot read, without asking the engine", async () => {
    await prepared();
    await flow.startRound({ ...DEFAULT_ROUND_CHOICE, trimEnd: "later" });
    expect(screen("ready").error).toBe("trimText");
    expect(screen("ready").setup.choice.trimEnd).toBe("later");
    expect(engine.calls.some((call) => call.command === "start_round")).toBe(false);
  });

  it("forgets the video when the teacher wants a new one", async () => {
    await prepared();
    await flow.newVideo();
    expect(screen("home")).toEqual({ name: "home", url: "", error: null });
    expect(video.calls.at(-1)).toBe("unload");
    expect(engine.calls.at(-1)).toEqual({ command: "discard_choreography" });
  });

  it("goes home even when discarding fails", async () => {
    await prepared();
    engine.failNext("discard_choreography", "busy");
    await flow.newVideo();
    expect(screen("home").error).toBeNull();
    expect(logged).toContain("discarding the choreography failed");
  });
});

describe("choosing the reference dancer", () => {
  it("starts with the engine's reference dancer and nothing being selected", async () => {
    await prepared();
    const ready = screen("ready");
    expect(ready.selecting).toBeNull();
    expect(ready.setup.prepared.referenceDancer).toBe(3);
    expect(ready.setup.prepared.candidates.map((candidate) => candidate.trackId)).toEqual([3, 0, 5]);
  });

  it("makes another candidate the reference dancer, with its dance segments", async () => {
    await prepared();
    engine.referenceDancerSelected = {
      referenceDancer: 0,
      danceSegments: [{ startSecs: 1, endSecs: 9 }],
      storeProblems: [],
    };
    const selecting = flow.selectReferenceDancer(0);
    expect(screen("ready").selecting).toBe(0);
    await selecting;
    const ready = screen("ready");
    expect(ready.selecting).toBeNull();
    expect(ready.setup.prepared.referenceDancer).toBe(0);
    expect(ready.setup.prepared.danceSegments).toEqual([{ startSecs: 1, endSecs: 9 }]);
    expect(ready.setup.prepared.candidates).toHaveLength(3);
    expect(engine.calls.at(-1)).toEqual({ command: "select_reference_dancer", request: { trackId: 0 } });
  });

  it("shows that nothing is left to dance when the new reference dancer does not dance", async () => {
    await prepared();
    engine.referenceDancerSelected = { referenceDancer: 0, danceSegments: [], storeProblems: [] };
    await flow.selectReferenceDancer(0);
    expect(screen("ready").setup.prepared.danceSegments).toEqual([]);
  });

  it("does not ask the engine for the reference dancer already chosen or an unknown one", async () => {
    await prepared();
    await flow.selectReferenceDancer(3);
    await flow.selectReferenceDancer(42);
    expect(engine.calls.some((call) => call.command === "select_reference_dancer")).toBe(false);
    expect(screen("ready").selecting).toBeNull();
  });

  it("keeps the reference dancer and shows the error when the engine refuses", async () => {
    await prepared();
    engine.failNext("select_reference_dancer", "busy");
    await flow.selectReferenceDancer(0);
    const ready = screen("ready");
    expect(ready.error).toBe("busy");
    expect(ready.selecting).toBeNull();
    expect(ready.setup.prepared.referenceDancer).toBe(3);
  });

  it("waits for one choice before taking another or starting a round", async () => {
    await prepared();
    engine.holdSelections = true;
    const selecting = flow.selectReferenceDancer(0);
    await flow.selectReferenceDancer(3);
    await flow.startRound(DEFAULT_ROUND_CHOICE);
    expect(engine.calls.filter((call) => call.command === "select_reference_dancer")).toHaveLength(1);
    expect(engine.calls.some((call) => call.command === "start_round")).toBe(false);
    engine.finishSelection();
    await selecting;
    expect(screen("ready").setup.prepared.referenceDancer).toBe(0);
  });

  it("ignores a late answer once the teacher went for a new video", async () => {
    await prepared();
    engine.holdSelections = true;
    const selecting = flow.selectReferenceDancer(0);
    await flow.newVideo();
    engine.finishSelection();
    await selecting;
    expect(screen("home").error).toBeNull();
  });

  it("logs store problems without bothering the teacher", async () => {
    await prepared();
    engine.referenceDancerSelected = {
      referenceDancer: 0,
      danceSegments: [],
      storeProblems: ["the choreography storage is not available: disk full"],
    };
    await flow.selectReferenceDancer(0);
    expect(logged).toContain("choreography store problems");
    expect(screen("ready").error).toBeNull();
  });

  it("dances the new reference dancer's segments in the next round", async () => {
    await prepared();
    await flow.selectReferenceDancer(0);
    await flow.startRound(DEFAULT_ROUND_CHOICE);
    expect(screen("round").setup.prepared.referenceDancer).toBe(0);
  });

  it("is only possible on the ready screen", async () => {
    await flow.selectReferenceDancer(0);
    await inRound();
    await flow.selectReferenceDancer(0);
    expect(engine.calls.some((call) => call.command === "select_reference_dancer")).toBe(false);
  });
});

describe("joining candidates", () => {
  it("joins candidates the teacher says are one person, and shows the candidates ranked again", async () => {
    await prepared();
    engine.holdSelections = true;
    const joining = flow.joinCandidates([5, 0]);
    expect(screen("ready").regrouping).toBe(true);
    await flow.startRound(DEFAULT_ROUND_CHOICE);
    await flow.selectReferenceDancer(0);
    expect(engine.calls.some((call) => call.command === "start_round")).toBe(false);
    expect(engine.calls.some((call) => call.command === "select_reference_dancer")).toBe(false);
    engine.finishSelection();
    await joining;
    const ready = screen("ready");
    expect(ready.regrouping).toBe(false);
    expect(ready.error).toBeNull();
    expect(ready.setup.prepared.candidates.map((c) => [c.trackId, c.parts])).toEqual([
      [3, []],
      [0, [0, 5]],
    ]);
    expect(ready.setup.prepared.referenceDancer).toBe(3);
    expect(engine.calls.filter((call) => call.command === "join_candidates")).toEqual([
      {
        command: "join_candidates",
        request: { videoSourceId: samplePreparedChoreography().videoSourceId, trackIds: [5, 0] },
      },
    ]);
  });

  it("separates a joined candidate again", async () => {
    await prepared();
    await flow.joinCandidates([3, 5]);
    expect(screen("ready").setup.prepared.referenceDancer).toBe(3);
    await flow.separateCandidate(3);
    const ready = screen("ready");
    expect(ready.setup.prepared.candidates).toEqual(samplePreparedChoreography().candidates);
    expect(ready.setup.prepared.referenceDancer).toBe(3);
    expect(engine.calls.filter((call) => call.command === "separate_candidate")).toEqual([
      {
        command: "separate_candidate",
        request: { videoSourceId: samplePreparedChoreography().videoSourceId, trackId: 3 },
      },
    ]);
  });

  it("cuts again the snapshots of the candidates that changed, keeping the others", async () => {
    engine.snapshots.set(3, sampleCandidateSnapshot());
    await prepared();
    await flow.snapshots.load(screen("ready").setup.prepared);
    await flow.joinCandidates([0, 5]);
    await settle();
    const asked = engine.calls.flatMap((call) =>
      call.command === "load_candidate_snapshot" ? [call.request.trackId] : [],
    );
    expect(asked).toEqual([3, 0, 5, 0]);
    expect(flow.snapshots.state.snapshots.get(3)?.dataUrl).toBe(sampleCandidateSnapshot().dataUrl);
  });

  it("asks nothing for fewer than two candidates, unknown ones, or a candidate joining nothing", async () => {
    await prepared();
    await flow.joinCandidates([3]);
    await flow.joinCandidates([3, 3]);
    await flow.joinCandidates([3, 42]);
    await flow.separateCandidate(3);
    await flow.separateCandidate(42);
    expect(
      engine.calls.some((call) => call.command === "join_candidates" || call.command === "separate_candidate"),
    ).toBe(false);
    expect(screen("ready").regrouping).toBe(false);
  });

  it("keeps the candidates and shows the error when the engine refuses", async () => {
    await prepared();
    engine.failNext("join_candidates", "busy");
    await flow.joinCandidates([3, 0]);
    const ready = screen("ready");
    expect(ready.error).toBe("busy");
    expect(ready.regrouping).toBe(false);
    expect(ready.setup.prepared.candidates).toEqual(samplePreparedChoreography().candidates);
  });

  it("clears an earlier error once the teacher tries again", async () => {
    await prepared();
    engine.failNext("join_candidates", "busy");
    await flow.joinCandidates([3, 0]);
    await flow.joinCandidates([3, 0]);
    expect(screen("ready").error).toBeNull();
    expect(screen("ready").setup.prepared.candidates).toHaveLength(2);
  });

  it("ignores a late answer once the teacher went for a new video", async () => {
    await prepared();
    engine.holdSelections = true;
    const joining = flow.joinCandidates([3, 0]);
    await flow.newVideo();
    engine.finishSelection();
    await joining;
    expect(screen("home").error).toBeNull();
  });

  it("is only possible on the ready screen", async () => {
    await flow.joinCandidates([3, 0]);
    await inRound();
    await flow.joinCandidates([3, 0]);
    await flow.separateCandidate(0);
    expect(
      engine.calls.some((call) => call.command === "join_candidates" || call.command === "separate_candidate"),
    ).toBe(false);
  });
});

describe("candidate snapshots", () => {
  it("keeps the snapshots of the prepared video across rounds", async () => {
    engine.snapshots.set(3, sampleCandidateSnapshot());
    await prepared();
    await flow.snapshots.load(screen("ready").setup.prepared);
    expect(flow.snapshots.state.snapshots.get(3)?.dataUrl).toBe(sampleCandidateSnapshot().dataUrl);
    await flow.startRound(DEFAULT_ROUND_CHOICE);
    expect(flow.snapshots.state.snapshots.size).toBe(3);
  });

  it("forgets them when a video is prepared", async () => {
    engine.snapshots.set(3, sampleCandidateSnapshot());
    await flow.snapshots.load(samplePreparedChoreography());
    expect(flow.snapshots.state.snapshots.size).toBe(3);
    const preparing = flow.prepare("https://www.youtube.com/watch?v=abcdefghijk");
    expect(flow.snapshots.state).toBe(NO_SNAPSHOTS);
    engine.finishPreparation();
    await preparing;
    expect(flow.snapshots.state).toBe(NO_SNAPSHOTS);
  });

  it("forgets them when the teacher goes back for a new video", async () => {
    await prepared();
    await flow.snapshots.load(screen("ready").setup.prepared);
    await flow.newVideo();
    expect(flow.snapshots.state).toBe(NO_SNAPSHOTS);
  });
});

describe("choosing the reference mirroring", () => {
  it("starts with the mirroring the engine keeps for the choreography", async () => {
    await prepared();
    const ready = screen("ready");
    expect(ready.setup.prepared.mirroring).toBe("mirrored");
    expect(ready.savingMirroring).toBeNull();
  });

  it("starts with the teacher's earlier choice for this video", async () => {
    const preparing = flow.prepare("https://www.youtube.com/watch?v=abcdefghijk");
    engine.finishPreparation({ ...samplePreparedChoreography(), mirroring: "asIs" });
    await preparing;
    expect(screen("ready").setup.prepared.mirroring).toBe("asIs");
  });

  it("asks the engine to keep the new choice and shows it once taken", async () => {
    await prepared();
    engine.holdSelections = true;
    const saving = flow.selectReferenceMirroring("asIs");
    expect(screen("ready").savingMirroring).toBe("asIs");
    engine.finishSelection();
    await saving;
    const ready = screen("ready");
    expect(ready.savingMirroring).toBeNull();
    expect(ready.setup.prepared.mirroring).toBe("asIs");
    expect(engine.calls.at(-1)).toEqual({
      command: "select_reference_mirroring",
      request: { mirroring: "asIs" },
    });
    engine.holdSelections = false;
    await flow.selectReferenceMirroring("mirrored");
    expect(screen("ready").setup.prepared.mirroring).toBe("mirrored");
  });

  it("does not ask the engine for the mirroring already chosen", async () => {
    await prepared();
    await flow.selectReferenceMirroring("mirrored");
    expect(engine.calls.some((call) => call.command === "select_reference_mirroring")).toBe(false);
  });

  it("keeps the mirroring and shows the error when the engine refuses", async () => {
    await prepared();
    engine.failNext("select_reference_mirroring", "busy");
    await flow.selectReferenceMirroring("asIs");
    const ready = screen("ready");
    expect(ready.error).toBe("busy");
    expect(ready.savingMirroring).toBeNull();
    expect(ready.setup.prepared.mirroring).toBe("mirrored");
  });

  it("waits for the choice to be kept before taking another or starting a round", async () => {
    await prepared();
    engine.holdSelections = true;
    const saving = flow.selectReferenceMirroring("asIs");
    await flow.selectReferenceMirroring("mirrored");
    await flow.selectReferenceDancer(0);
    await flow.startRound(DEFAULT_ROUND_CHOICE);
    const commands = engine.calls.map((call) => call.command);
    expect(commands.filter((command) => command === "select_reference_mirroring")).toHaveLength(1);
    expect(commands).not.toContain("select_reference_dancer");
    expect(commands).not.toContain("start_round");
    engine.finishSelection();
    await saving;
    await flow.startRound(DEFAULT_ROUND_CHOICE);
    expect(engine.calls.at(-1)?.command).toBe("start_round");
    expect(screen("round").setup.prepared.mirroring).toBe("asIs");
  });

  it("waits for the reference dancer to be chosen before changing the mirroring", async () => {
    await prepared();
    engine.holdSelections = true;
    const selecting = flow.selectReferenceDancer(0);
    await flow.selectReferenceMirroring("asIs");
    expect(engine.calls.some((call) => call.command === "select_reference_mirroring")).toBe(false);
    engine.finishSelection();
    await selecting;
  });

  it("keeps the choice for the next rounds and after the results", async () => {
    await prepared();
    await flow.selectReferenceMirroring("asIs");
    await flow.startRound(DEFAULT_ROUND_CHOICE);
    finish(roundEventSamples.finished[0]!);
    flow.openSettings();
    const ready = screen("ready");
    expect(ready.setup.prepared.mirroring).toBe("asIs");
    expect(ready.savingMirroring).toBeNull();
  });

  it("logs store problems without bothering the teacher", async () => {
    await prepared();
    engine.referenceMirroringSelected = {
      mirroring: "asIs",
      storeProblems: ["the choreography storage is not available: disk full"],
    };
    await flow.selectReferenceMirroring("asIs");
    expect(logged).toContain("choreography store problems");
    expect(screen("ready").error).toBeNull();
    expect(screen("ready").setup.prepared.mirroring).toBe("asIs");
  });

  it("ignores a late answer once the teacher went for a new video", async () => {
    await prepared();
    engine.holdSelections = true;
    const saving = flow.selectReferenceMirroring("asIs");
    await flow.newVideo();
    engine.finishSelection();
    await saving;
    expect(screen("home").error).toBeNull();
  });

  it("is only possible on the ready screen", async () => {
    await flow.selectReferenceMirroring("asIs");
    await inRound();
    await flow.selectReferenceMirroring("asIs");
    expect(engine.calls.some((call) => call.command === "select_reference_mirroring")).toBe(false);
  });
});

describe("a round", () => {
  it("starts with the chosen settings and rewinds the video", async () => {
    await prepared();
    await flow.startRound({
      ...DEFAULT_ROUND_CHOICE,
      cameraIndex: 1,
      players: 2,
      trimStart: "0:05",
      trimEnd: "",
    });
    expect(engine.calls.at(-1)).toEqual({
      command: "start_round",
      request: {
        cameraIndex: 1,
        players: 2,
        trim: { startSecs: 5 },
      },
    });
    const round = screen("round");
    expect(round.started).toEqual({ ...engine.roundStarted, players: 2 });
    expect(round.round.players).toHaveLength(2);
    expect(round.round.phase).toBe("countdown");
    expect(video.calls.at(-1)).toBe("rewind");
  });

  it("counts down, then plays the video from the start", async () => {
    await inRound();
    engine.emitRoundEvent({ type: "countdownTick", secondsLeft: 2 });
    expect(screen("round").round.secondsLeft).toBe(2);
    engine.emitRoundEvent({ type: "countdownFinished" });
    expect(screen("round").round.phase).toBe("playing");
    expect(video.calls.at(-1)).toBe("playFromStart");
  });

  it("asks for a click when the video may not start by itself", async () => {
    await inRound();
    video.playFailure = new DOMException("no autoplay", "NotAllowedError");
    engine.emitRoundEvent({ type: "countdownFinished" });
    await settle();
    expect(screen("round").needsTap).toBe(true);
    flow.tapToPlay();
    expect(screen("round").needsTap).toBe(false);
    expect(video.calls.at(-1)).toBe("resume");
  });

  it("only logs other playback failures", async () => {
    await inRound();
    video.playFailure = new DOMException("no source", "NotSupportedError");
    engine.emitRoundEvent({ type: "countdownFinished" });
    await settle();
    expect(screen("round").needsTap).toBe(false);
    expect(logged).toContain("the video cannot be played");
    flow.tapToPlay();
    expect(video.calls.at(-1)).toBe("playFromStart");
  });

  it("shows judgements as emoji and a miss run as the miss run emoji", async () => {
    await inRound();
    engine.emitRoundEvents([{ type: "countdownFinished" }, judged("perfect", 100)]);
    const first = screen("round").round.players[0]!;
    expect(JUDGEMENT_EMOJI.perfect).toContain(first.feedback?.emoji);
    expect(first.scorecard.score).toBe(100);
    engine.emitRoundEvents([judged("miss"), judged("miss"), judged("miss")]);
    expect(screen("round").round.players[0]!.feedback?.emoji).toBe(MISS_RUN_EMOJI);
  });

  it("keeps the events that come before start_round answers", async () => {
    await prepared();
    engine.startRound = (request, onEvent) => {
      engine.calls.push({ command: "start_round", request });
      onEvent({ type: "countdownTick", secondsLeft: 3 });
      onEvent({ type: "countdownTick", secondsLeft: 2 });
      return Promise.resolve(engine.roundStarted);
    };
    await flow.startRound(DEFAULT_ROUND_CHOICE);
    expect(screen("round").round.secondsLeft).toBe(2);
    expect(screen("round").started).not.toBeNull();
  });

  it("shows the results when the round finishes, and pauses the video", async () => {
    await inRound();
    engine.emitRoundEvents([{ type: "countdownFinished" }, ...roundEventSamples.moveJudged]);
    finish(roundEventSamples.finished[0]!);
    const results = screen("results");
    expect(results.players[0]!.scorecard).toEqual(roundEventSamples.finished[0]!.scorecards[0]);
    expect(results.players[0]!.counts).toEqual({ perfect: 1, good: 1, ok: 1, miss: 1 });
    expect(video.calls.at(-1)).toBe("pause");
  });

  it("shows Fine! over the last frame, with the players' scores, before the results", async () => {
    await inRound();
    engine.emitRoundEvents([{ type: "countdownFinished" }, ...roundEventSamples.moveJudged]);
    engine.emitRoundEvent(roundEventSamples.finished[0]!);
    const finishing = screen("round");
    expect(finishing.finish?.bestMoments).toEqual(roundEventSamples.finished[0]!.bestMoments);
    expect(finishing.round.phase).toBe("finished");
    expect(finishing.round.players[0]!.scorecard).toEqual(roundEventSamples.finished[0]!.scorecards[0]);
    expect(video.calls.at(-1)).toBe("pause");
    expect([...timers.pending.values()].map((timer) => timer.ms)).toEqual([FINISH_MS]);
    timers.runPending();
    expect(screen("results").bestMoments).toEqual(roundEventSamples.finished[0]!.bestMoments);
    expect(screens).toEqual(["preparing", "ready", "round", "results"]);
  });

  it("skips Fine! straight to the results, and the late timer changes nothing", async () => {
    await inRound();
    engine.emitRoundEvent(roundEventSamples.finished[0]!);
    expect(flow.skipFinish()).toBe(true);
    const results = screen("results");
    expect(timers.pending.size).toBe(0);
    expect(flow.skipFinish()).toBe(false);
    expect(flow.screen).toBe(results);
  });

  it("skips Fine! with Space or Escape instead of pausing the round", async () => {
    for (const key of ["space", "escape"] as const) {
      create();
      await inRound();
      engine.emitRoundEvent(roundEventSamples.finished[0]!);
      expect(flow.pressPauseKey(key, false)).toBe(true);
      expect(screen("results")).toBeDefined();
    }
  });

  it("can neither pause, nor stop, nor restart a round showing Fine!", async () => {
    await inRound();
    engine.emitRoundEvent(roundEventSamples.finished[0]!);
    flow.pauseRound();
    await flow.restartRound();
    await flow.stopRound();
    flow.tapToPlay();
    const finishing = screen("round");
    expect(finishing.pause).toBeNull();
    expect(finishing.stopping).toBe(false);
    expect(engine.calls.filter((call) => call.command === "stop_round")).toHaveLength(0);
    timers.runPending();
    expect(screen("results")).toBeDefined();
  });

  it("closes the pause menu when the round finishes while it is open", async () => {
    await inRound();
    engine.emitRoundEvent({ type: "countdownFinished" });
    flow.pauseRound();
    flow.askToQuit();
    engine.emitRoundEvent(roundEventSamples.finished[0]!);
    expect(screen("round").pause).toBeNull();
    expect(screen("round").finish).not.toBeNull();
  });

  it("has nothing to skip while the round runs, or on another screen", async () => {
    expect(flow.skipFinish()).toBe(false);
    await inRound();
    expect(flow.skipFinish()).toBe(false);
    expect(screen("round").finish).toBeNull();
  });

  it("shows a view for every player from the start and ranks them all in the results", async () => {
    await prepared();
    const starting = flow.startRound({ ...DEFAULT_ROUND_CHOICE, players: 2 });
    expect(screen("round").round.players).toHaveLength(2);
    await starting;
    engine.emitRoundEvents([{ type: "countdownFinished" }, ...roundEventSamples.moveJudged]);
    finish(roundEventSamples.finished[1]!);
    const results = screen("results");
    expect(results.players.map((player) => player.scorecard)).toEqual(
      roundEventSamples.finished[1]!.scorecards,
    );
    expect(results.setup.choice.players).toBe(2);
  });

  it("starts a round of players told apart by bib, coloured by bib to the results", async () => {
    await prepared();
    const choice = {
      ...DEFAULT_ROUND_CHOICE,
      players: 2,
      identification: "bibs" as const,
      bibs: ["green", "orange", "red", "blue"] as const,
    };
    const starting = flow.startRound(choice);
    expect(engine.calls.at(-1)).toEqual({
      command: "start_round",
      request: { players: 2, bibs: ["green", "orange"] },
    });
    expect(screen("round").round.bibs).toEqual(["green", "orange"]);
    await starting;
    expect(screen("round").started?.bibs).toEqual(["green", "orange"]);
    finish(roundEventSamples.finished[1]!);
    expect(screen("results").bibs).toEqual(["green", "orange"]);
    expect(screen("results").setup.choice.identification).toBe("bibs");
  });

  it("keeps the players' best moments for the replay with the results", async () => {
    await prepared();
    await flow.startRound({ ...DEFAULT_ROUND_CHOICE, players: 2 });
    finish(roundEventSamples.finished[1]!);
    expect(screen("results").bestMoments).toEqual(roundEventSamples.finished[1]!.bestMoments);
  });

  it("forgets the best moments as soon as the results go away", async () => {
    const hasPoses = () => JSON.stringify(flow.screen).includes("playerPoses");
    for (const leave of [
      () => flow.playAgain(),
      () => flow.openSettings(),
      () => flow.newVideo(),
    ]) {
      create();
      await prepared();
      await flow.startRound({ ...DEFAULT_ROUND_CHOICE, players: 2 });
      finish(roundEventSamples.finished[1]!);
      expect(hasPoses()).toBe(true);
      await leave();
      await settle();
      expect(flow.screen.name).not.toBe("results");
      expect(hasPoses()).toBe(false);
    }
  });

  it("has no best moment after a stopped round", async () => {
    await inRound();
    engine.emitRoundEvent(roundEventSamples.stopped[0]!);
    expect(JSON.stringify(flow.screen)).not.toContain("playerPoses");
  });

  it("tells the players apart by zone in the results of a round by zone", async () => {
    await inRound();
    finish(roundEventSamples.finished[0]!);
    expect(screen("results").bibs).toBeNull();
  });

  it("goes back to the ready screen when stopped", async () => {
    await inRound();
    await flow.stopRound();
    expect(screen("ready").stopped).toBe(true);
    expect(engine.isRoundRunning).toBe(false);
    expect(video.calls.slice(-2)).toEqual(["pause", "rewind"]);
  });

  it("goes back to the ready screen when stopping fails", async () => {
    await inRound();
    engine.failNext("stop_round", "internal");
    await flow.stopRound();
    expect(screen("ready").error).toBe("internal");
  });

  it("goes back to the ready screen with the error when the round cannot start", async () => {
    for (const code of ["cameraNotFound", "cameraUnavailable", "noDanceSegment", "invalidTrim"] as const) {
      create();
      await prepared();
      engine.failNext("start_round", code);
      await flow.startRound({ ...DEFAULT_ROUND_CHOICE, trimEnd: "1:00" });
      const ready = screen("ready");
      expect(ready.error).toBe(code);
      expect(ready.setup.choice.trimEnd).toBe("1:00");
      expect(video.calls.at(-1)).toBe("rewind");
    }
  });

  it("tells the teacher when the camera stalls or fails, without stopping", async () => {
    await inRound();
    engine.emitRoundEvent({ type: "cameraStalled" });
    expect(screen("round").round.camera.kind).toBe("stalled");
    engine.emitRoundEvent(roundEventSamples.cameraFailed[0]!);
    expect(screen("round").round.camera).toEqual({ kind: "failed", code: "cameraFailed" });
    expect(engine.isRoundRunning).toBe(true);
  });

  it("notifies on live poses, touching the players only when one of them shows up", async () => {
    await inRound();
    const before = screen("round").round.players;
    expect(before[0]!.present).toBe(false);
    engine.emitRoundEvent(roundEventSamples.livePoses[0]!);
    expect(screen("round").round.people).toHaveLength(2);
    const seen = screen("round").round.players;
    expect(seen[0]!.present).toBe(true);
    engine.emitRoundEvent(roundEventSamples.livePoses[0]!);
    expect(screen("round").round.players).toBe(seen);
  });

  it("reports that a round runs only on the round screen", async () => {
    expect(flow.isRoundRunning).toBe(false);
    await inRound();
    expect(flow.isRoundRunning).toBe(true);
    await flow.stopRound();
    expect(flow.isRoundRunning).toBe(false);
  });
});

describe("the pause menu", () => {
  /** A round that plays: the countdown is over and the video plays. */
  async function playing(): Promise<void> {
    await inRound();
    engine.emitRoundEvent({ type: "countdownFinished" });
    expect(video.paused).toBe(false);
  }

  function pause(): Screen & { name: "round" } {
    return screen("round");
  }

  it("opens on pause, pausing the video, which the engine follows", async () => {
    await playing();
    flow.pauseRound();
    expect(pause().pause).toEqual({ kind: "menu", confirmingQuit: false });
    expect(video.calls.at(-1)).toBe("pause");
    expect(video.paused).toBe(true);
    // Pausing again changes nothing.
    flow.pauseRound();
    expect(video.calls.filter((call) => call === "pause")).toHaveLength(1);
  });

  it("opens on Space or Escape while the round plays", async () => {
    await playing();
    expect(flow.pressPauseKey("escape", false)).toBe(true);
    expect(pause().pause?.kind).toBe("menu");
    create();
    await playing();
    expect(flow.pressPauseKey("space", true)).toBe(true);
    expect(pause().pause?.kind).toBe("menu");
  });

  it("resumes after a 3-2-1 countdown, with the video paused until its end", async () => {
    await playing();
    flow.pauseRound();
    engine.emitRoundEvent({ type: "paused" });
    flow.resumeRound();
    expect(pause().pause).toEqual({ kind: "resuming", secondsLeft: 3 });
    expect([...timers.pending.values()].map((timer) => timer.ms)).toEqual([RESUME_STEP_MS]);
    timers.runPending();
    expect(pause().pause).toEqual({ kind: "resuming", secondsLeft: 2 });
    timers.runPending();
    expect(pause().pause).toEqual({ kind: "resuming", secondsLeft: 1 });
    expect(video.paused).toBe(true);
    timers.runPending();
    expect(pause().pause).toBeNull();
    expect(video.calls.at(-1)).toBe("resume");
    expect(video.paused).toBe(false);
    expect(timers.pending.size).toBe(0);
  });

  it("resumes from the menu on Escape, and lets Space press the focused button", async () => {
    await playing();
    flow.pauseRound();
    expect(flow.pressPauseKey("space", true)).toBe(false);
    expect(pause().pause?.kind).toBe("menu");
    expect(flow.pressPauseKey("escape", true)).toBe(true);
    expect(pause().pause?.kind).toBe("resuming");
  });

  it("goes back to the menu when a pause key stops the resume countdown", async () => {
    await playing();
    flow.pauseRound();
    flow.resumeRound();
    timers.runPending();
    expect(flow.pressPauseKey("space", false)).toBe(true);
    expect(pause().pause).toEqual({ kind: "menu", confirmingQuit: false });
    expect(timers.pending.size).toBe(0);
    expect(video.paused).toBe(true);
  });

  it("asks before quitting, and stays paused when the teacher says no", async () => {
    await playing();
    flow.pauseRound();
    flow.askToQuit();
    expect(pause().pause).toEqual({ kind: "menu", confirmingQuit: true });
    // Resuming needs an answer first.
    flow.resumeRound();
    await flow.restartRound();
    expect(pause().pause).toEqual({ kind: "menu", confirmingQuit: true });
    expect(flow.pressPauseKey("escape", false)).toBe(true);
    expect(pause().pause).toEqual({ kind: "menu", confirmingQuit: false });
    expect(engine.isRoundRunning).toBe(true);
  });

  it("quits to the ready screen once the teacher confirms, the round's scores lost", async () => {
    await playing();
    engine.emitRoundEvent(judged("perfect", 100));
    flow.pauseRound();
    await flow.quitRound();
    // Not without confirming.
    expect(engine.isRoundRunning).toBe(true);
    flow.askToQuit();
    await flow.quitRound();
    expect(screen("ready").stopped).toBe(true);
    expect(engine.isRoundRunning).toBe(false);
    expect(screens).not.toContain("results");
  });

  it("goes back to the ready screen with the error when quitting fails", async () => {
    await playing();
    flow.pauseRound();
    flow.askToQuit();
    engine.failNext("stop_round", "internal");
    await flow.quitRound();
    expect(screen("ready").error).toBe("internal");
  });

  it("restarts the round from the start with the same choices", async () => {
    await prepared();
    await flow.startRound({ ...DEFAULT_ROUND_CHOICE, players: 2, names: ["Anna", "", "", ""] });
    engine.emitRoundEvents([{ type: "countdownFinished" }, judged("perfect", 100)]);
    const first = pause().roundId;
    flow.pauseRound();
    await flow.restartRound();
    const round = pause();
    expect(round.roundId).toBe(first + 1);
    expect(round.pause).toBeNull();
    expect(round.stopping).toBe(false);
    expect(round.round.phase).toBe("countdown");
    expect(round.round.players.map((player) => player.scorecard.score)).toEqual([0, 0]);
    expect(round.names[0]).toBe("Anna");
    expect(engine.calls.filter((call) => call.command === "stop_round")).toHaveLength(1);
    const starts = engine.calls.filter((call) => call.command === "start_round");
    expect(starts).toHaveLength(2);
    expect(starts[1]).toEqual(starts[0]);
    expect(video.calls.slice(-2)).toEqual(["pause", "rewind"]);
    // Straight from one round to the next, never by the ready screen.
    expect(screens).toEqual(["preparing", "ready", "round"]);
  });

  it("restarts without any best moment, and replays only the restarted round's", async () => {
    await prepared();
    await flow.startRound({ ...DEFAULT_ROUND_CHOICE, players: 2 });
    engine.emitRoundEvents([{ type: "countdownFinished" }, judged("perfect", 100)]);
    flow.pauseRound();
    await flow.restartRound();
    expect(JSON.stringify(flow.screen)).not.toContain("playerPoses");
    const restarted = roundEventSamples.finished[1]!;
    engine.emitRoundEvent({ type: "countdownFinished" });
    finish(restarted);
    expect(screen("results").bestMoments).toEqual(restarted.bestMoments);
  });

  it("restarts also when the engine says it stopped only after answering", async () => {
    await playing();
    const stop = engine.stopRound.bind(engine);
    let late: (() => void) | undefined;
    engine.stopRound = () => {
      engine.calls.push({ command: "stop_round" });
      late = () => void stop();
      return Promise.resolve();
    };
    flow.pauseRound();
    const restarting = flow.restartRound();
    expect(pause().stopping).toBe(true);
    // The engine has not told the channel yet: a new round would be refused while it runs.
    engine.stopRound = stop;
    late?.();
    await restarting;
    expect(pause().round.phase).toBe("countdown");
    expect(pause().pause).toBeNull();
  });

  it("goes back to the ready screen with the error when restarting fails to stop", async () => {
    await playing();
    flow.pauseRound();
    engine.failNext("stop_round", "internal");
    await flow.restartRound();
    expect(screen("ready").error).toBe("internal");
  });

  it("goes back to the ready screen with the error when the restarted round cannot start", async () => {
    await playing();
    flow.pauseRound();
    engine.failNext("start_round", "cameraUnavailable");
    await flow.restartRound();
    expect(screen("ready").error).toBe("cameraUnavailable");
  });

  it("ignores the menu while the round is being stopped", async () => {
    await playing();
    flow.pauseRound();
    const stop = engine.stopRound.bind(engine);
    let release: (() => void) | undefined;
    engine.stopRound = () =>
      new Promise<void>((resolve) => {
        release = () => void stop().then(resolve);
      });
    const restarting = flow.restartRound();
    flow.resumeRound();
    flow.askToQuit();
    await flow.restartRound();
    expect(flow.pressPauseKey("escape", false)).toBe(false);
    expect(pause().pause).toEqual({ kind: "menu", confirmingQuit: false });
    release?.();
    await restarting;
    expect(pause().round.phase).toBe("countdown");
  });

  it("can pause during the countdown, and then starts the video only on resume", async () => {
    await inRound();
    engine.emitRoundEvent({ type: "countdownTick", secondsLeft: 2 });
    flow.pauseRound();
    expect(video.calls.at(-1)).toBe("rewind");
    engine.emitRoundEvent({ type: "countdownFinished" });
    expect(video.calls).not.toContain("playFromStart");
    expect(video.paused).toBe(true);
    flow.resumeRound();
    timers.runPending();
    timers.runPending();
    timers.runPending();
    expect(video.calls.at(-1)).toBe("resume");
  });

  it("leaves the start of the video to the countdown's end when resumed before it", async () => {
    await inRound();
    engine.emitRoundEvent({ type: "countdownTick", secondsLeft: 3 });
    flow.pauseRound();
    flow.resumeRound();
    timers.runPending();
    timers.runPending();
    timers.runPending();
    expect(pause().pause).toBeNull();
    expect(video.calls).not.toContain("resume");
    engine.emitRoundEvent({ type: "countdownFinished" });
    expect(video.calls.at(-1)).toBe("playFromStart");
  });

  it("forgets the resume countdown when the round finishes meanwhile", async () => {
    await playing();
    flow.pauseRound();
    flow.resumeRound();
    finish(roundEventSamples.finished[0]!);
    expect(screen("results")).toBeDefined();
    expect(timers.pending.size).toBe(0);
  });

  it("cannot pause a round that is over, nor resume one that is not paused", async () => {
    await playing();
    flow.resumeRound();
    flow.backToPauseMenu();
    flow.askToQuit();
    expect(pause().pause).toBeNull();
    expect(video.calls).not.toContain("pause");
  });

  it("asks for a tap when the browser refuses to play the video after the resume countdown", async () => {
    await playing();
    flow.pauseRound();
    flow.resumeRound();
    video.resume = () => {
      video.calls.push("resume");
      return Promise.reject(Object.assign(new Error("autoplay"), { name: "NotAllowedError" }));
    };
    timers.runPending();
    timers.runPending();
    timers.runPending();
    await settle();
    expect(pause().pause).toBeNull();
    expect(pause().needsTap).toBe(true);
  });

  it("waits for the teacher to resume instead of asking for a tap to play", async () => {
    await inRound();
    video.playFailure = Object.assign(new Error("autoplay"), { name: "NotAllowedError" });
    engine.emitRoundEvent({ type: "countdownFinished" });
    await settle();
    expect(pause().needsTap).toBe(true);
    flow.pauseRound();
    expect(pause().needsTap).toBe(false);
    flow.tapToPlay();
    expect(video.calls).not.toContain("resume");
  });
});

describe("after the results", () => {
  async function results(): Promise<void> {
    await inRound();
    finish(roundEventSamples.finished[0]!);
  }

  it("dances again with the same choices", async () => {
    await prepared();
    await flow.startRound({ ...DEFAULT_ROUND_CHOICE, players: 2 });
    finish(roundEventSamples.finished[0]!);
    await flow.playAgain();
    expect(screen("round").setup.choice.players).toBe(2);
    expect(engine.calls.filter((call) => call.command === "start_round")).toHaveLength(2);
    expect(screen("round").round.players[0]!.scorecard.score).toBe(0);
  });

  it("opens the settings on the ready screen", async () => {
    await results();
    flow.openSettings();
    expect(screen("ready").stopped).toBe(false);
  });

  it("starts over with a new video", async () => {
    await results();
    await flow.newVideo();
    expect(screen("home").url).toBe("");
  });

  it("ignores actions of other screens", async () => {
    await results();
    flow.pauseRound();
    flow.resumeRound();
    flow.askToQuit();
    flow.backToPauseMenu();
    await flow.quitRound();
    await flow.restartRound();
    expect(flow.pressPauseKey("escape", false)).toBe(false);
    flow.tapToPlay();
    await flow.stopRound();
    await flow.cancelPreparation();
    await flow.prepare("https://example.org/x");
    await flow.reloadCameras();
    expect(screen("results")).toBeDefined();
    flow.openSettings();
    await flow.playAgain();
    expect(screen("ready")).toBeDefined();
  });
});

describe("player names", () => {
  const named = { ...DEFAULT_ROUND_CHOICE, players: 3, names: ["  Anna ", "", "Leo 🦁", "Sara"] };

  it("carries the names of the players who dance to the round and the results", async () => {
    await prepared();
    await flow.startRound(named);
    expect(screen("round").names).toEqual(["Anna", null, "Leo 🦁"]);
    finish(roundEventSamples.finished[1]!);
    expect(screen("results").names).toEqual(["Anna", null, "Leo 🦁"]);
  });

  it("never sends the names to the engine", async () => {
    await prepared();
    await flow.startRound(named);
    expect(engine.calls.at(-1)).toEqual({ command: "start_round", request: { players: 3 } });
    expect(JSON.stringify(engine.calls)).not.toContain("Anna");
  });

  it("gives nobody a name when nothing was typed", async () => {
    await inRound();
    expect(screen("round").names).toEqual([null]);
  });

  it("refuses a name that is too long, without asking the engine, keeping what was typed", async () => {
    await prepared();
    const tooLong = { ...named, names: ["Anna", "x".repeat(21), "", ""] };
    await flow.startRound(tooLong);
    const ready = screen("ready");
    expect(ready.error).toBe("nameTooLong");
    expect(ready.setup.choice.names).toEqual(tooLong.names);
    expect(engine.calls.some((call) => call.command === "start_round")).toBe(false);
  });

  it("explains unreadable times before names", async () => {
    await prepared();
    await flow.startRound({ ...named, names: ["x".repeat(21)], trimStart: "soon" });
    expect(screen("ready").error).toBe("trimText");
  });

  it("keeps the names for the next round and after changing players", async () => {
    await prepared();
    await flow.startRound(named);
    finish(roundEventSamples.finished[1]!);
    await flow.playAgain();
    expect(screen("round").names).toEqual(["Anna", null, "Leo 🦁"]);
    finish(roundEventSamples.finished[1]!);
    flow.openSettings();
    expect(screen("ready").setup.choice.names).toEqual(named.names);
  });

  it("starts the next video with the same players, names and camera, but no dance trim", async () => {
    await prepared();
    await flow.startRound({ ...named, cameraIndex: 1, identification: "bibs", trimEnd: "1:00" });
    finish(roundEventSamples.finished[1]!);
    await flow.newVideo();
    await prepared();
    const { choice } = screen("ready").setup;
    expect(choice.names).toEqual(named.names);
    expect(choice.players).toBe(3);
    expect(choice.identification).toBe("bibs");
    expect(choice.cameraIndex).toBe(1);
    expect(choice.trimEnd).toBe("");
  });

  it("starts the first video with nobody named", async () => {
    await prepared();
    expect(screen("ready").setup.choice).toEqual({ ...DEFAULT_ROUND_CHOICE, cameraIndex: 0 });
  });

  it("forgets the names of a round that could not start for the next video", async () => {
    await prepared();
    await flow.startRound({ ...named, names: ["x".repeat(21), "", "", ""] });
    await flow.newVideo();
    await prepared();
    expect(screen("ready").setup.choice.names).toEqual(DEFAULT_ROUND_CHOICE.names);
  });
});

describe("each player following their own dancer", () => {
  beforeEach(() => create());

  /** Prepares the sample video, whose kept dancer line-up is `dancerLineup`. */
  async function preparedWithLineup(dancerLineup: number[] | null): Promise<void> {
    const preparing = flow.prepare("https://www.youtube.com/watch?v=abcdefghijk");
    engine.finishPreparation({ ...samplePreparedChoreography(), dancerLineup });
    await preparing;
  }

  it("starts a video with the dancer line-up the engine kept for it", async () => {
    await preparedWithLineup([3, 0]);
    expect(screen("ready").setup.choice.dancers).toEqual([3, 0]);
  });

  it("starts a video unchosen without a kept line-up, as an old cast, for the default to apply", async () => {
    await preparedWithLineup(null);
    expect(screen("ready").setup.choice.dancers).toBeNull();
  });

  it("starts a video where everyone follows the same dancer when the kept line-up gives them all one", async () => {
    await preparedWithLineup([3, 3]);
    expect(screen("ready").setup.choice.dancers).toBe("same");
  });

  it("starts a video without a kept line-up whose dancers are no candidates", async () => {
    await preparedWithLineup([3, 42]);
    expect(screen("ready").setup.choice.dancers).toBeNull();
  });

  it("never takes one video's line-up to the next", async () => {
    await preparedWithLineup([3, 0]);
    await flow.startRound({ ...screen("ready").setup.choice, players: 2 });
    finish(roundEventSamples.finished[1]!);
    await flow.newVideo();
    await preparedWithLineup(null);
    const { choice } = screen("ready").setup;
    expect(choice.players).toBe(2);
    expect(choice.dancers).toBeNull();
  });

  it("starts a round where each player follows their dancer, and says so in the results", async () => {
    await preparedWithLineup(null);
    await flow.startRound({ ...DEFAULT_ROUND_CHOICE, players: 2, dancers: [0, 3] });
    expect(engine.calls.at(-1)).toEqual({
      command: "start_round",
      request: { players: 2, dancers: [0, 3] },
    });
    expect(screen("round").dancers).toEqual([0, 3]);
    finish(roundEventSamples.finished[1]!);
    expect(screen("results").dancers).toEqual([0, 3]);
  });

  it("tells the results which players rested all round, as the engine said", async () => {
    await preparedWithLineup(null);
    engine.roundStarted = { ...engine.roundStarted, restingPlayers: [1] };
    await flow.startRound({ ...DEFAULT_ROUND_CHOICE, players: 2, dancers: [0, 3], trimStart: "1:00" });
    finish(roundEventSamples.finished[1]!);
    expect(screen("results").resting).toEqual([1]);
  });

  it("has no resting players on the results when everyone danced", async () => {
    await preparedWithLineup(null);
    await flow.startRound({ ...DEFAULT_ROUND_CHOICE, players: 2, dancers: [0, 3] });
    finish(roundEventSamples.finished[1]!);
    expect(screen("results").resting).toEqual([]);
  });

  it("asks the engine to keep that everyone follows the reference dancer, without different parts", async () => {
    for (const dancers of [[3, 3], "same"] as const) {
      await preparedWithLineup(null);
      await flow.startRound({ ...DEFAULT_ROUND_CHOICE, players: 2, dancers });
      expect(engine.calls.at(-1)).toEqual({ command: "start_round", request: { players: 2, dancers: [3, 3] } });
      finish(roundEventSamples.finished[1]!);
      expect(screen("results").dancers).toEqual([3, 3]);
      await flow.newVideo();
    }
  });

  it("logs the problems met remembering the line-up, and plays on", async () => {
    await preparedWithLineup(null);
    engine.roundStarted = {
      ...engine.roundStarted,
      storeProblems: ["the choreography storage is not available: disk full"],
    };
    await flow.startRound({ ...DEFAULT_ROUND_CHOICE, players: 2, dancers: [0, 3] });
    expect(logged).toContain("choreography store problems");
    expect(screen("round").started).not.toBeNull();
  });

  it("logs nothing when the line-up was remembered", async () => {
    await preparedWithLineup(null);
    await flow.startRound({ ...DEFAULT_ROUND_CHOICE, players: 2, dancers: [0, 3] });
    expect(logged).not.toContain("choreography store problems");
  });
});
