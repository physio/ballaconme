/**
 * The flow of the game, from pasting a video URL to the results, driven by the engine and the
 * teacher's actions. It knows nothing about the DOM: the view renders its screens and calls its
 * actions, and the `<video>` element is behind the `VideoPort`.
 */

import type {
  BibColour,
  CameraInfo,
  CandidatesChanged,
  LibraryEntry,
  Mirroring,
  PreparationProgress,
  PreparedChoreography,
  RoundEvent,
  RoundStarted,
} from "../ipc/contract";
import { EngineError, videoSource, type Engine } from "../ipc/engine";
import type { Random } from "../feedback/emoji";
import type { UiErrorCode } from "../i18n/strings";
import {
  initialRoundState,
  reduceRound,
  withRoundStarted,
  type PlayerView,
  type RoundState,
} from "../round/round-state";
import { playerNames, type PlayerName } from "../round/player-name";
import { CandidateSnapshots } from "./candidate-snapshots";
import { LibraryFlow, type CopyText } from "./library";
import { keptLineup } from "./dancer-lineup";
import { DEFAULT_ROUND_CHOICE, startRoundRequest, type RoundChoice } from "./round-choice";

/** What the flow needs from the `<video>` element. */
export interface VideoPort {
  /** Loads the video at `src`, paused at the start. */
  load(src: string): void;
  /** Removes the video. */
  unload(): void;
  /** Pauses at the start. */
  rewind(): void;
  /** Plays from the start. Rejects like `HTMLMediaElement.play`. */
  playFromStart(): Promise<void>;
  /** Plays from where it is. Rejects like `HTMLMediaElement.play`. */
  resume(): Promise<void>;
  pause(): void;
  readonly paused: boolean;
}

/** What is set up for rounds: the prepared video, the cameras and the teacher's choices. */
export interface Setup {
  readonly prepared: PreparedChoreography;
  /** The cameras found, or `null` when they could not be listed. */
  readonly cameras: readonly CameraInfo[] | null;
  readonly choice: RoundChoice;
}

/** The screen on show, with everything it needs. */
export type Screen =
  | { readonly name: "home"; readonly url: string; readonly error: UiErrorCode | null }
  | {
      readonly name: "preparing";
      readonly url: string;
      /** The video's title, when it was picked from the library and has one, or `null`. */
      readonly title: string | null;
      /** Whether a library entry is analysed again, instead of prepared. */
      readonly reanalysis: boolean;
      /** The last progress, or `null` before the first. */
      readonly progress: PreparationProgress | null;
      readonly cancelling: boolean;
    }
  | {
      readonly name: "ready";
      readonly setup: Setup;
      readonly camerasLoading: boolean;
      /** The track id of the candidate being made the reference dancer, or `null`. */
      readonly selecting: number | null;
      /** The reference mirroring being chosen, until the engine has it, or `null`. */
      readonly savingMirroring: Mirroring | null;
      /** Whether candidates are being joined or separated, until the engine has done it. */
      readonly regrouping: boolean;
      readonly error: UiErrorCode | null;
      /** Whether the last round was stopped before its end. */
      readonly stopped: boolean;
    }
  | {
      readonly name: "round";
      readonly setup: Setup;
      /** The answer of `start_round`, or `null` until it comes. */
      readonly started: RoundStarted | null;
      readonly round: RoundState;
      /** Each player's name, by player index, or `null` for a player without one. */
      readonly names: readonly (PlayerName | null)[];
      /** The `trackId` each player follows, by player index, or `null` when all follow the reference dancer. */
      readonly dancers: readonly number[] | null;
      /** Whether the video could not start by itself and waits for a click. */
      readonly needsTap: boolean;
      readonly stopping: boolean;
    }
  | {
      readonly name: "results";
      readonly setup: Setup;
      readonly players: readonly PlayerView[];
      /** The bib colour of each player, or `null` when they were told apart by zone. */
      readonly bibs: readonly BibColour[] | null;
      /** Each player's name, by player index, or `null` for a player without one. */
      readonly names: readonly (PlayerName | null)[];
      /**
       * The `trackId` each player followed, by player index, when they danced different parts,
       * or `null` when all followed the reference dancer.
       */
      readonly dancers: readonly number[] | null;
    };

/** The name of a screen. */
export type ScreenName = Screen["name"];

/** What the flow is made of. */
export interface AppFlowOptions {
  readonly engine: Engine;
  readonly video: VideoPort;
  readonly random?: Random;
  /** The URL the video element plays a prepared video from. */
  readonly videoSource?: (prepared: PreparedChoreography) => string;
  /** Where problems that the screens do not show are written. */
  readonly log?: (message: string, detail?: unknown) => void;
  /** Puts a text on the clipboard: the link of a library entry. The system clipboard by default. */
  readonly copyText?: CopyText;
}

function errorCode(reason: unknown): UiErrorCode {
  return EngineError.from(reason).code;
}

function isAutoplayRefusal(reason: unknown): boolean {
  return (
    typeof reason === "object" &&
    reason !== null &&
    (reason as { name?: unknown }).name === "NotAllowedError"
  );
}

/** The game flow. Listeners hear every screen change, synchronously. */
export class AppFlow {
  /** The choreography library the home screen shows. */
  readonly library: LibraryFlow;
  /** The candidate snapshots the ready screen shows, for the prepared video. */
  readonly snapshots: CandidateSnapshots;
  private readonly engine: Engine;
  private readonly video: VideoPort;
  private readonly random: Random;
  private readonly videoSource: (prepared: PreparedChoreography) => string;
  private readonly log: (message: string, detail?: unknown) => void;
  private readonly listeners = new Set<(screen: Screen) => void>();
  private current: Screen = { name: "home", url: "", error: null };
  /** Changes with each preparation, round and new video, so that late answers are ignored. */
  private generation = 0;
  /**
   * The choices of the last round started, so that the next video starts with the same players,
   * names and camera. Kept in memory only, while the app is open.
   */
  private lastChoice: RoundChoice = DEFAULT_ROUND_CHOICE;

  constructor(options: AppFlowOptions) {
    this.engine = options.engine;
    this.video = options.video;
    this.random = options.random ?? Math.random;
    this.videoSource = options.videoSource ?? ((prepared) => videoSource(prepared));
    this.log = options.log ?? ((message, detail) => console.warn(message, detail));
    this.library = new LibraryFlow(this.engine, this.log, options.copyText);
    this.snapshots = new CandidateSnapshots(this.engine, this.log);
  }

  /** The screen on show. */
  get screen(): Screen {
    return this.current;
  }

  /** Calls `listener` on every screen change; returns a function that stops it. */
  subscribe(listener: (screen: Screen) => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  /** Whether a round runs, so that playback is worth reporting. */
  get isRoundRunning(): boolean {
    return this.current.name === "round";
  }

  private show(screen: Screen): void {
    this.current = screen;
    for (const listener of this.listeners) {
      listener(screen);
    }
  }

  private nextGeneration(): number {
    this.generation += 1;
    return this.generation;
  }

  /**
   * Prepares the video at `url`, then shows the ready screen. Only from the home screen. `title`
   * is shown while preparing, when known.
   */
  async prepare(url: string, title: string | null = null): Promise<void> {
    if (this.current.name !== "home") {
      return;
    }
    const trimmed = url.trim();
    if (trimmed === "") {
      this.show({ name: "home", url, error: "emptyUrl" });
      return;
    }
    await this.runPreparation(trimmed, title, false, (onProgress) =>
      this.engine.prepareChoreography({ url: trimmed }, onProgress),
    );
  }

  /**
   * Shows the preparing screen while `start` prepares the video at `url`, then the ready
   * screen; back on the home screen, with why, when it fails.
   */
  private async runPreparation(
    url: string,
    title: string | null,
    reanalysis: boolean,
    start: (onProgress: (progress: PreparationProgress) => void) => Promise<PreparedChoreography>,
  ): Promise<void> {
    const generation = this.nextGeneration();
    this.snapshots.forget();
    this.show({ name: "preparing", url, title, reanalysis, progress: null, cancelling: false });
    try {
      const prepared = await start((progress) => {
        if (generation === this.generation && this.current.name === "preparing") {
          this.show({ ...this.current, progress });
        }
      });
      if (generation !== this.generation) {
        return;
      }
      if (prepared.storeProblems.length > 0) {
        this.log("choreography store problems", prepared.storeProblems);
      }
      this.video.load(this.videoSource(prepared));
      this.show({
        name: "ready",
        setup: { prepared, cameras: null, choice: this.choiceForNewVideo(prepared) },
        camerasLoading: true,
        selecting: null,
        savingMirroring: null,
        regrouping: false,
        error: null,
        stopped: false,
      });
      await this.reloadCameras();
    } catch (reason) {
      if (generation !== this.generation) {
        return;
      }
      const code = errorCode(reason);
      this.show({ name: "home", url, error: code === "cancelled" ? null : code });
    }
  }

  /**
   * The choices a newly prepared video starts with: the last round's, without its dance trim,
   * and with the dancer line-up the engine kept for this video, if any.
   */
  private choiceForNewVideo(prepared: PreparedChoreography): RoundChoice {
    return {
      ...this.lastChoice,
      dancers: keptLineup(prepared.dancerLineup, prepared.candidates),
      trimStart: "",
      trimEnd: "",
    };
  }

  /**
   * Prepares a video of the library, from the home screen. Its choreography comes from the
   * store, with the teacher's choices: only the video is downloaded again, since the app never
   * keeps it. When the download fails, the entry stays in the library.
   */
  async prepareFromLibrary(entry: LibraryEntry): Promise<void> {
    await this.prepare(entry.videoUrl, entry.title);
  }

  /**
   * Analyses again the library entry the teacher confirmed (see `LibraryFlow.askToReanalyse`),
   * from the home screen: its video is downloaded again and its choreography extracted again,
   * which replaces the stored one; the teacher's choices are carried over where they can be,
   * and the ready screen tells which were not. When it fails or is cancelled, the stored
   * choreography stays as it was.
   */
  async reanalyseConfirmed(): Promise<void> {
    if (this.current.name !== "home") {
      return;
    }
    const entry = this.library.takeReanalysis();
    if (entry === undefined) {
      return;
    }
    await this.runPreparation(entry.videoUrl, entry.title, true, (onProgress) =>
      this.engine.reanalyseChoreography({ videoSourceId: entry.videoSourceId }, onProgress),
    );
  }

  /** Cancels the preparation in progress. */
  async cancelPreparation(): Promise<void> {
    if (this.current.name !== "preparing" || this.current.cancelling) {
      return;
    }
    this.show({ ...this.current, cancelling: true });
    try {
      await this.engine.cancelPreparation();
    } catch (reason) {
      this.log("cancelling the preparation failed", reason);
      if (this.current.name === "preparing") {
        this.show({ ...this.current, cancelling: false });
      }
    }
  }

  /** Lists the cameras again, keeping the chosen one when it is still there. */
  async reloadCameras(): Promise<void> {
    if (this.current.name !== "ready") {
      return;
    }
    const generation = this.generation;
    this.show({ ...this.current, camerasLoading: true, error: null });
    let cameras: CameraInfo[] | null = null;
    let error: UiErrorCode | null = null;
    try {
      cameras = await this.engine.listCameras();
    } catch (reason) {
      error = errorCode(reason);
    }
    if (generation !== this.generation || this.current.name !== "ready") {
      return;
    }
    const { setup } = this.current;
    const chosen = setup.choice.cameraIndex;
    const cameraIndex =
      cameras === null || cameras.some((camera) => camera.index === chosen)
        ? chosen
        : (cameras[0]?.index ?? null);
    this.show({
      ...this.current,
      setup: { ...setup, cameras, choice: { ...setup.choice, cameraIndex } },
      camerasLoading: false,
      error,
    });
  }

  /**
   * Makes the candidate `trackId` the reference dancer, from the ready screen. The dance
   * segments shown follow the new reference dancer.
   */
  async selectReferenceDancer(trackId: number): Promise<void> {
    if (this.current.name !== "ready" || this.isChoosing(this.current)) {
      return;
    }
    const { prepared } = this.current.setup;
    if (
      prepared.referenceDancer === trackId ||
      !prepared.candidates.some((candidate) => candidate.trackId === trackId)
    ) {
      return;
    }
    const generation = this.generation;
    this.show({ ...this.current, selecting: trackId, error: null, stopped: false });
    try {
      const selected = await this.engine.selectReferenceDancer({ trackId });
      if (generation !== this.generation || this.current.name !== "ready") {
        return;
      }
      if (selected.storeProblems.length > 0) {
        this.log("choreography store problems", selected.storeProblems);
      }
      const { setup } = this.current;
      this.show({
        ...this.current,
        setup: {
          ...setup,
          prepared: {
            ...setup.prepared,
            referenceDancer: selected.referenceDancer,
            danceSegments: selected.danceSegments,
          },
        },
        selecting: null,
      });
    } catch (reason) {
      if (generation !== this.generation || this.current.name !== "ready") {
        return;
      }
      this.show({ ...this.current, selecting: null, error: errorCode(reason) });
    }
  }

  /** Whether the ready screen waits for the engine to take a choice of the teacher. */
  private isChoosing(screen: Extract<Screen, { name: "ready" }>): boolean {
    return screen.selecting !== null || screen.savingMirroring !== null || screen.regrouping;
  }

  /**
   * Joins the candidates `trackIds`, from the ready screen, when the teacher tells that they are
   * one person: the candidates are ranked again, and the snapshots of those that changed are cut
   * again. A reference dancer among them becomes the joined candidate.
   */
  async joinCandidates(trackIds: readonly number[]): Promise<void> {
    if (this.current.name !== "ready" || this.isChoosing(this.current)) {
      return;
    }
    const { prepared } = this.current.setup;
    const ids = [...new Set(trackIds)];
    if (ids.length < 2 || !ids.every((id) => prepared.candidates.some((c) => c.trackId === id))) {
      return;
    }
    await this.changeCandidates(ids, () =>
      this.engine.joinCandidates({ videoSourceId: prepared.videoSourceId, trackIds: ids }),
    );
  }

  /**
   * Separates the joined candidate `trackId` again into its parts, from the ready screen: the
   * candidates are ranked again, and the snapshots of the parts are cut again.
   */
  async separateCandidate(trackId: number): Promise<void> {
    if (this.current.name !== "ready" || this.isChoosing(this.current)) {
      return;
    }
    const { prepared } = this.current.setup;
    const joined = prepared.candidates.find((candidate) => candidate.trackId === trackId);
    if (joined === undefined || joined.parts.length === 0) {
      return;
    }
    await this.changeCandidates(joined.parts, () =>
      this.engine.separateCandidate({ videoSourceId: prepared.videoSourceId, trackId }),
    );
  }

  /**
   * Waits for `change` of the candidates on the ready screen, then shows the candidates it
   * answers, and cuts again the snapshots of `trackIds`, the candidates that changed: those
   * joined (the joined candidate takes the smallest id among them) or the parts separated.
   */
  private async changeCandidates(
    trackIds: readonly number[],
    change: () => Promise<CandidatesChanged>,
  ): Promise<void> {
    if (this.current.name !== "ready") {
      return;
    }
    const generation = this.generation;
    this.show({ ...this.current, regrouping: true, error: null, stopped: false });
    try {
      const changed = await change();
      if (generation !== this.generation || this.current.name !== "ready") {
        return;
      }
      if (changed.storeProblems.length > 0) {
        this.log("choreography store problems", changed.storeProblems);
      }
      const { setup } = this.current;
      const prepared: PreparedChoreography = {
        ...setup.prepared,
        candidates: changed.candidates,
        referenceDancer: changed.referenceDancer,
        danceSegments: changed.danceSegments,
      };
      this.show({ ...this.current, setup: { ...setup, prepared }, regrouping: false });
      void this.snapshots.reload(prepared, trackIds);
    } catch (reason) {
      if (generation !== this.generation || this.current.name !== "ready") {
        return;
      }
      this.show({ ...this.current, regrouping: false, error: errorCode(reason) });
    }
  }

  /**
   * Chooses how the players copy the reference dancer, from the ready screen: for every round
   * of the video, and the next time it is prepared.
   */
  async selectReferenceMirroring(mirroring: Mirroring): Promise<void> {
    if (this.current.name !== "ready" || this.isChoosing(this.current)) {
      return;
    }
    if (this.current.setup.prepared.mirroring === mirroring) {
      return;
    }
    const generation = this.generation;
    this.show({ ...this.current, savingMirroring: mirroring, error: null, stopped: false });
    try {
      const selected = await this.engine.selectReferenceMirroring({ mirroring });
      if (generation !== this.generation || this.current.name !== "ready") {
        return;
      }
      if (selected.storeProblems.length > 0) {
        this.log("choreography store problems", selected.storeProblems);
      }
      const { setup } = this.current;
      this.show({
        ...this.current,
        setup: { ...setup, prepared: { ...setup.prepared, mirroring: selected.mirroring } },
        savingMirroring: null,
        regrouping: false,
      });
    } catch (reason) {
      if (generation !== this.generation || this.current.name !== "ready") {
        return;
      }
      this.show({ ...this.current, savingMirroring: null, error: errorCode(reason) });
    }
  }

  /** Starts a round with `choice`, from the ready or results screen. */
  async startRound(choice: RoundChoice): Promise<void> {
    const from = this.current;
    if (from.name !== "ready" && from.name !== "results") {
      return;
    }
    if (from.name === "ready" && this.isChoosing(from)) {
      return;
    }
    const setup: Setup = { ...from.setup, choice };
    const request = startRoundRequest(choice, from.setup.prepared.referenceDancer);
    const names = request && playerNames(choice.names, request.players ?? 1);
    if (request === undefined || names === undefined) {
      this.show({
        name: "ready",
        setup,
        camerasLoading: false,
        selecting: null,
        savingMirroring: null,
        regrouping: false,
        error: request === undefined ? "trimText" : "nameTooLong",
        stopped: false,
      });
      return;
    }
    this.lastChoice = choice;
    const generation = this.nextGeneration();
    this.video.rewind();
    this.show({
      name: "round",
      setup,
      started: null,
      round: initialRoundState(request.players, request.bibs ?? null),
      names,
      dancers: request.dancers ?? null,
      needsTap: false,
      stopping: false,
    });
    try {
      const started = await this.engine.startRound(request, (event) =>
        this.onRoundEvent(generation, event),
      );
      if (generation === this.generation && this.current.name === "round") {
        if (started.storeProblems.length > 0) {
          this.log("choreography store problems", started.storeProblems);
        }
        this.show({ ...this.current, started, round: withRoundStarted(this.current.round, started) });
      }
    } catch (reason) {
      if (generation !== this.generation) {
        return;
      }
      this.nextGeneration();
      this.video.rewind();
      this.show({
        name: "ready",
        setup,
        camerasLoading: false,
        selecting: null,
        savingMirroring: null,
        regrouping: false,
        error: errorCode(reason),
        stopped: false,
      });
    }
  }

  private onRoundEvent(generation: number, event: RoundEvent): void {
    const screen = this.current;
    if (generation !== this.generation || screen.name !== "round") {
      return;
    }
    const round = reduceRound(screen.round, event, this.random);
    switch (event.type) {
      case "countdownFinished":
        this.show({ ...screen, round });
        this.playFromStart(generation);
        return;
      case "finished":
        this.nextGeneration();
        this.video.pause();
        this.show({
          name: "results",
          setup: screen.setup,
          players: round.players,
          bibs: round.bibs,
          names: screen.names,
          dancers: screen.dancers,
        });
        return;
      case "stopped":
        this.nextGeneration();
        this.video.rewind();
        this.show({
          name: "ready",
          setup: screen.setup,
          camerasLoading: false,
          selecting: null,
          savingMirroring: null,
          regrouping: false,
          error: null,
          stopped: true,
        });
        return;
      default:
        if (round !== screen.round) {
          this.show({ ...screen, round });
        }
    }
  }

  private playFromStart(generation: number): void {
    this.video.playFromStart().catch((reason: unknown) => {
      if (generation !== this.generation || this.current.name !== "round") {
        return;
      }
      if (isAutoplayRefusal(reason)) {
        this.show({ ...this.current, needsTap: true });
      } else {
        this.log("the video cannot be played", reason);
      }
    });
  }

  /** Starts the video by hand when it could not start by itself. */
  tapToPlay(): void {
    if (this.current.name !== "round" || !this.current.needsTap) {
      return;
    }
    this.show({ ...this.current, needsTap: false });
    this.video.resume().catch((reason: unknown) => this.log("the video cannot be played", reason));
  }

  /** Pauses or resumes the video while the round plays. The engine follows the video. */
  togglePause(): void {
    if (this.current.name !== "round") {
      return;
    }
    const { phase } = this.current.round;
    if (phase !== "playing" && phase !== "paused") {
      return;
    }
    if (this.video.paused) {
      this.video.resume().catch((reason: unknown) => this.log("the video cannot be played", reason));
    } else {
      this.video.pause();
    }
  }

  /** Stops the round. The engine answers with `stopped`, which leads back to the ready screen. */
  async stopRound(): Promise<void> {
    if (this.current.name !== "round" || this.current.stopping) {
      return;
    }
    const generation = this.generation;
    this.show({ ...this.current, stopping: true });
    this.video.pause();
    try {
      await this.engine.stopRound();
    } catch (reason) {
      if (generation !== this.generation || this.current.name !== "round") {
        return;
      }
      this.nextGeneration();
      this.video.rewind();
      this.show({
        name: "ready",
        setup: this.current.setup,
        camerasLoading: false,
        selecting: null,
        savingMirroring: null,
        regrouping: false,
        error: errorCode(reason),
        stopped: true,
      });
    }
  }

  /** Dances the same video again with the same choices, from the results. */
  async playAgain(): Promise<void> {
    if (this.current.name === "results") {
      await this.startRound(this.current.setup.choice);
    }
  }

  /** Goes back from the results to the ready screen, to change the choices. */
  openSettings(): void {
    if (this.current.name === "results") {
      this.show({
        name: "ready",
        setup: this.current.setup,
        camerasLoading: false,
        selecting: null,
        savingMirroring: null,
        regrouping: false,
        error: null,
        stopped: false,
      });
    }
  }

  /** Forgets the prepared video and goes back to the home screen. */
  async newVideo(): Promise<void> {
    if (this.current.name !== "ready" && this.current.name !== "results") {
      return;
    }
    this.nextGeneration();
    this.snapshots.forget();
    this.video.unload();
    this.show({ name: "home", url: "", error: null });
    try {
      await this.engine.discardChoreography();
    } catch (reason) {
      this.log("discarding the choreography failed", reason);
    }
  }
}
