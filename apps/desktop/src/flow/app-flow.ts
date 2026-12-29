/**
 * The flow of the game, from pasting a video URL to the results, driven by the engine and the
 * teacher's actions. It knows nothing about the DOM: the view renders its screens and calls its
 * actions, and the `<video>` element is behind the `VideoPort`.
 */

import type {
  BestMoment,
  BibColour,
  CameraInfo,
  CandidatePose,
  CandidatesChanged,
  CommunityDance,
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
  isRoundOver,
  reduceRound,
  withRoundStarted,
  type PlayerView,
  type RoundState,
} from "../round/round-state";
import { playerNames, type PlayerName } from "../round/player-name";
import { CandidateSnapshots } from "./candidate-snapshots";
import { LibraryFlow, type CopyText } from "./library";
import { CommunityFlow } from "./community";
import { keptChoice } from "./dancer-lineup";
import { DEFAULT_ROUND_CHOICE, startRoundRequest, type RoundChoice } from "./round-choice";
import {
  OPEN_PAUSE_MENU,
  RESUME_COUNTDOWN_SECS,
  nextResumeStep,
  pauseKeyAction,
  type PauseKey,
  type PauseMenu,
} from "./pause-menu";
import { FINISH_MS } from "../results/results-sequence";
import { advanceLoading, startLoading, type Loading, type LoadingKind } from "./loading";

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

/**
 * The picture of the video on the loading screen: its video thumbnail as a data URL, else the
 * skeleton of its signature pose; neither for a new video until the engine fetches it.
 */
export interface LoadingPicture {
  readonly thumbnail: string | null;
  readonly signaturePose: CandidatePose | null;
}

/** No picture yet. */
const NO_PICTURE: LoadingPicture = { thumbnail: null, signaturePose: null };

/** The screen on show, with everything it needs. */
export type Screen =
  | { readonly name: "home"; readonly url: string; readonly error: UiErrorCode | null }
  | {
      readonly name: "preparing";
      readonly url: string;
      /**
       * The video's title, when it was picked from the library and has one, or once the engine
       * fetched the video and reported it; `null` until then.
       */
      readonly title: string | null;
      /** What is loaded: a new video, a library dance, or a library entry analysed again. */
      readonly kind: LoadingKind;
      /** The video's picture. */
      readonly picture: LoadingPicture;
      /** The last progress, or `null` before the first. */
      readonly progress: PreparationProgress | null;
      /** How far the loading has got, for the bar, the time left and cancelling. */
      readonly loading: Loading;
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
      /**
       * The `trackId` each player follows, by player index (possibly the same for all), or `null`
       * when all follow the reference dancer without a line-up.
       */
      readonly dancers: readonly number[] | null;
      /** Whether the video could not start by itself and waits for a click. */
      readonly needsTap: boolean;
      /** Whether the round is being stopped, to quit or to restart it. */
      readonly stopping: boolean;
      /** Whether the round is being stopped to start again at once with the same choices. */
      readonly restarting: boolean;
      /** The pause menu, while the round is paused, or `null` while it plays. */
      readonly pause: PauseMenu | null;
      /** Counts the rounds started, so that a restarted round shows on a fresh screen. */
      readonly roundId: number;
      /**
       * The end of the round on show ("Fine!" over the last frame, ADR 0023), with what the
       * results need from it, or `null` while the round runs.
       */
      readonly finish: RoundFinish | null;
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
       * The `trackId` each player followed, by player index (the results name them only when they
       * danced different parts), or `null` when all followed the reference dancer without a
       * line-up.
       */
      readonly dancers: readonly number[] | null;
      /**
       * The resting players, by player index: their dancer did not dance in the round, so they
       * rested all round and are not ranked (`RoundStarted.restingPlayers`).
       */
      readonly resting: readonly number[];
      /**
       * Each player's best moment, for the replay: poses only, held for this screen alone and
       * forgotten with it.
       */
      readonly bestMoments: readonly BestMoment[];
    };

/**
 * A round that has just finished, for the moment "Fine!" shows over its last frame before the
 * results: the players' best moments, held until the results take them.
 */
export interface RoundFinish {
  readonly bestMoments: readonly BestMoment[];
}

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
  /** The timers of the resume countdown; the browser's by default. */
  readonly timers?: FlowTimers;
}

/** One-shot timers, like `setTimeout` and `clearTimeout`. Replaceable in tests. */
export interface FlowTimers {
  setTimeout(callback: () => void, ms: number): unknown;
  clearTimeout(handle: unknown): void;
}

/** The browser's own timers. */
export const BROWSER_FLOW_TIMERS: FlowTimers = {
  setTimeout: (callback, ms) => globalThis.setTimeout(callback, ms),
  clearTimeout: (handle) => globalThis.clearTimeout(handle as ReturnType<typeof setTimeout>),
};

/** How long each second of the resume countdown lasts, in milliseconds. */
export const RESUME_STEP_MS = 1000;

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
  /** The community library (ADR 0033), in the library's tabs when this computer has the shared data. */
  readonly community: CommunityFlow;
  /** The candidate snapshots the ready screen shows, for the prepared video. */
  readonly snapshots: CandidateSnapshots;
  private readonly engine: Engine;
  private readonly video: VideoPort;
  private readonly random: Random;
  private readonly videoSource: (prepared: PreparedChoreography) => string;
  private readonly log: (message: string, detail?: unknown) => void;
  private readonly timers: FlowTimers;
  /** The pending step of the resume countdown, if any. */
  private resumeTimer: unknown = undefined;
  /** The end of the "Fine!" moment of a finished round, if pending. */
  private finishTimer: unknown = undefined;
  /** How many rounds were started, for `roundId`. */
  private roundsStarted = 0;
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
    this.timers = options.timers ?? BROWSER_FLOW_TIMERS;
    this.library = new LibraryFlow(this.engine, this.log, options.copyText);
    this.community = new CommunityFlow(this.engine, this.log, this.timers);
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
    if (screen.name !== "round" || screen.pause?.kind !== "resuming") {
      this.cancelResumeTimer();
    }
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
    await this.prepareAs("newVideo", url, title, NO_PICTURE);
  }

  /** Prepares the video at `url` as `kind`, showing `title` and `picture` while it loads. */
  private async prepareAs(
    kind: LoadingKind,
    url: string,
    title: string | null,
    picture: LoadingPicture,
  ): Promise<void> {
    if (this.current.name !== "home") {
      return;
    }
    const trimmed = url.trim();
    if (trimmed === "") {
      this.show({ name: "home", url, error: "emptyUrl" });
      return;
    }
    await this.runPreparation(trimmed, title, kind, picture, (onProgress) =>
      this.engine.prepareChoreography({ url: trimmed }, onProgress),
    );
  }

  /** The picture the library has of `entry`, for its loading screen. */
  private pictureOf(entry: LibraryEntry): LoadingPicture {
    return {
      thumbnail: this.library.state.thumbnails[entry.videoSourceId] ?? null,
      signaturePose: entry.signaturePose,
    };
  }

  /**
   * Shows the loading screen while `start` prepares the video at `url`, then the ready
   * screen; back on the home screen, with why, when it fails. The video fetched gives the screen
   * its title and its video thumbnail, when the engine has them.
   */
  private async runPreparation(
    url: string,
    title: string | null,
    kind: LoadingKind,
    picture: LoadingPicture,
    start: (onProgress: (progress: PreparationProgress) => void) => Promise<PreparedChoreography>,
  ): Promise<void> {
    const generation = this.nextGeneration();
    this.snapshots.forget();
    this.show({
      name: "preparing",
      url,
      title,
      kind,
      picture,
      progress: null,
      loading: startLoading(kind),
      cancelling: false,
    });
    try {
      const prepared = await start((progress) => {
        if (generation !== this.generation || this.current.name !== "preparing") {
          return;
        }
        const current = this.current;
        const fetched = progress.type === "videoFetched" ? progress : null;
        this.show({
          ...current,
          progress,
          loading: advanceLoading(current.loading, progress),
          title: fetched?.title ?? current.title,
          picture:
            fetched?.thumbnail != null ? { ...current.picture, thumbnail: fetched.thumbnail } : current.picture,
        });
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
   * and with whom the players followed in the last round of this video (see `keptChoice`).
   */
  private choiceForNewVideo(prepared: PreparedChoreography): RoundChoice {
    return {
      ...this.lastChoice,
      dancers: keptChoice(prepared.dancerLineup, prepared.candidates),
      trimStart: "",
      trimEnd: "",
    };
  }

  /**
   * Prepares a video of the library, from the home screen. Its choreography comes from the
   * store, with the teacher's choices: only the video is downloaded again, and not even that
   * when it is in the playback cache (ADR 0028). When the download fails, the entry stays in the
   * library.
   */
  async prepareFromLibrary(entry: LibraryEntry): Promise<void> {
    await this.prepareAs("libraryDance", entry.videoUrl, entry.title, this.pictureOf(entry));
  }

  /**
   * Prepares a dance of the community library (ADR 0033), from the home screen: one already in the
   * teacher's own library ("Già tuo") as that library entry, with the teacher's choices; any other
   * by its address, whose moves come from the shared data instead of a study (a short load), the
   * published picture and the title showing meanwhile. Once prepared it is in the teacher's own
   * library like any other video.
   */
  async prepareFromCommunity(dance: CommunityDance): Promise<void> {
    const own = dance.inLibrary
      ? this.library.state.entries?.find((entry) => entry.videoSourceId === dance.videoSourceId)
      : undefined;
    if (own !== undefined) {
      await this.prepareFromLibrary(own);
      return;
    }
    const picture: LoadingPicture = {
      thumbnail: this.community.state.thumbnails[dance.videoSourceId] ?? null,
      signaturePose: null,
    };
    await this.prepareAs("communityDance", dance.videoUrl, dance.title, picture);
  }

  /**
   * Analyses again the library entry the teacher confirmed (see `LibraryFlow.askToReanalyse`),
   * from the home screen: its video is taken from the playback cache or downloaded again, and its
   * choreography extracted again, which replaces the stored one; the teacher's choices are
   * carried over where they can be, and the ready screen tells which were not. When it fails or
   * is cancelled, the stored choreography stays as it was.
   */
  async reanalyseConfirmed(): Promise<void> {
    if (this.current.name !== "home") {
      return;
    }
    const entry = this.library.takeReanalysis();
    if (entry === undefined) {
      return;
    }
    await this.runPreparation(entry.videoUrl, entry.title, "reanalysis", this.pictureOf(entry), (onProgress) =>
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
    await this.beginRound({ ...from.setup, choice });
  }

  /** Starts a round of `setup` with its choices; back on the ready screen when it cannot start. */
  private async beginRound(setup: Setup): Promise<void> {
    const { choice } = setup;
    const request = startRoundRequest(choice, setup.prepared.referenceDancer);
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
    this.roundsStarted += 1;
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
      restarting: false,
      pause: null,
      roundId: this.roundsStarted,
      finish: null,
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
        // Paused during the countdown: the video starts when the teacher resumes.
        if (screen.pause === null) {
          this.playFromStart(generation);
        }
        return;
      case "finished":
        this.finishRound(screen, round, event.bestMoments);
        return;
      case "stopped":
        this.nextGeneration();
        if (screen.restarting) {
          // `restartRound` starts the next round once the engine has stopped this one.
          return;
        }
        this.video.rewind();
        this.show(this.stoppedReadyScreen(screen.setup, null));
        return;
      default:
        if (round !== screen.round) {
          this.show({ ...screen, round });
        }
    }
  }

  /**
   * The round is over: "Fine!" shows over its last frame, with the players' HUDs, for
   * `FINISH_MS`, then the results (ADR 0023). The pause menu closes; nothing can pause or stop
   * the round any more.
   */
  private finishRound(
    screen: Extract<Screen, { name: "round" }>,
    round: RoundState,
    bestMoments: readonly BestMoment[],
  ): void {
    this.nextGeneration();
    this.cancelResumeTimer();
    this.video.pause();
    this.show({ ...screen, round, pause: null, needsTap: false, finish: { bestMoments } });
    const generation = this.generation;
    this.cancelFinishTimer();
    this.finishTimer = this.timers.setTimeout(() => {
      this.finishTimer = undefined;
      if (generation === this.generation) {
        this.showResults();
      }
    }, FINISH_MS);
  }

  /**
   * Skips the rest of the "Fine!" moment of a finished round, straight to the results: Enter,
   * Space, Escape or a click. Returns whether there was one to skip.
   */
  skipFinish(): boolean {
    if (this.current.name !== "round" || this.current.finish === null) {
      return false;
    }
    this.showResults();
    return true;
  }

  /** Shows the results of the finished round on show. */
  private showResults(): void {
    const screen = this.current;
    if (screen.name !== "round" || screen.finish === null) {
      return;
    }
    this.cancelFinishTimer();
    this.show({
      name: "results",
      setup: screen.setup,
      players: screen.round.players,
      bibs: screen.round.bibs,
      names: screen.names,
      dancers: screen.dancers,
      resting: screen.started?.restingPlayers ?? [],
      bestMoments: screen.finish.bestMoments,
    });
  }

  private cancelFinishTimer(): void {
    if (this.finishTimer !== undefined) {
      this.timers.clearTimeout(this.finishTimer);
      this.finishTimer = undefined;
    }
  }

  private playFromStart(generation: number): void {
    this.play(generation, this.video.playFromStart());
  }

  /**
   * Waits for the video to play; when the browser refuses to play it by itself, the round screen
   * asks for a tap.
   */
  private play(generation: number, playing: Promise<void>): void {
    playing.catch((reason: unknown) => {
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
    if (this.current.name !== "round" || !this.current.needsTap || this.current.pause !== null) {
      return;
    }
    this.show({ ...this.current, needsTap: false });
    this.video.resume().catch((reason: unknown) => this.log("the video cannot be played", reason));
  }

  /**
   * Pauses the round and opens the pause menu: the video pauses, and the engine with it, so that
   * no paused time is judged. Also during the countdown, so that the teacher can quit or restart
   * before the dance starts, and during the resume countdown, which it stops.
   */
  pauseRound(): void {
    const screen = this.current;
    if (screen.name !== "round" || screen.stopping || isRoundOver(screen.round)) {
      return;
    }
    if (screen.pause?.kind === "menu") {
      return;
    }
    if (!this.video.paused) {
      this.video.pause();
    }
    this.show({ ...screen, pause: OPEN_PAUSE_MENU, needsTap: false });
  }

  /**
   * A pause key pressed on the round screen (see `pauseKeyAction`), with `onButton` telling
   * whether the focus is on a button. Returns whether the key did something, so that the page
   * does not act on it as well.
   */
  pressPauseKey(key: PauseKey, onButton: boolean): boolean {
    const screen = this.current;
    if (screen.name !== "round" || screen.stopping) {
      return false;
    }
    if (screen.finish !== null) {
      // Over: a pause key skips "Fine!" instead.
      return this.skipFinish();
    }
    switch (pauseKeyAction(screen.pause, key, onButton)) {
      case "pause":
        this.pauseRound();
        return true;
      case "resume":
        this.resumeRound();
        return true;
      case "backToMenu":
        this.backToPauseMenu();
        return true;
      case "none":
        return false;
    }
  }

  /**
   * Resumes the round from the pause menu ("Riprendi"): a short resume countdown, then the video
   * plays from where it paused. The players get back into position meanwhile, while the video
   * and the judging stay paused.
   */
  resumeRound(): void {
    const screen = this.current;
    if (screen.name !== "round" || screen.stopping || screen.pause?.kind !== "menu") {
      return;
    }
    if (screen.pause.confirmingQuit) {
      return;
    }
    this.show({ ...screen, pause: { kind: "resuming", secondsLeft: RESUME_COUNTDOWN_SECS } });
    this.scheduleResumeStep(this.generation);
  }

  private scheduleResumeStep(generation: number): void {
    this.cancelResumeTimer();
    this.resumeTimer = this.timers.setTimeout(() => {
      this.resumeTimer = undefined;
      this.resumeStep(generation);
    }, RESUME_STEP_MS);
  }

  private cancelResumeTimer(): void {
    if (this.resumeTimer !== undefined) {
      this.timers.clearTimeout(this.resumeTimer);
      this.resumeTimer = undefined;
    }
  }

  /** One second of the resume countdown; at its end the video plays again. */
  private resumeStep(generation: number): void {
    const screen = this.current;
    if (generation !== this.generation || screen.name !== "round" || screen.pause?.kind !== "resuming") {
      return;
    }
    const next = nextResumeStep(screen.pause.secondsLeft);
    this.show({ ...screen, pause: next });
    if (next !== null) {
      this.scheduleResumeStep(generation);
      return;
    }
    // Before the engine's countdown is over, its end starts the video from the start.
    const { phase } = screen.round;
    if (phase === "playing" || phase === "paused") {
      this.play(generation, this.video.resume());
    }
  }

  /** Goes back to the pause menu: from the quit confirmation, or stopping the resume countdown. */
  backToPauseMenu(): void {
    const screen = this.current;
    if (screen.name !== "round" || screen.stopping || screen.pause === null) {
      return;
    }
    if (screen.pause.kind === "menu" && !screen.pause.confirmingQuit) {
      return;
    }
    this.show({ ...screen, pause: OPEN_PAUSE_MENU });
  }

  /**
   * Asks in the pause menu whether to quit ("Esci"), since the round's scores are lost: never a
   * browser dialog.
   */
  askToQuit(): void {
    const screen = this.current;
    if (screen.name !== "round" || screen.stopping || screen.pause?.kind !== "menu") {
      return;
    }
    if (!screen.pause.confirmingQuit) {
      this.show({ ...screen, pause: { kind: "menu", confirmingQuit: true } });
    }
  }

  /** Quits the round once the teacher confirmed it, back to the ready screen. */
  async quitRound(): Promise<void> {
    const screen = this.current;
    if (screen.name !== "round" || screen.pause?.kind !== "menu" || !screen.pause.confirmingQuit) {
      return;
    }
    await this.stopRound();
  }

  /**
   * Starts the round again from the pause menu ("Ricomincia"), with the same choices: the engine
   * stops this round, then a new one counts down from the start of the video.
   */
  async restartRound(): Promise<void> {
    const screen = this.current;
    if (screen.name !== "round" || screen.stopping || screen.pause?.kind !== "menu") {
      return;
    }
    if (screen.pause.confirmingQuit) {
      return;
    }
    this.show({ ...screen, stopping: true, restarting: true });
    this.video.pause();
    try {
      await this.engine.stopRound();
    } catch (reason) {
      if (this.current.name === "round" && this.current.restarting) {
        this.nextGeneration();
        this.video.rewind();
        this.show(this.stoppedReadyScreen(this.current.setup, errorCode(reason)));
      }
      return;
    }
    // The engine's `stopped` may come before or after its answer: either way the round is over.
    const now = this.current;
    if (now.name === "round" && now.restarting) {
      await this.beginRound(now.setup);
    }
  }

  /** The ready screen after a round stopped before its end, with why when it failed. */
  private stoppedReadyScreen(setup: Setup, error: UiErrorCode | null): Screen {
    return {
      name: "ready",
      setup,
      camerasLoading: false,
      selecting: null,
      savingMirroring: null,
      regrouping: false,
      error,
      stopped: true,
    };
  }

  /**
   * Stops the round, as quitting from the pause menu does. The engine answers with `stopped`,
   * which leads back to the ready screen.
   */
  async stopRound(): Promise<void> {
    // A finished round has nothing left to stop.
    if (this.current.name !== "round" || this.current.stopping || this.current.finish !== null) {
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
      this.show(this.stoppedReadyScreen(this.current.setup, errorCode(reason)));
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
