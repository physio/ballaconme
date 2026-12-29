/**
 * A pretend engine for trying the UI in a browser without the Rust side or a camera: open the
 * development server with `?demo`. It fakes a preparation and a round with random judgements and
 * a waving skeleton. With several players, player 2 walks away for a few moves and comes back,
 * and players 3 and 4 never show up, so that their slots stay waiting. Like the engine, it follows
 * the playback reports: a pause stops the moves until the video plays again, so that the pause
 * menu can be tried. It is only loaded in development builds.
 */

import type {
  AnalysisOrigin,
  BestMoment,
  CameraInfo,
  CandidateSnapshot,
  CandidatesChanged,
  ChoreographyLibrary,
  ColleaguesServer,
  CommunityDances,
  ConnectColleaguesServerRequest,
  DeleteChoreographyRequest,
  JoinCandidatesRequest,
  Judgement,
  Keypoint,
  ListCommunityDancesRequest,
  LoadCandidateSnapshotRequest,
  LoadCommunityThumbnailRequest,
  LoadVideoThumbnailRequest,
  Person,
  PlaybackCacheEmptied,
  PlaybackReport,
  PreparationProgress,
  PrepareChoreographyRequest,
  PreparedChoreography,
  ReanalyseChoreographyRequest,
  ReferenceDancerSelected,
  ReferenceMirroringSelected,
  RoundEvent,
  RoundStarted,
  Scorecard,
  SelectReferenceDancerRequest,
  SelectReferenceMirroringRequest,
  SeparateCandidateRequest,
  SetAnalysisSharingRequest,
  StartRoundRequest,
  VideoThumbnail,
} from "../ipc/contract";
import { commandSamples, roundEventSamples } from "../ipc/contract.fixtures";

/** The app version the demo's game menu shows: fixed, and plainly not a release's. */
export const DEMO_APP_VERSION = "0.1.0-demo";
import { EngineError, type Engine } from "../ipc/engine";
import { SimulatedJoins, type SimulatedCandidates } from "../ipc/simulated-joins";
import type { Random } from "../feedback/emoji";
import { playerCount } from "../flow/round-choice";
import { DemoColleagues } from "./demo-colleagues";

/** The timers the demo runs on, replaceable in tests. */
export interface DemoTimers {
  setInterval(callback: () => void, ms: number): unknown;
  clearInterval(handle: unknown): void;
}

/** The browser's own timers. */
export const BROWSER_TIMERS: DemoTimers = {
  setInterval: (callback, ms) => globalThis.setInterval(callback, ms),
  clearInterval: (handle) => globalThis.clearInterval(handle as ReturnType<typeof setInterval>),
};

/** The points each judgement adds, as in the domain. */
export const DEMO_POINTS: Readonly<Record<Judgement, number>> = {
  perfect: 100,
  good: 70,
  ok: 40,
  miss: 0,
};

/** How many moves a demo round has. */
export const DEMO_MOVES = 24;

/** The moves that are always missed, so that the miss run shows. */
const FORCED_MISSES = new Set([8, 9, 10]);

/** The moves during which player 2 is away, so that their slot waits and they come back. */
const AWAY_MOVES = new Set([13, 14, 15, 16]);

/**
 * Whether the demo camera sees the player of index `player` during move `move` (a negative move
 * before the first one): player 1 always, player 2 except while away, players 3 and 4 never.
 */
export function demoSeen(player: number, move: number): boolean {
  if (player === 0) {
    return true;
  }
  return player === 1 && !AWAY_MOVES.has(move);
}

/** A judgement drawn at random: mostly good ones. */
export function demoJudgement(random: number): Judgement {
  if (random < 0.3) return "perfect";
  if (random < 0.6) return "good";
  if (random < 0.8) return "ok";
  return "miss";
}

/** The scorecard after `judgement`, following the domain's streak rule. */
export function nextScorecard(card: Scorecard, judgement: Judgement): Scorecard {
  const streak = judgement === "perfect" || judgement === "good" ? card.streak + 1 : 0;
  return {
    ...card,
    score: card.score + DEMO_POINTS[judgement],
    streak,
    bestStreak: Math.max(card.bestStreak, streak),
    judgedMoves: card.judgedMoves + 1,
  };
}

/** The scorecard after an unseen move: no points, the streak as it is. */
export function unseenScorecard(card: Scorecard): Scorecard {
  return { ...card, unseenMoves: card.unseenMoves + 1 };
}

/** The sample people of one player and of two players, each with a bystander. */
const ONE_PLAYER: readonly Person[] = roundEventSamples.livePoses[0]?.people ?? [];
const TWO_PLAYERS: readonly Person[] = roundEventSamples.livePoses[2]?.people ?? [];

/** The sample people of a round of `players`: the samples hold two players at most. */
export function demoPeople(players: number): readonly Person[] {
  return players > 1 ? TWO_PLAYERS : ONE_PLAYER;
}

/**
 * The demo people of a round of `players` at `secs`, during move `move` (negative before the
 * first): the sample poses with waving arms, without the players the camera does not see.
 */
export function wavingPeople(secs: number, players = 1, move = -1): Person[] {
  const wave = Math.sin(secs * Math.PI * 2 * 0.8);
  const lift: Record<number, number> = { 7: 0.08, 8: 0.08, 9: 0.2, 10: 0.2 };
  const seen = demoPeople(players).filter(
    (person) => person.player === null || demoSeen(person.player, move),
  );
  return seen.map((person) => ({
    player: person.player,
    keypoints: person.keypoints.map(
      (keypoint, index): Keypoint => ({
        ...keypoint,
        y: keypoint.y - (lift[index] ?? 0) * (index % 2 === 0 ? -wave : wave),
      }),
    ),
  }));
}

/**
 * The best moments of a demo round: the waving pose, the player's a little late, for every
 * player who was judged on a move.
 */
export function demoBestMoments(cards: readonly Scorecard[]): BestMoment[] {
  const players = cards.length;
  return cards
    .filter((card) => card.judgedMoves > 0)
    .map((card) => {
      const dancerOf = (secs: number) => wavingPeople(secs, players)[0]!;
      const playerOf = (secs: number) =>
        wavingPeople(secs - 0.2, players).find((person) => person.player === card.player) ??
        dancerOf(secs - 0.2);
      const times = (from: number, to: number) =>
        Array.from({ length: Math.round((to - from) * 10) }, (_, step) => from + step / 10);
      return {
        player: card.player,
        move: { index: 5, startSecs: 5, endSecs: 6 },
        judgement: card.player === 0 ? "perfect" : "good",
        mirroring: "mirrored",
        referencePoses: times(5, 6).map((secs) => ({ timestampSecs: secs, keypoints: dancerOf(secs).keypoints })),
        playerPoses: times(5, 6.5).map((secs) => ({ timestampSecs: secs, keypoints: playerOf(secs).keypoints })),
      };
    });
}

/** The demo preparation's steps, 200 ms each: the video fetched after a 2 s download. */
const DEMO_FETCHED_STEP = 11;
/** The pose models until this step, then the study until the next. */
const DEMO_STUDY_START_STEP = 14;
const DEMO_STUDY_END_STEP = 74;
/** A colleague's analysis downloads in this many steps. */
const DEMO_SHARED_STEPS = 5;
/** The size of a colleague's analysis: 256 KB, about a 3-minute video. */
const DEMO_SHARED_BYTES = 262_144;

/** The size the demo gives a video it puts in the playback cache: 73 MB, about a 3-minute video. */
const DEMO_VIDEO_BYTES = 73_400_320;

/** A pretend engine for the demo. */
export class DemoEngine implements Engine {
  private preparation: { timer: unknown; reject: (error: EngineError) => void } | undefined;
  private round:
    | {
        timer: unknown;
        onEvent: (event: RoundEvent) => void;
        cards: Scorecard[];
        /** Tenths of a second of the round, but for the paused ones after the countdown. */
        ticks: number;
        /** Whether the video was paused after the countdown, which holds the moves back. */
        paused: boolean;
      }
    | undefined;
  /**
   * The demo's choreography library: the sample entries, until the teacher deletes them, the
   * video of each round started dated and moved first, as the engine lists it.
   */
  private library: ChoreographyLibrary = structuredClone(
    commandSamples.list_choreographies.results[0]!,
  );
  /** The candidates of the sample choreography, as the teacher joins and separates them. */
  private shown: SimulatedCandidates = {
    candidates: structuredClone(commandSamples.prepare_choreography.results[0]!.candidates),
    referenceDancer: commandSamples.prepare_choreography.results[0]!.referenceDancer,
  };
  private readonly joins = new SimulatedJoins();

  constructor(
    private readonly random: Random = Math.random,
    private readonly timers: DemoTimers = BROWSER_TIMERS,
    private readonly now: () => number = Date.now,
    private readonly colleagues: DemoColleagues = new DemoColleagues(),
  ) {}

  /**
   * Prepares the sample choreography. A video of the demo's library comes from its store: only
   * the download, as the engine does, and not even that when its video is in the playback
   * cache; any other address is downloaded, looked up on the pretend colleagues' server, and
   * studied when no colleague shared it.
   */
  prepareChoreography(
    request: PrepareChoreographyRequest,
    onProgress: (progress: PreparationProgress) => void,
  ): Promise<PreparedChoreography> {
    const stored = this.library.entries.find((entry) => entry.videoUrl === request.url.trim());
    return this.simulatePreparation(
      onProgress,
      (prepared) => ({ ...prepared, fromStore: stored !== undefined }),
      stored === undefined,
      stored !== undefined && stored.cachedBytes !== null,
      stored?.title,
      true,
    );
  }

  /** Prepares the sample choreography again, every choice carried over. */
  reanalyseChoreography(
    request: ReanalyseChoreographyRequest,
    onProgress: (progress: PreparationProgress) => void,
  ): Promise<PreparedChoreography> {
    if (!this.library.entries.some((entry) => entry.videoSourceId === request.videoSourceId)) {
      return Promise.reject(new EngineError("noChoreography", "the demo has no such entry"));
    }
    const cached = this.library.entries.some(
      (entry) => entry.videoSourceId === request.videoSourceId && entry.cachedBytes !== null,
    );
    return this.simulatePreparation(onProgress, (prepared) => ({
      ...prepared,
      fromStore: false,
      carriedOver: { referenceDancer: true, joinsKept: 0, joinsDropped: 0, playerDancersDropped: 0 },
    }), true, cached);
  }

  /**
   * Simulates a preparation, a step every 200 ms: the download (2 s, none for a `cached` video),
   * the video fetched, then, when it `studies` the video, the pose models (0.6 s) and the study
   * (12 s, long enough for the loading screen to tell the time left). When it `asksColleagues`,
   * the pretend colleagues' server is looked up first (0.4 s): a colleague's analysis downloads
   * (1 s) instead of the study.
   */
  private simulatePreparation(
    onProgress: (progress: PreparationProgress) => void,
    answer: (prepared: PreparedChoreography) => PreparedChoreography,
    studies = true,
    cached = false,
    videoTitle?: string | null,
    asksColleagues = false,
  ): Promise<PreparedChoreography> {
    if (this.preparation || this.round) {
      return Promise.reject(new EngineError("busy", "the demo is busy"));
    }
    const sample = commandSamples.prepare_choreography.results[0]!;
    // A library video keeps its own title; any other is the sample's.
    const title =
      videoTitle !== undefined
        ? videoTitle
        : (this.library.entries.find((entry) => entry.videoSourceId === sample.videoSourceId)?.title ?? null);
    const script: PreparationProgress[] = [];
    if (!cached) {
      for (let step = 1; step < DEMO_FETCHED_STEP; step += 1) {
        script.push({ type: "downloading", downloadedBytes: step * 2097152, totalBytes: 20971520 });
      }
    }
    // The demo has no thumbnail: the loading screen shows its empty frame.
    script.push({ type: "videoFetched", title, thumbnail: null });
    let origin: AnalysisOrigin = studies ? "extracted" : "store";
    const lookup = studies && asksColleagues ? this.colleagues.lookup() : "skipped";
    if (lookup !== "skipped") {
      script.push({ type: "lookingUpSharedAnalysis" }, { type: "lookingUpSharedAnalysis" });
    }
    if (lookup === "shared") {
      origin = "colleagues";
      for (let step = 1; step <= DEMO_SHARED_STEPS; step += 1) {
        const totalBytes = DEMO_SHARED_BYTES;
        script.push({
          type: "downloadingSharedAnalysis",
          downloadedBytes: (step * totalBytes) / DEMO_SHARED_STEPS,
          totalBytes,
        });
      }
    } else if (studies) {
      for (let step = DEMO_FETCHED_STEP; step < DEMO_STUDY_START_STEP; step += 1) {
        script.push({ type: "preparingPoseModels" });
      }
      for (let step = DEMO_STUDY_START_STEP + 1; step <= DEMO_STUDY_END_STEP; step += 1) {
        const studied = (step - DEMO_STUDY_START_STEP) / (DEMO_STUDY_END_STEP - DEMO_STUDY_START_STEP);
        script.push({ type: "extracting", reachedSecs: studied * 180, durationSecs: 180 });
      }
    }
    return new Promise((resolve, reject) => {
      let step = 0;
      const timer = this.timers.setInterval(() => {
        const progress = script[step];
        step += 1;
        if (progress) {
          onProgress(progress);
          return;
        }
        this.timers.clearInterval(timer);
        this.preparation = undefined;
        // The demo has no video file: the screen stays dark behind the overlays.
        const prepared = structuredClone(sample);
        this.joins.clear();
        this.shown = { candidates: prepared.candidates, referenceDancer: prepared.referenceDancer };
        resolve(answer({ ...prepared, videoPath: "", analysisOrigin: origin }));
      }, 200);
      this.preparation = { timer, reject };
    });
  }

  cancelPreparation(): Promise<void> {
    const preparation = this.preparation;
    if (preparation) {
      this.timers.clearInterval(preparation.timer);
      this.preparation = undefined;
      preparation.reject(new EngineError("cancelled", "the demo preparation was cancelled"));
    }
    return Promise.resolve();
  }

  selectReferenceDancer(request: SelectReferenceDancerRequest): Promise<ReferenceDancerSelected> {
    this.shown = { ...this.shown, referenceDancer: request.trackId };
    const sample = structuredClone(commandSamples.select_reference_dancer.results[0]!);
    return Promise.resolve({ ...sample, referenceDancer: request.trackId });
  }

  selectReferenceMirroring(
    request: SelectReferenceMirroringRequest,
  ): Promise<ReferenceMirroringSelected> {
    return Promise.resolve({ mirroring: request.mirroring, storeProblems: [] });
  }

  /** Joins candidates of the sample choreography, simulated. */
  joinCandidates(request: JoinCandidatesRequest): Promise<CandidatesChanged> {
    return this.changeCandidates((shown) =>
      this.joins.join(shown.candidates, request.trackIds, shown.referenceDancer),
    );
  }

  /** Separates a joined candidate of the sample choreography, simulated. */
  separateCandidate(request: SeparateCandidateRequest): Promise<CandidatesChanged> {
    return this.changeCandidates((shown) =>
      this.joins.separate(shown.candidates, request.trackId, shown.referenceDancer),
    );
  }

  private changeCandidates(
    change: (shown: SimulatedCandidates) => SimulatedCandidates | undefined,
  ): Promise<CandidatesChanged> {
    const changed = change(this.shown);
    if (changed === undefined) {
      return Promise.reject(new EngineError("invalidRequest", "the demo cannot do that"));
    }
    this.shown = changed;
    const sample = commandSamples.prepare_choreography.results[0]!;
    return Promise.resolve({
      ...structuredClone(changed),
      danceSegments: structuredClone(sample.danceSegments),
      storeProblems: [],
    });
  }

  discardChoreography(): Promise<void> {
    return Promise.resolve();
  }

  listChoreographies(): Promise<ChoreographyLibrary> {
    return Promise.resolve(structuredClone(this.library));
  }

  /** The demo has no video thumbnails: the library draws the signature poses instead. */
  loadVideoThumbnail(_request: LoadVideoThumbnailRequest): Promise<VideoThumbnail> {
    return Promise.resolve({ dataUrl: null });
  }

  /** The demo has no video to cut candidate snapshots from: the picker draws skeletons. */
  loadCandidateSnapshot(_request: LoadCandidateSnapshotRequest): Promise<CandidateSnapshot> {
    return Promise.resolve({ dataUrl: null, highlight: null });
  }

  deleteChoreography(request: DeleteChoreographyRequest): Promise<void> {
    const deleted = this.library.entries.find((entry) => entry.videoSourceId === request.videoSourceId);
    this.library = {
      ...this.library,
      entries: this.library.entries.filter((entry) => entry.videoSourceId !== request.videoSourceId),
      playbackCacheBytes: Math.max(0, this.library.playbackCacheBytes - (deleted?.cachedBytes ?? 0)),
    };
    return Promise.resolve();
  }

  /** Empties the demo's pretend playback cache: no entry is ready any more. */
  emptyPlaybackCache(): Promise<PlaybackCacheEmptied> {
    const freedBytes = this.library.playbackCacheBytes;
    this.library = {
      ...this.library,
      entries: this.library.entries.map((entry) => ({ ...entry, cachedBytes: null })),
      playbackCacheBytes: 0,
    };
    return Promise.resolve({ freedBytes });
  }

  listCameras(): Promise<CameraInfo[]> {
    return Promise.resolve(structuredClone(commandSamples.list_cameras.results[0]!));
  }

  startRound(
    request: StartRoundRequest,
    onEvent: (event: RoundEvent) => void,
  ): Promise<RoundStarted> {
    if (this.preparation || this.round) {
      return Promise.reject(new EngineError("busy", "the demo is busy"));
    }
    const players = playerCount(request.players ?? 1);
    const tickMs = 100;
    let wallTicks = 0;
    const timer = this.timers.setInterval(() => this.tick((wallTicks += 1), tickMs), tickMs);
    const cards = Array.from({ length: players }, (_, player) => ({
      player,
      score: 0,
      streak: 0,
      bestStreak: 0,
      judgedMoves: 0,
      unseenMoves: 0,
    }));
    this.round = { timer, onEvent, cards, ticks: 0, paused: false };
    this.markDanced(commandSamples.prepare_choreography.results[0]!.videoSourceId);
    return Promise.resolve({ ...structuredClone(commandSamples.start_round.results[0]!), players });
  }

  /**
   * Dates the library entry `videoSourceId` as danced now, first in the library, its video in the
   * playback cache (of a sample size when it was not there yet).
   */
  private markDanced(videoSourceId: string): void {
    const entry = this.library.entries.find((shown) => shown.videoSourceId === videoSourceId);
    if (entry === undefined) {
      return;
    }
    const others = this.library.entries.filter((shown) => shown !== entry);
    const cachedBytes = entry.cachedBytes ?? DEMO_VIDEO_BYTES;
    this.library = {
      entries: [{ ...entry, lastDancedAt: this.now(), cachedBytes }, ...others],
      storeProblems: this.library.storeProblems,
      playbackCacheBytes: this.library.playbackCacheBytes + cachedBytes - (entry.cachedBytes ?? 0),
    };
  }

  /**
   * One step of the demo round: a pose every tick, the countdown and a move every second. While
   * paused, the poses go on but the round's own clock waits.
   */
  private tick(wallTicks: number, tickMs: number): void {
    const round = this.round;
    if (!round) {
      return;
    }
    round.onEvent({
      type: "livePoses",
      timestampSecs: null,
      latencySecs: 0,
      people: wavingPeople(
        (wallTicks * tickMs) / 1000,
        round.cards.length,
        Math.floor((round.ticks * tickMs) / 1000) - 4,
      ),
    });
    if (round.paused) {
      return;
    }
    round.ticks += 1;
    const ticks = round.ticks;
    if (ticks % 10 !== 0) {
      return;
    }
    const second = ticks / 10;
    if (second <= 3) {
      round.onEvent(second < 3 ? { type: "countdownTick", secondsLeft: 3 - second } : { type: "countdownFinished" });
      return;
    }
    const index = second - 4;
    if (index >= DEMO_MOVES) {
      this.end({
        type: "finished",
        scorecards: round.cards,
        bestMoments: demoBestMoments(round.cards),
      });
      return;
    }
    const move = { index, startSecs: index, endSecs: index + 1 };
    round.cards = round.cards.map((card) => {
      if (!demoSeen(card.player, index)) {
        const unseen = unseenScorecard(card);
        round.onEvent({ type: "moveUnseen", move, scorecard: unseen });
        return unseen;
      }
      // Player 1 always misses the forced moves, so that the miss run shows.
      const forced = card.player === 0 && FORCED_MISSES.has(index);
      const judgement = forced ? "miss" : demoJudgement(this.random());
      const next = nextScorecard(card, judgement);
      round.onEvent({
        type: "moveJudged",
        move,
        judgement,
        points: DEMO_POINTS[judgement],
        scorecard: next,
      });
      return next;
    });
  }

  private end(event: RoundEvent): void {
    const round = this.round;
    if (!round) {
      return;
    }
    this.timers.clearInterval(round.timer);
    this.round = undefined;
    round.onEvent(event);
  }

  /**
   * Follows the video as the engine does: a pause after the countdown pauses the round, and the
   * video playing again resumes it.
   */
  reportPlayback(report: PlaybackReport): Promise<void> {
    const round = this.round;
    if (round && round.ticks >= 30) {
      if (report.type === "paused" && !round.paused) {
        round.paused = true;
        round.onEvent({ type: "paused" });
      } else if (report.type === "playing" && round.paused) {
        round.paused = false;
        round.onEvent({ type: "resumed" });
      }
    }
    return Promise.resolve();
  }

  stopRound(): Promise<void> {
    if (this.round) {
      this.end({ type: "stopped", scorecards: this.round.cards });
    }
    return Promise.resolve();
  }

  getColleaguesServer(): Promise<ColleaguesServer> {
    return Promise.resolve(this.colleagues.get());
  }

  /** Connects to the pretend server after a second, as a real one would answer. */
  connectColleaguesServer(request: ConnectColleaguesServerRequest): Promise<ColleaguesServer> {
    return new Promise((resolve, reject) => {
      let waited = 0;
      const timer = this.timers.setInterval(() => {
        waited += 1;
        if (waited < 5) {
          return;
        }
        this.timers.clearInterval(timer);
        try {
          resolve(this.colleagues.connect(request.invitation));
        } catch (error) {
          reject(EngineError.from(error));
        }
      }, 200);
    });
  }

  disconnectColleaguesServer(): Promise<void> {
    this.colleagues.disconnect();
    return Promise.resolve();
  }

  setAnalysisSharing(request: SetAnalysisSharingRequest): Promise<ColleaguesServer> {
    try {
      return Promise.resolve(this.colleagues.setSharing(request.sharing));
    } catch (error) {
      return Promise.reject(EngineError.from(error));
    }
  }

  /** A page of the pretend community library after 0.4 s, as a server far away would answer. */
  listCommunityDances(request: ListCommunityDancesRequest): Promise<CommunityDances> {
    return new Promise((resolve) => {
      const timer = this.timers.setInterval(() => {
        this.timers.clearInterval(timer);
        resolve(
          this.colleagues.browse(request, (id) => this.library.entries.some((entry) => entry.videoSourceId === id)),
        );
      }, 400);
    });
  }

  /** The demo fetches nothing from the video site: every community tile shows its empty frame. */
  loadCommunityThumbnail(_request: LoadCommunityThumbnailRequest): Promise<VideoThumbnail> {
    return Promise.resolve({ dataUrl: null });
  }
}
