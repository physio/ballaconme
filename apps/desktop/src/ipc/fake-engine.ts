/**
 * A fake engine for UI tests: it records every command, answers with the contract samples,
 * and lets the test drive preparation progress and round events by hand.
 *
 * Unlike Tauri channels, it delivers events synchronously, inside the `emit…` call, so that a
 * test can check the UI right after emitting.
 */

import { commandSamples } from "./contract.fixtures";
import type {
  CameraInfo,
  CandidateSnapshot,
  CandidatesChanged,
  ChoreographyLibrary,
  ColleaguesServer,
  CommandName,
  CommunityDance,
  CommunityDances,
  ConnectColleaguesServerRequest,
  DeleteChoreographyRequest,
  ErrorCode,
  JoinCandidatesRequest,
  ListCommunityDancesRequest,
  LoadCandidateSnapshotRequest,
  LoadCommunityThumbnailRequest,
  LoadVideoThumbnailRequest,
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
} from "./contract";
import { EngineError, type Engine } from "./engine";
import { SimulatedJoins, type SimulatedCandidates } from "./simulated-joins";

/** A command the fake engine received, with its arguments. */
export type EngineCall =
  | { command: "prepare_choreography"; request: PrepareChoreographyRequest }
  | { command: "reanalyse_choreography"; request: ReanalyseChoreographyRequest }
  | { command: "cancel_preparation" }
  | { command: "select_reference_dancer"; request: SelectReferenceDancerRequest }
  | { command: "select_reference_mirroring"; request: SelectReferenceMirroringRequest }
  | { command: "join_candidates"; request: JoinCandidatesRequest }
  | { command: "separate_candidate"; request: SeparateCandidateRequest }
  | { command: "discard_choreography" }
  | { command: "list_choreographies" }
  | { command: "load_video_thumbnail"; request: LoadVideoThumbnailRequest }
  | { command: "load_candidate_snapshot"; request: LoadCandidateSnapshotRequest }
  | { command: "delete_choreography"; request: DeleteChoreographyRequest }
  | { command: "empty_playback_cache" }
  | { command: "list_cameras" }
  | { command: "start_round"; request: StartRoundRequest }
  | { command: "report_playback"; report: PlaybackReport }
  | { command: "stop_round" }
  | { command: "get_colleagues_server" }
  | { command: "connect_colleagues_server"; request: ConnectColleaguesServerRequest }
  | { command: "disconnect_colleagues_server" }
  | { command: "set_analysis_sharing"; request: SetAnalysisSharingRequest }
  | { command: "list_community_dances"; request: ListCommunityDancesRequest }
  | { command: "load_community_thumbnail"; request: LoadCommunityThumbnailRequest };

interface PendingPreparation {
  onProgress: (progress: PreparationProgress) => void;
  resolve: (prepared: PreparedChoreography) => void;
  reject: (error: EngineError) => void;
}

function sample<T>(value: T | undefined): T {
  if (value === undefined) {
    throw new Error("the contract fixtures lack a sample");
  }
  return structuredClone(value);
}

/** A sample prepared choreography, from the contract fixtures. */
export function samplePreparedChoreography(): PreparedChoreography {
  return sample(commandSamples.prepare_choreography.results[0]);
}

/**
 * A sample choreography analysed again, with the reference dancer and one join carried over,
 * from the contract fixtures.
 */
export function sampleReanalysedChoreography(): PreparedChoreography {
  return sample(commandSamples.reanalyse_choreography.results[0]);
}

/** A sample selection of the reference dancer, from the contract fixtures. */
export function sampleReferenceDancerSelected(): ReferenceDancerSelected {
  return sample(commandSamples.select_reference_dancer.results[0]);
}

/** A sample choreography library of two entries, from the contract fixtures. */
export function sampleChoreographyLibrary(): ChoreographyLibrary {
  return sample(commandSamples.list_choreographies.results[0]);
}

/** A sample video thumbnail as a data URL, from the contract fixtures. */
export function sampleThumbnailDataUrl(): string {
  return sample(commandSamples.load_video_thumbnail.results[0]?.dataUrl ?? undefined);
}

/** A sample candidate snapshot with a picture and a highlight, from the contract fixtures. */
export function sampleCandidateSnapshot(): CandidateSnapshot {
  return sample(commandSamples.load_candidate_snapshot.results[0]);
}

/** A sample colleagues' server, connected, ready and sharing, from the contract fixtures. */
export function sampleColleaguesServer(): Extract<ColleaguesServer, { type: "connected" }> {
  const connected = commandSamples.connect_colleagues_server.results[0];
  if (connected?.type !== "connected") {
    throw new Error("the contract fixtures lack a connected server");
  }
  return structuredClone(connected);
}

/** A sample page of the community library, from the contract fixtures. */
export function sampleCommunityDances(): Extract<CommunityDances, { type: "page" }> {
  const page = commandSamples.list_community_dances.results[0];
  if (page?.type !== "page") {
    throw new Error("the contract fixtures lack a community page");
  }
  return structuredClone(page);
}

/**
 * `count` community dances, `youtube:community01`… titled "Ballo 1", "Ballo 2"…, the most recently
 * shared first; the ones in `mine` (by number) are already in the library.
 */
export function communityDances(count: number, mine: readonly number[] = []): CommunityDance[] {
  return Array.from({ length: count }, (_, index) => {
    const number = index + 1;
    const id = `community${String(number).padStart(2, "0")}`;
    return {
      key: String(number % 10).repeat(64),
      videoSourceId: `youtube:${id}`,
      videoUrl: `https://www.youtube.com/watch?v=${id}`,
      title: `Ballo ${number}`,
      durationSecs: 120 + number,
      sharedOn: "2026-12-12",
      downloads: number,
      inLibrary: mine.includes(number),
    };
  });
}

/** A sample started round, from the contract fixtures. */
export function sampleRoundStarted(): RoundStarted {
  return sample(commandSamples.start_round.results[0]);
}

/** A fake engine driven by the test. */
export class FakeEngine implements Engine {
  /** Every command received, in order. */
  readonly calls: EngineCall[] = [];
  /**
   * The choreography library `listChoreographies` answers. `deleteChoreography` removes the
   * entry it is asked to delete.
   */
  library: ChoreographyLibrary = sampleChoreographyLibrary();
  /**
   * The video thumbnails `loadVideoThumbnail` answers, as data URLs by `videoSourceId`: the
   * sample one for the first sample entry; any other entry has none. `deleteChoreography`
   * removes the thumbnail of the entry it deletes.
   */
  thumbnails = new Map<string, string>([["youtube:abcdefghijk", sampleThumbnailDataUrl()]]);
  /**
   * The candidate snapshots `loadCandidateSnapshot` answers, by `trackId`; any other candidate
   * has none. They resolve at once unless `holdSnapshots` is set.
   */
  snapshots = new Map<number, CandidateSnapshot>();
  /** Whether candidate snapshots wait for `finishSnapshot`. */
  holdSnapshots = false;
  private readonly heldSnapshots: (() => void)[] = [];
  /** What `listCameras` answers. */
  cameras: CameraInfo[] = sample(commandSamples.list_cameras.results[0]);
  /**
   * What `startRound` answers, with as many players as the request asks for (one by default, or
   * one per bib colour) and its bib colours.
   */
  roundStarted: RoundStarted = sampleRoundStarted();
  /**
   * What `selectReferenceDancer` answers, with the requested track id as the reference
   * dancer. It resolves at once unless `holdSelections` is set.
   */
  referenceDancerSelected: ReferenceDancerSelected = sampleReferenceDancerSelected();
  /**
   * What `selectReferenceMirroring` answers, with the requested mirroring. It resolves at once
   * unless `holdSelections` is set.
   */
  referenceMirroringSelected: ReferenceMirroringSelected = sample(
    commandSamples.select_reference_mirroring.results[0],
  );
  /**
   * Whether selections of the reference dancer or mirroring, and joins and separations of
   * candidates, wait for `finishSelection`.
   */
  holdSelections = false;
  private heldSelection: (() => void) | undefined;

  /**
   * The colleagues' server of this computer: none at first. `connectColleaguesServer` connects
   * to the sample server, ready, keeping the sharing switch; `disconnectColleaguesServer` forgets
   * it; `setAnalysisSharing` switches it.
   */
  colleaguesServer: ColleaguesServer = { type: "notConnected" };
  /**
   * The community library `listCommunityDances` pages and searches (titles, case and accents
   * ignored), 8 a page, while a server is connected; `notConnected` otherwise. `communityState`
   * answers `unreachable` or `keyRefused` instead, and resolves at once unless `holdCommunity` is
   * set.
   */
  community: CommunityDance[] = [];
  communityState: "page" | "unreachable" | "keyRefused" = "page";
  /** Whether community pages wait for `finishCommunity`. */
  holdCommunity = false;
  private readonly heldCommunity: (() => void)[] = [];
  /** The published pictures `loadCommunityThumbnail` answers, as data URLs by `videoSourceId`. */
  communityThumbnails = new Map<string, string>();
  /** Whether `connectColleaguesServer` waits for `finishConnection`. */
  holdConnections = false;
  private heldConnection: (() => void) | undefined;

  private readonly failures = new Map<CommandName, EngineError>();
  private preparation: PendingPreparation | undefined;
  /**
   * The candidates and reference dancer of the last prepared choreography, as joins and
   * separations change them, simulated.
   */
  private shown: SimulatedCandidates | undefined;
  private readonly joins = new SimulatedJoins();
  private roundListener: ((event: RoundEvent) => void) | undefined;
  private scorecards: Scorecard[] = [];

  /** Makes the next call of `command` reject with `code`. */
  failNext(command: CommandName, code: ErrorCode, message = `fake ${code} error`): void {
    this.failures.set(command, new EngineError(code, message));
  }

  /** Whether a preparation is waiting to be finished or failed. */
  get isPreparing(): boolean {
    return this.preparation !== undefined;
  }

  /** Whether a round is running: started, and neither finished nor stopped. */
  get isRoundRunning(): boolean {
    return this.roundListener !== undefined;
  }

  /** The playback reports received so far, in order. */
  get playbackReports(): PlaybackReport[] {
    return this.calls.flatMap((call) => (call.command === "report_playback" ? [call.report] : []));
  }

  private takeFailure(command: CommandName): EngineError | undefined {
    const failure = this.failures.get(command);
    this.failures.delete(command);
    return failure;
  }

  private settle(command: CommandName): Promise<void> {
    const failure = this.takeFailure(command);
    return failure ? Promise.reject(failure) : Promise.resolve();
  }

  prepareChoreography(
    request: PrepareChoreographyRequest,
    onProgress: (progress: PreparationProgress) => void,
  ): Promise<PreparedChoreography> {
    this.calls.push({ command: "prepare_choreography", request });
    const failure = this.takeFailure("prepare_choreography");
    if (failure) {
      return Promise.reject(failure);
    }
    if (this.preparation || this.roundListener) {
      return Promise.reject(new EngineError("busy", "fake engine is busy"));
    }
    return new Promise((resolve, reject) => {
      this.preparation = { onProgress, resolve, reject };
    });
  }

  /**
   * Like `prepareChoreography`, finished or failed by hand the same way; rejects with
   * `noChoreography` for an entry that is not in `library`.
   */
  reanalyseChoreography(
    request: ReanalyseChoreographyRequest,
    onProgress: (progress: PreparationProgress) => void,
  ): Promise<PreparedChoreography> {
    this.calls.push({ command: "reanalyse_choreography", request });
    const failure = this.takeFailure("reanalyse_choreography");
    if (failure) {
      return Promise.reject(failure);
    }
    if (this.preparation || this.roundListener) {
      return Promise.reject(new EngineError("busy", "fake engine is busy"));
    }
    if (!this.library.entries.some((entry) => entry.videoSourceId === request.videoSourceId)) {
      return Promise.reject(new EngineError("noChoreography", "no such library entry"));
    }
    return new Promise((resolve, reject) => {
      this.preparation = { onProgress, resolve, reject };
    });
  }

  private pendingPreparation(): PendingPreparation {
    if (!this.preparation) {
      throw new Error("no preparation is in progress");
    }
    return this.preparation;
  }

  /** Sends `progress` to the preparation in progress. */
  emitPreparationProgress(progress: PreparationProgress): void {
    this.pendingPreparation().onProgress(progress);
  }

  /** Resolves the preparation in progress with `prepared`. */
  finishPreparation(prepared: PreparedChoreography = samplePreparedChoreography()): void {
    const preparation = this.pendingPreparation();
    this.preparation = undefined;
    this.joins.clear();
    this.shown = {
      candidates: structuredClone(prepared.candidates),
      referenceDancer: prepared.referenceDancer,
    };
    preparation.resolve(prepared);
  }

  /** Rejects the preparation in progress with `code`. */
  failPreparation(code: ErrorCode, message = `fake ${code} error`): void {
    const preparation = this.pendingPreparation();
    this.preparation = undefined;
    preparation.reject(new EngineError(code, message));
  }

  cancelPreparation(): Promise<void> {
    this.calls.push({ command: "cancel_preparation" });
    if (this.preparation) {
      this.failPreparation("cancelled", "the preparation was cancelled");
    }
    return this.settle("cancel_preparation");
  }

  selectReferenceDancer(request: SelectReferenceDancerRequest): Promise<ReferenceDancerSelected> {
    this.calls.push({ command: "select_reference_dancer", request });
    const failure = this.takeFailure("select_reference_dancer");
    if (failure) {
      return Promise.reject(failure);
    }
    const answer = { ...structuredClone(this.referenceDancerSelected), referenceDancer: request.trackId };
    if (this.shown) {
      this.shown = { ...this.shown, referenceDancer: request.trackId };
    }
    return this.answerSelection(answer);
  }

  /** Answers a choice of the ready screen at once, or when `finishSelection` is called. */
  private answerSelection<T>(answer: T): Promise<T> {
    if (!this.holdSelections) {
      return Promise.resolve(answer);
    }
    return new Promise((resolve) => {
      this.heldSelection = () => resolve(answer);
    });
  }

  /** The answer to a join or a separation that gave `changed`, with the sample's dance segments. */
  private candidatesChanged(changed: SimulatedCandidates): CandidatesChanged {
    this.shown = changed;
    return {
      candidates: structuredClone(changed.candidates),
      referenceDancer: changed.referenceDancer,
      danceSegments: samplePreparedChoreography().danceSegments,
      storeProblems: [],
    };
  }

  /**
   * Joins candidates of the last prepared choreography, simulated: the joined one takes the
   * smallest track id and the screen times added up. Rejects with `invalidRequest` when they
   * cannot be joined.
   */
  joinCandidates(request: JoinCandidatesRequest): Promise<CandidatesChanged> {
    this.calls.push({ command: "join_candidates", request });
    const failure = this.takeFailure("join_candidates");
    if (failure) {
      return Promise.reject(failure);
    }
    const changed =
      this.shown && this.joins.join(this.shown.candidates, request.trackIds, this.shown.referenceDancer);
    if (!changed) {
      return Promise.reject(new EngineError("invalidRequest", "fake engine cannot join them"));
    }
    return this.answerSelection(this.candidatesChanged(changed));
  }

  /**
   * Separates a joined candidate of the last prepared choreography, simulated. Rejects with
   * `invalidRequest` when it joins nothing.
   */
  separateCandidate(request: SeparateCandidateRequest): Promise<CandidatesChanged> {
    this.calls.push({ command: "separate_candidate", request });
    const failure = this.takeFailure("separate_candidate");
    if (failure) {
      return Promise.reject(failure);
    }
    const changed =
      this.shown && this.joins.separate(this.shown.candidates, request.trackId, this.shown.referenceDancer);
    if (!changed) {
      return Promise.reject(new EngineError("invalidRequest", "fake engine cannot separate it"));
    }
    return this.answerSelection(this.candidatesChanged(changed));
  }

  selectReferenceMirroring(
    request: SelectReferenceMirroringRequest,
  ): Promise<ReferenceMirroringSelected> {
    this.calls.push({ command: "select_reference_mirroring", request });
    const failure = this.takeFailure("select_reference_mirroring");
    if (failure) {
      return Promise.reject(failure);
    }
    const answer = { ...structuredClone(this.referenceMirroringSelected), mirroring: request.mirroring };
    return this.answerSelection(answer);
  }

  /** Resolves the selection held by `holdSelections`. */
  finishSelection(): void {
    const finish = this.heldSelection;
    if (!finish) {
      throw new Error("no selection is held");
    }
    this.heldSelection = undefined;
    finish();
  }

  discardChoreography(): Promise<void> {
    this.calls.push({ command: "discard_choreography" });
    return this.settle("discard_choreography");
  }

  listChoreographies(): Promise<ChoreographyLibrary> {
    this.calls.push({ command: "list_choreographies" });
    return this.settle("list_choreographies").then(() => structuredClone(this.library));
  }

  loadVideoThumbnail(request: LoadVideoThumbnailRequest): Promise<VideoThumbnail> {
    this.calls.push({ command: "load_video_thumbnail", request });
    return this.settle("load_video_thumbnail").then(() => ({
      dataUrl: this.thumbnails.get(request.videoSourceId) ?? null,
    }));
  }

  loadCandidateSnapshot(request: LoadCandidateSnapshotRequest): Promise<CandidateSnapshot> {
    this.calls.push({ command: "load_candidate_snapshot", request });
    const failure = this.takeFailure("load_candidate_snapshot");
    if (failure) {
      return Promise.reject(failure);
    }
    const answer = structuredClone(
      this.snapshots.get(request.trackId) ?? { dataUrl: null, highlight: null },
    );
    if (!this.holdSnapshots) {
      return Promise.resolve(answer);
    }
    return new Promise((resolve) => this.heldSnapshots.push(() => resolve(answer)));
  }

  /** How many candidate snapshots wait for `finishSnapshot`. */
  get heldSnapshotCount(): number {
    return this.heldSnapshots.length;
  }

  /** Answers the oldest candidate snapshot held back by `holdSnapshots`. */
  finishSnapshot(): void {
    this.heldSnapshots.shift()?.();
  }

  deleteChoreography(request: DeleteChoreographyRequest): Promise<void> {
    this.calls.push({ command: "delete_choreography", request });
    return this.settle("delete_choreography").then(() => {
      this.thumbnails.delete(request.videoSourceId);
      const deleted = this.library.entries.find((entry) => entry.videoSourceId === request.videoSourceId);
      this.library = {
        ...this.library,
        entries: this.library.entries.filter(
          (entry) => entry.videoSourceId !== request.videoSourceId,
        ),
        playbackCacheBytes: Math.max(0, this.library.playbackCacheBytes - (deleted?.cachedBytes ?? 0)),
      };
    });
  }

  /** Empties the playback cache of `library`: no entry is cached any more. */
  emptyPlaybackCache(): Promise<PlaybackCacheEmptied> {
    this.calls.push({ command: "empty_playback_cache" });
    return this.settle("empty_playback_cache").then(() => {
      const freedBytes = this.library.playbackCacheBytes;
      this.library = {
        ...this.library,
        entries: this.library.entries.map((entry) => ({ ...entry, cachedBytes: null })),
        playbackCacheBytes: 0,
      };
      return { freedBytes };
    });
  }

  listCameras(): Promise<CameraInfo[]> {
    this.calls.push({ command: "list_cameras" });
    return this.settle("list_cameras").then(() => structuredClone(this.cameras));
  }

  startRound(
    request: StartRoundRequest,
    onEvent: (event: RoundEvent) => void,
  ): Promise<RoundStarted> {
    this.calls.push({ command: "start_round", request });
    const failure = this.takeFailure("start_round");
    if (failure) {
      return Promise.reject(failure);
    }
    if (this.preparation || this.roundListener) {
      return Promise.reject(new EngineError("busy", "fake engine is busy"));
    }
    this.roundListener = onEvent;
    const bibs = request.bibs ? [...request.bibs] : null;
    const started = {
      ...structuredClone(this.roundStarted),
      players: request.players ?? bibs?.length ?? 1,
      bibs,
    };
    this.scorecards = Array.from({ length: started.players }, (_, player) => ({
      player,
      score: 0,
      streak: 0,
      bestStreak: 0,
      judgedMoves: 0,
      unseenMoves: 0,
    }));
    return Promise.resolve(started);
  }

  /** Sends `event` to the running round. `finished` and `stopped` end it. */
  emitRoundEvent(event: RoundEvent): void {
    const listener = this.roundListener;
    if (!listener) {
      throw new Error("no round is running");
    }
    if (event.type === "moveJudged" || event.type === "moveUnseen") {
      this.scorecards = this.scorecards.map((card) =>
        card.player === event.scorecard.player ? event.scorecard : card,
      );
    }
    if (event.type === "finished" || event.type === "stopped") {
      this.roundListener = undefined;
    }
    listener(event);
  }

  /** Sends each of `events` to the running round, in order. */
  emitRoundEvents(events: readonly RoundEvent[]): void {
    for (const event of events) {
      this.emitRoundEvent(event);
    }
  }

  reportPlayback(report: PlaybackReport): Promise<void> {
    this.calls.push({ command: "report_playback", report });
    return this.settle("report_playback");
  }

  stopRound(): Promise<void> {
    this.calls.push({ command: "stop_round" });
    const failure = this.takeFailure("stop_round");
    if (failure) {
      return Promise.reject(failure);
    }
    if (this.roundListener) {
      this.emitRoundEvent({ type: "stopped", scorecards: structuredClone(this.scorecards) });
    }
    return Promise.resolve();
  }

  getColleaguesServer(): Promise<ColleaguesServer> {
    this.calls.push({ command: "get_colleagues_server" });
    return this.settle("get_colleagues_server").then(() => structuredClone(this.colleaguesServer));
  }

  connectColleaguesServer(request: ConnectColleaguesServerRequest): Promise<ColleaguesServer> {
    this.calls.push({ command: "connect_colleagues_server", request });
    const failure = this.takeFailure("connect_colleagues_server");
    const connect = (): ColleaguesServer => {
      const sharing =
        this.colleaguesServer.type === "connected" ? this.colleaguesServer.sharing : true;
      this.colleaguesServer = { ...sampleColleaguesServer(), sharing };
      return structuredClone(this.colleaguesServer);
    };
    if (!this.holdConnections) {
      return failure ? Promise.reject(failure) : Promise.resolve(connect());
    }
    return new Promise((resolve, reject) => {
      this.heldConnection = () => (failure ? reject(failure) : resolve(connect()));
    });
  }

  /** Answers the connection held back by `holdConnections`. */
  finishConnection(): void {
    const finish = this.heldConnection;
    if (!finish) {
      throw new Error("no connection is held");
    }
    this.heldConnection = undefined;
    finish();
  }

  disconnectColleaguesServer(): Promise<void> {
    this.calls.push({ command: "disconnect_colleagues_server" });
    return this.settle("disconnect_colleagues_server").then(() => {
      this.colleaguesServer = { type: "notConnected" };
    });
  }

  setAnalysisSharing(request: SetAnalysisSharingRequest): Promise<ColleaguesServer> {
    this.calls.push({ command: "set_analysis_sharing", request });
    return this.settle("set_analysis_sharing").then(() => {
      if (this.colleaguesServer.type !== "connected") {
        throw new EngineError("invalidRequest", "this computer has no colleagues' server");
      }
      this.colleaguesServer = { ...this.colleaguesServer, sharing: request.sharing };
      return structuredClone(this.colleaguesServer);
    });
  }

  listCommunityDances(request: ListCommunityDancesRequest): Promise<CommunityDances> {
    this.calls.push({ command: "list_community_dances", request });
    const failure = this.takeFailure("list_community_dances");
    const answer = (): CommunityDances => {
      if (this.colleaguesServer.type !== "connected") {
        return { type: "notConnected" };
      }
      if (this.communityState !== "page") {
        return { type: this.communityState };
      }
      const fold = (text: string): string =>
        text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().trim();
      const search = fold(request.search ?? "");
      const found =
        search.length < 2 ? this.community : this.community.filter((dance) => fold(dance.title).includes(search));
      const page = request.page ?? 1;
      const perPage = 8;
      return {
        type: "page",
        page,
        perPage,
        total: found.length,
        pageCount: Math.max(1, Math.ceil(found.length / perPage)),
        entries: structuredClone(found.slice((page - 1) * perPage, page * perPage)),
      };
    };
    if (!this.holdCommunity) {
      return failure ? Promise.reject(failure) : Promise.resolve(answer());
    }
    return new Promise((resolve, reject) => {
      this.heldCommunity.push(() => (failure ? reject(failure) : resolve(answer())));
    });
  }

  /** Answers the community pages held back by `holdCommunity`, in order. */
  finishCommunity(): void {
    if (this.heldCommunity.length === 0) {
      throw new Error("no community page is held");
    }
    for (const finish of this.heldCommunity.splice(0)) {
      finish();
    }
  }

  loadCommunityThumbnail(request: LoadCommunityThumbnailRequest): Promise<VideoThumbnail> {
    this.calls.push({ command: "load_community_thumbnail", request });
    return this.settle("load_community_thumbnail").then(() => ({
      dataUrl: this.communityThumbnails.get(request.videoSourceId) ?? null,
    }));
  }
}
