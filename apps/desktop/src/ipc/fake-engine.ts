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
  ChoreographyLibrary,
  CommandName,
  DeleteChoreographyRequest,
  ErrorCode,
  LoadCandidateSnapshotRequest,
  LoadVideoThumbnailRequest,
  PlaybackReport,
  PreparationProgress,
  PrepareChoreographyRequest,
  PreparedChoreography,
  ReferenceDancerSelected,
  ReferenceMirroringSelected,
  RoundEvent,
  RoundStarted,
  Scorecard,
  SelectReferenceDancerRequest,
  SelectReferenceMirroringRequest,
  StartRoundRequest,
  VideoThumbnail,
} from "./contract";
import { EngineError, type Engine } from "./engine";

/** A command the fake engine received, with its arguments. */
export type EngineCall =
  | { command: "prepare_choreography"; request: PrepareChoreographyRequest }
  | { command: "cancel_preparation" }
  | { command: "select_reference_dancer"; request: SelectReferenceDancerRequest }
  | { command: "select_reference_mirroring"; request: SelectReferenceMirroringRequest }
  | { command: "discard_choreography" }
  | { command: "list_choreographies" }
  | { command: "load_video_thumbnail"; request: LoadVideoThumbnailRequest }
  | { command: "load_candidate_snapshot"; request: LoadCandidateSnapshotRequest }
  | { command: "delete_choreography"; request: DeleteChoreographyRequest }
  | { command: "list_cameras" }
  | { command: "start_round"; request: StartRoundRequest }
  | { command: "report_playback"; report: PlaybackReport }
  | { command: "stop_round" };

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
  /** Whether selections of the reference dancer or mirroring wait for `finishSelection`. */
  holdSelections = false;
  private heldSelection: (() => void) | undefined;

  private readonly failures = new Map<CommandName, EngineError>();
  private preparation: PendingPreparation | undefined;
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
    if (!this.holdSelections) {
      return Promise.resolve(answer);
    }
    return new Promise((resolve) => {
      this.heldSelection = () => resolve(answer);
    });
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
    if (!this.holdSelections) {
      return Promise.resolve(answer);
    }
    return new Promise((resolve) => {
      this.heldSelection = () => resolve(answer);
    });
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
      this.library = {
        ...this.library,
        entries: this.library.entries.filter(
          (entry) => entry.videoSourceId !== request.videoSourceId,
        ),
      };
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
}
