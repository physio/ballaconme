/**
 * The entry point of the UI: wires the engine, the game flow, the `<video>` element and the
 * screens, and handles the keyboard.
 *
 * In development, `?demo` in the address runs a pretend engine and a pretend video clock, to try
 * the UI in a browser.
 */

import { getCurrentWindow } from "@tauri-apps/api/window";

import { applyFullscreen, fullscreenCommand } from "./fullscreen";
import { AppFlow } from "./flow/app-flow";
import { chooseLanguage } from "./i18n/strings";
import { TauriEngine, type Engine } from "./ipc/engine";
import type { ProgressSource } from "./playback/follow-playback";
import { attachPlaybackReporter } from "./playback/playback-reporter";
import { AppView } from "./view/app-view";
import { roundKeyCommand } from "./view/keys";
import { HtmlVideoPort, type VideoElement } from "./view/video-port";
import "./styles.css";
import "./replay/replay.css";

const LANGUAGE_KEY = "ballaconme.language";

/** What plays the video: the `<video>` element, or the demo's pretend one. */
type PlaybackElement = VideoElement & ProgressSource;

async function createEngine(): Promise<{
  engine: Engine;
  demo: boolean;
  demoPlayback: PlaybackElement | undefined;
}> {
  if (import.meta.env.DEV && new URLSearchParams(window.location.search).has("demo")) {
    const { DemoEngine } = await import("./demo/demo-engine");
    const { demoVideo } = await import("./demo/demo-video");
    return { engine: new DemoEngine(), demo: true, demoPlayback: demoVideo() };
  }
  return { engine: new TauriEngine(), demo: false, demoPlayback: undefined };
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

async function start(): Promise<void> {
  const root = document.getElementById("app");
  if (!root) {
    throw new Error("the page has no #app element");
  }
  const { engine, demo, demoPlayback } = await createEngine();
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
  const view = new AppView({
    root,
    flow,
    video,
    playback,
    language: chooseLanguage(storedLanguage(), navigator.languages),
    onLanguageChange: storeLanguage,
  });

  const appWindow = demo ? undefined : getCurrentWindow();
  window.addEventListener("keydown", (event) => {
    // During a round Space and Escape act on the pause (Escape does not leave full screen).
    const roundCommand = flow.screen.name === "round" ? roundKeyCommand(event) : undefined;
    if (roundCommand === "toggleDeveloperOverlay") {
      event.preventDefault();
      view.toggleDeveloperOverlay();
      return;
    }
    if (roundCommand !== undefined) {
      const focused = document.activeElement;
      if (flow.pressPauseKey(roundCommand, focused instanceof HTMLButtonElement)) {
        // Space would otherwise also press the focused button, such as Pause.
        event.preventDefault();
        if (focused instanceof HTMLElement && roundCommand === "space") {
          focused.blur();
        }
      }
      return;
    }
    const command = fullscreenCommand(event);
    if (command) {
      event.preventDefault();
      if (appWindow) {
        void applyFullscreen(appWindow, command);
      }
    }
  });
}

void start();
