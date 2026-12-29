/**
 * The entry point of the UI: wires the engine, the game flow, the `<video>` element and the
 * screens, and handles the keyboard, full screen and the idle pointer (ADR 0027).
 *
 * In development, `?demo` in the address runs a pretend engine and a pretend video clock, to try
 * the UI in a browser; `&update=available` (or `failing`, `broken`, `offline`) pretends an update
 * of the app (ADR 0031), and `&colleagues=on` (or `offline`, `refused`) a colleagues' server
 * (ADR 0033).
 */

import { getVersion } from "@tauri-apps/api/app";
import { getCurrentWindow } from "@tauri-apps/api/window";

import {
  FULLSCREEN_KEY,
  FullscreenControl,
  isFullscreenKey,
  type FullscreenWindow,
  type PreferenceStore,
} from "./fullscreen";
import { appVersion } from "./app-version";
import { AppFlow } from "./flow/app-flow";
import { GamepadInput, browserGamepads } from "./input/gamepad-input";
import { chooseLanguage } from "./i18n/strings";
import { TauriEngine, type Engine } from "./ipc/engine";
import { TauriUpdater } from "./ipc/tauri-updater";
import type { ProgressSource } from "./playback/follow-playback";
import { attachPlaybackReporter } from "./playback/playback-reporter";
import { watchPointer } from "./pointer-idle";
import { AppView } from "./view/app-view";
import { EDITING_CLASS } from "./view/navigator";
import { HtmlVideoPort, type VideoElement } from "./view/video-port";
import { UpdateFlow, storageSkippedVersion, type Updater } from "./update/update-flow";
import "./styles.css";
import "./results/results.css";
import "./replay/replay.css";

const LANGUAGE_KEY = "ballaconme.language";

/** What plays the video: the `<video>` element, or the demo's pretend one. */
type PlaybackElement = VideoElement & ProgressSource;

async function createEngine(): Promise<{
  engine: Engine;
  updater: Updater;
  demo: boolean;
  demoPlayback: PlaybackElement | undefined;
  /** Reads the app version: Tauri's, or the demo's fixed one. */
  readVersion: () => Promise<string>;
}> {
  if (import.meta.env.DEV && new URLSearchParams(window.location.search).has("demo")) {
    const { DemoEngine, DEMO_APP_VERSION } = await import("./demo/demo-engine");
    const { DemoColleagues, demoColleaguesScenario } = await import("./demo/demo-colleagues");
    const { demoVideo } = await import("./demo/demo-video");
    const { DemoUpdater, demoUpdateScenario } = await import("./demo/demo-updater");
    return {
      engine: new DemoEngine(
        Math.random,
        undefined,
        Date.now,
        new DemoColleagues(demoColleaguesScenario(window.location.search)),
      ),
      updater: new DemoUpdater(demoUpdateScenario(window.location.search)),
      demo: true,
      demoPlayback: demoVideo(),
      readVersion: async () => DEMO_APP_VERSION,
    };
  }
  return {
    engine: new TauriEngine(),
    updater: new TauriUpdater(),
    demo: false,
    demoPlayback: undefined,
    readVersion: getVersion,
  };
}

function storedLanguage(): string | null {
  try {
    return window.localStorage.getItem(LANGUAGE_KEY);
  } catch {
    return null;
  }
}

function storeLanguage(language: string): void {
  try {
    window.localStorage.setItem(LANGUAGE_KEY, language);
  } catch {
    // Not remembering the language is fine.
  }
}

/** The full-screen choice, in the page's local storage: on this computer only. */
const fullscreenStore: PreferenceStore = {
  get: () => window.localStorage.getItem(FULLSCREEN_KEY),
  set: (value) => window.localStorage.setItem(FULLSCREEN_KEY, value),
};

/** The demo's pretend window, in a browser: full screen is only a flag there. */
function demoWindow(): FullscreenWindow & { close(): Promise<void> } {
  let fullscreen = true;
  return {
    isFullscreen: async () => fullscreen,
    setFullscreen: async (wanted) => {
      fullscreen = wanted;
    },
    close: async () => console.info("the demo has no window to close"),
  };
}

async function start(): Promise<void> {
  const root = document.getElementById("app");
  if (!root) {
    throw new Error("the page has no #app element");
  }
  const { engine, updater, demo, demoPlayback, readVersion } = await createEngine();
  const video = document.createElement("video");
  video.preload = "auto";
  video.playsInline = true;
  video.disablePictureInPicture = true;
  const playback: PlaybackElement = demoPlayback ?? video;

  const flow = new AppFlow({
    engine,
    video: new HtmlVideoPort(playback),
    ...(demo ? { videoSource: () => "" } : {}),
  });
  attachPlaybackReporter(
    playback,
    (report) => {
      engine.reportPlayback(report).catch((reason: unknown) => {
        console.warn("a playback report failed", reason);
      });
    },
    () => flow.isRoundRunning,
  );
  // Full screen as the teacher left it: the window is created full screen (ADR 0027).
  const appWindow = demo ? demoWindow() : getCurrentWindow();
  const fullscreen = new FullscreenControl(appWindow, fullscreenStore);
  const warn = (what: string) => (reason: unknown) => console.warn(what, reason);
  fullscreen.start().catch(warn("full screen could not be restored"));

  // The app's own updates (ADR 0031): the skipped version is kept on this computer only.
  const updates = new UpdateFlow({
    updater,
    skipped: storageSkippedVersion(() => window.localStorage),
    online: () => navigator.onLine,
  });

  const view = new AppView({
    root,
    flow,
    video,
    playback,
    language: chooseLanguage(storedLanguage(), navigator.languages),
    onLanguageChange: storeLanguage,
    game: {
      fullscreen: {
        get fullscreen() {
          return fullscreen.fullscreen;
        },
        set: (on) => void fullscreen.set(on).catch(warn("full screen could not be changed")),
        subscribe: (listener) => fullscreen.subscribe(listener),
      },
      // As Alt+F4: the window closes and the engine shuts down with the app.
      quit: () => void appWindow.close().catch(warn("the window could not be closed")),
      // At the menu's foot, for bug reports (#143): asked once.
      version: appVersion(readVersion, warn("the app version could not be read")),
    },
    updates,
    // The colleagues' server (ADR 0033): the access key only ever goes to the engine.
    colleagues: {
      get: () => engine.getColleaguesServer(),
      connect: (invitation) => engine.connectColleaguesServer({ invitation }),
      disconnect: () => engine.disconnectColleaguesServer(),
      setSharing: (sharing) => engine.setAnalysisSharing({ sharing }),
    },
  });
  // Once per start, silently: offered on the home screen when a newer version is published.
  void updates.checkAtStart();

  // The idle pointer hides, and hides at once as each round's countdown starts.
  const pointer = watchPointer({
    events: window,
    root: document.documentElement,
    typing: () => document.activeElement?.classList.contains(EDITING_CLASS) ?? false,
    now: () => performance.now(),
    setTimeout: (callback, ms) => window.setTimeout(callback, ms),
    clearTimeout: (handle) => window.clearTimeout(handle as number),
  });
  let round: number | null = null;
  flow.subscribe((screen) => {
    const next = screen.name === "round" ? screen.roundId : null;
    if (next !== null && next !== round) {
      pointer.hideNow();
    }
    round = next;
  });

  window.addEventListener("keydown", (event) => {
    if (event.defaultPrevented) {
      return;
    }
    // The game's keys first (ADR 0021): navigation, back, and the pause during a round. Escape is
    // always one of them: it never leaves full screen.
    if (view.handleKey(event)) {
      return;
    }
    if (isFullscreenKey(event)) {
      event.preventDefault();
      fullscreen.toggle().catch(warn("full screen could not be changed"));
    }
  });

  // Gamepads drive the menus and the pause like the keys, read only while one is connected
  // (ADR 0026); without the Gamepad API this does nothing.
  new GamepadInput(browserGamepads(window), (command) => view.runGamepad(command)).start();
}

void start();
