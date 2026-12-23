/**
 * The entry point of the UI: wires the engine, the game flow, the `<video>` element and the
 * screens, and handles the keyboard.
 *
 * In development, `?demo` in the address runs a pretend engine, to try the UI in a browser.
 */

import { getCurrentWindow } from "@tauri-apps/api/window";

import { applyFullscreen, fullscreenCommand } from "./fullscreen";
import { AppFlow } from "./flow/app-flow";
import { chooseLanguage } from "./i18n/strings";
import { TauriEngine, type Engine } from "./ipc/engine";
import { attachPlaybackReporter } from "./playback/playback-reporter";
import { AppView } from "./view/app-view";
import { roundKeyCommand } from "./view/keys";
import { HtmlVideoPort } from "./view/video-port";
import "./styles.css";

const LANGUAGE_KEY = "ballaconme.language";

async function createEngine(): Promise<{ engine: Engine; demo: boolean }> {
  if (import.meta.env.DEV && new URLSearchParams(window.location.search).has("demo")) {
    const { DemoEngine } = await import("./demo/demo-engine");
    return { engine: new DemoEngine(), demo: true };
  }
  return { engine: new TauriEngine(), demo: false };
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
  const { engine, demo } = await createEngine();
  const video = document.createElement("video");
  video.preload = "auto";
  video.playsInline = true;
  video.disablePictureInPicture = true;

  const flow = new AppFlow({
    engine,
    video: new HtmlVideoPort(video),
    ...(demo ? { videoSource: () => "" } : {}),
  });
  attachPlaybackReporter(
    video,
    (report) => {
      engine.reportPlayback(report).catch((reason: unknown) => {
        console.warn("a playback report failed", reason);
      });
    },
    () => flow.isRoundRunning,
  );
  new AppView({
    root,
    flow,
    video,
    language: chooseLanguage(storedLanguage(), navigator.languages),
    onLanguageChange: storeLanguage,
  });

  const appWindow = demo ? undefined : getCurrentWindow();
  window.addEventListener("keydown", (event) => {
    const command = fullscreenCommand(event);
    if (command) {
      event.preventDefault();
      if (appWindow) {
        void applyFullscreen(appWindow, command);
      }
      return;
    }
    if (flow.screen.name === "round" && roundKeyCommand(event) === "togglePause") {
      // Space would otherwise also press the focused button, such as Stop.
      event.preventDefault();
      if (document.activeElement instanceof HTMLElement) {
        document.activeElement.blur();
      }
      flow.togglePause();
    }
  });
}

void start();
