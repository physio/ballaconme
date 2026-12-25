/**
 * Renders the screens of the flow into the page, and turns clicks into flow actions.
 * The `<video>` element stays in place across screens; the round screen is drawn over it.
 */

import type { AppFlow, Screen } from "../flow/app-flow";
import { otherLanguage, stringsFor, type Language, type Strings } from "../i18n/strings";
import { el } from "./dom";
import type { Repeat } from "./candidate-picker";
import type { ProgressSource } from "../playback/follow-playback";
import { RoundView, type FrameScheduler } from "./round-view";
import { LibraryView } from "./library-view";
import { HomeView, PreparingView, ReadyView, ResultsView } from "./setup-views";
import { replayForResults } from "../replay/replay-view";

/** A screen on show: its name, its root element and how to update it. */
interface ShownScreen {
  /** The screen's name, and which round for the round screen: a restarted round starts afresh. */
  readonly key: string;
  readonly root: HTMLElement;
  update(screen: Screen): void;
  focus?(): void;
  /** Lets go of what the screen holds on to outside its elements. */
  dispose?(): void;
  /** Shows or hides the developer overlay, on the screens that have one. */
  setDeveloperOverlay?(shown: boolean): void;
}

/** What tells one screen on show from the next: its name, and which round. */
function screenKey(screen: Screen): string {
  return screen.name === "round" ? `round-${screen.roundId}` : screen.name;
}

/** What the view is made of. */
export interface AppViewOptions {
  readonly root: HTMLElement;
  readonly flow: AppFlow;
  readonly video: HTMLVideoElement;
  /** What the round screen's progress bar follows: `video` unless told otherwise. */
  readonly playback?: ProgressSource;
  readonly language: Language;
  /** Called when the teacher switches language, to remember it. */
  readonly onLanguageChange?: (language: Language) => void;
  readonly scheduleFrame?: FrameScheduler;
  /** Animates the candidates' thumbnails; `setInterval` by default. */
  readonly repeat?: Repeat;
  /** The clock of the replay on the results, in milliseconds; `performance.now` by default. */
  readonly now?: () => number;
  /** Whether the system asks for less motion; the `prefers-reduced-motion` query by default. */
  readonly reducedMotion?: () => boolean;
}

/** The whole UI. */
export class AppView {
  private readonly root: HTMLElement;
  private readonly flow: AppFlow;
  private readonly layer = el("div", "screen-layer");
  private readonly onLanguageChange: (language: Language) => void;
  private readonly scheduleFrame: FrameScheduler;
  private readonly repeat: Repeat | undefined;
  private readonly now: () => number;
  private readonly reducedMotion: (() => boolean) | undefined;
  private readonly playback: ProgressSource;
  private strings: Strings;
  private shown: ShownScreen | undefined;
  /** Whether the developer overlay is on, across rounds. Off by default. */
  private developerOverlay = false;

  constructor(options: AppViewOptions) {
    this.root = options.root;
    this.flow = options.flow;
    this.strings = stringsFor(options.language);
    this.onLanguageChange = options.onLanguageChange ?? (() => undefined);
    this.scheduleFrame =
      options.scheduleFrame ?? ((draw) => void window.requestAnimationFrame(() => draw()));
    this.repeat = options.repeat;
    this.now = options.now ?? (() => performance.now());
    this.reducedMotion = options.reducedMotion;
    this.playback = options.playback ?? options.video;
    options.video.classList.add("stage-video");
    this.root.replaceChildren(options.video, this.layer);
    document.documentElement.lang = this.strings.language;
    this.flow.subscribe((screen) => this.render(screen));
    this.render(this.flow.screen);
  }

  /** The language on show. */
  get language(): Language {
    return this.strings.language;
  }

  /** Turns the developer overlay on or off: the round screen shows the pose latency. */
  toggleDeveloperOverlay(): void {
    this.developerOverlay = !this.developerOverlay;
    this.shown?.setDeveloperOverlay?.(this.developerOverlay);
  }

  /** Switches to `language` and draws the screen again. */
  setLanguage(language: Language): void {
    this.strings = stringsFor(language);
    document.documentElement.lang = language;
    this.shown?.dispose?.();
    this.shown = undefined;
    this.render(this.flow.screen);
    this.onLanguageChange(language);
  }

  private render(screen: Screen): void {
    this.root.dataset.screen = screen.name;
    if (this.shown?.key === screenKey(screen)) {
      this.shown.update(screen);
      return;
    }
    this.shown?.dispose?.();
    this.shown = this.create(screen);
    this.layer.replaceChildren(this.shown.root);
    this.shown.focus?.();
  }

  private create(screen: Screen): ShownScreen {
    const strings = this.strings;
    const flow = this.flow;
    switch (screen.name) {
      case "home": {
        const view = new HomeView(strings, screen, {
          prepare: (url) => void flow.prepare(url),
          switchLanguage: () => this.setLanguage(otherLanguage(strings.language)),
        });
        // The library: loaded again each time the home screen shows, since every preparation
        // and every choice of the teacher may have changed it.
        const library = flow.library;
        library.cancelDelete();
        library.cancelReanalyse();
        const libraryView = new LibraryView(strings, library.state, {
          pick: (entry) => void flow.prepareFromLibrary(entry),
          setQuery: (query) => library.setQuery(query),
          askToDelete: (id) => library.askToDelete(id),
          confirmDelete: () => void library.confirmDelete(),
          cancelDelete: () => library.cancelDelete(),
          askToReanalyse: (id) => library.askToReanalyse(id),
          confirmReanalyse: () => void flow.reanalyseConfirmed(),
          cancelReanalyse: () => library.cancelReanalyse(),
          copyLink: (id) => void library.copyLink(id),
        });
        view.librarySlot.append(libraryView.root);
        const stopListening = library.subscribe((state) => libraryView.update(strings, state));
        void library.refresh();
        return {
          key: screenKey(screen),
          root: view.root,
          update: (next) => next.name === "home" && view.update(strings, next),
          focus: () => view.focus(),
          dispose: () => stopListening(),
        };
      }
      case "preparing": {
        const view = new PreparingView(strings, screen, {
          cancel: () => void flow.cancelPreparation(),
        });
        return {
          key: screenKey(screen),
          root: view.root,
          update: (next) => next.name === "preparing" && view.update(strings, next),
        };
      }
      case "ready": {
        const snapshots = flow.snapshots;
        const view = new ReadyView(
          strings,
          screen,
          {
            start: (choice) => void flow.startRound(choice),
            selectReferenceDancer: (trackId) => void flow.selectReferenceDancer(trackId),
            selectReferenceMirroring: (mirroring) => void flow.selectReferenceMirroring(mirroring),
            joinCandidates: (trackIds) => void flow.joinCandidates(trackIds),
            separateCandidate: (trackId) => void flow.separateCandidate(trackId),
            reloadCameras: () => void flow.reloadCameras(),
            newVideo: () => void flow.newVideo(),
          },
          this.repeat,
        );
        // The candidate snapshots: loaded while the ready screen shows, held for the video.
        view.showSnapshots(snapshots.state);
        const stopShowing = snapshots.subscribe((state) => view.showSnapshots(state));
        void snapshots.load(screen.setup.prepared);
        return {
          key: screenKey(screen),
          root: view.root,
          update: (next) => next.name === "ready" && view.update(strings, next),
          focus: () => view.focus(),
          dispose: () => {
            stopShowing();
            snapshots.stop();
          },
        };
      }
      case "round": {
        const view = new RoundView(
          strings,
          {
            pause: () => flow.pauseRound(),
            resume: () => flow.resumeRound(),
            restart: () => void flow.restartRound(),
            askToQuit: () => flow.askToQuit(),
            cancelQuit: () => flow.backToPauseMenu(),
            quit: () => void flow.quitRound(),
            tapToPlay: () => flow.tapToPlay(),
          },
          this.scheduleFrame,
          this.playback,
        );
        view.update(screen);
        view.setDeveloperOverlay(this.developerOverlay);
        return {
          key: screenKey(screen),
          root: view.root,
          update: (next) => next.name === "round" && view.update(next),
          dispose: () => view.dispose(),
          setDeveloperOverlay: (shown) => view.setDeveloperOverlay(shown),
        };
      }
      case "results": {
        const view = new ResultsView(strings, screen, {
          playAgain: () => void flow.playAgain(),
          changePlayers: () => flow.openSettings(),
          newVideo: () => void flow.newVideo(),
        });
        // The replay of the players' best moves: poses only, forgotten with the screen.
        const replay = replayForResults(strings, screen, {
          scheduleFrame: this.scheduleFrame,
          now: this.now,
          onSkip: () => view.focus(),
          reducedMotion: this.reducedMotion?.(),
        });
        if (replay !== null) {
          view.replaySlot.append(replay.root);
        }
        return {
          key: screenKey(screen),
          root: view.root,
          update: () => undefined,
          focus: () => view.focus(),
          dispose: () => replay?.dispose(),
        };
      }
    }
  }
}
