/**
 * Renders the screens of the flow into the page, and turns clicks and keys into flow actions.
 * The `<video>` element stays in place across screens; the round screen is drawn over it.
 *
 * Every screen follows the game's navigation model (ADR 0021): one selection, moved by the arrow
 * keys and the mouse, confirmed with Enter or Space; Escape and Backspace go back. Each screen
 * opens with its default selection, and going back has a destination on every screen: the
 * preparation cancels (asking first once the study is under way), the lobby asks before going
 * back to the library and its dance settings go back to it, the results skip their sequence to
 * its end and then go back to the library (on the video danced last), the pause menu resumes,
 * dialogs close. The home screen has
 * nothing to go back to: there back opens the game menu (full screen, quit the game; ADR 0027).
 *
 * The app's own updates (ADR 0031) show on the home screen only: an update found during a
 * preparation, a round or the results is offered once the teacher is back home.
 *
 * Under every screen the prompt bar shows the keys that work there (ADR 0025), with the glyphs of
 * the input device used last (ADR 0026); during the dance it shrinks to the pause key in a corner.
 */

import type { AppFlow, Screen } from "../flow/app-flow";
import { otherLanguage, stringsFor, type Language, type Strings } from "../i18n/strings";
import { el } from "./dom";
import type { Repeat } from "./candidate-picker";
import type { ProgressSource } from "../playback/follow-playback";
import { keepsFromBrowser, pageKeyFallback, roundKeyCommand, skipsFinish } from "./keys";
import { Navigator, isTextField, onBack, type Measure } from "./navigator";
import { gamepadAction, type GamepadCommand } from "../input/gamepad-mapping";
import { LastInputDevice } from "../input/input-device";
import { PromptBar, readPromptState, roundPromptPlace } from "./prompt-bar";
import { glyphsFor, promptsFor, type GlyphSet, type PromptCommand, type PromptState } from "./prompts";
import { isRoundOver } from "../round/round-state";
import { RoundView, type FrameScheduler } from "./round-view";
import { HomeView } from "./home-view";
import type { ColleaguesServerActions } from "./colleagues-panel";
import type { GameMenuActions } from "./game-menu";
import { BROWSER_CLOCK, PreparingView, type LoadingClock } from "./setup-views";
import { ReadyView, type LobbySelection, type VideoFacts } from "./ready-view";
import { entryPicture } from "./library-view";
import { hasReplay, prefersReducedMotion, replayForResults } from "../replay/replay-view";
import { ResultsView } from "../results/results-view";
import type { UpdateFlow } from "../update/update-flow";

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
  /** Where an element is on the screen, for the arrow keys; `getBoundingClientRect` by default. */
  readonly measure?: Measure;
  /**
   * Full screen, quitting and the app version, for the game menu; a window that never changes,
   * and no version, by default.
   */
  readonly game?: GameMenuActions;
  /** The loading screen's clock, for the time left; the browser's by default. */
  readonly loadingClock?: LoadingClock;
  /** The app's own updates (ADR 0031), offered on the home screen; none by default. */
  readonly updates?: UpdateFlow;
  /** The colleagues' server, in the game menu (ADR 0033); none by default. */
  readonly colleagues?: ColleaguesServerActions;
}

/** The game menu's actions when the app is given no window to change, as in the tests. */
const NO_WINDOW: GameMenuActions = {
  fullscreen: { fullscreen: false, set: () => undefined, subscribe: () => () => undefined },
  quit: () => undefined,
  version: async () => null,
};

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
  private readonly game: GameMenuActions;
  private readonly loadingClock: LoadingClock;
  private readonly updates: UpdateFlow | undefined;
  private readonly colleagues: ColleaguesServerActions | undefined;
  private strings: Strings;
  private shown: ShownScreen | undefined;
  /** Whether the developer overlay is on, across rounds. Off by default. */
  private developerOverlay = false;
  private readonly navigator: Navigator;
  /** The video of the last ready screen, so that the library selects it again on the way back. */
  private lastDanced: string | null = null;
  /** Where the next lobby opens its selection: the first player card after "Cambia giocatori". */
  private lobbySelection: LobbySelection = "start";
  /**
   * The input device used last (ADR 0026), also on the root as `data-input`, so that the button
   * prompts can show the keys or the gamepad's buttons.
   */
  readonly inputDevice = new LastInputDevice();
  /** The keys that work on the screen on show, under it. */
  private readonly promptBar: PromptBar;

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
    this.game = options.game ?? NO_WINDOW;
    this.loadingClock = options.loadingClock ?? BROWSER_CLOCK;
    this.updates = options.updates;
    this.colleagues = options.colleagues === undefined ? undefined : this.following(options.colleagues);
    options.video.classList.add("stage-video");
    this.promptBar = new PromptBar(this.strings, this.glyphs(), (command) =>
      this.runPrompt(command),
    );
    this.root.replaceChildren(options.video, this.layer, this.promptBar.root);
    this.navigator = new Navigator({
      root: this.root,
      screen: () => this.shown?.root ?? null,
      measure: options.measure,
    });
    this.watchPrompts();
    document.documentElement.lang = this.strings.language;
    this.root.dataset.input = this.inputDevice.current;
    this.inputDevice.subscribe((device) => {
      this.root.dataset.input = device;
      // The prompts show the keys, or the gamepad's buttons, of the device used last.
      this.promptBar.setGlyphs(this.glyphs());
    });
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

  /**
   * Handles a key press, and returns whether it did something, so that the page does not act on
   * it as well. During a round Space and Escape act on the pause (ADR 0019) and F3 shows the
   * developer overlay; everywhere else, and in the pause menu, the keys navigate (ADR 0021). A
   * presentation remote's keys do the same (ADR 0026, `keys.ts`).
   */
  handleKey(event: KeyboardEvent): boolean {
    this.inputDevice.use("keyboard");
    const handled = this.handleGameKey(event);
    this.refreshPrompts();
    return handled;
  }

  /** The keys of the game: the round's first, then the navigation. */
  private handleGameKey(event: KeyboardEvent): boolean {
    const { screen } = this.flow;
    if (screen.name === "round" && screen.finish !== null && skipsFinish(event)) {
      // "Fine!" at the end of the round: Enter, Space and Escape skip it to the results.
      event.preventDefault();
      this.flow.skipFinish();
      return true;
    }
    const roundCommand = this.flow.screen.name === "round" ? roundKeyCommand(event) : undefined;
    if (roundCommand === "toggleDeveloperOverlay") {
      event.preventDefault();
      this.toggleDeveloperOverlay();
      return true;
    }
    if (roundCommand !== undefined) {
      const focused = document.activeElement;
      if (this.flow.pressPauseKey(roundCommand, focused instanceof HTMLButtonElement)) {
        // Space would otherwise also press the focused button, such as Pause.
        event.preventDefault();
        if (focused instanceof HTMLElement && roundCommand === "space") {
          focused.blur();
        }
        return true;
      }
      if (roundCommand === "escape") {
        // During a round Escape is the pause key only, even when it does nothing.
        event.preventDefault();
        return true;
      }
      // Space on a button of the pause menu presses it.
    }
    if (this.navigator.handleKey(event)) {
      return true;
    }
    // A presentation remote with only "next" and "previous": where no page or tab takes them,
    // PageDown confirms and PageUp goes back (ADR 0026).
    const fallback = pageKeyFallback(event, this.flow.screen.name, isTextField(document.activeElement));
    if (fallback !== undefined && this.navigator.run(fallback)) {
      event.preventDefault();
      return true;
    }
    if (keepsFromBrowser(event)) {
      // F5 never loads the page again in the middle of the game.
      event.preventDefault();
      return true;
    }
    return false;
  }

  /**
   * Runs a gamepad's command (ADR 0026), and returns whether it did something. In the menus it is
   * the navigation command of the same key, Start confirming; during a round Start and back act
   * on the pause as Escape does and the rest moves through the pause menu; on "Fine!" Start,
   * confirm and back skip it. A gamepad never reaches the scoring.
   */
  runGamepad(command: GamepadCommand): boolean {
    this.inputDevice.use("gamepad");
    const handled = this.runGamepadCommand(command);
    this.refreshPrompts();
    return handled;
  }

  /** A gamepad's command, by what it does where the players are. */
  private runGamepadCommand(command: GamepadCommand): boolean {
    const { screen } = this.flow;
    const context = screen.name !== "round" ? "menus" : screen.finish !== null ? "finish" : "round";
    const action = gamepadAction(command, context);
    switch (action?.kind) {
      case undefined:
        return false;
      case "skipFinish":
        return this.flow.skipFinish();
      case "pause": {
        const focused = document.activeElement;
        return this.flow.pressPauseKey("escape", focused instanceof HTMLButtonElement);
      }
      case "navigate":
        return this.navigator.run(action.command);
    }
  }

  /**
   * `colleagues`, telling the community library when the game menu's dialog connects or
   * disconnects, so that the library's tabs show or hide at once.
   */
  private following(colleagues: ColleaguesServerActions): ColleaguesServerActions {
    const community = this.flow.community;
    return {
      ...colleagues,
      connect: async (invitation) => {
        const server = await colleagues.connect(invitation);
        community.connectionChanged(server);
        return server;
      },
      disconnect: async () => {
        await colleagues.disconnect();
        community.connectionChanged({ type: "notConnected" });
      },
    };
  }

  /** The glyphs of the input device used last, in the language on show. */
  private glyphs(): GlyphSet {
    return glyphsFor(this.inputDevice.current, this.strings);
  }

  /** Switches to `language` and draws the screen again. */
  setLanguage(language: Language): void {
    this.strings = stringsFor(language);
    document.documentElement.lang = language;
    this.promptBar.setStrings(this.strings);
    this.promptBar.setGlyphs(this.glyphs());
    this.shown?.dispose?.();
    this.shown = undefined;
    this.render(this.flow.screen);
    this.onLanguageChange(language);
  }

  private render(screen: Screen): void {
    this.root.dataset.screen = screen.name;
    if (screen.name === "ready") {
      this.lastDanced = screen.setup.prepared.videoSourceId;
    }
    if (this.shown?.key === screenKey(screen)) {
      this.shown.update(screen);
      this.navigator.restore();
      this.refreshPrompts();
      return;
    }
    const loaded = this.shown?.key === "preparing" && screen.name === "ready";
    this.shown?.dispose?.();
    // Updates are offered and installed on the home screen only (ADR 0031).
    this.updates?.setAtHome(screen.name === "home");
    this.shown = this.create(screen);
    // Never an invisible stop of the Tab key, though the screen may scroll.
    this.shown.root.tabIndex = -1;
    // The loading screen done, the lobby arrives (ADR 0030).
    this.shown.root.classList.toggle("arrive", loaded);
    this.layer.replaceChildren(this.shown.root);
    this.shown.focus?.();
    this.refreshPrompts();
  }

  /**
   * Follows what the prompts depend on: the selection moving, typing, the screens' modes and
   * dialogs showing (their attributes), and the flow (in `render`).
   */
  private watchPrompts(): void {
    const refresh = (): void => this.refreshPrompts();
    for (const type of ["focusin", "input", "click"]) {
      this.root.addEventListener(type, refresh);
    }
    // The focus lost (a selected button removed or disabled): no selection.
    this.root.addEventListener("focusout", (event) => {
      if (event.relatedTarget === null) {
        queueMicrotask(refresh);
      }
    });
    if (typeof MutationObserver === "function") {
      new MutationObserver(refresh).observe(this.layer, {
        subtree: true,
        attributes: true,
        attributeFilter: ["hidden", "disabled", "data-prompts", "data-prompt-pages"],
      });
    }
  }

  /** What the prompts depend on now: the round's state from the flow, the page's otherwise. */
  private promptState(): PromptState {
    const { screen } = this.flow;
    if (screen.name === "round") {
      const active = document.activeElement;
      const scope = this.navigator.scope();
      const selected =
        active instanceof HTMLButtonElement &&
        scope !== null &&
        scope.contains(active) &&
        !active.disabled &&
        active.closest("[hidden]") === null;
      const place = roundPromptPlace({
        finish: screen.finish,
        pause: screen.pause,
        stopping: screen.stopping,
        over: isRoundOver(screen.round),
      });
      return { place, selection: selected ? "control" : "none", pages: "none" };
    }
    return readPromptState(this.navigator.scope(), document.activeElement);
  }

  /** Shows the prompts of the screen on show and its selection. */
  private refreshPrompts(): void {
    const state = this.promptState();
    this.promptBar.show(promptsFor(state), state.place);
  }

  /**
   * Does what a prompt's key does, for a click or a tap on it: the round's pause keys go to the
   * pause menu as Space and Escape do, Enter in the address submits it, and the rest are the
   * navigation commands.
   */
  private runPrompt(command: PromptCommand): void {
    const { screen } = this.flow;
    if (screen.name === "round") {
      if (screen.finish !== null) {
        this.flow.skipFinish();
      } else if (command === "pause" || command === "back") {
        this.flow.pressPauseKey("escape", false);
      } else {
        this.navigator.run(command as Exclude<PromptCommand, "pause" | "submit">);
      }
    } else if (command === "submit") {
      const active = document.activeElement;
      if (isTextField(active)) {
        active.form?.requestSubmit();
      }
    } else if (command !== "pause") {
      this.navigator.run(command);
    }
    this.refreshPrompts();
  }

  /** The title and picture of a video of the library, for the lobby; nothing for a new video. */
  private videoFacts(videoSourceId: string): VideoFacts | undefined {
    const { entries, thumbnails } = this.flow.library.state;
    const entry = entries?.find((candidate) => candidate.videoSourceId === videoSourceId);
    if (entry === undefined) {
      return undefined;
    }
    return { title: entry.title, picture: entryPicture(entry, thumbnails[videoSourceId]) };
  }

  private create(screen: Screen): ShownScreen {
    const strings = this.strings;
    const flow = this.flow;
    switch (screen.name) {
      case "home": {
        // The library grid: loaded again each time the home screen shows, since every
        // preparation and every choice of the teacher may have changed it (ADR 0024).
        const library = flow.library;
        library.cancelDelete();
        library.cancelReanalyse();
        // Back from a dance, the teacher's own library, on the video danced last (ADR 0033).
        const community = flow.community;
        if (this.lastDanced !== null) {
          community.selectTab("mine");
        }
        const view = new HomeView(
          strings,
          screen,
          library.state,
          {
          prepare: (url) => void flow.prepare(url),
          switchLanguage: () => this.setLanguage(otherLanguage(strings.language)),
          library: {
            pick: (entry) => void flow.prepareFromLibrary(entry),
            setQuery: (query) => library.setQuery(query),
            askToDelete: (id) => library.askToDelete(id),
            confirmDelete: () => void library.confirmDelete(),
            cancelDelete: () => library.cancelDelete(),
            askToReanalyse: (id) => library.askToReanalyse(id),
            confirmReanalyse: () => void flow.reanalyseConfirmed(),
            cancelReanalyse: () => library.cancelReanalyse(),
            copyLink: (id) => void library.copyLink(id),
          },
          game: this.game,
          space: {
            bytes: () => library.state.cacheBytes,
            subscribe: (listener) => library.subscribe(() => listener()),
            free: () => library.freeSpace(),
          },
          ...(this.updates === undefined ? {} : { updates: this.updates }),
          ...(this.colleagues === undefined ? {} : { colleagues: this.colleagues }),
          // The community library (ADR 0033): its tabs show with the shared data only.
          community: {
            pick: (dance) => void flow.prepareFromCommunity(dance),
            selectTab: (tab) => community.selectTab(tab),
            switchTab: (step) => community.switchTab(step),
            showPage: (page) => community.showPage(page),
            setQuery: (query) => community.setQuery(query),
            retry: () => community.retry(),
            ready: (id) =>
              library.state.entries?.some((entry) => entry.videoSourceId === id && entry.cachedBytes !== null) ??
              false,
          },
          },
          community.state,
        );
        const stopListening = library.subscribe((state) => {
          view.library.update(strings, state);
          // The "Pronto" marks of the community tiles follow the library.
          view.updateCommunity(strings, community.state);
        });
        const stopCommunity = community.subscribe((state) => view.updateCommunity(strings, state));
        void library.refresh();
        void community.refresh();
        const lastDanced = this.lastDanced;
        return {
          key: screenKey(screen),
          root: view.root,
          update: (next) => next.name === "home" && view.update(strings, next),
          // The video danced last, when coming back from it; the first tile otherwise.
          focus: () => view.open(screen, lastDanced),
          dispose: () => {
            stopListening();
            stopCommunity();
            community.cancelSearch();
            view.dispose();
          },
        };
      }
      case "preparing": {
        const view = new PreparingView(
          strings,
          screen,
          { cancel: () => void flow.cancelPreparation() },
          this.loadingClock,
        );
        // Back cancels; once the study is under way it asks first, in the app.
        onBack(view.root, () => view.askToCancel());
        return {
          key: screenKey(screen),
          root: view.root,
          update: (next) => next.name === "preparing" && view.update(strings, next),
          focus: () => view.focus(),
          dispose: () => view.dispose(),
        };
      }
      case "ready": {
        const snapshots = flow.snapshots;
        const select = this.lobbySelection;
        this.lobbySelection = "start";
        // The lobby goes back to the library itself, once the teacher confirms.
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
          { repeat: this.repeat, facts: this.videoFacts(screen.setup.prepared.videoSourceId), select },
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
            resume: () => flow.resumeRound(),
            restart: () => void flow.restartRound(),
            askToQuit: () => flow.askToQuit(),
            cancelQuit: () => flow.backToPauseMenu(),
            quit: () => void flow.quitRound(),
            tapToPlay: () => flow.tapToPlay(),
            skipFinish: () => void flow.skipFinish(),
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
        // The results sequence (ADR 0023), then the replay of the players' best moves: poses
        // only, forgotten with the screen.
        const reducedMotion = this.reducedMotion?.() ?? prefersReducedMotion();
        const view = new ResultsView(
          strings,
          screen,
          {
            playAgain: () => void flow.playAgain(),
            changePlayers: () => {
              // The lobby opens on the first player card, to change the players.
              this.lobbySelection = "players";
              flow.openSettings();
            },
            otherDance: () => void flow.newVideo(),
          },
          {
            scheduleFrame: this.scheduleFrame,
            now: this.now,
            reducedMotion,
            hasReplay: hasReplay(screen),
            replay: (onSkip) =>
              replayForResults(strings, screen, {
                scheduleFrame: this.scheduleFrame,
                now: this.now,
                onSkip,
                reducedMotion,
              }),
          },
        );
        // Back skips the sequence to its end first, then goes to the library.
        onBack(view.root, () => {
          if (!view.skip()) {
            void flow.newVideo();
          }
          return true;
        });
        return {
          key: screenKey(screen),
          root: view.root,
          update: () => undefined,
          focus: () => view.focus(),
          dispose: () => view.dispose(),
        };
      }
    }
  }
}
