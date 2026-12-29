/**
 * The typed client of the engine: every command of the contract as a method, and the errors
 * they reject with. The UI depends on the `Engine` interface only, so that tests can use the
 * `FakeEngine` instead of Tauri.
 */

import { Channel, convertFileSrc, invoke } from "@tauri-apps/api/core";

import {
  ERROR_CODES,
  type CameraInfo,
  type CandidateSnapshot,
  type CandidatesChanged,
  type ChoreographyLibrary,
  type ColleaguesServer,
  type CommandName,
  type Commands,
  type CommunityDances,
  type ConnectColleaguesServerRequest,
  type DeleteChoreographyRequest,
  type ErrorCode,
  type JoinCandidatesRequest,
  type ListCommunityDancesRequest,
  type LoadCandidateSnapshotRequest,
  type LoadCommunityThumbnailRequest,
  type LoadVideoThumbnailRequest,
  type PlaybackCacheEmptied,
  type PlaybackReport,
  type PreparationProgress,
  type PrepareChoreographyRequest,
  type PreparedChoreography,
  type ReanalyseChoreographyRequest,
  type RoundEvent,
  type ReferenceDancerSelected,
  type ReferenceMirroringSelected,
  type RoundStarted,
  type SelectReferenceDancerRequest,
  type SelectReferenceMirroringRequest,
  type SeparateCandidateRequest,
  type SetAnalysisSharingRequest,
  type StartRoundRequest,
  type VideoThumbnail,
} from "./contract";

/** A command failed. `code` says why; `message` is an English explanation for logs. */
export class EngineError extends Error {
  readonly code: ErrorCode;

  constructor(code: ErrorCode, message: string) {
    super(message);
    this.name = "EngineError";
    this.code = code;
  }

  /** The error a command rejected with. Anything but a contract error becomes `internal`. */
  static from(reason: unknown): EngineError {
    if (reason instanceof EngineError) {
      return reason;
    }
    if (isErrorPayload(reason)) {
      return new EngineError(reason.code, reason.message);
    }
    const message = reason instanceof Error ? reason.message : String(reason);
    return new EngineError("internal", message);
  }
}

function isErrorPayload(value: unknown): value is { code: ErrorCode; message: string } {
  if (typeof value !== "object" || value === null) {
    return false;
  }
  const { code, message } = value as Record<string, unknown>;
  return (
    typeof message === "string" &&
    typeof code === "string" &&
    (ERROR_CODES as readonly string[]).includes(code)
  );
}

/** The engine, as the UI sees it. Every method rejects with an `EngineError`. */
export interface Engine {
  /**
   * Downloads the video, obtains its choreography and detects its dance segments. Progress
   * goes to `onProgress` until the promise settles. Discards any earlier choreography.
   */
  prepareChoreography(
    request: PrepareChoreographyRequest,
    onProgress: (progress: PreparationProgress) => void,
  ): Promise<PreparedChoreography>;
  /**
   * Takes the video of a library entry from the playback cache, or downloads it again, and
   * extracts its choreography again, which replaces the stored one, carrying the teacher's
   * choices over where it can. Progress goes to `onProgress` until the promise settles. On failure the stored choreography stays as it was.
   * Discards any earlier choreography.
   */
  reanalyseChoreography(
    request: ReanalyseChoreographyRequest,
    onProgress: (progress: PreparationProgress) => void,
  ): Promise<PreparedChoreography>;
  /** Cancels the preparation in progress, which then rejects with `cancelled`. */
  cancelPreparation(): Promise<void>;
  /**
   * Makes a candidate of the prepared choreography the reference dancer, remembered for the
   * next time, and answers with its dance segments.
   */
  selectReferenceDancer(request: SelectReferenceDancerRequest): Promise<ReferenceDancerSelected>;
  /**
   * Chooses how the players copy the reference dancer of the prepared choreography, for every
   * round from now on, remembered for the next time.
   */
  selectReferenceMirroring(
    request: SelectReferenceMirroringRequest,
  ): Promise<ReferenceMirroringSelected>;
  /**
   * Joins candidates of the prepared choreography that the teacher says are one person,
   * remembered for the next time, and answers with every candidate ranked again.
   */
  joinCandidates(request: JoinCandidatesRequest): Promise<CandidatesChanged>;
  /**
   * Separates a joined candidate of the prepared choreography again into its parts, remembered
   * for the next time, and answers with every candidate ranked again.
   */
  separateCandidate(request: SeparateCandidateRequest): Promise<CandidatesChanged>;
  /**
   * Forgets the prepared choreography. Its video stays in the playback cache, ready for the next
   * time (ADR 0028).
   */
  discardChoreography(): Promise<void>;
  /**
   * The choreography library: the choreographies prepared before, the last danced first. Pick
   * one by preparing its `videoUrl`: only the video is downloaded again, and not even that when
   * it is in the playback cache (`cachedBytes`).
   */
  listChoreographies(): Promise<ChoreographyLibrary>;
  /**
   * The video thumbnail of an entry of the choreography library, as a data URL, or `null` when
   * it has none.
   */
  loadVideoThumbnail(request: LoadVideoThumbnailRequest): Promise<VideoThumbnail>;
  /**
   * The candidate snapshot of a candidate of the prepared choreography, cut from its video now,
   * or `null` pictures when there is none: draw the skeleton. Hold it in memory only.
   */
  loadCandidateSnapshot(request: LoadCandidateSnapshotRequest): Promise<CandidateSnapshot>;
  /** Deletes an entry of the choreography library, and its video from the playback cache. */
  deleteChoreography(request: DeleteChoreographyRequest): Promise<void>;
  /**
   * Empties the playback cache ("Libera spazio"): every video is downloaded again the next time it
   * is danced. The library stays. Answers the space freed.
   */
  emptyPlaybackCache(): Promise<PlaybackCacheEmptied>;
  /** The cameras the players can be filmed with. */
  listCameras(): Promise<CameraInfo[]>;
  /**
   * Starts a round of the prepared choreography. Its events go to `onEvent`, and may arrive
   * before the promise resolves; `finished` or `stopped` is the last one.
   */
  startRound(
    request: StartRoundRequest,
    onEvent: (event: RoundEvent) => void,
  ): Promise<RoundStarted>;
  /** Tells the engine what the `<video>` element just did. Reports are sent one at a time. */
  reportPlayback(report: PlaybackReport): Promise<void>;
  /** Stops the round, if any: its last event is `stopped`. */
  stopRound(): Promise<void>;
  /** The colleagues' server of this computer (ADR 0033), never its access key. */
  getColleaguesServer(): Promise<ColleaguesServer>;
  /**
   * Connects to the colleagues' server of the invitation the teacher pasted, which the server must
   * confirm, and keeps it. Rejects with `invalidInvitation`, `network`, `accessKeyRefused` or
   * `serverIncompatible`, and then changes nothing.
   */
  connectColleaguesServer(request: ConnectColleaguesServerRequest): Promise<ColleaguesServer>;
  /** Forgets the colleagues' server, its access key and the analyses waiting to be shared. */
  disconnectColleaguesServer(): Promise<void>;
  /** Turns analysis sharing on or off. Rejects with `invalidRequest` without a server. */
  setAnalysisSharing(request: SetAnalysisSharingRequest): Promise<ColleaguesServer>;
  listCommunityDances(request: ListCommunityDancesRequest): Promise<CommunityDances>;
  loadCommunityThumbnail(request: LoadCommunityThumbnailRequest): Promise<VideoThumbnail>;
}

/** What the Tauri engine needs from `@tauri-apps/api`, replaceable in tests. */
export interface TauriBindings {
  invoke(command: string, args: Record<string, unknown>): Promise<unknown>;
  /** A channel argument that passes each message to `onMessage`. */
  channel<T>(onMessage: (message: T) => void): unknown;
}

/** The real bindings: Tauri's `invoke` and `Channel`. */
export const tauriBindings: TauriBindings = {
  invoke: (command, args) => invoke(command, args),
  channel<T>(onMessage: (message: T) => void) {
    const channel = new Channel<T>();
    channel.onmessage = onMessage;
    return channel;
  },
};

/** The engine behind Tauri's IPC. */
export class TauriEngine implements Engine {
  private readonly bindings: TauriBindings;
  /** The last playback report sent, so that the next one waits for it. */
  private playbackQueue: Promise<unknown> = Promise.resolve();

  constructor(bindings: TauriBindings = tauriBindings) {
    this.bindings = bindings;
  }

  private async call<K extends CommandName>(
    command: K,
    args: Commands[K]["args"] & Record<string, unknown>,
  ): Promise<Commands[K]["result"]> {
    try {
      return (await this.bindings.invoke(command, args)) as Commands[K]["result"];
    } catch (reason) {
      throw EngineError.from(reason);
    }
  }

  prepareChoreography(
    request: PrepareChoreographyRequest,
    onProgress: (progress: PreparationProgress) => void,
  ): Promise<PreparedChoreography> {
    return this.call("prepare_choreography", {
      request,
      onProgress: this.bindings.channel(onProgress),
    });
  }

  reanalyseChoreography(
    request: ReanalyseChoreographyRequest,
    onProgress: (progress: PreparationProgress) => void,
  ): Promise<PreparedChoreography> {
    return this.call("reanalyse_choreography", {
      request,
      onProgress: this.bindings.channel(onProgress),
    });
  }

  async cancelPreparation(): Promise<void> {
    await this.call("cancel_preparation", {});
  }

  selectReferenceDancer(request: SelectReferenceDancerRequest): Promise<ReferenceDancerSelected> {
    return this.call("select_reference_dancer", { request });
  }

  selectReferenceMirroring(
    request: SelectReferenceMirroringRequest,
  ): Promise<ReferenceMirroringSelected> {
    return this.call("select_reference_mirroring", { request });
  }

  joinCandidates(request: JoinCandidatesRequest): Promise<CandidatesChanged> {
    return this.call("join_candidates", { request });
  }

  separateCandidate(request: SeparateCandidateRequest): Promise<CandidatesChanged> {
    return this.call("separate_candidate", { request });
  }

  async discardChoreography(): Promise<void> {
    await this.call("discard_choreography", {});
  }

  listChoreographies(): Promise<ChoreographyLibrary> {
    return this.call("list_choreographies", {});
  }

  loadVideoThumbnail(request: LoadVideoThumbnailRequest): Promise<VideoThumbnail> {
    return this.call("load_video_thumbnail", { request });
  }

  loadCandidateSnapshot(request: LoadCandidateSnapshotRequest): Promise<CandidateSnapshot> {
    return this.call("load_candidate_snapshot", { request });
  }

  async deleteChoreography(request: DeleteChoreographyRequest): Promise<void> {
    await this.call("delete_choreography", { request });
  }

  emptyPlaybackCache(): Promise<PlaybackCacheEmptied> {
    return this.call("empty_playback_cache", {});
  }

  listCameras(): Promise<CameraInfo[]> {
    return this.call("list_cameras", {});
  }

  startRound(
    request: StartRoundRequest,
    onEvent: (event: RoundEvent) => void,
  ): Promise<RoundStarted> {
    return this.call("start_round", { request, onEvent: this.bindings.channel(onEvent) });
  }

  reportPlayback(report: PlaybackReport): Promise<void> {
    // Separate invokes may be handled out of order: wait for the previous report first.
    const sent = this.playbackQueue.then(() => this.call("report_playback", { report }));
    this.playbackQueue = sent.catch(() => undefined);
    return sent.then(() => undefined);
  }

  async stopRound(): Promise<void> {
    await this.call("stop_round", {});
  }

  getColleaguesServer(): Promise<ColleaguesServer> {
    return this.call("get_colleagues_server", {});
  }

  connectColleaguesServer(request: ConnectColleaguesServerRequest): Promise<ColleaguesServer> {
    return this.call("connect_colleagues_server", { request });
  }

  async disconnectColleaguesServer(): Promise<void> {
    await this.call("disconnect_colleagues_server", {});
  }

  setAnalysisSharing(request: SetAnalysisSharingRequest): Promise<ColleaguesServer> {
    return this.call("set_analysis_sharing", { request });
  }

  listCommunityDances(request: ListCommunityDancesRequest): Promise<CommunityDances> {
    return this.call("list_community_dances", { request });
  }

  loadCommunityThumbnail(request: LoadCommunityThumbnailRequest): Promise<VideoThumbnail> {
    return this.call("load_community_thumbnail", { request });
  }
}

/**
 * The URL the `<video>` element plays the prepared video from: Tauri's asset protocol, which
 * serves only the engine's playback cache folder (see ADR 0003 and ADR 0028).
 */
export function videoSource(
  prepared: Pick<PreparedChoreography, "videoPath">,
  convert: (path: string) => string = convertFileSrc,
): string {
  return convert(prepared.videoPath);
}
