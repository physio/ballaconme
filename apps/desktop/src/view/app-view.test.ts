// @vitest-environment happy-dom

import { beforeEach, describe, expect, it } from "vitest";

import type { Judgement, LibraryEntry, RoundEvent } from "../ipc/contract";
import { roundEventSamples } from "../ipc/contract.fixtures";
import {
  FakeEngine,
  sampleCandidateSnapshot,
  samplePreparedChoreography,
  sampleReanalysedChoreography,
  sampleThumbnailDataUrl,
} from "../ipc/fake-engine";
import {
  FUN_TITLE_EMOJI,
  JUDGEMENT_EMOJI,
  LEVEL_EMOJI,
  MISS_RUN_EMOJI,
  WINNER_EMOJI,
} from "../feedback/emoji";
import { BIB_COLORS, PLAYER_COLORS } from "../overlay/skeleton";
import { stringsFor, type Language } from "../i18n/strings";
import { AppFlow, type VideoPort } from "../flow/app-flow";
import type { ProgressSource } from "../playback/follow-playback";
import { AppView } from "./app-view";

const it_ = stringsFor("it");
const en = stringsFor("en");

class SilentVideo implements VideoPort {
  paused = true;
  load(): void {}
  unload(): void {}
  rewind(): void {
    this.paused = true;
  }
  playFromStart(): Promise<void> {
    this.paused = false;
    return Promise.resolve();
  }
  resume(): Promise<void> {
    this.paused = false;
    return Promise.resolve();
  }
  pause(): void {
    this.paused = true;
  }
}

/** What the progress bar follows, moved by the tests as a `<video>` element would move. */
class FakePlayback extends EventTarget implements ProgressSource {
  currentTime = 0;
  duration = Number.NaN;
  paused = true;
  ended = false;

  fire(event: string, state: Partial<Omit<ProgressSource, keyof EventTarget>> = {}): void {
    Object.assign(this, state);
    this.dispatchEvent(new Event(event));
  }
}

let engine: FakeEngine;
let playback: FakePlayback;
let flow: AppFlow;
let root: HTMLElement;
let view: AppView;
let languages: Language[];
let frames: (() => void)[];
let ticks: (() => boolean)[];
/** The pending steps of the resume countdown. */
let timeouts: (() => void)[];
/** What the app put on the clipboard, and whether the clipboard refuses. */
let clipboard: string[];
let clipboardRefuses: boolean;
/** The window's full screen as the game menu sees it, its listeners, and how often it quit. */
let fullscreenOn: boolean;
let fullscreenListeners: Set<(fullscreen: boolean) => void>;
let fullscreenChoices: boolean[];
let quits: number;
/** The app version the game menu is told, asked again each time the home screen is drawn. */
let appVersion: () => Promise<string | null>;
/** The loading screen's clock, in milliseconds, and its running timers. */
let clockMs: number;
let clockTicks: (() => void)[];

/** The window changes full screen (F11, or the game menu): the listeners hear of it. */
function setWindowFullscreen(fullscreen: boolean): void {
  fullscreenOn = fullscreen;
  for (const listener of fullscreenListeners) {
    listener(fullscreen);
  }
}

function create(language: Language = "it"): void {
  engine = new FakeEngine();
  clipboard = [];
  clipboardRefuses = false;
  timeouts = [];
  flow = new AppFlow({
    engine,
    timers: {
      setTimeout: (callback) => timeouts.push(callback),
      clearTimeout: () => undefined,
    },
    video: new SilentVideo(),
    random: () => 0,
    videoSource: () => "",
    log: () => undefined,
    copyText: async (text) => {
      if (clipboardRefuses) {
        throw new Error("clipboard refused");
      }
      clipboard.push(text);
    },
  });
  root = document.createElement("main");
  document.body.replaceChildren(root);
  languages = [];
  playback = new FakePlayback();
  frames = [];
  ticks = [];
  fullscreenOn = true;
  fullscreenListeners = new Set();
  fullscreenChoices = [];
  quits = 0;
  appVersion = async () => "0.1.0";
  clockMs = 0;
  clockTicks = [];
  view = new AppView({
    root,
    flow,
    video: document.createElement("video"),
    playback,
    language,
    onLanguageChange: (next) => languages.push(next),
    scheduleFrame: (draw) => frames.push(draw),
    repeat: (_ms, tick) => ticks.push(tick),
    measure: listLayout,
    game: {
      fullscreen: {
        get fullscreen() {
          return fullscreenOn;
        },
        set: (fullscreen) => {
          fullscreenChoices.push(fullscreen);
          setWindowFullscreen(fullscreen);
        },
        subscribe: (listener) => {
          fullscreenListeners.add(listener);
          return () => fullscreenListeners.delete(listener);
        },
      },
      quit: () => {
        quits += 1;
      },
      version: () => appVersion(),
    },
    loadingClock: {
      now: () => clockMs,
      every: (_ms, tick) => {
        clockTicks.push(tick);
        return () => {
          clockTicks = clockTicks.filter((other) => other !== tick);
        };
      },
    },
  });
}

/** Moves the loading screen's clock on by `ms`, its timers ticking. */
function advanceClock(ms: number): void {
  clockMs += ms;
  for (const tick of [...clockTicks]) {
    tick();
  }
}

/**
 * A page without layout (happy-dom) laid out as one column in the page's order, each element
 * below the one before: ↓ walks the page's order, ↑ back.
 */
function listLayout(element: Element): { left: number; top: number; width: number; height: number } {
  const all = [...document.querySelectorAll("*")];
  return { left: 0, top: all.indexOf(element) * 50, width: 100, height: 40 };
}

/** Presses `key` as the window would: through the view's keys. */
function press(key: string, init: KeyboardEventInit = {}): KeyboardEvent {
  const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init });
  view.handleKey(event);
  return event;
}

/** The text of the element that has the focus, or its class when it has no text. */
function selected(): string {
  const active = document.activeElement as HTMLElement | null;
  return active?.textContent || active?.className || "";
}

function $(selector: string): HTMLElement {
  const element = root.querySelector<HTMLElement>(selector);
  if (!element) {
    throw new Error(`nothing matches ${selector}`);
  }
  return element;
}

function visibleText(selector: string): string {
  const element = $(selector);
  return element.hidden ? "" : (element.textContent ?? "");
}

/**
 * The prompt bar as the players read it: each prompt's keys and label, " · " between prompts; ""
 * while it is hidden.
 */
function promptBar(): string {
  const bar = $(".prompt-bar");
  if (bar.hidden) {
    return "";
  }
  return [...bar.children]
    .map((prompt) => {
      const keys = [...prompt.querySelectorAll(".keycap")].map((key) => key.textContent).join(" ");
      return `${keys} ${prompt.querySelector(".prompt-label")?.textContent ?? ""}`;
    })
    .join(" · ");
}

/** Clicks the keycap of `command` on the prompt bar, as a mouse or a finger would. */
function clickPrompt(command: string): void {
  const key = root.querySelector<HTMLButtonElement>(`.prompt-bar [data-command="${command}"]`);
  if (key === null) {
    throw new Error(`no prompt ${command} on the bar: ${promptBar()}`);
  }
  key.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
  key.click();
}

function click(selector: string, text?: string): void {
  const buttons = [...root.querySelectorAll<HTMLButtonElement>(selector)];
  const target = text === undefined ? buttons[0] : buttons.find((b) => b.textContent === text);
  if (!target) {
    throw new Error(`no button ${selector} ${text ?? ""}`);
  }
  target.click();
}

async function settle(): Promise<void> {
  for (let i = 0; i < 5; i += 1) {
    await Promise.resolve();
  }
}

async function toReady(): Promise<void> {
  ($("#video-url") as HTMLInputElement).value = "https://www.youtube.com/watch?v=abcdefghijk";
  $("form").dispatchEvent(new Event("submit", { cancelable: true }));
  engine.finishPreparation();
  await settle();
}

async function toRound(players = 1): Promise<void> {
  await toReady();
  choosePlayers(players);
  click("button.primary", it_.start);
  await settle();
}

/** The player cards of the lobby whose players dance. */
function activeCards(): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>(".player-card:not(.empty)")];
}

/** Makes `players` players dance, with the lobby's "+ Aggiungi" and "− Togli". */
function choosePlayers(players: number): void {
  if (players > activeCards().length) {
    $(`.player-card[data-player="${players}"] .add-player`).click();
  }
  while (activeCards().length > players) {
    (activeCards().at(-1)!.querySelector(".remove-player") as HTMLButtonElement).click();
  }
  expect(activeCards()).toHaveLength(players);
}

/** Steps the cycler `cycler` on until it shows `value`. */
function cycleTo(cycler: HTMLElement, value: string): void {
  for (let step = 0; step < 8 && cycler.dataset.value !== value; step += 1) {
    cycler.click();
  }
  expect(cycler.dataset.value).toBe(value);
}

function chooseIdentification(mode: "zones" | "bibs"): void {
  cycleTo($(".identification-cycler"), mode);
}

/** The bib colour each possible player has in the lobby. */
function bibChoices(): (string | undefined)[] {
  return [...root.querySelectorAll<HTMLElement>(".bib-cycler")].map((cycler) => cycler.dataset.value);
}

/** Steps the bib cycler of the player at index `player` to `colour`. */
function chooseBib(player: number, colour: string): void {
  cycleTo(root.querySelectorAll<HTMLElement>(".bib-cycler")[player]!, colour);
}

/** Opens the dance settings from the lobby's entry. */
function openSettings(): void {
  click(".settings-entry");
  expect($(".dance-settings").hidden).toBe(false);
}

/** Shows the tab `tab` of the dance settings. */
function showTab(tab: string): void {
  $(`.settings-tab[data-tab="${tab}"]`).click();
}

/** Asks to leave the lobby and says yes: back to the library. */
async function leaveLobby(): Promise<void> {
  press("Escape");
  click(".leave-lobby button.danger");
  await settle();
}

function nameInputs(): HTMLInputElement[] {
  return [...root.querySelectorAll<HTMLInputElement>(".player-name-input")];
}

function typeName(player: number, text: string): void {
  const input = nameInputs()[player]!;
  input.value = text;
  input.dispatchEvent(new Event("input"));
}

function texts(selector: string): string[] {
  return [...root.querySelectorAll<HTMLElement>(selector)].map((element) => element.textContent ?? "");
}

/**
 * The engine finishes the round with `event`; "Fine!" has had its moment, and the teacher skips
 * the results sequence to its end, where the menu waits.
 */
function finish(event: RoundEvent): void {
  showResults(event);
  const skip = root.querySelector<HTMLButtonElement>(".results-skip");
  if (skip !== null && !skip.closest("[hidden]")) {
    skip.click();
  }
}

/** The engine finishes the round with `event`, and "Fine!" has had its moment: the results show. */
function showResults(event: RoundEvent): void {
  engine.emitRoundEvent(event);
  for (const timeout of timeouts.splice(0)) {
    timeout();
  }
}

let move = 0;
function judged(judgement: Judgement, score: number, streak = 0, player = 0): RoundEvent {
  const index = move++;
  return {
    type: "moveJudged",
    move: { index, startSecs: index, endSecs: index + 1 },
    judgement,
    points: 0,
    scorecard: { player, score, streak, bestStreak: streak, judgedMoves: index + 1, unseenMoves: 0 },
  };
}

function unseen(player = 0, unseenMoves = 1): RoundEvent {
  const index = move++;
  return {
    type: "moveUnseen",
    move: { index, startSecs: index, endSecs: index + 1 },
    scorecard: { player, score: 0, streak: 0, bestStreak: 0, judgedMoves: 0, unseenMoves },
  };
}

/** A camera frame that sees the players of `players`. */
function seeing(...players: number[]): Extract<RoundEvent, { type: "livePoses" }> {
  const keypoints = roundEventSamples.livePoses[0]!.people[0]!.keypoints;
  return {
    type: "livePoses",
    timestampSecs: null,
    latencySecs: 0.03,
    people: players.map((player) => ({ player, keypoints })),
  };
}

beforeEach(() => create());

describe("the home screen", () => {
  it("is in Italian by default, with the video element in place", () => {
    expect(root.dataset.screen).toBe("home");
    expect($("h1").textContent).toBe("Ballaconme");
    expect($("label").textContent).toBe(it_.urlLabel);
    expect(root.querySelectorAll("video")).toHaveLength(1);
    expect(document.documentElement.lang).toBe("it");
  });

  it("asks for a URL in a friendly way", async () => {
    $("form").dispatchEvent(new Event("submit", { cancelable: true }));
    await settle();
    expect(visibleText(".error")).toBe(it_.errors.emptyUrl);
  });

  it("switches to English and remembers it", () => {
    click(".link-button");
    expect($("label").textContent).toBe(en.urlLabel);
    expect(view.language).toBe("en");
    expect(languages).toEqual(["en"]);
    expect(document.documentElement.lang).toBe("en");
  });

  it("explains a failed preparation and keeps the URL", async () => {
    ($("#video-url") as HTMLInputElement).value = "https://example.org/private";
    $("form").dispatchEvent(new Event("submit", { cancelable: true }));
    engine.failPreparation("videoUnavailable");
    await settle();
    expect(visibleText(".error")).toBe(it_.errors.videoUnavailable);
    expect(($("#video-url") as HTMLInputElement).value).toBe("https://example.org/private");
  });
});

describe("the library grid on the home screen", () => {
  function tiles(): HTMLElement[] {
    return [...root.querySelectorAll<HTMLElement>(".library-tile")];
  }

  function tileOf(videoSourceId: string): HTMLElement {
    const found = tiles().find((item) => item.dataset.videoSourceId === videoSourceId);
    if (!found) {
      throw new Error(`no tile ${videoSourceId}`);
    }
    return found;
  }

  function play(videoSourceId: string): HTMLButtonElement {
    return tileOf(videoSourceId).querySelector<HTMLButtonElement>(".library-tile-button")!;
  }

  /** The `videoSourceId` of the selected tile, or `""` when the selection is not on a tile. */
  function selectedTile(): string {
    const active = document.activeElement as HTMLElement | null;
    return active?.classList.contains("library-tile-button")
      ? (active.closest<HTMLElement>(".library-tile")?.dataset.videoSourceId ?? "")
      : "";
  }

  /** Opens the options menu of a tile with its "⋯" button, as the mouse does. */
  function openOptions(videoSourceId = "youtube:abcdefghijk"): void {
    tileOf(videoSourceId).querySelector<HTMLButtonElement>(".library-tile-options")!.click();
    expect($(".library-dialog").hidden).toBe(false);
  }

  /** A library of `count` entries, `Dance 1` the most recent, `youtube:entry-0` its id. */
  async function library(count: number): Promise<void> {
    create();
    const sample = engine.library.entries[0]!;
    engine.library = {
      entries: Array.from({ length: count }, (_, index) => ({
        ...sample,
        videoSourceId: `youtube:entry-${index}`,
        videoUrl: `https://www.youtube.com/watch?v=entry-${index}`,
        title: `Dance ${index + 1}`,
      })),
      storeProblems: [],
      playbackCacheBytes: engine.library.playbackCacheBytes,
    };
    // The view loaded the sample library on creation; it loads again on the next home screen.
    view.setLanguage("it");
    await settle();
  }

  function picture(tile: HTMLElement): HTMLElement {
    const frame = tile.querySelector<HTMLElement>(".library-entry-picture");
    if (!frame) {
      throw new Error("the tile has no picture");
    }
    return frame;
  }

  describe("its tiles", () => {
    it("show the videos prepared before with their picture, length and title", async () => {
      await settle();
      expect($(".library-title").textContent).toBe(it_.libraryTitle);
      expect(texts(".library-tile-title")).toEqual(["Kids group dance — Level 2", "https://example.org/dance.mp4"]);
      expect(texts(".library-tile-length")).toEqual(["3:00", "1:05"]);
      expect(play("youtube:abcdefghijk").getAttribute("aria-label")).toBe(
        `${it_.libraryDance}: Kids group dance — Level 2, ${it_.libraryReadyHint}`,
      );
      expect(root.querySelector(".library-entry-url")).toBeNull();
      expect(tiles()[0]!.textContent).not.toContain("youtube.com");
      expect($(".library-search").hidden).toBe(true);
      expect(visibleText(".library-status")).toBe("");
    });

    /** Milliseconds since the epoch, `days` calendar days before today, in local time. */
    function daysAgo(days: number): number {
      const date = new Date();
      date.setDate(date.getDate() - days);
      return date.getTime();
    }

    /** Shows the sample library again, its entries changed by `change`. */
    async function sampleLibraryWith(
      change: (entry: LibraryEntry, index: number) => LibraryEntry,
      language: Language = "it",
    ): Promise<void> {
      engine.library = { ...engine.library, entries: engine.library.entries.map(change) };
      view.setLanguage(language);
      await settle();
    }

    it("mark the tiles whose video is in the playback cache as ready, and only those", async () => {
      await settle();
      const mark = (id: string) => play(id).querySelector<HTMLElement>(".library-tile-ready");
      expect(mark("youtube:abcdefghijk")?.textContent).toBe(it_.libraryReady);
      expect(mark("youtube:abcdefghijk")?.getAttribute("aria-hidden")).toBe("true");
      expect(mark("url:https://example.org/dance.mp4")).toBeNull();
      expect(play("url:https://example.org/dance.mp4").getAttribute("aria-label")).toBe(
        `${it_.libraryDance}: https://example.org/dance.mp4`,
      );
    });

    it("show no ready mark once nothing is cached", async () => {
      await sampleLibraryWith((entry) => ({ ...entry, cachedBytes: null }));
      expect(root.querySelectorAll(".library-tile-ready")).toHaveLength(0);
    });

    it("show the selected tile's facts in large type under the grid, whole", async () => {
      // Never danced: when it was prepared.
      await sampleLibraryWith((entry) => ({ ...entry, lastDancedAt: null }));
      expect(selectedTile()).toBe("youtube:abcdefghijk");
      expect($(".library-details-title").textContent).toBe("Kids group dance — Level 2");
      expect($(".library-details-facts").textContent).toBe(
        "Durata 3:00 · Segue il Ballerino 1 di 3 · Specchio acceso · 2 parti da ballare · Preparato il 23 dicembre 2026",
      );
      play("url:https://example.org/dance.mp4").focus();
      expect($(".library-details-facts").textContent).toBe(
        "Durata 1:05 · 1 ballerino · Specchio spento · Nessuna parte da ballare trovata",
      );
      // The selection leaves the grid: the facts go.
      $("#video-url").focus();
      expect($(".library-details-facts").textContent).toBe("");
    });

    it("say when a video was last danced in place of when it was prepared, in words for the last days", async () => {
      // Noon UTC on 20 December 2026, the same day in every time zone of the school year.
      const prepared = 1_797_768_000_000;
      await sampleLibraryWith((entry, index) =>
        index === 0
          ? { ...entry, lastDancedAt: Date.now() }
          : { ...entry, extractedAt: prepared, lastDancedAt: null },
      );
      expect($(".library-details-facts").textContent).toBe(
        "Durata 3:00 · Segue il Ballerino 1 di 3 · Specchio acceso · 2 parti da ballare · Ballato oggi",
      );
      play("url:https://example.org/dance.mp4").focus();
      expect($(".library-details-facts").textContent).toBe(
        "Durata 1:05 · 1 ballerino · Specchio spento · Nessuna parte da ballare trovata · Preparato il 20 dicembre 2026",
      );
      await sampleLibraryWith((entry) => ({ ...entry, lastDancedAt: daysAgo(3) }), "en");
      expect(selectedTile()).toBe("youtube:abcdefghijk");
      expect($(".library-details-facts").textContent).toBe(
        "Length 3:00 · Follows Dancer 1 of 3 · Mirror on · 2 parts to dance · Danced 3 days ago",
      );
    });

    it("show the video thumbnail once loaded, and an empty frame meanwhile", async () => {
      create();
      const held: (() => void)[] = [];
      const load = engine.loadVideoThumbnail.bind(engine);
      engine.loadVideoThumbnail = (request) =>
        new Promise((resolve) => held.push(() => void load(request).then(resolve)));
      await settle();
      await settle();
      expect(tiles().map((tile) => picture(tile).dataset.picture)).toEqual(["loading", "loading"]);
      for (const release of held) {
        release();
      }
      await settle();
      await settle();
      const [withThumbnail, without] = tiles();
      expect(picture(withThumbnail!).dataset.picture).toBe("thumbnail");
      const image = withThumbnail!.querySelector<HTMLImageElement>("img.library-entry-thumbnail")!;
      expect(image.getAttribute("src")).toBe(sampleThumbnailDataUrl());
      expect(image.alt).toBe("");
      expect(picture(without!).dataset.picture).toBe("none");
      expect(without!.querySelector("img, svg")).toBeNull();
    });

    it("draw the signature pose of a video without a thumbnail", async () => {
      create();
      const pose = engine.library.entries[0]!.signaturePose;
      expect(pose).not.toBeNull();
      engine.thumbnails.clear();
      engine.library.entries[1]!.signaturePose = pose;
      view.setLanguage("it");
      await settle();
      for (const tile of tiles()) {
        expect(picture(tile).dataset.picture).toBe("skeleton");
        const svg = tile.querySelector("svg.library-entry-skeleton")!;
        expect(svg.getAttribute("aria-hidden")).toBe("true");
        expect(svg.querySelectorAll("line").length).toBeGreaterThan(0);
        expect(tile.querySelector("img")).toBeNull();
      }
    });

    it("show an empty frame for a video with neither a thumbnail nor a pose to draw", async () => {
      create();
      engine.thumbnails.clear();
      engine.library.entries[0]!.signaturePose = null;
      view.setLanguage("it");
      await settle();
      expect(tiles().map((tile) => picture(tile).dataset.picture)).toEqual(["none", "none"]);
    });

    it("name a video without a title by its address, and never show the address otherwise", async () => {
      await settle();
      expect(tileOf("url:https://example.org/dance.mp4").querySelector(".library-tile-title")!.textContent).toBe(
        "https://example.org/dance.mp4",
      );
      expect(tileOf("youtube:abcdefghijk").textContent).not.toContain("https://");
    });

    it("keep a long title to two lines on the tile, and whole in the facts and the tooltip", async () => {
      create();
      const long = "A very long title ".repeat(12).trim();
      engine.library.entries[0]!.title = long;
      view.setLanguage("it");
      await settle();
      const title = tileOf("youtube:abcdefghijk").querySelector<HTMLElement>(".library-tile-title")!;
      expect(title.textContent).toBe(long);
      expect(title.title).toBe(long);
      expect($(".library-details-title").textContent).toBe(long);
    });

    it("dance a video of the library with Enter, without pasting its address", async () => {
      await settle();
      expect(selectedTile()).toBe("youtube:abcdefghijk");
      press("Enter");
      expect(root.dataset.screen).toBe("preparing");
      expect($(".loading-video-title").textContent).toBe("Kids group dance — Level 2");
      expect(engine.calls.at(-1)).toEqual({
        command: "prepare_choreography",
        request: { url: "https://www.youtube.com/watch?v=abcdefghijk" },
      });
      engine.finishPreparation();
      await settle();
      expect(root.dataset.screen).toBe("ready");
    });

    it("dance a video with a click too", async () => {
      await settle();
      play("url:https://example.org/dance.mp4").click();
      expect(root.dataset.screen).toBe("preparing");
      expect(engine.calls.at(-1)).toEqual({
        command: "prepare_choreography",
        request: { url: "https://example.org/dance.mp4" },
      });
    });

    it("explain a refused download on the home screen, with the library still there", async () => {
      await settle();
      play("youtube:abcdefghijk").click();
      engine.failPreparation("downloadRefused");
      await settle();
      expect(root.dataset.screen).toBe("home");
      expect(visibleText(".error")).toBe(it_.errors.downloadRefused);
      expect(tiles()).toHaveLength(2);
      // The error is about the address field's preparation: the selection waits there.
      expect(document.activeElement).toBe($("#video-url"));
    });

    it("are loaded again when the teacher comes back home", async () => {
      await toReady();
      const before = engine.calls.filter((call) => call.command === "list_choreographies").length;
      await leaveLobby();
      const after = engine.calls.filter((call) => call.command === "list_choreographies").length;
      expect(after).toBe(before + 1);
      expect(tiles()).toHaveLength(2);
    });

    it("speak English too", async () => {
      create("en");
      await sampleLibraryWith((entry) => ({ ...entry, lastDancedAt: daysAgo(1) }), "en");
      expect($(".library-title").textContent).toBe(en.libraryTitle);
      expect(play("youtube:abcdefghijk").getAttribute("aria-label")).toBe(
        `${en.libraryDance}: Kids group dance — Level 2, ${en.libraryReadyHint}`,
      );
      expect($(".library-details-facts").textContent).toContain(" · Danced yesterday");
      expect(promptBar()).toBe("↵ Dance · O Options · Esc Menu");
    });
  });

  describe("when empty", () => {
    it("says what the library is for, and selects the address field", async () => {
      await library(0);
      expect(tiles()).toHaveLength(0);
      expect($(".library-grid").hidden).toBe(true);
      expect(visibleText(".library-status")).toBe(it_.libraryEmpty);
      expect(document.activeElement).toBe($("#video-url"));
      expect(promptBar()).toBe(`↵ ${it_.prompts.type} · Esc ${it_.prompts.menu}`);
      expect(visibleText(".library-page")).toBe("");
    });
  });

  describe("with one video", () => {
    it("shows one tile on one page, selected, and the arrows keep it", async () => {
      await library(1);
      expect(tiles()).toHaveLength(1);
      expect(selectedTile()).toBe("youtube:entry-0");
      expect(visibleText(".library-page")).toBe("");
      expect($(".library-page-arrow.next").classList.contains("inactive")).toBe(true);
      expect(press("PageDown").defaultPrevented).toBe(false);
      press("ArrowRight");
      press("ArrowLeft");
      expect(selectedTile()).toBe("youtube:entry-0");
      expect(promptBar()).toBe("↵ Balla · O Opzioni · Esc Menu");
    });
  });

  describe("with many videos", () => {
    it("shows eight tiles a page and names the page", async () => {
      await library(30);
      expect(texts(".library-tile-title")).toEqual(Array.from({ length: 8 }, (_, i) => `Dance ${i + 1}`));
      expect(visibleText(".library-page")).toBe(it_.libraryPage(1, 4));
      expect($(".library-page-arrow.next").classList.contains("inactive")).toBe(false);
      expect(promptBar()).toBe("↵ Balla · O Opzioni · PagSu PagGiù Pagina · Esc Menu");
    });

    it("moves to the next page on PageDown keeping the column, and back on PageUp", async () => {
      await library(30);
      play("youtube:entry-5").focus();
      expect(press("PageDown").defaultPrevented).toBe(true);
      expect(selectedTile()).toBe("youtube:entry-13");
      expect(visibleText(".library-page")).toBe(it_.libraryPage(2, 4));
      expect($(".library-grid").classList.contains("turn-next")).toBe(true);
      press("PageUp");
      expect(selectedTile()).toBe("youtube:entry-5");
      expect($(".library-grid").classList.contains("turn-previous")).toBe(true);
    });

    it("wraps around from the last page to the first, landing on a short last page's last tile", async () => {
      await library(30);
      play("youtube:entry-7").focus();
      press("PageUp");
      expect(selectedTile()).toBe("youtube:entry-29");
      expect(texts(".library-tile-title")).toHaveLength(6);
      press("PageDown");
      expect(selectedTile()).toBe("youtube:entry-5");
    });

    it("moves across the pages with the arrows: past a row's end, and past the bottom row", async () => {
      await library(30);
      play("youtube:entry-3").focus();
      press("ArrowRight");
      expect(selectedTile()).toBe("youtube:entry-8");
      press("ArrowLeft");
      expect(selectedTile()).toBe("youtube:entry-3");
      press("ArrowDown");
      expect(selectedTile()).toBe("youtube:entry-7");
      press("ArrowDown");
      expect(selectedTile()).toBe("youtube:entry-11");
      press("ArrowUp");
      expect(selectedTile()).toBe("youtube:entry-7");
    });

    it("leaves the grid above its first page, for what lies above it", async () => {
      await library(30);
      play("youtube:entry-0").focus();
      press("ArrowUp");
      expect(selectedTile()).toBe("");
      expect(document.activeElement).toBe($(".library-search"));
    });

    it("flips the page with the mouse's arrows, the selection following to the same place", async () => {
      await library(30);
      play("youtube:entry-2").focus();
      const next = $(".library-page-arrow.next") as HTMLButtonElement;
      expect(next.tabIndex).toBe(-1);
      expect(next.dataset.navSkip).toBe("");
      next.click();
      expect(selectedTile()).toBe("youtube:entry-10");
      ($(".library-page-arrow.previous") as HTMLButtonElement).click();
      ($(".library-page-arrow.previous") as HTMLButtonElement).click();
      expect(selectedTile()).toBe("youtube:entry-26");
    });

    it("flips the page from the address field too, leaving the selection there", async () => {
      await library(30);
      $("#video-url").focus();
      expect(press("PageDown").defaultPrevented).toBe(true);
      expect(visibleText(".library-page")).toBe(it_.libraryPage(2, 4));
      expect(texts(".library-tile-title")[0]).toBe("Dance 9");
      expect(document.activeElement).toBe($("#video-url"));
    });

    it("keeps the selection on the same tile while the grid is drawn afresh", async () => {
      await library(30);
      play("youtube:entry-4").focus();
      press("PageDown");
      expect(selectedTile()).toBe("youtube:entry-12");
      flow.library.setQuery("");
      await flow.library.refresh();
      await settle();
      expect(selectedTile()).toBe("youtube:entry-12");
      expect(visibleText(".library-page")).toBe(it_.libraryPage(2, 4));
    });

    it("comes back from a round on its video's tile, on the first page where the library now lists it", async () => {
      await library(30);
      press("PageDown");
      expect(visibleText(".library-page")).toBe(it_.libraryPage(2, 4));
      play("youtube:entry-12").click();
      engine.finishPreparation({ ...samplePreparedChoreography(), videoSourceId: "youtube:entry-12" });
      await settle();
      expect(root.dataset.screen).toBe("ready");
      choosePlayers(1);
      click("button.primary", it_.start);
      await settle();
      engine.emitRoundEvent({ type: "countdownFinished" });
      finish(roundEventSamples.finished[0]!);
      // The engine dated the video when the round started: it comes first.
      const entries = engine.library.entries;
      const danced = { ...entries[12]!, lastDancedAt: Date.now() };
      engine.library = { ...engine.library, entries: [danced, ...entries.filter((entry) => entry !== entries[12])] };
      click("button.secondary", it_.otherDance);
      expect(selectedTile()).not.toBe("youtube:entry-12");
      await settle();
      expect(root.dataset.screen).toBe("home");
      expect(selectedTile()).toBe("youtube:entry-12");
      expect(visibleText(".library-page")).toBe(it_.libraryPage(1, 4));
      expect(texts(".library-tile-title").slice(0, 2)).toEqual(["Dance 13", "Dance 1"]);
    });

    it("comes back on the first tile when the video danced is not in the library any more", async () => {
      await library(30);
      play("youtube:entry-3").click();
      engine.finishPreparation({ ...samplePreparedChoreography(), videoSourceId: "youtube:entry-3" });
      await settle();
      engine.library = {
        ...engine.library,
        entries: engine.library.entries.filter((entry) => entry.videoSourceId !== "youtube:entry-3"),
      };
      await leaveLobby();
      await settle();
      expect(root.dataset.screen).toBe("home");
      expect(selectedTile()).toBe("youtube:entry-0");
      expect(visibleText(".library-page")).toBe(it_.libraryPage(1, 4));
    });

    it("searches by title, from the first page", async () => {
      await library(30);
      press("PageDown");
      const search = $(".library-search") as HTMLInputElement;
      expect(search.hidden).toBe(false);
      search.focus();
      expect(visibleText(".library-page")).toBe(it_.libraryPage(2, 4));
      search.value = "dance";
      search.dispatchEvent(new Event("input", { bubbles: true }));
      expect(texts(".library-tile-title")[0]).toBe("Dance 1");
      expect(visibleText(".library-page")).toBe(it_.libraryPage(1, 4));
      search.value = "dance 30";
      search.dispatchEvent(new Event("input", { bubbles: true }));
      expect(texts(".library-tile-title")).toEqual(["Dance 30"]);
      expect(visibleText(".library-page")).toBe("");
      search.value = "tango";
      search.dispatchEvent(new Event("input", { bubbles: true }));
      expect(tiles()).toHaveLength(0);
      expect(visibleText(".library-status")).toBe(it_.libraryNoMatch);
      // Back in the search field empties it first.
      press("Escape");
      expect(press("Escape").defaultPrevented).toBe(true);
      expect(search.value).toBe("");
      expect(tiles()).toHaveLength(8);
    });
  });

  describe("the options menu", () => {
    it("opens with the tile's ⋯, offering to copy the link, analyse again or delete", async () => {
      await settle();
      const dots = tileOf("youtube:abcdefghijk").querySelector<HTMLButtonElement>(".library-tile-options")!;
      expect(dots.textContent).toBe("⋯");
      expect(dots.getAttribute("aria-label")).toBe(`${it_.libraryOptions}: Kids group dance — Level 2`);
      expect(dots.dataset.navSkip).toBe("");
      openOptions();
      expect($(".library-options").getAttribute("role")).toBe("dialog");
      expect(visibleText(".library-options .game-dialog-title")).toBe("Kids group dance — Level 2");
      expect(texts(".library-options-choices button")).toEqual([
        it_.libraryCopyLink,
        it_.libraryReanalyse,
        it_.libraryDelete,
        it_.libraryOptionsClose,
      ]);
      expect(selected()).toBe(it_.libraryCopyLink);
      // The arrows stay in the menu, wrapping around.
      press("ArrowUp");
      expect(selected()).toBe(it_.libraryOptionsClose);
    });

    it("opens with O and the context-menu key on the selected tile", async () => {
      await settle();
      play("url:https://example.org/dance.mp4").focus();
      expect(press("o").defaultPrevented).toBe(true);
      expect(visibleText(".library-options .game-dialog-title")).toBe("https://example.org/dance.mp4");
      press("Escape");
      expect($(".library-dialog").hidden).toBe(true);
      expect(selectedTile()).toBe("url:https://example.org/dance.mp4");
      press("ContextMenu");
      expect($(".library-dialog").hidden).toBe(false);
    });

    it("opens with a right click or a long press, instead of the browser's menu", async () => {
      await settle();
      const event = new MouseEvent("contextmenu", { bubbles: true, cancelable: true });
      tileOf("url:https://example.org/dance.mp4").querySelector(".library-tile-title")!.dispatchEvent(event);
      expect(event.defaultPrevented).toBe(true);
      expect(visibleText(".library-options .game-dialog-title")).toBe("https://example.org/dance.mp4");
      expect(selected()).toBe(it_.libraryCopyLink);
    });

    it("never opens over the address field, where O is typed", async () => {
      await settle();
      $("#video-url").focus();
      expect(press("o").defaultPrevented).toBe(false);
      expect($(".library-dialog").hidden).toBe(true);
    });

    it("closes with Escape, with Chiudi and with a click beside it, back on the tile", async () => {
      await settle();
      openOptions("url:https://example.org/dance.mp4");
      press("Escape");
      expect($(".library-dialog").hidden).toBe(true);
      expect(selectedTile()).toBe("url:https://example.org/dance.mp4");
      openOptions("url:https://example.org/dance.mp4");
      click(".library-options-close");
      expect($(".library-dialog").hidden).toBe(true);
      expect(selectedTile()).toBe("url:https://example.org/dance.mp4");
      openOptions("url:https://example.org/dance.mp4");
      $(".library-dialog").click();
      expect($(".library-dialog").hidden).toBe(true);
    });

    it("copies the link of a video and says so, the selection staying on it", async () => {
      await settle();
      openOptions();
      click(".library-copy-link");
      await settle();
      expect(clipboard).toEqual(["https://www.youtube.com/watch?v=abcdefghijk"]);
      expect(visibleText(".library-copy-link")).toBe(it_.libraryLinkCopied);
      expect(selected()).toBe(it_.libraryLinkCopied);
      expect(root.querySelector(".library-entry-url")).toBeNull();
    });

    it("shows the link, ready to copy by hand, when the clipboard refuses it", async () => {
      await settle();
      clipboardRefuses = true;
      openOptions();
      click(".library-copy-link");
      await settle();
      const url = $(".library-entry-url") as HTMLInputElement;
      expect(url.value).toBe("https://www.youtube.com/watch?v=abcdefghijk");
      expect(url.readOnly).toBe(true);
      expect(document.activeElement).toBe(url);
      expect(visibleText(".library-entry-url-label")).toBe(it_.libraryCopyLinkByHand);
      expect(visibleText(".library-copy-link")).toBe(it_.libraryCopyLink);
    });
  });

  describe("deleting", () => {
    it("asks in a game dialog with No selected, and keeps the video when the teacher says no", async () => {
      await settle();
      openOptions();
      click(".library-delete");
      expect($(".library-confirm").getAttribute("role")).toBe("alertdialog");
      expect($(".library-confirm-text").textContent).toBe(it_.libraryConfirmDelete("Kids group dance — Level 2"));
      expect(selected()).toBe(it_.libraryConfirmNo);
      // The arrows move between the answers, and stay in the question.
      press("ArrowDown");
      expect(selected()).toBe(it_.libraryConfirmYes);
      press("ArrowDown");
      expect(selected()).toBe(it_.libraryConfirmNo);
      press("Enter");
      expect($(".library-dialog").hidden).toBe(true);
      expect(selectedTile()).toBe("youtube:abcdefghijk");
      expect(engine.calls.some((call) => call.command === "delete_choreography")).toBe(false);
      expect(tiles()).toHaveLength(2);
    });

    it("says no with Escape, back on the tile", async () => {
      await settle();
      openOptions("url:https://example.org/dance.mp4");
      click(".library-delete");
      expect(press("Escape").defaultPrevented).toBe(true);
      expect($(".library-dialog").hidden).toBe(true);
      expect(selectedTile()).toBe("url:https://example.org/dance.mp4");
    });

    it("deletes once the teacher confirms, selecting the tile that took its place", async () => {
      await settle();
      openOptions();
      click(".library-delete");
      click(".library-confirm-delete");
      await settle();
      expect(engine.calls).toContainEqual({
        command: "delete_choreography",
        request: { videoSourceId: "youtube:abcdefghijk" },
      });
      expect(texts(".library-tile-title")).toEqual(["https://example.org/dance.mp4"]);
      expect(selectedTile()).toBe("url:https://example.org/dance.mp4");
    });

    it("waits while deleting: both answers and the tiles hold still", async () => {
      await settle();
      const held: (() => void)[] = [];
      const remove = engine.deleteChoreography.bind(engine);
      engine.deleteChoreography = (request) =>
        new Promise((resolve, reject) => held.push(() => void remove(request).then(resolve, reject)));
      openOptions();
      click(".library-delete");
      click(".library-confirm-delete");
      expect(visibleText(".library-confirm-delete")).toBe(it_.libraryDeleting);
      expect(($(".library-confirm-delete") as HTMLButtonElement).disabled).toBe(true);
      expect(($(".library-keep") as HTMLButtonElement).disabled).toBe(true);
      expect(tiles().every((tile) => tile.querySelector<HTMLButtonElement>(".library-tile-button")!.disabled)).toBe(
        true,
      );
      // Escape cannot take the question away while it deletes.
      expect(press("Escape").defaultPrevented).toBe(true);
      expect($(".library-dialog").hidden).toBe(false);
      held.forEach((release) => release());
      await settle();
      await settle();
      expect($(".library-dialog").hidden).toBe(true);
      expect(tiles()).toHaveLength(1);
    });

    it("selects the last tile of the page before when the only tile of the last page goes", async () => {
      await library(9);
      press("PageDown");
      expect(selectedTile()).toBe("youtube:entry-8");
      expect(visibleText(".library-page")).toBe(it_.libraryPage(2, 2));
      press("o");
      click(".library-delete");
      click(".library-confirm-delete");
      await settle();
      await settle();
      expect(selectedTile()).toBe("youtube:entry-7");
      expect(visibleText(".library-page")).toBe("");
    });

    it("selects the address field once the last video is deleted", async () => {
      await library(1);
      press("o");
      click(".library-delete");
      click(".library-confirm-delete");
      await settle();
      await settle();
      expect(tiles()).toHaveLength(0);
      expect(visibleText(".library-status")).toBe(it_.libraryEmpty);
      expect(document.activeElement).toBe($("#video-url"));
    });

    it("explains a video that cannot be deleted and keeps it", async () => {
      await settle();
      openOptions();
      click(".library-delete");
      engine.failNext("delete_choreography", "storeUnavailable");
      click(".library-confirm-delete");
      await settle();
      expect(texts(".library > .error")).toEqual([it_.errors.storeUnavailable]);
      expect(tiles()).toHaveLength(2);
      expect(selectedTile()).toBe("youtube:abcdefghijk");
    });
  });

  describe("analysing again", () => {
    it("asks in a game dialog, saying how long it takes, with No selected", async () => {
      await settle();
      openOptions();
      click(".library-reanalyse");
      expect($(".library-confirm").getAttribute("role")).toBe("alertdialog");
      // Its video is in the playback cache: nothing is downloaded again (ADR 0028).
      expect($(".library-confirm-text").textContent).toBe(
        it_.libraryConfirmReanalyse("Kids group dance — Level 2", "3:00", true),
      );
      expect(selected()).toBe(it_.libraryConfirmReanalyseNo);
      click(".library-keep");
      expect($(".library-dialog").hidden).toBe(true);
      expect(selectedTile()).toBe("youtube:abcdefghijk");
      openOptions();
      click(".library-reanalyse");
      press("Backspace");
      expect($(".library-dialog").hidden).toBe(true);
      expect(engine.calls.some((call) => call.command === "reanalyse_choreography")).toBe(false);
    });

    it("says the video is downloaded again only when it is not in the playback cache", async () => {
      await settle();
      openOptions("url:https://example.org/dance.mp4");
      click(".library-reanalyse");
      const text = $(".library-confirm-text").textContent ?? "";
      expect(text).toContain("Il video viene scaricato di nuovo");
      expect(text).toBe(
        it_.libraryConfirmReanalyse("https://example.org/dance.mp4", text.match(/\((\d+:\d\d)\)/)![1]!, false),
      );
    });

    it("says the video is downloaded again once the playback cache is emptied from the game menu", async () => {
      await settle();
      press("Escape");
      press("ArrowUp");
      press("ArrowUp");
      press("Enter");
      press("ArrowDown");
      press("Enter");
      await settle();
      await settle();
      press("Escape");
      expect($(".game-menu").hidden).toBe(true);
      openOptions();
      click(".library-reanalyse");
      expect($(".library-confirm-text").textContent).toBe(
        it_.libraryConfirmReanalyse("Kids group dance — Level 2", "3:00", false),
      );
    });

    it("analyses the video again once the teacher confirms, then tells what was carried over", async () => {
      await settle();
      openOptions();
      click(".library-reanalyse");
      click(".library-confirm-reanalyse");
      expect(root.dataset.screen).toBe("preparing");
      expect($(".screen-title").textContent).toBe(it_.reanalysingTitle);
      expect($(".loading-video-title").textContent).toBe("Kids group dance — Level 2");
      expect(engine.calls.at(-1)).toEqual({
        command: "reanalyse_choreography",
        request: { videoSourceId: "youtube:abcdefghijk" },
      });
      engine.finishPreparation(sampleReanalysedChoreography());
      await settle();
      expect(root.dataset.screen).toBe("ready");
      expect(texts(".carried-over")).toEqual([it_.carriedOverAll]);
    });

    it("warns about the choices that could not be carried over", async () => {
      await settle();
      openOptions();
      click(".library-reanalyse");
      click(".library-confirm-reanalyse");
      engine.finishPreparation({
        ...sampleReanalysedChoreography(),
        carriedOver: { referenceDancer: false, joinsKept: 0, joinsDropped: 2, playerDancersDropped: 1 },
      });
      await settle();
      expect(texts(".warning.carried-over")).toEqual([
        it_.carriedOverReferenceLost,
        it_.carriedOverJoinsDropped(2),
        it_.carriedOverPlayerDancersDropped(1),
      ]);
    });

    it("keeps the video in the library when analysing it again is refused", async () => {
      await settle();
      openOptions();
      click(".library-reanalyse");
      click(".library-confirm-reanalyse");
      engine.failPreparation("downloadRefused");
      await settle();
      expect(root.dataset.screen).toBe("home");
      expect(visibleText(".error")).toBe(it_.errors.downloadRefused);
      expect(tiles()).toHaveLength(2);
      expect($(".library-dialog").hidden).toBe(true);
    });
  });

  it("pastes into the address field from anywhere on the screen, typing in it", async () => {
    await settle();
    expect(selectedTile()).toBe("youtube:abcdefghijk");
    const paste = new Event("paste", { bubbles: true, cancelable: true }) as ClipboardEvent;
    Object.defineProperty(paste, "clipboardData", {
      value: { getData: () => "  https://www.youtube.com/watch?v=pasted12345 " },
    });
    play("youtube:abcdefghijk").dispatchEvent(paste);
    expect(paste.defaultPrevented).toBe(true);
    const input = $("#video-url") as HTMLInputElement;
    expect(input.value).toBe("https://www.youtube.com/watch?v=pasted12345");
    expect(document.activeElement).toBe(input);
    expect(input.classList.contains("editing")).toBe(true);
  });
});

describe("the preparation screen", () => {
  /** Prepares a new video from the address field. */
  function prepareNewVideo(url = "https://example.org/x"): void {
    ($("#video-url") as HTMLInputElement).value = url;
    $("form").dispatchEvent(new Event("submit", { cancelable: true }));
  }

  /** The study at `secs` of a 100 s video, `ms` after the last event. */
  function studyAt(secs: number, ms = 0): void {
    advanceClock(ms);
    engine.emitPreparationProgress({ type: "extracting", reachedSecs: secs, durationSecs: 100 });
  }

  it("shows the phase, one bar for the whole preparation and the address of a new video", () => {
    prepareNewVideo();
    expect(root.dataset.screen).toBe("preparing");
    expect($(".screen-title").textContent).toBe(it_.preparingTitle);
    expect($(".loading-video-title").textContent).toBe("https://example.org/x");
    expect($(".progress-label").textContent).toBe(it_.preparationStarting);
    expect($(".progress-track").classList.contains("indeterminate")).toBe(true);
    engine.emitPreparationProgress({ type: "downloading", downloadedBytes: 10485760, totalBytes: 20971520 });
    expect($(".progress-label").textContent).toBe(it_.downloading);
    expect($(".progress-detail").textContent).toBe("10,0 MB di 20,0 MB");
    expect($(".progress-track").classList.contains("indeterminate")).toBe(false);
    expect($(".progress-track").getAttribute("aria-valuenow")).toBe("8");
    engine.emitPreparationProgress({ type: "extracting", reachedSecs: 90, durationSecs: 180 });
    expect($(".progress-label").textContent).toBe(it_.extracting);
    expect($(".progress-detail").textContent).toBe("1:30 di 3:00");
    expect($(".progress-bar").style.transform).toBe("scaleX(0.6)");
    expect($(".progress-track").getAttribute("aria-valuenow")).toBe("60");
  });

  it("shows an empty frame for a new video, then the fetched video's thumbnail and title", () => {
    prepareNewVideo();
    expect($(".loading-picture").dataset.picture).toBe("none");
    engine.emitPreparationProgress({
      type: "videoFetched",
      title: "Kids group dance — Level 2",
      thumbnail: "data:image/jpeg;base64,/9j/AA==",
    });
    expect($(".loading-video-title").textContent).toBe("Kids group dance — Level 2");
    expect($(".loading-picture").dataset.picture).toBe("thumbnail");
    expect(($(".loading-thumbnail") as HTMLImageElement).src).toBe("data:image/jpeg;base64,/9j/AA==");
  });

  it("shows a library dance's thumbnail at once, as a short load that says the moves are learnt", async () => {
    await settle();
    press("Enter");
    expect($(".screen-title").textContent).toBe(it_.loadingLibraryTitle);
    expect($(".loading-picture").dataset.picture).toBe("thumbnail");
    expect($(".loading-hint").textContent).toBe(it_.loadingLibraryHint);
    engine.emitPreparationProgress({ type: "preparingPoseModels" });
    expect($(".progress-label").textContent).toBe(it_.preparingPoseModels);
    expect(visibleText(".progress-detail")).toBe("");
  });

  it("starts a cached library dance past the download: the video is ready at once", async () => {
    await settle();
    press("Enter");
    engine.emitPreparationProgress({ type: "videoFetched", title: null, thumbnail: null });
    expect($(".progress-label").textContent).toBe(it_.videoFetched);
    expect($(".progress-track").getAttribute("aria-valuenow")).toBe("90");
    expect($(".loading-video-title").textContent).toBe("Kids group dance — Level 2");
    expect(visibleText(".loading-time-left")).toBe("");
  });

  it("draws the signature pose of a library dance without a thumbnail", async () => {
    engine.thumbnails.clear();
    await flow.library.refresh();
    await settle();
    press("Enter");
    expect($(".loading-picture").dataset.picture).toBe("skeleton");
    expect(root.querySelectorAll(".loading-skeleton line").length).toBeGreaterThan(0);
  });

  it("turns a library dance that must be studied again into a preparation", async () => {
    await settle();
    press("Enter");
    engine.emitPreparationProgress({ type: "extracting", reachedSecs: 10, durationSecs: 100 });
    expect($(".screen-title").textContent).toBe(it_.preparingTitle);
    expect($(".loading-hint").textContent).toBe(it_.loadingLeaveOpen);
  });

  it("has a dancing figure of four poses, hidden from screen readers", () => {
    prepareNewVideo();
    const dancer = $(".loading-dancer");
    expect(dancer.getAttribute("aria-hidden")).toBe("true");
    expect(dancer.querySelectorAll(".dancer-frame")).toHaveLength(4);
  });

  it("says the app can be left open, and tells no time left before the study", () => {
    prepareNewVideo();
    expect($(".loading-hint").textContent).toBe(it_.loadingLeaveOpen);
    engine.emitPreparationProgress({ type: "downloading", downloadedBytes: 1, totalBytes: 2 });
    advanceClock(5_000);
    expect(visibleText(".loading-time-left")).toBe("");
  });

  it("works the time left out from the study so far, then counts it down with the clock", () => {
    prepareNewVideo();
    studyAt(0);
    expect(visibleText(".loading-time-left")).toBe(it_.timeLeftEstimating);
    // 10 % in 10 s: 90 s to go.
    for (let second = 1; second <= 10; second += 1) {
      studyAt(second, 1_000);
    }
    expect(visibleText(".loading-time-left")).toBe("Mancano circa 2 minuti");
    advanceClock(35_000 - 15_000);
    // Stalled for 20 s: no estimate until the study moves again.
    expect(visibleText(".loading-time-left")).toBe(it_.timeLeftEstimating);
    studyAt(98, 1_000);
    expect(visibleText(".loading-time-left")).not.toBe("");
  });

  it("counts the time left down to almost ready between two events", () => {
    prepareNewVideo();
    for (let second = 0; second <= 50; second += 10) {
      studyAt(second * 1.8, second === 0 ? 0 : 10_000);
    }
    // 90 % in 50 s: about 5.6 s to go.
    expect(visibleText(".loading-time-left")).toBe(it_.timeLeftAlmost);
    advanceClock(1_000);
    expect(visibleText(".loading-time-left")).toBe(it_.timeLeftAlmost);
  });

  it("stops its clock once it is gone", async () => {
    prepareNewVideo();
    expect(clockTicks).toHaveLength(1);
    engine.finishPreparation();
    await settle();
    expect(clockTicks).toHaveLength(0);
  });

  it("cancels at once before the study, and asks first once the study is under way", async () => {
    prepareNewVideo();
    engine.emitPreparationProgress({ type: "downloading", downloadedBytes: 1, totalBytes: 2 });
    click("button.secondary", it_.cancel);
    await settle();
    expect(root.dataset.screen).toBe("home");
    expect(visibleText(".error")).toBe("");
    prepareNewVideo();
    studyAt(10);
    click("button.secondary", it_.cancel);
    expect($(".cancel-preparation").hidden).toBe(false);
    expect(root.dataset.screen).toBe("preparing");
    click("button.danger", it_.cancelPreparationYes);
    await settle();
    expect(root.dataset.screen).toBe("home");
  });

  it("brings the lobby in with a short transition once loaded, and only then", async () => {
    prepareNewVideo();
    engine.finishPreparation();
    await settle();
    expect($(".ready-screen").classList.contains("arrive")).toBe(true);
    press("Escape");
    click("button.danger", it_.leaveLobbyYes);
    await settle();
    expect($(".home-screen").classList.contains("arrive")).toBe(false);
  });
});

describe("the ready screen", () => {
  it("shows the video, its dance segments and the cameras", async () => {
    await toReady();
    expect(root.dataset.screen).toBe("ready");
    const info = $(".video-info").textContent ?? "";
    expect(info).toContain("3:00");
    expect(info).toContain("0:04–1:32, 1:36–2:51");
    const camera = $("#camera");
    expect(camera.dataset.value).toBe("0");
    expect(camera.textContent).toContain("Integrated Camera");
    camera.click();
    expect(camera.textContent).toContain("USB Camera");
  });

  it("says nothing about carried-over choices after a plain preparation", async () => {
    await toReady();
    expect(root.querySelector(".carried-over")).toBeNull();
  });

  it("warns when no dance segment was found, in the lobby and on the trim tab", async () => {
    ($("#video-url") as HTMLInputElement).value = "https://example.org/x";
    $("form").dispatchEvent(new Event("submit", { cancelable: true }));
    engine.finishPreparation({ ...samplePreparedChoreography(), danceSegments: [] });
    await settle();
    expect($(".video-info .warning").textContent).toBe(it_.noDanceSegments);
    expect($('[data-tab="trim"] .settings-notes').textContent).toBe(it_.noDanceSegments);
  });

  it("cannot start without a camera", async () => {
    engine.cameras = [];
    await toReady();
    expect(visibleText(".camera-message")).toBe(it_.noCamera);
    expect(($("button.primary") as HTMLButtonElement).disabled).toBe(true);
    expect($("#camera").hidden).toBe(true);
  });

  it("starts the round with what the teacher chose", async () => {
    await toReady();
    $("#camera").click();
    ($("#trim-start") as HTMLInputElement).value = "0:10";
    choosePlayers(3);
    click("button.primary", it_.start);
    await settle();
    expect(engine.calls.at(-1)).toEqual({
      command: "start_round",
      request: {
        cameraIndex: 1,
        players: 3,
        // The video shows two dancers: each player follows their own, as proposed.
        dancers: [0, 0, 3],
        trim: { startSecs: 10 },
      },
    });
    expect(root.dataset.screen).toBe("round");
  });

  it("shows four player cards in one row, one player by default, and keeps the count for the next round", async () => {
    await toReady();
    const cards = [...root.querySelectorAll<HTMLElement>(".player-card")];
    expect(cards.map((card) => card.dataset.player)).toEqual(["1", "2", "3", "4"]);
    expect(activeCards()).toHaveLength(1);
    expect(cards.slice(1).every((card) => card.classList.contains("empty"))).toBe(true);
    expect(cards[1]!.querySelector(".add-player")!.getAttribute("aria-label")).toBe(it_.addPlayerLabel(2));
    choosePlayers(2);
    click("button.primary", it_.start);
    await settle();
    finish(roundEventSamples.finished[0]!);
    click("button.secondary", it_.changePlayers);
    expect(activeCards()).toHaveLength(2);
  });

  it("adds every player up to the card chosen, and removes only the last one", async () => {
    await toReady();
    $('.player-card[data-player="4"] .add-player').click();
    expect(activeCards()).toHaveLength(4);
    expect(document.activeElement).toBe(nameInputs()[3]);
    const removable = activeCards().filter((card) => !(card.querySelector(".remove-player") as HTMLElement).hidden);
    expect(removable.map((card) => card.dataset.player)).toEqual(["4"]);
    (removable[0]!.querySelector(".remove-player") as HTMLButtonElement).click();
    expect(activeCards()).toHaveLength(3);
    // The selection stays where the card was: on its "+ Aggiungi".
    expect(document.activeElement).toBe($('.player-card[data-player="4"] .add-player'));
    choosePlayers(1);
    expect(($(".remove-player") as HTMLElement).hidden).toBe(true);
  });

  it("tells the players apart by column unless the teacher picks bibs", async () => {
    await toReady();
    expect($(".identification-cycler").dataset.value).toBe("zones");
    expect(visibleText(".identification .setting-row-label")).toBe(it_.identificationLegend);
    const bibs = [...root.querySelectorAll<HTMLElement>(".bib-cycler")];
    expect(bibs).toHaveLength(4);
    expect(bibs.every((bib) => bib.hidden)).toBe(true);
    choosePlayers(2);
    $("button.primary").focus();
    expect(visibleText(".lobby .description-band")).toBe(it_.playersHint);
  });

  it("offers a bib colour for each player, all different, and starts with them", async () => {
    await toReady();
    choosePlayers(3);
    chooseIdentification("bibs");
    const cyclers = [...root.querySelectorAll<HTMLElement>(".bib-cycler")];
    expect(cyclers.slice(0, 3).map((cycler) => cycler.closest("[hidden]") === null)).toEqual([true, true, true]);
    expect(cyclers[3]!.closest("[hidden]")).not.toBeNull();
    expect(bibChoices().slice(0, 3)).toEqual(["red", "blue", "yellow"]);
    expect(cyclers[0]!.textContent).toContain(it_.bibColours.red);
    expect(cyclers[0]!.getAttribute("aria-label")).toBe(`${it_.bibLabel(1)}: ${it_.bibColours.red}`);
    // Player 3 steps through their own colour and those nobody dancing wears: never red or blue.
    const seen = new Set<string>();
    for (let step = 0; step < 5; step += 1) {
      cyclers[2]!.click();
      seen.add(cyclers[2]!.dataset.value!);
    }
    expect([...seen].sort()).toEqual(["green", "orange", "yellow"]);
    chooseBib(2, "yellow");
    chooseBib(0, "green");
    expect(bibChoices().slice(0, 3)).toEqual(["green", "blue", "yellow"]);
    expect(activeCards()[0]!.style.getPropertyValue("--player-color")).toBe(BIB_COLORS.green);
    click("button.primary", it_.start);
    await settle();
    expect(engine.calls.at(-1)).toEqual({
      command: "start_round",
      request: { cameraIndex: 0, players: 3, bibs: ["green", "blue", "yellow"], dancers: [0, 0, 3] },
    });
  });

  it("changes a bib with the arrow keys while the selection stays on it", async () => {
    await toReady();
    choosePlayers(2);
    chooseIdentification("bibs");
    const cycler = root.querySelectorAll<HTMLElement>(".bib-cycler")[1]!;
    cycler.focus();
    // Player 2 wears blue, the last colour; red is player 1's: → wraps around to orange.
    press("ArrowRight");
    expect(bibChoices().slice(0, 2)).toEqual(["red", "orange"]);
    press("ArrowLeft");
    expect(bibChoices().slice(0, 2)).toEqual(["red", "blue"]);
    expect(document.activeElement).toBe(cycler);
    expect(visibleText(".lobby .description-band")).toBe(it_.bibHint);
  });

  it("keeps the bib colours for the next round", async () => {
    await toReady();
    choosePlayers(2);
    chooseIdentification("bibs");
    chooseBib(1, "orange");
    click("button.primary", it_.start);
    await settle();
    finish(roundEventSamples.finished[0]!);
    click("button.secondary", it_.changePlayers);
    expect($(".identification-cycler").dataset.value).toBe("bibs");
    expect(bibChoices()).toEqual(["red", "orange", "yellow", "green"]);
  });

  it("explains why a round cannot start, keeping what was typed", async () => {
    await toReady();
    engine.failNext("start_round", "cameraUnavailable");
    ($("#trim-end") as HTMLInputElement).value = "2:00";
    click("button.primary", it_.start);
    await settle();
    expect(root.dataset.screen).toBe("ready");
    expect(visibleText(".lobby .error")).toBe(it_.errors.cameraUnavailable);
    expect(($("#trim-end") as HTMLInputElement).value).toBe("2:00");
    expect($(".settings-entry").classList.contains("needs-attention")).toBe(true);
    expect(visibleText(".settings-entry-check")).toContain(it_.settingsTabs.webcam);
  });

  it("shows the title and picture of a video of the library", async () => {
    await settle();
    const tile = [...root.querySelectorAll<HTMLElement>(".library-tile")].find(
      (item) => item.dataset.videoSourceId === "youtube:abcdefghijk",
    )!;
    (tile.querySelector(".library-tile-button") as HTMLButtonElement).click();
    engine.finishPreparation({ ...samplePreparedChoreography(), fromStore: true });
    await settle();
    expect(root.dataset.screen).toBe("ready");
    expect(root.querySelector(".lobby-video .library-entry-picture")).not.toBeNull();
    expect(visibleText(".lobby-video-title")).not.toBe("");
  });
});

describe("the dance settings", () => {
  async function toReadyWith(changes: Partial<ReturnType<typeof samplePreparedChoreography>>): Promise<void> {
    ($("#video-url") as HTMLInputElement).value = "https://example.org/x";
    $("form").dispatchEvent(new Event("submit", { cancelable: true }));
    engine.finishPreparation({ ...samplePreparedChoreography(), ...changes });
    await settle();
  }

  function settingsScreen(): HTMLElement {
    return $(".dance-settings");
  }

  function shownTab(): string {
    return $(".settings-tab.current").dataset.tab ?? "";
  }

  it("live on a screen of their own, with a tab each, out of the lobby", async () => {
    await toReadyWith({ fromStore: true });
    expect(settingsScreen().hidden).toBe(true);
    expect($(".lobby").hidden).toBe(false);
    for (const selector of [".candidates", ".mirror", ".identification", "#camera", ".trim"]) {
      expect(settingsScreen().contains($(selector)), selector).toBe(true);
    }
    for (const selector of [".player-cards", "button.primary"]) {
      expect(settingsScreen().contains($(selector)), selector).toBe(false);
    }
    expect(texts(".settings-tab-label")).toEqual(Object.values(it_.settingsTabs));
    expect(root.querySelector("details, select")).toBeNull();
    expect(document.activeElement).toBe($("button.primary"));
  });

  it("open from the lobby's entry and go back to it with Escape, on the entry", async () => {
    await toReadyWith({ fromStore: true });
    openSettings();
    expect($(".lobby").hidden).toBe(true);
    expect(shownTab()).toBe("follow");
    expect(document.activeElement).toBe($(".settings-tab.current"));
    press("Escape");
    expect(settingsScreen().hidden).toBe(true);
    expect($(".lobby").hidden).toBe(false);
    expect(document.activeElement).toBe($(".settings-entry"));
    expect(root.dataset.screen).toBe("ready");
  });

  it("open with PageDown from the lobby and switch tabs with PageUp and PageDown", async () => {
    await toReadyWith({ fromStore: true });
    press("PageDown");
    expect(settingsScreen().hidden).toBe(false);
    press("PageDown");
    expect(shownTab()).toBe("mirror");
    press("PageUp");
    press("PageUp");
    expect(shownTab()).toBe("trim");
    expect([...root.querySelectorAll<HTMLElement>(".settings-panel")].filter((panel) => !panel.hidden)).toHaveLength(1);
  });

  it("go back to the lobby with their back button too", async () => {
    await toReadyWith({ fromStore: true });
    openSettings();
    click(".dance-settings .back-button");
    expect(settingsScreen().hidden).toBe(true);
    expect(document.activeElement).toBe($(".settings-entry"));
  });

  it("start a round with one key from a video of the library, summed up on the lobby's entry", async () => {
    await toReadyWith({ fromStore: true });
    expect(visibleText(".settings-entry-title")).toBe(`⚙ ${it_.danceSettings}!`);
    expect($(".settings-entry .attention-badge").hidden).toBe(true);
    expect(visibleText(".settings-entry-summary")).toBe(
      ["Segue: Ballerino 1", "Specchio acceso", "Ognuno nella sua colonna", "Tutto il video", "Integrated Camera"].join(
        " · ",
      ),
    );
    press("Enter");
    await settle();
    expect(engine.calls.at(-1)).toEqual({ command: "start_round", request: { cameraIndex: 0, players: 1 } });
  });

  it("ask to check whom to follow for a video prepared for the first time that shows several people", async () => {
    await toReadyWith({ fromStore: false });
    expect($(".settings-entry .attention-badge").hidden).toBe(false);
    expect(visibleText(".settings-entry-check")).toBe(it_.settingsToCheck([it_.settingsTabs.follow]));
    // The lobby still opens on "Si balla!".
    expect(document.activeElement).toBe($("button.primary"));
    openSettings();
    expect(shownTab()).toBe("follow");
    expect($('.settings-tab[data-tab="follow"] .attention-badge').hidden).toBe(false);
    press("Escape");
    // Seen once: no badge any more.
    expect($(".settings-entry .attention-badge").hidden).toBe(true);
  });

  it("open on the trim when the trim cannot be read, and keep the badge until it is fixed", async () => {
    await toReadyWith({ fromStore: true });
    ($("#trim-start") as HTMLInputElement).value = "abc";
    click("button.primary", it_.start);
    await settle();
    expect(visibleText(".error")).toBe(it_.errors.trimText);
    expect(visibleText(".settings-entry-check")).toBe(it_.settingsToCheck([it_.settingsTabs.trim]));
    openSettings();
    expect(shownTab()).toBe("trim");
    expect(visibleText(".settings-error")).toBe(it_.errors.trimText);
    press("Escape");
    expect($(".settings-entry .attention-badge").hidden).toBe(false);
  });

  it("open on the webcam when there is none", async () => {
    engine.cameras = [];
    await toReadyWith({ fromStore: true });
    openSettings();
    expect(shownTab()).toBe("webcam");
    expect($('[data-tab="webcam"] .settings-notes').textContent).toBe(it_.noCamera);
  });

  it("show the re-analysis warnings on the tab of whom to follow", async () => {
    const reanalysed = sampleReanalysedChoreography();
    await toReadyWith({ ...reanalysed, carriedOver: { ...reanalysed.carriedOver!, referenceDancer: false } });
    expect($(".video-info").textContent).not.toContain(it_.carriedOverReferenceLost);
    expect($('[data-tab="follow"] .settings-notes').textContent).toBe(it_.carriedOverReferenceLost);
    expect(visibleText(".settings-entry-check")).toBe(it_.settingsToCheck([it_.settingsTabs.follow]));
  });

  it("hide the tab of whom to follow when the video shows a single person", async () => {
    const prepared = samplePreparedChoreography();
    await toReadyWith({ fromStore: true, candidates: prepared.candidates.slice(0, 1) });
    expect($('.settings-tab[data-tab="follow"]').hidden).toBe(true);
    openSettings();
    expect(shownTab()).toBe("mirror");
  });

  it("sum up the teacher's changes as they are made", async () => {
    await toReadyWith({ fromStore: true });
    chooseIdentification("bibs");
    const trimEnd = $("#trim-end") as HTMLInputElement;
    trimEnd.value = "2:00";
    trimEnd.dispatchEvent(new Event("input"));
    $("#camera").click();
    const overview = visibleText(".settings-entry-summary");
    expect(overview).toContain(it_.bibsSummary);
    expect(overview).toContain("Fino a 2:00");
    expect(overview).toContain("USB Camera");
  });

  it("set the trim a second at a time with the arrow keys, empty meaning the whole video", async () => {
    await toReadyWith({ fromStore: true });
    openSettings();
    showTab("trim");
    const start = $("#trim-start") as HTMLInputElement;
    const end = $("#trim-end") as HTMLInputElement;
    expect(start.placeholder).toBe(it_.trimStartPlaceholder);
    expect(end.placeholder).toBe(it_.trimEndPlaceholder);
    start.focus();
    press("ArrowRight");
    expect(start.value).toBe("0:01");
    end.focus();
    press("ArrowLeft");
    expect(end.value).toBe("2:59");
    expect(visibleText(".dance-settings .description-band")).toBe(it_.trimHint);
    expect(visibleText(".settings-entry-summary")).toContain("Da 0:01 a 2:59");
    press("Escape");
    click("button.primary", it_.start);
    await settle();
    expect(engine.calls.at(-1)).toEqual({
      command: "start_round",
      request: { cameraIndex: 0, players: 1, trim: { startSecs: 1, endSecs: 179 } },
    });
  });

  it("say when each player follows their own dancer instead of naming one", async () => {
    await toReadyWith({ fromStore: true });
    choosePlayers(2);
    cycleTo($(".own-dancers-cycler"), "true");
    expect(visibleText(".settings-entry-summary").startsWith(it_.ownDancers)).toBe(true);
  });

  it("speak English too", async () => {
    view.setLanguage("en");
    await toReadyWith({ fromStore: true });
    expect(texts(".settings-tab-label")).toEqual(Object.values(en.settingsTabs));
    expect(visibleText(".settings-entry-title")).toBe(`⚙ ${en.danceSettings}!`);
  });
});

describe("the mirror", () => {
  function mirror(): HTMLButtonElement {
    return $(".mirror-cycler") as HTMLButtonElement;
  }

  async function toReadyWith(mirroring: "asIs" | "mirrored"): Promise<void> {
    ($("#video-url") as HTMLInputElement).value = "https://example.org/x";
    $("form").dispatchEvent(new Event("submit", { cancelable: true }));
    engine.finishPreparation({ ...samplePreparedChoreography(), mirroring });
    await settle();
  }

  /** What the settings' description band says with the selection on the mirror. */
  function mirrorDescription(): string {
    mirror().focus();
    return visibleText(".dance-settings .description-band");
  }

  it("is on for a choreography copied like a mirror, and says what it means", async () => {
    await toReadyWith("mirrored");
    expect(visibleText(".mirror .setting-row-label")).toBe(it_.mirrorLegend);
    expect(mirror().dataset.value).toBe("mirrored");
    expect(visibleText(".mirror .cycler-text")).toBe(it_.mirrorOn);
    expect(mirrorDescription()).toBe(it_.mirrorOnHint);
  });

  it("is off for a choreography the teacher wants copied as it is", async () => {
    await toReadyWith("asIs");
    expect(mirror().dataset.value).toBe("asIs");
    expect(visibleText(".mirror .cycler-text")).toBe(it_.mirrorOff);
    expect(mirrorDescription()).toBe(it_.mirrorOffHint);
  });

  it("asks the engine to keep the new choice, and waits for it before starting", async () => {
    await toReadyWith("mirrored");
    engine.holdSelections = true;
    mirror().click();
    await settle();
    expect(engine.calls.at(-1)).toEqual({
      command: "select_reference_mirroring",
      request: { mirroring: "asIs" },
    });
    expect(mirror().dataset.value).toBe("asIs");
    expect(mirror().disabled).toBe(true);
    expect(($("button.primary") as HTMLButtonElement).disabled).toBe(true);
    engine.finishSelection();
    await settle();
    expect(mirror().disabled).toBe(false);
    expect(mirror().dataset.value).toBe("asIs");
    expect(mirrorDescription()).toBe(it_.mirrorOffHint);
    expect(($("button.primary") as HTMLButtonElement).disabled).toBe(false);

    mirror().click();
    await settle();
    expect(engine.calls.at(-1)).toEqual({
      command: "select_reference_mirroring",
      request: { mirroring: "mirrored" },
    });
  });

  it("goes back to the kept choice and explains why when the engine refuses", async () => {
    await toReadyWith("mirrored");
    engine.failNext("select_reference_mirroring", "busy");
    mirror().click();
    await settle();
    expect(mirror().dataset.value).toBe("mirrored");
    expect(mirrorDescription()).toBe(it_.mirrorOnHint);
    expect(visibleText(".error")).toBe(it_.errors.busy);
  });

  it("keeps the choice after a round, and sends no mirroring with the round", async () => {
    await toReadyWith("mirrored");
    mirror().click();
    await settle();
    click("button.primary", it_.start);
    await settle();
    const started = engine.calls.at(-1);
    expect(started?.command === "start_round" && started.request.settings).toBeUndefined();
    finish(roundEventSamples.finished[0]!);
    click("button.secondary", it_.changePlayers);
    expect(mirror().dataset.value).toBe("asIs");
  });

  it("speaks English too", async () => {
    view.setLanguage("en");
    await toReadyWith("asIs");
    expect(visibleText(".mirror .setting-row-label")).toBe(en.mirrorLegend);
    expect(visibleText(".mirror .cycler-text")).toBe(en.mirrorOff);
    expect(mirrorDescription()).toBe(en.mirrorOffHint);
  });
});

describe("choosing the reference dancer", () => {
  /** The candidate cards on show: brief candidates stay hidden until asked for. */
  function cards(): HTMLButtonElement[] {
    return [...root.querySelectorAll<HTMLButtonElement>("button.candidate")].filter((card) => !card.hidden);
  }

  it("shows each candidate as a skeleton thumbnail, the proposed one chosen", async () => {
    await toReady();
    expect($(".candidates").hidden).toBe(false);
    expect(visibleText(".candidates legend")).toBe(it_.candidatesLegend);
    const [first, second] = cards();
    expect(cards()).toHaveLength(2);
    expect(first!.textContent).toContain(it_.candidate(1));
    expect(first!.textContent).toContain(it_.proposedCandidate);
    // The screen time is the description band's, for the card selected.
    expect(first!.textContent).not.toContain(it_.candidateScreenTime("2:51"));
    expect(first!.getAttribute("aria-description")).toContain(it_.candidateScreenTime("2:51"));
    expect(first!.classList.contains("selected")).toBe(true);
    expect(first!.getAttribute("aria-pressed")).toBe("true");
    expect(second!.textContent).toContain(it_.candidate(2));
    expect(second!.textContent).not.toContain(it_.proposedCandidate);
    expect(second!.classList.contains("selected")).toBe(false);
  });

  it("draws skeletons on canvases when the video gives no snapshots", async () => {
    await toReady();
    expect($(".candidates").querySelectorAll("canvas")).toHaveLength(
      root.querySelectorAll("button.candidate").length,
    );
    expect($(".candidates").querySelectorAll("img, video")).toHaveLength(0);
  });

  it("shows the brief candidates only when the teacher asks to show everyone", async () => {
    await toReady();
    expect(cards()).toHaveLength(2);
    click(".candidate-toggle");
    expect(cards()).toHaveLength(3);
    expect(cards()[2]!.textContent).toContain(it_.candidate(3));
    expect(visibleText(".candidate-toggle")).toBe(it_.showFewerCandidates);
  });

  it("asks nothing when the video shows a single candidate", async () => {
    ($("#video-url") as HTMLInputElement).value = "https://example.org/x";
    $("form").dispatchEvent(new Event("submit", { cancelable: true }));
    const prepared = samplePreparedChoreography();
    engine.finishPreparation({ ...prepared, candidates: prepared.candidates.slice(0, 1) });
    await settle();
    expect($(".candidates").hidden).toBe(true);
  });

  it("makes the clicked candidate the reference dancer and shows its dance segments", async () => {
    await toReady();
    engine.referenceDancerSelected = {
      referenceDancer: 0,
      danceSegments: [{ startSecs: 10, endSecs: 70 }],
      storeProblems: [],
    };
    cards()[1]!.click();
    await settle();
    expect(engine.calls.at(-1)).toEqual({ command: "select_reference_dancer", request: { trackId: 0 } });
    expect(cards()[1]!.classList.contains("selected")).toBe(true);
    expect(cards()[0]!.classList.contains("selected")).toBe(false);
    expect($(".video-info").textContent).toContain("0:10–1:10");
  });

  it("warns when the new reference dancer has nothing to dance", async () => {
    await toReady();
    engine.referenceDancerSelected = { referenceDancer: 0, danceSegments: [], storeProblems: [] };
    cards()[1]!.click();
    await settle();
    expect($(".warning").textContent).toBe(it_.noDanceSegments);
  });

  it("shows that the choice is being made, and waits before starting", async () => {
    await toReady();
    engine.holdSelections = true;
    cards()[1]!.click();
    await settle();
    expect(visibleText(".candidate-status")).toBe(it_.selectingCandidate);
    expect(cards()[1]!.classList.contains("pending")).toBe(true);
    expect(cards().every((card) => card.disabled)).toBe(true);
    expect(($("button.primary") as HTMLButtonElement).disabled).toBe(true);
    engine.finishSelection();
    await settle();
    expect(visibleText(".candidate-status")).toBe("");
    expect(cards().some((card) => card.disabled)).toBe(false);
    expect(($("button.primary") as HTMLButtonElement).disabled).toBe(false);
  });

  it("joins the cards the teacher picks as the same person, and separates them again", async () => {
    await toReady();
    click(".candidate-same", it_.samePerson);
    // The selection goes to the first card, and the description band says who it is and how to join.
    expect(visibleText(".dance-settings .description-band")).toBe(
      `${it_.candidate(1)} · ${it_.candidateScreenTime("2:51")}. ${it_.joinHint}`,
    );
    expect(($(".candidate-join") as HTMLButtonElement).disabled).toBe(true);
    click(".candidate-toggle");
    cards()[1]!.click();
    cards()[2]!.click();
    expect(engine.calls.some((call) => call.command === "select_reference_dancer")).toBe(false);
    engine.holdSelections = true;
    click(".candidate-join", it_.joinCandidates(2));
    await settle();
    expect(visibleText(".candidate-status")).toBe(it_.regroupingCandidates);
    expect(($("button.primary") as HTMLButtonElement).disabled).toBe(true);
    engine.finishSelection();
    await settle();
    expect(engine.calls.find((call) => call.command === "join_candidates")).toEqual({
      command: "join_candidates",
      request: { videoSourceId: samplePreparedChoreography().videoSourceId, trackIds: [0, 5] },
    });
    expect(cards()).toHaveLength(2);
    expect(cards()[1]!.getAttribute("aria-description")).toContain(it_.joinedCandidate(2));
    expect(($("button.primary") as HTMLButtonElement).disabled).toBe(false);

    engine.holdSelections = false;
    click(".candidate-separate", it_.joinedBadge(2));
    await settle();
    expect(engine.calls.find((call) => call.command === "separate_candidate")).toEqual({
      command: "separate_candidate",
      request: { videoSourceId: samplePreparedChoreography().videoSourceId, trackId: 0 },
    });
    expect(root.querySelector(".candidate-separate")).toBeNull();
    expect(root.querySelectorAll("button.candidate")).toHaveLength(3);
  });

  it("explains a refused join", async () => {
    await toReady();
    engine.failNext("join_candidates", "busy");
    click(".candidate-same");
    cards()[0]!.click();
    cards()[1]!.click();
    click(".candidate-join");
    await settle();
    expect(visibleText(".error")).toBe(it_.errors.busy);
    expect(cards()).toHaveLength(2);
    expect(root.querySelector(".candidate-separate")).toBeNull();
  });

  it("explains a refused choice", async () => {
    await toReady();
    engine.failNext("select_reference_dancer", "busy");
    cards()[1]!.click();
    await settle();
    expect(visibleText(".error")).toBe(it_.errors.busy);
    expect(cards()[0]!.classList.contains("selected")).toBe(true);
  });

  it("is in English too", async () => {
    create("en");
    await toReady();
    expect(visibleText(".candidates legend")).toBe(en.candidatesLegend);
    expect(cards()[0]!.textContent).toContain(en.proposedCandidate);
  });

  it("shows the snapshot of each candidate once it is cut from the video", async () => {
    engine.snapshots.set(3, sampleCandidateSnapshot());
    await toReady();
    await settle();
    const [first, second] = cards();
    expect(first!.dataset.picture).toBe("snapshot");
    expect(first!.querySelector<HTMLImageElement>("img")!.src).toBe(sampleCandidateSnapshot().dataUrl);
    expect(first!.querySelector(".candidate-highlight")).not.toBeNull();
    expect(second!.dataset.picture).toBe("skeleton");
    expect(second!.querySelector("canvas")).not.toBeNull();
    expect(
      engine.calls.filter((call) => call.command === "load_candidate_snapshot").map((call) => call.request),
    ).toEqual([
      { videoSourceId: "youtube:abcdefghijk", trackId: 3 },
      { videoSourceId: "youtube:abcdefghijk", trackId: 0 },
      { videoSourceId: "youtube:abcdefghijk", trackId: 5 },
    ]);
  });

  it("can be used while the snapshots load", async () => {
    engine.holdSnapshots = true;
    await toReady();
    expect(cards().every((card) => card.dataset.picture === "loading")).toBe(true);
    cards()[1]!.click();
    await settle();
    expect(engine.calls.at(-1)).toEqual({ command: "select_reference_dancer", request: { trackId: 0 } });
    expect(cards()[1]!.classList.contains("selected")).toBe(true);
  });

  it("stops loading snapshots when the ready screen is left, and forgets them with the video", async () => {
    engine.holdSnapshots = true;
    await toReady();
    expect(engine.heldSnapshotCount).toBe(1);
    await leaveLobby();
    engine.finishSnapshot();
    await settle();
    expect(engine.calls.filter((call) => call.command === "load_candidate_snapshot")).toHaveLength(1);
    expect(flow.snapshots.state.snapshots.size).toBe(0);
  });

  it("keeps the snapshots of the video for the next round", async () => {
    engine.snapshots.set(3, sampleCandidateSnapshot());
    await toReady();
    await settle();
    click("button.primary", it_.start);
    await settle();
    expect(root.dataset.screen).toBe("round");
    finish(roundEventSamples.finished[0]!);
    click("button.secondary", it_.changePlayers);
    await settle();
    expect(root.dataset.screen).toBe("ready");
    expect(cards()[0]!.dataset.picture).toBe("snapshot");
    expect(engine.calls.filter((call) => call.command === "load_candidate_snapshot")).toHaveLength(3);
  });

  it("animates the thumbnails while the ready screen is on show, then stops", async () => {
    await toReady();
    const animate = ticks.at(-1)!;
    expect(animate()).toBe(true);
    expect(animate()).toBe(true);
    await leaveLobby();
    expect(root.dataset.screen).toBe("home");
    expect(animate()).toBe(false);
  });
});

describe("the round screen", () => {
  it("counts down, then shows go", async () => {
    await toRound();
    expect($(".countdown-number").textContent).toBe("3");
    engine.emitRoundEvent({ type: "countdownTick", secondsLeft: 2 });
    expect($(".countdown-number").textContent).toBe("2");
    engine.emitRoundEvent({ type: "countdownFinished" });
    expect($(".countdown-number").textContent).toBe(it_.go);
  });

  it("shows a PERFECT as an emoji, the score and the streak", async () => {
    await toRound();
    engine.emitRoundEvents([{ type: "countdownFinished" }, judged("perfect", 100, 1)]);
    expect(JUDGEMENT_EMOJI.perfect).toContain($(".judgement").textContent);
    expect($(".judgement").dataset.moment).toBe("perfect");
    expect($(".score").textContent).toBe("100");
    expect(visibleText(".streak")).toBe("");
    engine.emitRoundEvent(judged("good", 170, 2));
    expect(root.querySelectorAll(".judgement")).toHaveLength(1);
    expect(visibleText(".streak")).toBe("🔥 2");
  });

  it("shows an ordinary judgement with a flash of the HUD, not an emoji", async () => {
    await toRound();
    engine.emitRoundEvents([{ type: "countdownFinished" }, judged("good", 70, 1)]);
    expect(root.querySelector(".judgement")).toBeNull();
    const cue = $(".hud-cue");
    expect(cue.dataset.judgement).toBe("good");
    expect(cue.classList.contains("flash")).toBe(true);
    expect(cue.getAttribute("aria-hidden")).toBe("true");
    engine.emitRoundEvent(judged("ok", 110, 0));
    expect(cue.dataset.judgement).toBe("ok");
    expect(root.querySelector(".judgement")).toBeNull();
  });

  it("gives each player a lane with their name, score and emoji", async () => {
    await toRound(2);
    expect($(".lanes").dataset.players).toBe("2");
    expect(texts(".hud-name")).toEqual([it_.player(1), it_.player(2)]);
    engine.emitRoundEvents([
      { type: "countdownFinished" },
      judged("perfect", 100, 1, 0),
      judged("miss", 0, 0, 1),
    ]);
    expect(texts(".player-lane .score")).toEqual(["100", "0"]);
    const lanes = [...root.querySelectorAll(".player-lane")];
    expect(JUDGEMENT_EMOJI.perfect).toContain(lanes[0]!.querySelector(".judgement")?.textContent);
    expect(lanes[1]!.querySelector(".judgement")).toBeNull();
    expect(lanes[1]!.querySelector<HTMLElement>(".hud-cue")?.dataset.judgement).toBe("miss");
  });

  it("waits quietly for the players the camera does not see yet", async () => {
    await toRound(2);
    const lanes = [...root.querySelectorAll<HTMLElement>(".player-lane")];
    expect(lanes.map((lane) => lane.classList.contains("waiting"))).toEqual([true, true]);
    expect(texts(".waiting-sign")).toEqual([`👀${it_.waitingForPlayer}`, `👀${it_.waitingForPlayer}`]);
    engine.emitRoundEvent(seeing(0));
    expect(lanes.map((lane) => lane.classList.contains("waiting"))).toEqual([false, true]);
    expect(lanes[0]!.querySelector(".waiting-sign")).toBeNull();
  });

  it("never shows an emoji or the miss run emoji for a slot nobody plays in", async () => {
    await toRound(4);
    engine.emitRoundEvents([{ type: "countdownFinished" }, seeing(0)]);
    for (let index = 0; index < 8; index += 1) {
      engine.emitRoundEvents([judged("perfect", 100 * (index + 1), index + 1, 0), unseen(1), unseen(2), unseen(3)]);
    }
    const lanes = [...root.querySelectorAll<HTMLElement>(".player-lane")];
    for (const lane of lanes.slice(1)) {
      expect(lane.classList.contains("waiting")).toBe(true);
      expect(lane.querySelector(".judgement")).toBeNull();
      expect(lane.querySelector(".hud-cue")?.classList.contains("flash")).toBe(false);
      expect(lane.querySelector(".score")?.textContent).toBe("0");
    }
    expect(lanes[0]!.classList.contains("waiting")).toBe(false);
    expect(root.textContent).not.toContain(MISS_RUN_EMOJI);
  });

  it("waits again for a player who leaves, and welcomes them back as soon as they are seen", async () => {
    await toRound();
    engine.emitRoundEvents([{ type: "countdownFinished" }, judged("perfect", 100, 1)]);
    const lane = $(".player-lane");
    expect(lane.classList.contains("waiting")).toBe(false);
    engine.emitRoundEvents([seeing(), unseen(0)]);
    expect(lane.classList.contains("waiting")).toBe(true);
    expect(lane.querySelector(".judgement")).toBeNull();
    expect(visibleText(".waiting-sign")).toContain(it_.waitingForPlayer);
    engine.emitRoundEvent(seeing(0));
    expect(lane.classList.contains("waiting")).toBe(false);
    expect(lane.querySelector(".waiting-sign")).toBeNull();
  });

  it("marks the players' zones during the countdown only", async () => {
    await toRound(3);
    expect($(".zone-guides").hidden).toBe(false);
    expect(root.querySelectorAll(".zone-guide")).toHaveLength(3);
    engine.emitRoundEvent({ type: "countdownTick", secondsLeft: 1 });
    expect($(".zone-guides").hidden).toBe(false);
    engine.emitRoundEvent({ type: "countdownFinished" });
    expect($(".zone-guides").hidden).toBe(true);
  });

  it("colours each lane with the bib of its player", async () => {
    await toReady();
    choosePlayers(2);
    chooseIdentification("bibs");
    chooseBib(0, "green");
    click("button.primary", it_.start);
    await settle();
    const lanes = [...root.querySelectorAll<HTMLElement>(".player-hud")];
    expect(lanes.map((lane) => lane.style.getPropertyValue("--player-color"))).toEqual([
      BIB_COLORS.green,
      BIB_COLORS.blue,
    ]);
    const guides = [...root.querySelectorAll<HTMLElement>(".zone-guide")];
    expect(guides.map((guide) => guide.style.getPropertyValue("--player-color"))).toEqual([
      BIB_COLORS.green,
      BIB_COLORS.blue,
    ]);
    finish(roundEventSamples.finished[1]!);
    const cards = [...root.querySelectorAll<HTMLElement>(".result-card")];
    expect(cards.map((card) => card.style.getPropertyValue("--player-color")).sort()).toEqual(
      [BIB_COLORS.green, BIB_COLORS.blue].sort(),
    );
  });

  it("marks no zone and names nobody for a single player", async () => {
    await toRound();
    expect($(".lanes").dataset.players).toBe("1");
    expect($(".zone-guides").hidden).toBe(true);
    expect(root.querySelectorAll(".player-lane")).toHaveLength(1);
  });

  it("shows the miss run emoji after three misses in a row", async () => {
    await toRound();
    engine.emitRoundEvents([judged("miss", 0), judged("miss", 0)]);
    expect(root.querySelector(".judgement")).toBeNull();
    engine.emitRoundEvent(judged("miss", 0));
    expect($(".judgement").textContent).toBe(MISS_RUN_EMOJI);
    expect($(".judgement").classList.contains("miss-run")).toBe(true);
  });

  it("tells the teacher about the camera", async () => {
    await toRound();
    engine.emitRoundEvent({ type: "cameraStalled" });
    expect(visibleText(".camera-banner")).toContain(it_.cameraStalled);
    engine.emitRoundEvent({ type: "cameraRecovered" });
    expect(visibleText(".camera-banner")).toBe("");
    engine.emitRoundEvent(roundEventSamples.cameraFailed[0]!);
    expect(visibleText(".camera-banner")).toContain(it_.errors.cameraFailed);
  });

  it("draws live poses once per frame, however many arrive", async () => {
    await toRound();
    engine.emitRoundEvents([roundEventSamples.livePoses[0]!, roundEventSamples.livePoses[1]!]);
    expect(frames).toHaveLength(1);
    frames[0]!();
    engine.emitRoundEvent(roundEventSamples.livePoses[0]!);
    expect(frames).toHaveLength(2);
  });

  it("hides the developer overlay until it is turned on, and keeps it for the next round", async () => {
    await toRound();
    const overlay = $(".developer-overlay");
    expect(overlay.hidden).toBe(true);
    view.toggleDeveloperOverlay();
    expect(overlay.hidden).toBe(false);
    expect(overlay.textContent).toBe(it_.developerNoLatency);
    const [poses] = roundEventSamples.livePoses;
    engine.emitRoundEvent(poses!);
    const ms = Math.round(poses!.latencySecs * 1000);
    expect(overlay.textContent).toBe(it_.developerLatency(ms, ms, ms));
    view.toggleDeveloperOverlay();
    expect(overlay.hidden).toBe(true);
  });

  it("shows the developer overlay on the skeleton panel, away from the dancer", async () => {
    view.toggleDeveloperOverlay();
    await toRound();
    const overlay = $(".developer-overlay");
    expect(overlay.hidden).toBe(false);
    expect(overlay.parentElement?.classList.contains("skeleton-panel")).toBe(true);
  });

  it("never shows an image of the players", async () => {
    await toRound();
    engine.emitRoundEvent(roundEventSamples.livePoses[0]!);
    expect(root.querySelectorAll("img, video:not(.stage-video)")).toHaveLength(0);
  });

  it("shows the playback progress with the dance segments of the round", async () => {
    await toRound();
    const bar = $(".playback-progress");
    expect(bar.getAttribute("role")).toBe("progressbar");
    // The sample video lasts 3:00 and dances from 0:04.5 to 1:32 and from 1:36 to 2:51.5.
    expect([...bar.querySelectorAll(".progress-span")].map((span) => span.className)).toEqual([
      "progress-span rest",
      "progress-span dance",
      "progress-span rest",
      "progress-span dance",
      "progress-span rest",
    ]);
    expect($(".progress-elapsed").textContent).toBe("0:00");
    expect($(".progress-remaining").textContent).toBe("−3:00");
  });

  it("follows the video frame by frame while it plays", async () => {
    await toRound();
    engine.emitRoundEvent({ type: "countdownFinished" });
    playback.fire("playing", { paused: false, currentTime: 0.2 });
    playback.currentTime = 45;
    frames.splice(0).forEach((frame) => frame());
    expect($(".progress-elapsed").textContent).toBe("0:45");
    expect($(".progress-remaining").textContent).toBe("−2:15");
    expect($(".progress-fill").style.transform).toBe("scaleX(0.25)");
    expect(frames).toHaveLength(1);
  });

  it("is right after a pause and a seek", async () => {
    await toRound();
    playback.fire("playing", { paused: false, currentTime: 90 });
    playback.fire("pause", { paused: true });
    playback.fire("seeking", { currentTime: 18 });
    expect($(".progress-elapsed").textContent).toBe("0:18");
    expect($(".progress-fill").style.transform).toBe("scaleX(0.1)");
  });

  it("lays the segments out again on the video's own length once it is known", async () => {
    await toRound();
    playback.fire("durationchange", { duration: 200 });
    expect($(".progress-remaining").textContent).toBe("−3:20");
    expect($(".progress-span.dance").style.left).toBe("2.25%");
  });

  it("is full at the end of the video", async () => {
    await toRound();
    playback.fire("playing", { paused: false, currentTime: 170 });
    playback.fire("ended", { paused: true, ended: true, currentTime: 179.98 });
    expect($(".progress-fill").style.transform).toBe("scaleX(1)");
    expect($(".progress-elapsed").textContent).toBe("3:00");
    expect($(".progress-remaining").textContent).toBe("−0:00");
  });

  it("stops following the video once the round screen is gone", async () => {
    await toRound();
    finish(roundEventSamples.finished[0]!);
    expect(root.dataset.screen).toBe("results");
    const requested = frames.length;
    playback.fire("playing", { paused: false });
    expect(frames).toHaveLength(requested);
  });

});

describe("the pause menu", () => {
  /** A round that plays, paused from its Pause button. */
  async function paused(): Promise<void> {
    await toRound();
    engine.emitRoundEvent({ type: "countdownFinished" });
    clickPrompt("pause");
  }

  function menuButtons(): string[] {
    return [...root.querySelectorAll<HTMLButtonElement>(".pause-overlay button")]
      .filter((button) => !button.closest("[hidden]"))
      .map((button) => button.textContent ?? "");
  }

  it("offers only Pause during the round, never Stop", async () => {
    await toRound();
    expect(root.querySelector(".stop-button")).toBeNull();
    // The prompt bar shrinks to the pause key, in a corner, and nothing else is a control.
    expect(promptBar()).toBe("Spazio Pausa");
    expect($(".prompt-bar").dataset.layout).toBe("corner");
    const shown = [...root.querySelectorAll(".round-screen button")].filter((button) => !button.closest("[hidden]"));
    expect(shown).toHaveLength(0);
    expect($(".pause-overlay").hidden).toBe(true);
  });

  it("opens over the video with Riprendi focused, its keys on the prompt bar instead of Pause", async () => {
    await paused();
    expect($(".pause-overlay").hidden).toBe(false);
    expect($(".pause-overlay").getAttribute("role")).toBe("dialog");
    expect($(".pause-overlay").getAttribute("aria-modal")).toBe("true");
    expect(visibleText(".pause-panel:not([hidden]) .pause-title")).toBe(it_.roundPaused);
    expect(menuButtons()).toEqual([it_.resume, it_.restart, it_.quit]);
    expect(document.activeElement?.textContent).toBe(it_.resume);
    expect(promptBar()).toBe("↵ Conferma · Esc Riprendi");
    expect($(".prompt-bar").dataset.layout).toBe("band");
  });

  it("resumes after a 3-2-1 countdown on the projector", async () => {
    await paused();
    click(".pause-choice", it_.resume);
    expect(menuButtons()).toEqual([]);
    expect(visibleText(".resume-label")).toBe(it_.resuming);
    expect(visibleText(".resume-number")).toBe("3");
    timeouts.shift()?.();
    expect(visibleText(".resume-number")).toBe("2");
    timeouts.shift()?.();
    timeouts.shift()?.();
    expect($(".pause-overlay").hidden).toBe(true);
    expect(promptBar()).toBe("Spazio Pausa");
  });

  it("asks in the menu before quitting, with No focused, and stays when the teacher says no", async () => {
    await paused();
    click(".pause-choice", it_.quit);
    expect(visibleText(".quit-confirm .pause-title")).toBe(it_.quitQuestion);
    expect(visibleText(".quit-warning")).toBe(it_.quitWarning);
    expect(menuButtons()).toEqual([it_.quitNo, it_.quitYes]);
    expect(document.activeElement?.textContent).toBe(it_.quitNo);
    click(".pause-choice", it_.quitNo);
    expect(menuButtons()).toEqual([it_.resume, it_.restart, it_.quit]);
    // Back on "Esci", where the teacher was.
    expect(document.activeElement?.textContent).toBe(it_.quit);
    expect(root.dataset.screen).toBe("round");
  });

  it("quits to the ready screen once the teacher confirms", async () => {
    await paused();
    click(".pause-choice", it_.quit);
    click(".pause-choice", it_.quitYes);
    await settle();
    expect(root.dataset.screen).toBe("ready");
    expect(visibleText(".notice")).toBe(it_.roundStopped);
  });

  it("restarts the round on a fresh screen, scores back to zero", async () => {
    await paused();
    engine.emitRoundEvent(judged("perfect", 100, 1));
    expect(visibleText(".score")).toBe("100");
    const before = $(".round-screen");
    click(".pause-choice", it_.restart);
    await settle();
    expect(root.dataset.screen).toBe("round");
    expect($(".round-screen")).not.toBe(before);
    expect(visibleText(".score")).toBe("0");
    expect($(".pause-overlay").hidden).toBe(true);
  });

  it("keeps Tab inside the menu", async () => {
    await paused();
    const buttons = [...root.querySelectorAll<HTMLButtonElement>(".pause-buttons button")].slice(0, 3);
    buttons[2]!.focus();
    expect(press("Tab").defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(buttons[0]);
    press("Tab", { shiftKey: true });
    expect(document.activeElement).toBe(buttons[2]);
  });

  it("speaks English too", async () => {
    view.setLanguage("en");
    await toReady();
    click("button.primary", en.start);
    await settle();
    clickPrompt("pause");
    expect(menuButtons()).toEqual(["Resume", "Restart", "Quit"]);
  });
});

describe("the results screen", () => {
  it("shows the score, best streak and moves per level with their emoji", async () => {
    await toRound();
    engine.emitRoundEvents([
      { type: "countdownFinished" },
      ...roundEventSamples.moveJudged.filter((event) => event.scorecard.player === 0),
    ]);
    finish(roundEventSamples.finished[0]!);
    expect(root.dataset.screen).toBe("results");
    expect(root.querySelectorAll(".result-card")).toHaveLength(1);
    expect(root.querySelectorAll(".player-name")).toHaveLength(0);
    expect($(".final-score").textContent).toBe("210");
    expect($(".best-streak").textContent).toBe(`${it_.bestStreak}: 🔥 2`);
    expect($(".count-perfect").textContent).toBe(`${LEVEL_EMOJI.perfect}1`);
    expect($(".count-miss").textContent).toBe(`${LEVEL_EMOJI.miss}1`);
  });

  it("shows the cards in zone order, from the left, with the ranking told by medals", async () => {
    await toRound(2);
    engine.emitRoundEvents([
      { type: "countdownFinished" },
      ...roundEventSamples.moveJudged,
    ]);
    finish(roundEventSamples.finished[1]!);
    expect(texts(".final-score")).toEqual(["210", "340"]);
    expect(texts(".player-name")).toEqual([`🥈${it_.player(1)}`, `🥇${it_.player(2)}`]);
    expect([...root.querySelectorAll(".place")].map((place) => place.getAttribute("aria-label"))).toEqual([
      it_.place(2),
      it_.place(1),
    ]);
    const cards = [...root.querySelectorAll<HTMLElement>(".result-card")];
    expect(cards.map((card) => card.classList.contains("first-place"))).toEqual([false, true]);
    expect(cards.map((card) => card.dataset.player)).toEqual(["0", "1"]);
  });

  it("puts the focus on dancing again, so that Enter starts the next round", async () => {
    await toRound();
    finish(roundEventSamples.finished[0]!);
    expect(document.activeElement?.textContent).toBe(it_.playAgain);
  });

  it("dances again", async () => {
    await toRound();
    finish(roundEventSamples.finished[0]!);
    click("button.primary", it_.playAgain);
    await settle();
    expect(root.dataset.screen).toBe("round");
  });

  it("goes back to the lobby, on the first player card, or to a new video", async () => {
    await toRound();
    finish(roundEventSamples.finished[0]!);
    click("button.secondary", it_.changePlayers);
    expect(root.dataset.screen).toBe("ready");
    expect(document.activeElement).toBe(nameInputs()[0]);
    await leaveLobby();
    expect(root.dataset.screen).toBe("home");
    await toRound();
    finish(roundEventSamples.finished[0]!);
    click("button.secondary", it_.otherDance);
    await settle();
    expect(root.dataset.screen).toBe("home");
  });

  it("opens the lobby on Si balla! again after changing the players once", async () => {
    await toRound();
    finish(roundEventSamples.finished[0]!);
    click("button.secondary", it_.changePlayers);
    click("button.primary", it_.start);
    await settle();
    finish(roundEventSamples.finished[0]!);
    press("Escape");
    await settle();
    expect(root.dataset.screen).toBe("home");
    await toReady();
    expect(document.activeElement).toBe($("button.primary"));
  });
});

describe("the end of the round and the results sequence", () => {
  it("shows Fine! over the last frame, the players' scores staying, then the results", async () => {
    await toRound(2);
    engine.emitRoundEvents([{ type: "countdownFinished" }, ...roundEventSamples.moveJudged]);
    engine.emitRoundEvent(roundEventSamples.finished[1]!);
    expect(root.dataset.screen).toBe("round");
    expect(visibleText(".round-finish")).toBe(it_.roundFinished);
    expect(texts(".player-hud .score")).toEqual(["210", "340"]);
    // Nothing can pause any more: the prompt bar hides, off the last frame.
    expect(promptBar()).toBe("");
    expect(timeouts).toHaveLength(1);
    timeouts.splice(0)[0]!();
    expect(root.dataset.screen).toBe("results");
  });

  it("skips Fine! with Enter, Space, Escape or a click, never pausing", async () => {
    for (const skip of [
      () => press("Enter"),
      () => press(" "),
      () => press("Escape"),
      () => $(".round-finish").click(),
    ]) {
      create();
      await toRound();
      engine.emitRoundEvent(roundEventSamples.finished[0]!);
      skip();
      expect(root.dataset.screen).toBe("results");
      expect(root.querySelector(".pause-overlay:not([hidden])")).toBeNull();
    }
  });

  it("opens the results on their title and scores, with Avanti selected", async () => {
    await toRound(2);
    showResults(roundEventSamples.finished[1]!);
    expect($(".results-screen").dataset.step).toBe("scores");
    expect(visibleText(".results-title")).toBe(it_.resultsTitle);
    expect(selected()).toBe(it_.resultsNext);
    expect($(".results-menu").hidden).toBe(true);
    expect(root.querySelector(".replay")).toBeNull();
  });

  it("moves on one step at a time with Enter, to the menu on Balla ancora", async () => {
    await toRound(2);
    showResults(roundEventSamples.finished[1]!);
    press("Enter");
    expect($(".results-screen").dataset.step).toBe("places");
    expect(texts(".final-score")).toEqual(["210", "340"]);
    press("Enter");
    expect($(".results-screen").dataset.step).toBe("end");
    expect(selected()).toBe(it_.playAgain);
    expect(root.querySelector(".replay")).not.toBeNull();
    expect(root.dataset.screen).toBe("results");
  });

  it("skips to the menu with Escape or Backspace, and only then goes back to the library", async () => {
    for (const key of ["Escape", "Backspace"]) {
      create();
      await toRound(2);
      showResults(roundEventSamples.finished[1]!);
      press(key);
      expect($(".results-screen").dataset.step).toBe("end");
      expect(selected()).toBe(it_.playAgain);
      expect(visibleText(".winner")).toBe(`${WINNER_EMOJI} ${it_.winner(it_.player(2))}`);
      press(key);
      await settle();
      expect(root.dataset.screen).toBe("home");
    }
  });

  it("moves the selection between the menu and Salta il replay with the arrows", async () => {
    await toRound(2);
    finish(roundEventSamples.finished[1]!);
    expect(selected()).toBe(it_.playAgain);
    // The test's layout is one column in the page's order: the replay above the menu.
    press("ArrowDown");
    expect(selected()).toBe(it_.changePlayers);
    press("ArrowDown");
    expect(selected()).toBe(it_.otherDance);
    press("ArrowUp");
    press("ArrowUp");
    expect(selected()).toBe(it_.playAgain);
    press("ArrowUp");
    expect(selected()).toBe(it_.replay.skip);
    press("Enter");
    expect($(".replay").hidden).toBe(true);
    expect(selected()).toBe(it_.playAgain);
  });

  it("forgets the replay's poses when the teacher dances again during the sequence", async () => {
    await toRound(2);
    showResults(roundEventSamples.finished[1]!);
    press("Escape");
    expect(root.querySelector(".replay")).not.toBeNull();
    click("button.primary", it_.playAgain);
    await settle();
    expect(root.dataset.screen).toBe("round");
    expect(root.querySelector(".replay")).toBeNull();
    expect(JSON.stringify(flow.screen)).not.toContain("playerPoses");
  });

  it("opens the results at their end when the system asks for less motion", async () => {
    view = new AppView({
      root,
      flow,
      video: document.createElement("video"),
      playback,
      language: "it",
      scheduleFrame: (draw) => frames.push(draw),
      measure: listLayout,
      reducedMotion: () => true,
    });
    await toRound(2);
    showResults(roundEventSamples.finished[1]!);
    expect($(".results-screen").dataset.step).toBe("end");
    expect(texts(".final-score")).toEqual(["210", "340"]);
    expect(selected()).toBe(it_.playAgain);
    expect($(".replay").classList.contains("still")).toBe(true);
  });
});

function finishedWith(scores: readonly number[], bestStreak = 0, absent: readonly number[] = []): RoundEvent {
  return {
    type: "finished",
    scorecards: scores.map((score, player) => ({
      player,
      score,
      streak: 0,
      bestStreak,
      judgedMoves: absent.includes(player) ? 0 : 1,
      unseenMoves: absent.includes(player) ? 24 : 0,
    })),
    bestMoments: [],
  };
}

describe("player names", () => {
  it("offers a name field on each player card, in the player's colour, named after them", async () => {
    await toReady();
    const cards = [...root.querySelectorAll<HTMLElement>(".player-card")];
    expect(cards.map((card) => card.classList.contains("empty"))).toEqual([false, true, true, true]);
    choosePlayers(3);
    expect(cards.map((card) => card.classList.contains("empty"))).toEqual([false, false, false, true]);
    expect(nameInputs().map((input) => input.placeholder)).toEqual([1, 2, 3, 4].map(it_.player));
    expect(nameInputs().map((input) => input.getAttribute("aria-label"))).toEqual(
      [1, 2, 3, 4].map(it_.playerNameLabel),
    );
    expect(nameInputs().every((input) => input.value === "")).toBe(true);
    expect(cards.map((card) => card.style.getPropertyValue("--player-color"))).toEqual([...PLAYER_COLORS]);
    nameInputs()[0]!.focus();
    expect(visibleText(".lobby .description-band")).toBe(it_.playerNamesHint);
  });

  it("colours each card with the player's bib when they are told apart by bib", async () => {
    await toReady();
    choosePlayers(2);
    chooseIdentification("bibs");
    chooseBib(0, "green");
    const cards = [...root.querySelectorAll<HTMLElement>(".player-card")];
    expect(cards.slice(0, 2).map((card) => card.style.getPropertyValue("--player-color"))).toEqual([
      BIB_COLORS.green,
      BIB_COLORS.blue,
    ]);
    chooseIdentification("zones");
    expect(cards[0]!.style.getPropertyValue("--player-color")).toBe(PLAYER_COLORS[0]);
  });

  it("cuts a name that gets too long while it is typed", async () => {
    await toReady();
    typeName(0, "Annabella Margherita Rossi");
    // The space after the twentieth letter stays: the name drops it.
    expect(nameInputs()[0]!.value).toBe("Annabella Margherita ");
    typeName(0, "Anna ");
    expect(nameInputs()[0]!.value).toBe("Anna ");
  });

  it("shows the names on the players' lanes, and the default for a player without one", async () => {
    await toReady();
    choosePlayers(2);
    typeName(0, "  Anna  ");
    click("button.primary", it_.start);
    await settle();
    expect(texts(".hud-name")).toEqual(["Anna", it_.player(2)]);
    expect([...root.querySelectorAll(".player-hud")].map((hud) => hud.classList.contains("named"))).toEqual([
      true,
      false,
    ]);
  });

  it("names a single player only when the teacher typed a name", async () => {
    await toReady();
    typeName(0, "Leo 🦁");
    click("button.primary", it_.start);
    await settle();
    expect($(".hud-name").textContent).toBe("Leo 🦁");
    expect($(".player-hud").classList.contains("named")).toBe(true);
    finish(finishedWith([120]));
    expect(texts(".player-label")).toEqual(["Leo 🦁"]);
  });

  it("shows the names on the results and keeps them for the next round", async () => {
    await toReady();
    choosePlayers(2);
    typeName(0, "Anna");
    typeName(1, "Luca");
    click("button.primary", it_.start);
    await settle();
    finish(finishedWith([210, 340]));
    expect(texts(".player-label")).toEqual(["Anna", "Luca"]);
    click("button.secondary", it_.changePlayers);
    expect(nameInputs().slice(0, 2).map((input) => input.value)).toEqual(["Anna", "Luca"]);
  });

  it("explains a name that is too long", async () => {
    await toReady();
    nameInputs()[0]!.value = "x".repeat(21);
    click("button.primary", it_.start);
    await settle();
    expect(root.dataset.screen).toBe("ready");
    expect(visibleText(".error")).toBe(it_.errors.nameTooLong);
  });

  it("keeps the names out of the engine and of the browser's storage", async () => {
    localStorage.clear();
    await toReady();
    choosePlayers(2);
    typeName(0, "Anna");
    typeName(1, "Luca");
    click("button.primary", it_.start);
    await settle();
    finish(finishedWith([10, 20]));
    expect(JSON.stringify(engine.calls)).not.toMatch(/Anna|Luca/);
    expect(localStorage.length).toBe(0);
  });

  it("shows a name as text, never as markup", async () => {
    await toReady();
    typeName(0, "<b>Leo</b>");
    click("button.primary", it_.start);
    await settle();
    expect($(".hud-name").textContent).toBe("<b>Leo</b>");
    expect(root.querySelector(".hud-name b")).toBeNull();
  });
});

describe("judgement and streak effects", () => {
  it("makes the emoji smaller as the lanes get narrower", async () => {
    for (const [players, size] of [
      [1, "large"],
      [2, "large"],
      [3, "medium"],
      [4, "small"],
    ] as const) {
      create();
      await toRound(players);
      expect($(".lanes").dataset.judgementSize, String(players)).toBe(size);
    }
  });

  it("names the judgement of each emoji in the teacher's language", async () => {
    await toRound();
    engine.emitRoundEvent(judged("perfect", 100, 1));
    expect($(".judgement").getAttribute("aria-label")).toBe(it_.levels.perfect);
  });

  it("grows the streak's flame at each streak milestone", async () => {
    await toRound();
    const hud = $(".player-hud");
    expect(hud.dataset.streakTier).toBe("0");
    engine.emitRoundEvent(judged("good", 70, 4));
    expect(hud.dataset.streakTier).toBe("0");
    expect($(".streak-flame").classList.contains("grow")).toBe(false);
    engine.emitRoundEvent(judged("good", 140, 5));
    expect(hud.dataset.streakTier).toBe("1");
    expect($(".streak-flame").classList.contains("grow")).toBe(true);
    engine.emitRoundEvent(judged("perfect", 240, 10));
    expect(hud.dataset.streakTier).toBe("2");
    engine.emitRoundEvent(judged("perfect", 340, 20));
    expect(hud.dataset.streakTier).toBe("3");
    expect(visibleText(".streak")).toBe("🔥 20");
    engine.emitRoundEvent(judged("miss", 340, 0));
    expect(hud.dataset.streakTier).toBe("0");
    expect(visibleText(".streak")).toBe("");
  });

  it("bursts once when a streak milestone is reached, and not again while it lasts", async () => {
    await toRound();
    engine.emitRoundEvent(judged("good", 70, 4));
    expect(root.querySelectorAll(".streak-burst")).toHaveLength(0);
    engine.emitRoundEvent(judged("good", 140, 5));
    const bursts = [...root.querySelectorAll<HTMLElement>(".streak-burst")];
    expect(bursts.map((burst) => burst.dataset.milestone)).toEqual(["5"]);
    expect(bursts[0]!.getAttribute("aria-hidden")).toBe("true");
    engine.emitRoundEvent(judged("good", 210, 6));
    expect(root.querySelectorAll(".streak-burst")).toHaveLength(1);
    bursts[0]!.dispatchEvent(new Event("animationend"));
    expect(root.querySelectorAll(".streak-burst")).toHaveLength(0);
  });

  it("keeps a single burst on screen when milestones come quickly", async () => {
    await toRound();
    engine.emitRoundEvents([judged("good", 70, 5), judged("good", 140, 10)]);
    expect(
      [...root.querySelectorAll<HTMLElement>(".streak-burst")].map((burst) => burst.dataset.milestone),
    ).toEqual(["10"]);
  });

  it("bursts on the lane of the player who reached the milestone", async () => {
    await toRound(2);
    engine.emitRoundEvents([judged("good", 70, 5, 1), judged("miss", 0, 0, 0)]);
    const lanes = [...root.querySelectorAll(".player-lane")];
    expect(lanes[0]!.querySelectorAll(".streak-burst")).toHaveLength(0);
    expect(lanes[1]!.querySelectorAll(".streak-burst")).toHaveLength(1);
  });
});

describe("the winner and fun titles", () => {
  it("announces the winner of several players by name", async () => {
    await toReady();
    choosePlayers(3);
    typeName(1, "Luca");
    click("button.primary", it_.start);
    await settle();
    finish(finishedWith([100, 500, 300]));
    expect(visibleText(".winner")).toBe(`${WINNER_EMOJI} ${it_.winner("Luca")}`);
    const cards = [...root.querySelectorAll(".result-card")];
    expect(cards.map((card) => card.classList.contains("first-place"))).toEqual([false, true, false]);
  });

  it("announces a tie with every player who shares the win", async () => {
    await toRound(3);
    finish(finishedWith([400, 100, 400]));
    expect(visibleText(".winner")).toBe(
      `${WINNER_EMOJI} ${it_.tie([it_.player(1), it_.player(3)])}`,
    );
    const cards = [...root.querySelectorAll(".result-card")];
    expect(cards.map((card) => card.classList.contains("first-place"))).toEqual([true, false, true]);
    // Two players share the first place, so the next one is third.
    expect(texts(".place")).toEqual(["🥇", "🥉", "🥇"]);
  });

  it("announces no winner for a single player", async () => {
    await toRound();
    finish(finishedWith([300]));
    expect(root.querySelector(".winner")).toBeNull();
    expect(root.querySelector(".first-place")).toBeNull();
  });

  it("gives four players a place each, with a number instead of a medal for the fourth", async () => {
    await toRound(4);
    finish(finishedWith([400, 300, 200, 100]));
    expect(texts(".place")).toEqual(["🥇", "🥈", "🥉", it_.place(4)]);
    expect($(".result-cards").dataset.players).toBe("4");
  });

  it("gives each player a fun title from their own moves", async () => {
    await toRound();
    engine.emitRoundEvents([
      { type: "countdownFinished" },
      judged("perfect", 100, 1),
      judged("perfect", 200, 2),
      judged("miss", 200, 0),
    ]);
    finish(finishedWith([200], 2));
    expect(visibleText(".fun-title")).toBe(`${FUN_TITLE_EMOJI.rhythmStar} ${it_.funTitles.rhythmStar}`);
  });

  it("shows a player the camera never saw as not played, in their zone and without a place", async () => {
    await toRound(4);
    finish(finishedWith([0, 300, 0, 100], 0, [0, 2]));
    const cards = [...root.querySelectorAll<HTMLElement>(".result-card")];
    expect(cards.map((card) => card.classList.contains("absent"))).toEqual([true, false, true, false]);
    expect(texts(".place")).toEqual(["🥇", "🥈"]);
    expect(texts(".final-score")).toEqual(["300", "100"]);
    expect(texts(".did-not-play")).toEqual([`👀 ${it_.didNotPlay}`, `👀 ${it_.didNotPlay}`]);
    expect(cards[0]!.querySelector(".fun-title")).toBeNull();
    expect(cards[0]!.querySelector(".final-score")).toBeNull();
    expect(texts(".player-label")).toEqual([1, 2, 3, 4].map((number) => it_.player(number)));
    expect(visibleText(".winner")).toBe(`${WINNER_EMOJI} ${it_.winner(it_.player(2))}`);
  });

  it("shows a player who rested all round kindly, apart from the ranking and without a replay", async () => {
    engine.roundStarted = { ...engine.roundStarted, restingPlayers: [1] };
    await toRound(3);
    finish({
      type: "finished",
      scorecards: [
        { player: 0, score: 300, streak: 3, bestStreak: 3, judgedMoves: 3, unseenMoves: 0 },
        { player: 1, score: 0, streak: 0, bestStreak: 0, judgedMoves: 0, unseenMoves: 0 },
        { player: 2, score: 100, streak: 1, bestStreak: 1, judgedMoves: 3, unseenMoves: 0 },
      ],
      bestMoments: roundEventSamples.finished[1]!.bestMoments.map((moment) => ({ ...moment, player: 1 })),
    });
    const cards = [...root.querySelectorAll<HTMLElement>(".result-card")];
    expect(texts(".player-label")).toEqual([it_.player(1), it_.player(2), it_.player(3)]);
    expect(cards.map((card) => card.classList.contains("rested"))).toEqual([false, true, false]);
    expect(texts(".place")).toEqual(["🥇", "🥈"]);
    expect(texts(".rested-throughout")).toEqual([it_.restedThroughout]);
    expect(cards[1]!.querySelector(".final-score")).toBeNull();
    expect(cards[1]!.querySelector(".did-not-play")).toBeNull();
    expect(visibleText(".winner")).toBe(`${WINNER_EMOJI} ${it_.winner(it_.player(1))}`);
    expect(root.querySelector(".replay")).toBeNull();
  });

  it("announces no winner when only one player of several played", async () => {
    await toRound(4);
    finish(finishedWith([400, 0, 0, 0], 0, [1, 2, 3]));
    expect(root.querySelector(".winner")).toBeNull();
    expect(root.querySelector(".first-place")).toBeNull();
  });

  it("says how many moves the camera saw a player in when it lost them for a while", async () => {
    await toRound();
    finish({
      type: "finished",
      scorecards: [{ player: 0, score: 900, streak: 0, bestStreak: 4, judgedMoves: 18, unseenMoves: 6 }],
      bestMoments: [],
    });
    expect(visibleText(".seen-moves")).toBe(it_.seenMoves(18, 24));
    create();
    await toRound();
    finish(finishedWith([300]));
    expect(root.querySelector(".seen-moves")).toBeNull();
  });

  it("praises a player who was never judged for warming up", async () => {
    await toRound();
    finish(finishedWith([0]));
    expect($(".fun-title").classList.contains("fun-title-warmedUp")).toBe(true);
  });

  it("names each level of the breakdown in the teacher's language", async () => {
    await toRound();
    finish(finishedWith([0]));
    expect($(".count-miss").title).toBe(it_.levels.miss);
    expect($(".count-miss .count-emoji").getAttribute("aria-label")).toBe(it_.levels.miss);
  });
});

describe("each player following their own dancer", () => {
  function switchOwnDancers(on: boolean): void {
    cycleTo($(".own-dancers-cycler"), String(on));
  }

  function dancerCyclers(): HTMLElement[] {
    return [...root.querySelectorAll<HTMLElement>(".dancer-cycler")];
  }

  /** The dancers chosen for the players whose dancer shows on their card. */
  function shownDancers(): string[] {
    return dancerCyclers()
      .filter((cycler) => cycler.closest("[hidden]") === null)
      .map((cycler) => cycler.dataset.value ?? "");
  }

  function chooseDancer(player: number, trackId: number): void {
    cycleTo(dancerCyclers()[player]!, String(trackId));
  }

  /** The names a player's dancer cycler steps through, from the one it shows. */
  function dancerNames(player: number): string[] {
    const cycler = dancerCyclers()[player]!;
    const start = cycler.dataset.value;
    const names: string[] = [];
    do {
      names.push(cycler.querySelector(".cycler-text")!.textContent ?? "");
      cycler.click();
    } while (cycler.dataset.value !== start && names.length < 10);
    return names;
  }

  async function start(): Promise<void> {
    click("button.primary", it_.start);
    await settle();
  }

  it("gives each player their own dancer by default once two players dance a video that shows several dancers", async () => {
    // A video never danced (or an old one), without a kept line-up.
    expect(samplePreparedChoreography().dancerLineup).toBeNull();
    await toReady();
    expect($(".own-dancers").hidden).toBe(true);
    expect(shownDancers()).toEqual([]);
    choosePlayers(2);
    expect($(".own-dancers").hidden).toBe(false);
    expect(visibleText(".own-dancers .setting-row-label")).toBe(it_.ownDancers);
    expect($(".own-dancers-cycler").dataset.value).toBe("true");
    expect(visibleText(".own-dancers .cycler-text")).toBe(it_.yes);
    // Dancer 2 (track 0) stands on the left of the video, dancer 1 (track 3) on the right.
    expect(shownDancers()).toEqual(["0", "3"]);
    expect(visibleText(".settings-entry-summary")).toContain(it_.ownDancers);
    await start();
    expect(engine.calls.at(-1)).toEqual({
      command: "start_round",
      request: { cameraIndex: 0, players: 2, dancers: [0, 3] },
    });
  });

  it("lets a single player follow the reference dancer, without a dancer on their card", async () => {
    await toReady();
    expect(shownDancers()).toEqual([]);
    await start();
    expect(engine.calls.at(-1)).toEqual({ command: "start_round", request: { cameraIndex: 0, players: 1 } });
  });

  it("does not give each player their own dancer by default when the other people are brief", async () => {
    ($("#video-url") as HTMLInputElement).value = "https://www.youtube.com/watch?v=abcdefghijk";
    $("form").dispatchEvent(new Event("submit", { cancelable: true }));
    const prepared = samplePreparedChoreography();
    const reference = prepared.candidates.find((candidate) => candidate.trackId === prepared.referenceDancer)!;
    const brief = prepared.candidates.filter((candidate) => candidate.hidden);
    expect(brief.length).toBeGreaterThan(0);
    engine.finishPreparation({ ...prepared, candidates: [reference, ...brief] });
    await settle();
    choosePlayers(2);
    expect($(".own-dancers").hidden, "the teacher may still choose them").toBe(false);
    expect($(".own-dancers-cycler").dataset.value).toBe("false");
    expect(shownDancers()).toEqual([]);
    await start();
    expect(engine.calls.at(-1)).toEqual({ command: "start_round", request: { cameraIndex: 0, players: 2 } });
  });

  it("remembers that everyone follows the same dancer, kept by the engine as a line-up of one dancer", async () => {
    ($("#video-url") as HTMLInputElement).value = "https://www.youtube.com/watch?v=abcdefghijk";
    $("form").dispatchEvent(new Event("submit", { cancelable: true }));
    engine.finishPreparation({ ...samplePreparedChoreography(), dancerLineup: [3, 3] });
    await settle();
    choosePlayers(3);
    expect($(".own-dancers-cycler").dataset.value).toBe("false");
    expect(shownDancers()).toEqual([]);
    await start();
    expect(engine.calls.at(-1)).toEqual({
      command: "start_round",
      request: { cameraIndex: 0, players: 3, dancers: [3, 3, 3] },
    });
  });

  it("keeps everyone following the same dancer through a round of one player", async () => {
    await toReady();
    choosePlayers(2);
    switchOwnDancers(false);
    choosePlayers(1);
    await start();
    finish(roundEventSamples.finished[0]!);
    click("button.secondary", it_.changePlayers);
    choosePlayers(2);
    expect($(".own-dancers-cycler").dataset.value).toBe("false");
    expect(shownDancers()).toEqual([]);
  });

  it("keeps the per-player switch above the cards, in a place that never moves", async () => {
    await toReady();
    choosePlayers(2);
    const panel = $('.dance-settings .settings-panel[data-tab="follow"] .settings-panel-body');
    const switchRow = $(".own-dancers");
    const row = $(".candidate-row");
    expect(switchRow.hidden).toBe(false);
    expect(switchRow.parentElement, "a row of the tab, not inside the picker").toBe(panel);
    expect(panel.firstElementChild, "the tab's first row").toBe(switchRow);
    expect(switchRow.compareDocumentPosition(row) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(switchRow.compareDocumentPosition($(".candidate-actions")) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("keeps the per-player switch visible with six joined candidates on the page", async () => {
    ($("#video-url") as HTMLInputElement).value = "https://www.youtube.com/watch?v=abcdefghijk";
    $("form").dispatchEvent(new Event("submit", { cancelable: true }));
    const prepared = samplePreparedChoreography();
    const base = prepared.candidates[0]!;
    const candidates = Array.from({ length: 6 }, (_, at) => ({
      ...base,
      trackId: 20 + at,
      proposed: at === 0,
      hidden: false,
      parts: [20 + at, 40 + at],
      automaticJoin: at % 2 === 1,
    }));
    engine.finishPreparation({ ...prepared, candidates, referenceDancer: 20 });
    await settle();
    choosePlayers(2);
    expect($(".own-dancers").hidden).toBe(false);
    expect(root.querySelectorAll(".candidate-separate")).toHaveLength(6);
    // The join badges sit on the cards' corners, so the pictures keep their size.
    expect([...root.querySelectorAll(".candidate-separate")].every((badge) => badge.closest(".candidate-slot"))).toBe(
      true,
    );
    // Whatever the cards hold, the switch comes first and the cards after it.
    expect($(".own-dancers").compareDocumentPosition($(".candidate-row")) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    click(".candidate-same", it_.samePerson);
    expect($(".own-dancers").hidden, "joining keeps the switch").toBe(false);
  });

  it("offers nothing when the video shows a single person", async () => {
    ($("#video-url") as HTMLInputElement).value = "https://www.youtube.com/watch?v=abcdefghijk";
    $("form").dispatchEvent(new Event("submit", { cancelable: true }));
    const prepared = samplePreparedChoreography();
    engine.finishPreparation({ ...prepared, candidates: prepared.candidates.slice(0, 1) });
    await settle();
    choosePlayers(4);
    expect($(".own-dancers").hidden).toBe(true);
    await start();
    expect(engine.calls.at(-1)).toEqual({ command: "start_round", request: { cameraIndex: 0, players: 4 } });
  });

  it("proposes whom each player follows, from where the dancers stand, and starts with it", async () => {
    await toReady();
    choosePlayers(2);
    switchOwnDancers(true);
    // Dancer 2 (track 0) stands on the left of the video, dancer 1 (track 3) on the right.
    expect(shownDancers()).toEqual(["0", "3"]);
    $(".own-dancers-cycler").focus();
    expect(visibleText(".dance-settings .description-band")).toBe(it_.ownDancersHint);
    expect(dancerCyclers()[1]!.getAttribute("aria-label")).toBe(`${it_.dancerLabel(2)}: ${it_.candidate(1)}`);
    expect(dancerNames(0)).toEqual([it_.candidate(2), it_.candidate(3), it_.candidate(1)]);
    dancerCyclers()[0]!.focus();
    expect(visibleText(".lobby .description-band")).toBe(it_.dancerHint);
    await start();
    expect(engine.calls.at(-1)).toEqual({
      command: "start_round",
      request: { cameraIndex: 0, players: 2, dancers: [0, 3] },
    });
  });

  it("warns the teacher when the trim leaves a player's dancer without any dancing", async () => {
    // A video of the library: nothing else to check.
    ($("#video-url") as HTMLInputElement).value = "https://example.org/x";
    $("form").dispatchEvent(new Event("submit", { cancelable: true }));
    engine.finishPreparation({ ...samplePreparedChoreography(), fromStore: true });
    await settle();
    choosePlayers(2);
    switchOwnDancers(true);
    expect(shownDancers()).toEqual(["0", "3"]);
    expect($(".resting-warning").hidden).toBe(true);
    expect($('[data-tab="trim"] .attention-badge').hidden).toBe(true);
    // Dancer 2 (track 0) dances from 30 to 60 s only: nothing from 1:35 on.
    const trimStart = $("#trim-start") as HTMLInputElement;
    trimStart.value = "1:35";
    trimStart.dispatchEvent(new Event("input"));
    // A short line in the lobby, a note and a badge to check on the trim tab.
    expect(visibleText(".resting-warning")).toBe(it_.restingPlayersShort([it_.player(1)]));
    expect($(".resting-note").textContent).toBe(it_.restingPlayersWarning([it_.player(1)]));
    expect(visibleText(".settings-entry-check")).toBe(it_.settingsToCheck([it_.settingsTabs.trim]));
    typeName(0, "Anna");
    expect(visibleText(".resting-warning")).toBe(it_.restingPlayersShort(["Anna"]));
    expect($(".resting-note").textContent).toBe(it_.restingPlayersWarning(["Anna"]));
    openSettings();
    expect($(".dance-settings .settings-tab.current").dataset.tab).toBe("trim");
    expect($('[data-tab="trim"] .settings-notes').textContent).toContain(it_.restingPlayersWarning(["Anna"]));
    press("Escape");
    // Seen: the badge goes, the lobby line stays while the player would rest.
    expect($(".settings-entry .attention-badge").hidden).toBe(true);
    expect($(".resting-warning").hidden).toBe(false);
    chooseDancer(0, 3);
    expect($(".resting-warning").hidden).toBe(true);
    expect($('[data-tab="trim"] .settings-notes').textContent).not.toContain(it_.restingPlayersWarning(["Anna"]));
    // Resting again is new: the badge comes back.
    chooseDancer(0, 0);
    expect($(".settings-entry .attention-badge").hidden).toBe(false);
    trimStart.value = "";
    trimStart.dispatchEvent(new Event("input"));
    expect($(".resting-warning").hidden).toBe(true);
  });

  it("follows the proposal as the players change, until the teacher changes a dancer", async () => {
    await toReady();
    choosePlayers(2);
    switchOwnDancers(true);
    choosePlayers(3);
    expect(shownDancers()).toEqual(["0", "0", "3"]);
    chooseDancer(0, 5);
    expect(shownDancers()).toEqual(["5", "0", "3"]);
    choosePlayers(2);
    expect(shownDancers()).toEqual(["5", "0"]);
    choosePlayers(3);
    expect(shownDancers()).toEqual(["5", "0", "3"]);
    await start();
    expect((engine.calls.at(-1) as { request: { dancers?: number[] } }).request.dancers).toEqual([5, 0, 3]);
  });

  it("reverses the proposal when the players copy the dancers as they are", async () => {
    await toReady();
    choosePlayers(2);
    switchOwnDancers(true);
    $(".mirror-cycler").click();
    await settle();
    expect(shownDancers()).toEqual(["3", "0"]);
  });

  it("lets everyone follow the reference dancer again when switched off", async () => {
    await toReady();
    choosePlayers(2);
    switchOwnDancers(true);
    chooseDancer(1, 0);
    switchOwnDancers(false);
    expect(shownDancers()).toEqual([]);
    expect(visibleText(".settings-entry-summary")).toContain(it_.followsSummary(it_.candidate(1)));
    await start();
    // The engine keeps the choice, as a line-up of the reference dancer for everyone.
    expect(engine.calls.at(-1)).toEqual({
      command: "start_round",
      request: { cameraIndex: 0, players: 2, dancers: [3, 3] },
    });
  });

  it("starts with the line-up of the last round of the video, and keeps it for the next round", async () => {
    ($("#video-url") as HTMLInputElement).value = "https://www.youtube.com/watch?v=abcdefghijk";
    $("form").dispatchEvent(new Event("submit", { cancelable: true }));
    engine.finishPreparation({ ...samplePreparedChoreography(), dancerLineup: [3, 3, 0] });
    await settle();
    choosePlayers(3);
    expect($(".own-dancers-cycler").dataset.value).toBe("true");
    expect(shownDancers()).toEqual(["3", "3", "0"]);
    await start();
    finish(roundEventSamples.finished[1]!);
    click("button.secondary", it_.changePlayers);
    expect(shownDancers()).toEqual(["3", "3", "0"]);
  });

  it("lets a player whose dancer is joined to another candidate follow the joined one", async () => {
    await toReady();
    choosePlayers(2);
    switchOwnDancers(true);
    chooseDancer(0, 5);
    expect(shownDancers()).toEqual(["5", "3"]);
    await flow.joinCandidates([3, 5]);
    await settle();
    expect(shownDancers()).toEqual(["3", "3"]);
    expect(dancerNames(0)).toHaveLength(2);
  });

  it("shows the snapshot of each player's dancer on their card", async () => {
    engine.snapshots.set(0, sampleCandidateSnapshot());
    await toReady();
    await settle();
    choosePlayers(2);
    switchOwnDancers(true);
    const pictures = dancerCyclers().map((cycler) => cycler.querySelector<HTMLElement>(".cycler-picture")!);
    expect(pictures[0]!.querySelector("img")?.getAttribute("src")).toBe(sampleCandidateSnapshot().dataUrl);
    expect(pictures[1]!.querySelector("img")).toBeNull();
    expect(pictures[1]!.hidden).toBe(true);
  });

  it("says in the results that the players danced different parts, and whom each followed", async () => {
    await toReady();
    choosePlayers(2);
    switchOwnDancers(true);
    await start();
    engine.emitRoundEvent({ type: "countdownFinished" });
    finish(roundEventSamples.finished[1]!);
    expect(root.dataset.screen).toBe("results");
    expect(visibleText(".different-parts")).toBe(it_.differentParts);
    // In zone order: player 1 followed dancer 2 (track 0), player 2 dancer 1 (track 3).
    expect(texts(".followed-dancer")).toEqual([
      it_.followedDancer(it_.candidate(2)),
      it_.followedDancer(it_.candidate(1)),
    ]);
  });

  it("says nothing about parts when every player followed the same dancer", async () => {
    await toReady();
    choosePlayers(2);
    switchOwnDancers(true);
    chooseDancer(0, 0);
    chooseDancer(1, 0);
    await start();
    engine.emitRoundEvent({ type: "countdownFinished" });
    finish(roundEventSamples.finished[1]!);
    expect(root.querySelector(".different-parts")).toBeNull();
    expect(root.querySelector(".followed-dancer")).toBeNull();
  });
});

describe("the replay on the results screen", () => {
  async function toResults(): Promise<void> {
    await toRound(2);
    engine.emitRoundEvent({ type: "countdownFinished" });
    finish(roundEventSamples.finished[1]!);
    expect(root.dataset.screen).toBe("results");
  }

  it("replays the players' best moves between the cards and the menu", async () => {
    await toResults();
    const screen = $(".results-screen");
    const order = [...screen.children].map((child) => child.className);
    expect(order).toEqual(["results-headline", "result-cards", "replay-slot", "results-bottom"]);
    expect(root.querySelector(".replay")).not.toBeNull();
    for (const frame of frames.splice(0)) {
      frame();
    }
    expect(texts(".replay-caption")).toEqual([it_.replay.numbered(1)]);
    expect(texts(".replay-player .replay-label")).toEqual([it_.player(1)]);
    expect(texts(".replay-dancer .replay-label")).toEqual([it_.replay.dancer]);
  });

  it("names the player in the caption when the teacher typed a name", async () => {
    await toReady();
    choosePlayers(2);
    typeName(0, "Anna");
    click("button.primary", it_.start);
    await settle();
    engine.emitRoundEvent({ type: "countdownFinished" });
    finish(roundEventSamples.finished[1]!);
    for (const frame of frames.splice(0)) {
      frame();
    }
    expect(texts(".replay-caption")).toEqual(["Ecco la mossa migliore di Anna!"]);
  });

  it("lets the teacher skip the replay, keeping every button of the results", async () => {
    await toResults();
    click("button.replay-skip", it_.replay.skip);
    expect($(".replay").hidden).toBe(true);
    expect(document.activeElement?.textContent).toBe(it_.playAgain);
    click("button.primary", it_.playAgain);
    await settle();
    expect(root.dataset.screen).toBe("round");
  });

  it("can be ignored: the teacher plays again while it plays, and it stops", async () => {
    await toResults();
    for (const frame of frames.splice(0)) {
      frame();
    }
    click("button.primary", it_.playAgain);
    await settle();
    expect(root.dataset.screen).toBe("round");
    expect(root.querySelector(".replay")).toBeNull();
  });

  it("shows no replay when nobody has a best move", async () => {
    await toRound(2);
    engine.emitRoundEvent({ type: "countdownFinished" });
    finish(finishedWith([0, 0], 0, [0, 1]));
    expect(root.querySelector(".replay")).toBeNull();
    expect($(".replay-slot").children).toHaveLength(0);
  });
});

describe("the game's navigation", () => {
  function editing(): boolean {
    return (document.activeElement as HTMLElement | null)?.classList.contains("editing") ?? false;
  }

  async function toResults(): Promise<void> {
    await toRound();
    engine.emitRoundEvent({ type: "countdownFinished" });
    finish(roundEventSamples.finished[0]!);
    expect(root.dataset.screen).toBe("results");
  }

  it("never makes a screen or a scrolling list a stop of the Tab key", async () => {
    await settle();
    expect($(".home-screen").tabIndex).toBe(-1);
    expect($(".library-grid").tabIndex).toBe(-1);
    await toReady();
    expect($(".ready-screen").tabIndex).toBe(-1);
  });

  describe("on the home screen", () => {
    it("selects the first tile of the library once it is loaded, the address field meanwhile", async () => {
      create();
      expect(document.activeElement).toBe($("#video-url"));
      expect(editing()).toBe(false);
      await settle();
      expect((document.activeElement as HTMLElement).closest(".library-tile")?.getAttribute("data-video-source-id")).toBe(
        "youtube:abcdefghijk",
      );
    });

    it("leaves the address field selected once the teacher did something on the screen", async () => {
      create();
      $("#video-url").dispatchEvent(new KeyboardEvent("keydown", { key: "a", bubbles: true }));
      await settle();
      expect(document.activeElement).toBe($("#video-url"));
    });

    it("selects the address field without typing in it, so that the arrows move on", async () => {
      await settle();
      $("#video-url").focus();
      expect(editing()).toBe(false);
      expect(press("ArrowDown").defaultPrevented).toBe(true);
      expect(selected()).toBe(it_.prepare);
    });

    it("keeps Backspace for deleting in the address field, and goes nowhere back", async () => {
      await settle();
      $("#video-url").focus();
      expect(press("Backspace").defaultPrevented).toBe(false);
      expect(root.dataset.screen).toBe("home");
    });

    it("starts typing the address with Enter, never with an empty submit", async () => {
      await settle();
      $("#video-url").focus();
      press("Enter");
      expect(editing()).toBe(true);
      expect(visibleText(".url-form .error")).toBe("");
      // Typing, Enter submits the form as usual.
      expect(press("Enter").defaultPrevented).toBe(false);
      expect(press("Escape").defaultPrevented).toBe(true);
      expect(editing()).toBe(false);
      expect(document.activeElement).toBe($("#video-url"));
    });

    it("opens the game menu with Escape, where there is nothing to go back to, on Continua", async () => {
      await settle();
      const tile = document.activeElement;
      expect(press("Escape").defaultPrevented).toBe(true);
      expect(root.dataset.screen).toBe("home");
      expect($(".game-menu").hidden).toBe(false);
      expect($(".game-menu .game-dialog").getAttribute("role")).toBe("dialog");
      expect(visibleText(".game-menu .game-dialog-title")).toBe(it_.gameMenuTitle);
      expect(selected()).toBe(it_.gameMenuResume);
      // Escape again closes it, back on the tile: never out of full screen.
      expect(press("Escape").defaultPrevented).toBe(true);
      expect($(".game-menu").hidden).toBe(true);
      expect(document.activeElement).toBe(tile);
      expect(fullscreenChoices).toEqual([]);
    });

    it("opens the game menu with Backspace too, outside the address field", async () => {
      await settle();
      expect(press("Backspace").defaultPrevented).toBe(true);
      expect($(".game-menu").hidden).toBe(false);
      expect(press("Backspace").defaultPrevented).toBe(true);
      expect($(".game-menu").hidden).toBe(true);
    });

    it("stops typing the address with Escape first, and opens the game menu with a second", async () => {
      await settle();
      $("#video-url").focus();
      press("Enter");
      expect(editing()).toBe(true);
      press("Escape");
      expect(editing()).toBe(false);
      expect($(".game-menu").hidden).toBe(true);
      press("Escape");
      expect($(".game-menu").hidden).toBe(false);
    });

    it("keeps the selection in the game menu, wrapping around its choices", async () => {
      await settle();
      press("Escape");
      press("ArrowDown");
      expect(document.activeElement).toBe($(".game-menu-fullscreen"));
      press("ArrowDown");
      expect(selected()).toBe(it_.freeSpace("1,2 GB"));
      press("ArrowDown");
      expect(selected()).toBe(it_.quitGame);
      press("ArrowDown");
      expect(selected()).toBe(it_.gameMenuResume);
      press("ArrowUp");
      expect(selected()).toBe(it_.quitGame);
    });

    it("closes the game menu with Continua or a click beside it", async () => {
      await settle();
      press("Escape");
      press("Enter");
      expect($(".game-menu").hidden).toBe(true);
      press("Escape");
      $(".game-menu").click();
      expect($(".game-menu").hidden).toBe(true);
      // A click inside the menu is no click beside it.
      press("Escape");
      $(".game-menu .game-dialog-title").click();
      expect($(".game-menu").hidden).toBe(false);
    });

    it("opens the game menu from the prompt bar's Esc Menu, for the mouse and touch", async () => {
      await settle();
      expect(promptBar()).toBe(`↵ ${it_.prompts.dance} · O ${it_.prompts.options} · Esc ${it_.prompts.menu}`);
      clickPrompt("back");
      expect($(".game-menu").hidden).toBe(false);
      expect(selected()).toBe(it_.gameMenuResume);
      expect(promptBar()).toBe(`↵ ${it_.prompts.confirm} · Esc ${it_.prompts.close}`);
      press("ArrowDown");
      expect(promptBar()).toBe(`← → ${it_.prompts.change} · Esc ${it_.prompts.close}`);
      clickPrompt("back");
      expect($(".game-menu").hidden).toBe(true);
    });

    it("shows full screen in the game menu and switches it with the arrows, remembering nothing itself", async () => {
      await settle();
      press("Escape");
      const row = $(".game-menu-fullscreen");
      expect(row.dataset.value).toBe("true");
      expect(row.getAttribute("aria-label")).toBe(`${it_.fullscreenSetting}: ${it_.yes}`);
      press("ArrowDown");
      expect(press("ArrowRight").defaultPrevented).toBe(true);
      expect(fullscreenChoices).toEqual([false]);
      expect(row.dataset.value).toBe("false");
      expect(document.activeElement).toBe(row);
      press("Enter");
      expect(fullscreenChoices).toEqual([false, true]);
    });

    it("follows full screen switched with F11 while the game menu shows", async () => {
      await settle();
      press("Escape");
      setWindowFullscreen(false);
      expect($(".game-menu-fullscreen").dataset.value).toBe("false");
      expect(fullscreenChoices).toEqual([]);
    });

    it("opens the game menu with the window's full screen, in a window too", async () => {
      fullscreenOn = false;
      view.setLanguage("it");
      await settle();
      press("Escape");
      expect($(".game-menu-fullscreen").dataset.value).toBe("false");
    });

    describe("the app version", () => {
      it("shows the app version at the menu's foot, never selected", async () => {
        await settle();
        press("Escape");
        const version = $(".game-menu-version");
        expect(version.hidden).toBe(false);
        expect(version.textContent).toBe(it_.appVersion("0.1.0"));
        expect(version.tagName).toBe("P");
        expect(version.tabIndex).toBe(-1);
        // The arrows go round the choices and never stop on it.
        const seen = new Set<Element | null>();
        for (let i = 0; i < 8; i += 1) {
          press("ArrowDown");
          seen.add(document.activeElement);
        }
        expect(seen.has(version)).toBe(false);
        expect(seen.size).toBe(4);
      });

      it("shows it in the language of the UI", async () => {
        view.setLanguage("en");
        await settle();
        press("Escape");
        expect(visibleText(".game-menu-version")).toBe(en.appVersion("0.1.0"));
        expect(visibleText(".game-menu-version")).toBe("Version 0.1.0");
      });

      it("keeps showing it while the menu asks before freeing up space", async () => {
        await settle();
        press("Escape");
        press("ArrowUp");
        press("ArrowUp");
        press("Enter");
        expect($(".game-menu-question").hidden).toBe(false);
        expect(visibleText(".game-menu-version")).toBe(it_.appVersion("0.1.0"));
      });

      it("shows no version when it cannot be told, and the menu still works", async () => {
        appVersion = () => Promise.reject(new Error("no app metadata"));
        view.setLanguage("it");
        await settle();
        press("Escape");
        expect($(".game-menu-version").hidden).toBe(true);
        expect(selected()).toBe(it_.gameMenuResume);
        press("ArrowUp");
        press("Enter");
        expect(quits).toBe(1);
      });

      it("shows no version when it is told as nothing or blank, nor when asking throws at once", async () => {
        for (const told of [
          async () => null,
          async () => "",
          async () => "  ",
          () => {
            throw new Error("no app metadata");
          },
        ]) {
          appVersion = told;
          view.setLanguage("it");
          await settle();
          expect($(".game-menu-version").hidden).toBe(true);
          expect($(".game-menu-version").textContent).toBe("");
        }
      });

      it("shows a long version whole, trimmed", async () => {
        appVersion = async () => " 0.1.0-alpha.12+build.20261227 ";
        view.setLanguage("it");
        await settle();
        expect($(".game-menu-version").textContent).toBe("Versione 0.1.0-alpha.12+build.20261227");
      });

      it("shows the version once it is told, even after the menu opened", async () => {
        let tell: (version: string) => void = () => undefined;
        appVersion = () => new Promise((resolve) => (tell = resolve));
        view.setLanguage("it");
        await settle();
        press("Escape");
        expect($(".game-menu-version").hidden).toBe(true);
        tell("0.2.0");
        await settle();
        expect(visibleText(".game-menu-version")).toBe(it_.appVersion("0.2.0"));
      });

      it("ignores a version told after the home screen is gone", async () => {
        let tell: (version: string) => void = () => undefined;
        appVersion = () => new Promise((resolve) => (tell = resolve));
        view.setLanguage("it");
        await settle();
        const gone = $(".game-menu-version");
        await toReady();
        tell("0.2.0");
        await settle();
        expect(gone.hidden).toBe(true);
        expect(gone.textContent).toBe("");
      });
    });

    describe("freeing up space", () => {
      /** Opens the game menu on "Libera spazio". */
      async function toFreeSpace(): Promise<void> {
        await settle();
        press("Escape");
        press("ArrowUp");
        press("ArrowUp");
        expect(selected()).toBe(it_.freeSpace("1,2 GB"));
      }

      it("asks first, with the size and No selected, in the menu itself", async () => {
        await toFreeSpace();
        press("Enter");
        expect($(".game-menu").hidden).toBe(false);
        expect($(".game-menu-choices").hidden).toBe(true);
        expect(visibleText(".game-menu-question-text")).toBe(it_.freeSpaceQuestion("1,2 GB"));
        expect(selected()).toBe(it_.freeSpaceNo);
        expect(promptBar()).toBe(`↵ ${it_.prompts.confirm} · Esc ${it_.prompts.no}`);
        expect(engine.calls.some((call) => call.command === "empty_playback_cache")).toBe(false);
      });

      it("says no with Escape, back on Libera spazio, the cache as it was", async () => {
        await toFreeSpace();
        press("Enter");
        expect(press("Escape").defaultPrevented).toBe(true);
        expect($(".game-menu").hidden).toBe(false);
        expect($(".game-menu-question").hidden).toBe(true);
        expect(selected()).toBe(it_.freeSpace("1,2 GB"));
        expect(promptBar()).toBe(`↵ ${it_.prompts.confirm} · Esc ${it_.prompts.close}`);
        expect(engine.calls.some((call) => call.command === "empty_playback_cache")).toBe(false);
        press("Escape");
        expect($(".game-menu").hidden).toBe(true);
      });

      it("empties the cache once confirmed, says how much was freed, and no tile is ready any more", async () => {
        await toFreeSpace();
        press("Enter");
        // The arrows move between the answers, as in every question.
        press("ArrowDown");
        expect(selected()).toBe(it_.freeSpaceYes);
        press("Enter");
        expect(visibleText(".game-menu-confirm-free")).toBe(it_.freeSpaceWorking);
        // Emptied, then the library loaded again.
        await settle();
        await settle();
        expect(engine.calls.filter((call) => call.command === "empty_playback_cache")).toHaveLength(1);
        expect(visibleText(".game-menu-status")).toBe(it_.freeSpaceDone("1,2 GB"));
        expect(selected()).toBe(it_.freeSpace(null));
        expect(root.querySelectorAll(".library-tile-ready")).toHaveLength(0);
        // Closed and opened again, the menu says nothing of it any more.
        press("Escape");
        press("Escape");
        expect(visibleText(".game-menu-status")).toBe("");
      });

      it("says at once that nothing is saved when the cache is empty, without asking", async () => {
        engine.library = {
          ...engine.library,
          entries: engine.library.entries.map((entry) => ({ ...entry, cachedBytes: null })),
          playbackCacheBytes: 0,
        };
        view.setLanguage("it");
        await settle();
        press("Escape");
        press("ArrowUp");
        press("ArrowUp");
        expect(selected()).toBe(it_.freeSpace(null));
        press("Enter");
        expect($(".game-menu-question").hidden).toBe(true);
        expect(visibleText(".game-menu-status")).toBe(it_.freeSpaceNothing);
        expect(engine.calls.some((call) => call.command === "empty_playback_cache")).toBe(false);
      });

      it("tells when the space could not be freed, and keeps the ready marks", async () => {
        await toFreeSpace();
        engine.failNext("empty_playback_cache", "busy");
        press("Enter");
        press("ArrowDown");
        press("Enter");
        await settle();
        expect(visibleText(".game-menu-status")).toBe(it_.freeSpaceFailed);
        expect(selected()).toBe(it_.freeSpace("1,2 GB"));
        expect(root.querySelectorAll(".library-tile-ready")).toHaveLength(1);
      });

      it("frees up space in English too", async () => {
        view.setLanguage("en");
        await settle();
        press("Escape");
        press("ArrowUp");
        press("ArrowUp");
        expect(selected()).toBe(en.freeSpace("1.2 GB"));
      });
    });

    it("quits the game from the game menu", async () => {
      await settle();
      press("Escape");
      press("ArrowUp");
      expect(selected()).toBe(it_.quitGame);
      press("Enter");
      expect(quits).toBe(1);
    });

    it("stops following full screen once the home screen is gone", async () => {
      await settle();
      expect(fullscreenListeners.size).toBe(1);
      await toReady();
      expect(fullscreenListeners.size).toBe(0);
    });

    it("leaves F11 to the page, for full screen", async () => {
      await settle();
      expect(press("F11").defaultPrevented).toBe(false);
      expect($(".game-menu").hidden).toBe(true);
    });
  });

  describe("on the preparation screen", () => {
    it("selects Annulla and prompts Enter and Esc for it", () => {
      ($("#video-url") as HTMLInputElement).value = "https://example.org/x";
      $("form").dispatchEvent(new Event("submit", { cancelable: true }));
      expect(selected()).toBe(it_.cancel);
      expect(promptBar()).toBe(`↵ ${it_.prompts.confirm} · Esc ${it_.prompts.cancel}`);
    });

    it("cancels at once with Escape or Backspace before the study", async () => {
      for (const key of ["Escape", "Backspace"]) {
        ($("#video-url") as HTMLInputElement).value = "https://example.org/x";
        $("form").dispatchEvent(new Event("submit", { cancelable: true }));
        engine.emitPreparationProgress({ type: "preparingPoseModels" });
        expect(press(key).defaultPrevented).toBe(true);
        await settle();
        expect(root.dataset.screen, key).toBe("home");
      }
    });

    it("selects Annulla, and asks before cancelling the study: No is selected, Escape says no", async () => {
      ($("#video-url") as HTMLInputElement).value = "https://example.org/x";
      $("form").dispatchEvent(new Event("submit", { cancelable: true }));
      engine.emitPreparationProgress({ type: "extracting", reachedSecs: 1, durationSecs: 100 });
      expect(selected()).toBe(it_.cancel);
      press("Escape");
      expect($(".cancel-preparation").hidden).toBe(false);
      expect($(".cancel-confirm").getAttribute("role")).toBe("alertdialog");
      expect(visibleText(".cancel-confirm-title")).toBe(it_.cancelPreparationQuestion);
      expect(selected()).toBe(it_.cancelPreparationNo);
      expect(promptBar()).toBe(`↵ ${it_.prompts.confirm} · Esc ${it_.prompts.no}`);
      press("Escape");
      expect($(".cancel-preparation").hidden).toBe(true);
      expect(selected()).toBe(it_.cancel);
      expect(engine.calls.some((call) => call.command === "cancel_preparation")).toBe(false);
      press("Enter");
      expect(selected()).toBe(it_.cancelPreparationNo);
      press("ArrowDown");
      expect(selected()).toBe(it_.cancelPreparationYes);
      press("Enter");
      await settle();
      expect(root.dataset.screen).toBe("home");
    });

    it("forgets the question once the preparation is being cancelled", async () => {
      ($("#video-url") as HTMLInputElement).value = "https://example.org/x";
      $("form").dispatchEvent(new Event("submit", { cancelable: true }));
      engine.emitPreparationProgress({ type: "extracting", reachedSecs: 1, durationSecs: 100 });
      press("Escape");
      flow.cancelPreparation();
      expect($(".cancel-preparation").hidden).toBe(true);
      expect(press("Escape").defaultPrevented).toBe(false);
    });
  });

  describe("on the ready screen", () => {
    it("selects Si balla! and presses it with Enter", async () => {
      await toReady();
      expect(selected()).toBe(it_.start);
      press("Enter");
      await settle();
      expect(root.dataset.screen).toBe("round");
    });

    it("asks before going back to the library with Escape: No is selected, Escape says no", async () => {
      await toReady();
      press("Escape");
      expect($(".leave-lobby").hidden).toBe(false);
      expect($(".leave-lobby .game-dialog").getAttribute("role")).toBe("alertdialog");
      expect(visibleText(".game-dialog-title")).toBe(it_.leaveLobbyQuestion);
      expect(visibleText(".game-dialog-text")).toBe(it_.leaveLobbyWarning);
      expect(selected()).toBe(it_.leaveLobbyNo);
      // The arrows stay in the question.
      press("ArrowDown");
      expect(selected()).toBe(it_.leaveLobbyYes);
      press("ArrowDown");
      expect(selected()).toBe(it_.leaveLobbyNo);
      press("Escape");
      expect($(".leave-lobby").hidden).toBe(true);
      expect(selected()).toBe(it_.start);
      expect(root.dataset.screen).toBe("ready");
      expect(engine.calls.some((call) => call.command === "discard_choreography")).toBe(false);
    });

    it("stays with No, on what was selected before the question", async () => {
      await toReady();
      const add = $('.player-card[data-player="3"] .add-player');
      add.focus();
      press("Backspace");
      expect(selected()).toBe(it_.leaveLobbyNo);
      press("Enter");
      expect($(".leave-lobby").hidden).toBe(true);
      expect(document.activeElement).toBe(add);
      // In a name field, Backspace deletes and never asks.
      nameInputs()[0]!.focus();
      expect(press("Backspace").defaultPrevented).toBe(false);
      expect($(".leave-lobby").hidden).toBe(true);
    });

    it("goes back to the library once the teacher says yes, on the video danced last", async () => {
      await settle();
      ($("#video-url") as HTMLInputElement).value = "https://example.org/dance.mp4";
      $("form").dispatchEvent(new Event("submit", { cancelable: true }));
      engine.finishPreparation({ ...samplePreparedChoreography(), videoSourceId: "url:https://example.org/dance.mp4" });
      await settle();
      expect(root.dataset.screen).toBe("ready");
      press("Escape");
      press("ArrowDown");
      expect(selected()).toBe(it_.leaveLobbyYes);
      press("Enter");
      await settle();
      expect(root.dataset.screen).toBe("home");
      expect(engine.calls.some((call) => call.command === "discard_choreography")).toBe(true);
      const now = document.activeElement as HTMLElement;
      expect(now.classList.contains("library-tile-button")).toBe(true);
      expect(now.closest<HTMLElement>(".library-tile")?.dataset.videoSourceId).toBe(
        "url:https://example.org/dance.mp4",
      );
    });

    it("asks with the back button too, for the mouse", async () => {
      await toReady();
      click(".lobby .back-button");
      expect($(".leave-lobby").hidden).toBe(false);
      expect(selected()).toBe(it_.leaveLobbyNo);
    });

    it("asks with Backspace too, outside a text field", async () => {
      await toReady();
      press("Backspace");
      expect($(".leave-lobby").hidden).toBe(false);
      expect(root.dataset.screen).toBe("ready");
    });

    it("moves between the player cards with the arrows, and adds a player with Enter", async () => {
      await toReady();
      nameInputs()[0]!.focus();
      press("ArrowDown");
      // In a page laid out as one column, ↓ walks the page's order: player 2's "+ Aggiungi".
      expect(document.activeElement).toBe($('.player-card[data-player="2"] .add-player'));
      expect(activeCards()).toHaveLength(1);
      press("Enter");
      expect(activeCards()).toHaveLength(2);
      expect(document.activeElement).toBe(nameInputs()[1]);
    });

    it("leaves a player's name with Escape, keeping it, and asks to leave with a second Escape", async () => {
      await toReady();
      const name = nameInputs()[0]!;
      name.focus();
      press("Enter");
      typeName(0, "Anna");
      expect(editing()).toBe(true);
      press("Escape");
      expect(root.dataset.screen).toBe("ready");
      expect(name.value).toBe("Anna");
      expect(document.activeElement).toBe(name);
      expect($(".leave-lobby").hidden).toBe(true);
      press("Escape");
      expect($(".leave-lobby").hidden).toBe(false);
    });

    it("goes back from the dance settings to the lobby with Backspace, asking nothing", async () => {
      await toReady();
      openSettings();
      press("Backspace");
      expect($(".dance-settings").hidden).toBe(true);
      expect($(".leave-lobby").hidden).toBe(true);
      expect(document.activeElement).toBe($(".settings-entry"));
    });

    it("switches the settings tabs with the arrows on the tab bar", async () => {
      await toReady();
      openSettings();
      press("ArrowRight");
      expect($(".settings-tab.current").dataset.tab).toBe("mirror");
      press("ArrowLeft");
      press("ArrowLeft");
      expect($(".settings-tab.current").dataset.tab).toBe("trim");
    });

    it("cancels picking the cards to join with Escape, on the button that started it", async () => {
      await toReady();
      openSettings();
      click(".candidate-same", it_.samePerson);
      expect((document.activeElement as HTMLElement).classList.contains("candidate")).toBe(true);
      press("Escape");
      expect($(".candidate-join-bar").hidden).toBe(true);
      expect(document.activeElement).toBe($(".candidate-same"));
      expect($(".dance-settings").hidden).toBe(false);
      press("Escape");
      expect($(".dance-settings").hidden).toBe(true);
      expect(root.dataset.screen).toBe("ready");
    });
  });

  describe("during a round", () => {
    it("keeps the arrows off the pause prompt while the round plays, and pauses with Escape", async () => {
      await toRound();
      engine.emitRoundEvent({ type: "countdownFinished" });
      expect(press("ArrowDown").defaultPrevented).toBe(false);
      expect(document.activeElement?.closest(".prompt-bar")).toBeFalsy();
      expect(press("Escape").defaultPrevented).toBe(true);
      expect($(".pause-overlay").hidden).toBe(false);
    });

    it("moves through the pause menu with the arrows, wrapping around, and Enter presses the selection", async () => {
      await toRound();
      engine.emitRoundEvent({ type: "countdownFinished" });
      press("Escape");
      expect(selected()).toBe(it_.resume);
      press("ArrowDown");
      expect(selected()).toBe(it_.restart);
      press("ArrowDown");
      expect(selected()).toBe(it_.quit);
      press("ArrowDown");
      expect(selected()).toBe(it_.resume);
      press("ArrowUp");
      expect(selected()).toBe(it_.quit);
      press("Enter");
      expect(selected()).toBe(it_.quitNo);
      press(" ");
      expect(selected()).toBe(it_.quit);
      expect(root.dataset.screen).toBe("round");
    });

    it("takes Escape back from the quit confirmation and from the resume countdown, never out of full screen", async () => {
      await toRound();
      engine.emitRoundEvent({ type: "countdownFinished" });
      press("Escape");
      click(".pause-choice", it_.quit);
      expect(press("Escape").defaultPrevented).toBe(true);
      expect(selected()).toBe(it_.quit);
      click(".pause-choice", it_.resume);
      expect(press("Escape").defaultPrevented).toBe(true);
      expect(selected()).toBe(it_.resume);
      expect(root.dataset.screen).toBe("round");
    });
  });

  describe("on the results", () => {
    it("selects Balla ancora, and goes back to the library with Escape", async () => {
      await toResults();
      expect(selected()).toBe(it_.playAgain);
      press("Escape");
      await settle();
      expect(root.dataset.screen).toBe("home");
    });

    it("selects the default with a stray Enter when nothing is selected, pressing nothing", async () => {
      await toResults();
      (document.activeElement as HTMLElement).blur();
      press("Enter");
      expect(root.dataset.screen).toBe("results");
      expect(selected()).toBe(it_.playAgain);
    });

    it("selects what the mouse hovers, so that mouse and keys share one selection", async () => {
      await toResults();
      const otherDance = [...root.querySelectorAll<HTMLButtonElement>(".button-row button")].find(
        (candidate) => candidate.textContent === it_.otherDance,
      )!;
      otherDance.dispatchEvent(new PointerEvent("pointermove", { bubbles: true, pointerType: "mouse" }));
      expect(document.activeElement).toBe(otherDance);
    });
  });
});

describe("the prompt bar", () => {
  const p = it_.prompts;
  const k = it_.keyNames;

  it("sits on every screen, outside the screens, and never takes the selection", async () => {
    await settle();
    const bar = $(".prompt-bar");
    expect(bar.closest(".screen-layer")).toBeNull();
    expect(bar.getAttribute("aria-label")).toBe(it_.promptBarLabel);
    const before = document.activeElement;
    clickPrompt("options");
    expect(document.activeElement === before || !$(".prompt-bar").contains(document.activeElement)).toBe(true);
  });

  it("shows submit and done while the address is typed in, and submits it when clicked", async () => {
    await settle();
    $("#video-url").focus();
    expect(promptBar()).toBe(`↵ ${p.type} · Esc ${p.menu}`);
    press("Enter");
    expect(promptBar()).toBe(`↵ ${p.submit} · Esc ${p.done}`);
    ($("#video-url") as HTMLInputElement).value = "https://www.youtube.com/watch?v=abcdefghijk";
    clickPrompt("submit");
    await settle();
    expect(root.dataset.screen).toBe("preparing");
    expect(promptBar()).toBe(`↵ ${p.confirm} · Esc ${p.cancel}`);
  });

  it("stops typing with the done prompt, the address kept", async () => {
    await settle();
    $("#video-url").focus();
    press("Enter");
    clickPrompt("back");
    expect(document.activeElement).toBe($("#video-url"));
    expect(promptBar()).toBe(`↵ ${p.type} · Esc ${p.menu}`);
  });

  it("asks before cancelling the study, back saying no", async () => {
    ($("#video-url") as HTMLInputElement).value = "https://www.youtube.com/watch?v=abcdefghijk";
    $("form").dispatchEvent(new Event("submit", { cancelable: true }));
    await settle();
    engine.emitPreparationProgress({ type: "extracting", reachedSecs: 1, durationSecs: 100 });
    clickPrompt("back");
    expect(promptBar()).toBe(`↵ ${p.confirm} · Esc ${p.no}`);
    clickPrompt("back");
    expect(promptBar()).toBe(`↵ ${p.confirm} · Esc ${p.cancel}`);
    expect(root.dataset.screen).toBe("preparing");
  });

  it("opens a tile's options and closes them from the bar", async () => {
    await settle();
    clickPrompt("options");
    expect(promptBar()).toBe(`↵ ${p.confirm} · Esc ${p.close}`);
    clickPrompt("back");
    expect(promptBar()).toBe(`↵ ${p.dance} · O ${p.options} · Esc ${p.menu}`);
  });

  it("opens the dance settings from the lobby, switches their tabs and comes back, all from the bar", async () => {
    await toReady();
    expect(promptBar()).toBe(`↵ ${p.confirm} · ${k.pageDown} ${p.settings} · Esc ${p.back}`);
    clickPrompt("nextPage");
    expect($(".dance-settings").hidden).toBe(false);
    // On the tab bar, ← → switch tabs: PageUp and PageDown would say it twice.
    expect(promptBar()).toBe(`← → ${p.tab} · Esc ${p.back}`);
    const tab = $(".settings-tab.current").textContent;
    clickPrompt("right");
    expect($(".settings-tab.current").textContent).not.toBe(tab);
    press("ArrowDown");
    expect(promptBar()).toContain(`${k.pageUp} ${k.pageDown} ${p.tab} · Esc ${p.back}`);
    clickPrompt("previousPage");
    expect($(".settings-tab.current").textContent).toBe(tab);
    clickPrompt("back");
    expect($(".dance-settings").hidden).toBe(true);
    expect(promptBar()).toBe(`↵ ${p.confirm} · ${k.pageDown} ${p.settings} · Esc ${p.back}`);
  });

  it("asks before leaving the lobby, back saying no", async () => {
    await toReady();
    clickPrompt("back");
    expect(promptBar()).toBe(`↵ ${p.confirm} · Esc ${p.no}`);
    clickPrompt("back");
    expect(root.dataset.screen).toBe("ready");
    expect(promptBar()).toContain(`Esc ${p.back}`);
  });

  it("resumes the round from the pause menu's back prompt, then shows back to the menu while counting", async () => {
    await toRound();
    engine.emitRoundEvent({ type: "countdownFinished" });
    clickPrompt("pause");
    expect(promptBar()).toBe(`↵ ${p.confirm} · Esc ${p.resume}`);
    clickPrompt("back");
    expect(visibleText(".resume-label")).toBe(it_.resuming);
    expect(promptBar()).toBe(`Esc ${p.menu}`);
    clickPrompt("back");
    expect(promptBar()).toBe(`↵ ${p.confirm} · Esc ${p.resume}`);
  });

  it("says no to quitting from the bar", async () => {
    await toRound();
    engine.emitRoundEvent({ type: "countdownFinished" });
    clickPrompt("pause");
    click(".pause-choice", it_.quit);
    expect(promptBar()).toBe(`↵ ${p.confirm} · Esc ${p.no}`);
    clickPrompt("back");
    expect(promptBar()).toBe(`↵ ${p.confirm} · Esc ${p.resume}`);
    expect(root.dataset.screen).toBe("round");
  });

  it("moves the results sequence on, skips it to the menu, and goes to the library from the bar", async () => {
    await toRound(2);
    showResults(roundEventSamples.finished[1]!);
    expect(promptBar()).toBe(`↵ ${p.next} · Esc ${p.skip}`);
    clickPrompt("confirm");
    expect($(".results-screen").dataset.step).not.toBe("scores");
    clickPrompt("back");
    expect($(".results-menu").hidden).toBe(false);
    expect(promptBar()).toBe(`↵ ${p.confirm} · Esc ${p.library}`);
    clickPrompt("back");
    expect(root.dataset.screen).toBe("home");
  });

  it("shows a gamepad's buttons once a gamepad is used, and the keys again after a key press", async () => {
    await toReady();
    expect(root.dataset.input).toBe("keyboard");
    view.runGamepad("down");
    expect(root.dataset.input).toBe("gamepad");
    const bar = $(".prompt-bar");
    expect(bar.dataset.device).toBe("gamepad");
    expect(bar.querySelector<HTMLElement>('[data-command="back"] .keycap')!.dataset.face).toBe("east");
    expect(bar.querySelector('[data-command="nextPage"] .keycap')!.textContent).toBe("R");
    press("ArrowUp");
    expect(bar.dataset.device).toBe("keyboard");
    expect(promptBar()).toContain(`${k.pageDown} ${p.settings} · Esc ${p.back}`);
  });

  it("shows Start for the pause while dancing with a gamepad", async () => {
    await toRound();
    engine.emitRoundEvent({ type: "countdownFinished" });
    view.runGamepad("down");
    expect(promptBar()).toBe(`Start ${p.pause}`);
    view.runGamepad("start");
    expect($(".pause-overlay").hidden).toBe(false);
    expect($(".prompt-bar").querySelector<HTMLElement>('[data-command="back"] .keycap')!.dataset.face).toBe("east");
  });

  it("speaks the language of the UI, the keys' names included", async () => {
    await toReady();
    view.setLanguage("en");
    expect(promptBar()).toBe(
      `↵ ${en.prompts.confirm} · ${en.keyNames.pageDown} ${en.prompts.settings} · Esc ${en.prompts.back}`,
    );
    view.setLanguage("it");
    expect(promptBar()).toBe(`↵ ${p.confirm} · ${k.pageDown} ${p.settings} · Esc ${p.back}`);
  });
});

describe("gamepads", () => {
  function editing(): boolean {
    return (document.activeElement as HTMLElement | null)?.classList.contains("editing") ?? false;
  }

  /** A round that plays, past its countdown. */
  async function playing(): Promise<void> {
    await toRound();
    engine.emitRoundEvent({ type: "countdownFinished" });
  }

  function paused(): boolean {
    return !$(".pause-overlay").hidden;
  }

  it("say which device was used last, on the root for the button prompts", async () => {
    await settle();
    expect(view.inputDevice.current).toBe("keyboard");
    expect(root.dataset.input).toBe("keyboard");
    view.runGamepad("down");
    expect(view.inputDevice.current).toBe("gamepad");
    expect(root.dataset.input).toBe("gamepad");
    press("ArrowUp");
    expect(root.dataset.input).toBe("keyboard");
  });

  it("open the game menu on the home screen with B, as Escape does, and close it with A or Start on Continua", async () => {
    for (const close of ["confirm", "start"] as const) {
      create();
      await settle();
      expect(view.runGamepad("back")).toBe(true);
      expect($(".game-menu").hidden).toBe(false);
      expect(selected()).toBe(it_.gameMenuResume);
      view.runGamepad(close);
      expect($(".game-menu").hidden, close).toBe(true);
      expect(root.dataset.screen).toBe("home");
    }
  });

  it("switch full screen in the game menu with the D-pad, and close it with B", async () => {
    await settle();
    view.runGamepad("back");
    view.runGamepad("down");
    expect(document.activeElement).toBe($(".game-menu-fullscreen"));
    view.runGamepad("right");
    expect(fullscreenChoices).toEqual([false]);
    view.runGamepad("down");
    expect(selected()).toBe(it_.freeSpace("1,2 GB"));
    view.runGamepad("down");
    expect(selected()).toBe(it_.quitGame);
    expect(quits).toBe(0);
    view.runGamepad("back");
    expect($(".game-menu").hidden).toBe(true);
  });

  it("start the round from the lobby with Start, which confirms the default selection", async () => {
    await toReady();
    expect(selected()).toBe(it_.start);
    expect(view.runGamepad("start")).toBe(true);
    await settle();
    expect(root.dataset.screen).toBe("round");
  });

  it("start the round from the lobby with A as well", async () => {
    await toReady();
    view.runGamepad("confirm");
    await settle();
    expect(root.dataset.screen).toBe("round");
  });

  it("open the dance settings with the right shoulder button, switch tabs with both, and go back with B", async () => {
    await toReady();
    view.runGamepad("nextPage");
    expect($(".dance-settings").hidden).toBe(false);
    const first = $(".settings-tab.current").dataset.tab;
    view.runGamepad("nextPage");
    expect($(".settings-tab.current").dataset.tab).not.toBe(first);
    view.runGamepad("previousPage");
    expect($(".settings-tab.current").dataset.tab).toBe(first);
    view.runGamepad("back");
    expect($(".dance-settings").hidden).toBe(true);
    expect(root.dataset.screen).toBe("ready");
  });

  it("move out of a text field being typed in with the D-pad, never trapped in it", async () => {
    await toReady();
    const name = nameInputs()[0]!;
    name.focus();
    press("Enter");
    typeName(0, "Anna");
    expect(editing()).toBe(true);
    view.runGamepad("down");
    expect(document.activeElement).not.toBe(name);
    expect(name.value).toBe("Anna");
    expect(name.classList.contains("editing")).toBe(false);
  });

  it("pause a round with Start and resume it from the menu with Start", async () => {
    await playing();
    expect(view.runGamepad("start")).toBe(true);
    expect(paused()).toBe(true);
    expect(selected()).toBe(it_.resume);
    view.runGamepad("start");
    expect(visibleText(".resume-label")).toBe(it_.resuming);
  });

  it("pause a round with B, as Escape does, and leave the quit question with B", async () => {
    await playing();
    view.runGamepad("back");
    expect(paused()).toBe(true);
    click(".pause-choice", it_.quit);
    expect(selected()).toBe(it_.quitNo);
    view.runGamepad("back");
    expect(selected()).toBe(it_.quit);
    expect(root.dataset.screen).toBe("round");
  });

  it("move through the pause menu with the D-pad and press the selection with A", async () => {
    await playing();
    view.runGamepad("start");
    view.runGamepad("down");
    expect(selected()).toBe(it_.restart);
    view.runGamepad("down");
    expect(selected()).toBe(it_.quit);
    view.runGamepad("confirm");
    expect(selected()).toBe(it_.quitNo);
  });

  it("do nothing with A, the D-pad or the shoulder buttons while the round plays", async () => {
    await playing();
    for (const command of ["confirm", "down", "nextPage", "options"] as const) {
      expect(view.runGamepad(command), command).toBe(false);
    }
    expect(paused()).toBe(false);
    // Nothing is selected on the round screen, the Pause prompt included.
    expect(document.activeElement instanceof HTMLButtonElement).toBe(false);
  });

  it("skip Fine! with Start, A or B, never pausing", async () => {
    for (const command of ["start", "confirm", "back"] as const) {
      create();
      await toRound();
      engine.emitRoundEvent(roundEventSamples.finished[0]!);
      expect(view.runGamepad(command), command).toBe(true);
      expect(root.dataset.screen).toBe("results");
      expect(root.querySelector(".pause-overlay:not([hidden])")).toBeNull();
    }
  });

  it("ignore the D-pad on Fine!", async () => {
    await toRound();
    engine.emitRoundEvent(roundEventSamples.finished[0]!);
    expect(view.runGamepad("down")).toBe(false);
    expect(root.dataset.screen).toBe("round");
  });

  it("go through the results with A, and back to the library with B", async () => {
    await toRound(2);
    showResults(roundEventSamples.finished[1]!);
    view.runGamepad("confirm");
    expect($(".results-screen").dataset.step).toBe("places");
    view.runGamepad("back");
    expect($(".results-screen").dataset.step).toBe("end");
    view.runGamepad("back");
    await settle();
    expect(root.dataset.screen).toBe("home");
  });
});

describe("presentation remotes", () => {
  it("start the round from the lobby with F5, the slide-show key, never loading the page again", async () => {
    await toReady();
    expect(press("F5").defaultPrevented).toBe(true);
    await settle();
    expect(root.dataset.screen).toBe("round");
  });

  it("pause a round with PageDown and resume it with PageUp", async () => {
    await toRound();
    engine.emitRoundEvent({ type: "countdownFinished" });
    expect(press("PageDown").defaultPrevented).toBe(true);
    expect($(".pause-overlay").hidden).toBe(false);
    expect(press("PageUp").defaultPrevented).toBe(true);
    expect(visibleText(".resume-label")).toBe(it_.resuming);
  });

  it("pause and resume a round with the blank-screen keys B and .", async () => {
    for (const key of ["b", "B", "."]) {
      create();
      await toRound();
      engine.emitRoundEvent({ type: "countdownFinished" });
      press(key);
      expect($(".pause-overlay").hidden, key).toBe(false);
      press(key);
      expect(visibleText(".resume-label"), key).toBe(it_.resuming);
    }
  });

  it("press the pause menu's selection with PageDown", async () => {
    await toRound();
    engine.emitRoundEvent({ type: "countdownFinished" });
    press("PageDown");
    press("ArrowDown");
    press("ArrowDown");
    expect(selected()).toBe(it_.quit);
    expect(press("PageDown").defaultPrevented).toBe(true);
    expect(selected()).toBe(it_.quitNo);
    press("PageUp");
    expect(selected()).toBe(it_.quit);
  });

  it("skip Fine! with PageDown", async () => {
    await toRound();
    engine.emitRoundEvent(roundEventSamples.finished[0]!);
    press("PageDown");
    expect(root.dataset.screen).toBe("results");
  });

  it("go through the results with PageDown and back to the library with PageUp", async () => {
    await toRound(2);
    showResults(roundEventSamples.finished[1]!);
    expect(press("PageDown").defaultPrevented).toBe(true);
    expect($(".results-screen").dataset.step).toBe("places");
    press("PageUp");
    expect($(".results-screen").dataset.step).toBe("end");
    expect(selected()).toBe(it_.playAgain);
    press("PageUp");
    await settle();
    expect(root.dataset.screen).toBe("home");
  });

  it("play again from the results menu with PageDown", async () => {
    await toRound(2);
    finish(roundEventSamples.finished[1]!);
    press("PageDown");
    await settle();
    expect(root.dataset.screen).toBe("round");
  });

  it("ask before leaving the lobby with PageUp, PageDown still opening the dance settings", async () => {
    await toReady();
    press("PageUp");
    expect($(".leave-lobby").hidden).toBe(false);
    press("Escape");
    expect($(".leave-lobby").hidden).toBe(true);
    press("PageDown");
    expect($(".dance-settings").hidden).toBe(false);
  });

  it("never open or close the game menu with PageUp or PageDown on the home screen", async () => {
    await settle();
    press("PageUp");
    expect($(".game-menu").hidden).toBe(true);
    press("Escape");
    press("PageDown");
    press("PageUp");
    expect($(".game-menu").hidden).toBe(false);
    expect(selected()).toBe(it_.gameMenuResume);
    expect(quits).toBe(0);
  });

  it("never start a video from the library with PageDown, which only turns its pages", async () => {
    await settle();
    expect((document.activeElement as HTMLElement).closest(".library-tile")).not.toBeNull();
    press("PageDown");
    press("PageUp");
    await settle();
    expect(root.dataset.screen).toBe("home");
  });

  it("leave typing alone: B and . are typed, and PageDown never confirms from a text field", async () => {
    await toReady();
    const name = nameInputs()[0]!;
    name.focus();
    press("Enter");
    expect(press("b").defaultPrevented).toBe(false);
    expect(press(".").defaultPrevented).toBe(false);
    press("PageDown");
    expect(root.dataset.screen).toBe("ready");
    expect($(".leave-lobby").hidden).toBe(true);
  });
});
