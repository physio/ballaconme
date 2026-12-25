// @vitest-environment happy-dom

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { LANDMARKS, type BestMoment, type TimedPose } from "../ipc/contract";
import { stringsFor } from "../i18n/strings";
import { PLAYER_COLORS, BIB_COLORS } from "../overlay/skeleton";
import type { PlayerName } from "../round/player-name";
import { replayClips, type ReplayClip } from "./replay-clips";
import { passMs, REPLAY_PASSES } from "./replay-schedule";
import {
  ReplayView,
  hasReplay,
  replayCaption,
  replayForResults,
  replayLabel,
  type ReplayViewOptions,
} from "./replay-view";

const it_ = stringsFor("it");
const en = stringsFor("en");

function timed(timestampSecs: number, x: number): TimedPose {
  return {
    timestampSecs,
    keypoints: LANDMARKS.map((_, index) => ({ x: x + index * 0.01, y: 0.1 + index * 0.05, confidence: 0.9 })),
  };
}

function moment(player: number, judgement: BestMoment["judgement"] = "perfect"): BestMoment {
  return {
    player,
    move: { index: 1, startSecs: 1, endSecs: 2 },
    judgement,
    mirroring: "mirrored",
    referencePoses: [timed(1, 0.2), timed(1.5, 0.3)],
    playerPoses: [timed(1.1, 0.6), timed(1.6, 0.7), timed(2.2, 0.8)],
  };
}

/** A typed player name, as the ready screen makes it. */
const anna = "Anna" as PlayerName;
const bea = "Bea" as PlayerName;

const played = { scorecard: { judgedMoves: 4 } };
const absent = { scorecard: { judgedMoves: 0 } };

/** The canvas operations a replay may use: lines, circles and text, never a picture. */
const DRAWING_CALLS = new Set(["clearRect", "beginPath", "moveTo", "lineTo", "arc", "stroke", "fill", "fillText"]);

let frames: (() => void)[];
let clock: number;
let calls: string[];

/** Runs the frames scheduled so far, once each. */
function runFrames(): void {
  for (const frame of frames.splice(0)) {
    frame();
  }
}

beforeEach(() => {
  frames = [];
  clock = 0;
  calls = [];
  // happy-dom has no 2D context and lays nothing out: record the drawing on a sized canvas.
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation(function () {
    return new Proxy(
      {},
      {
        get: (_target, property) => (...args: unknown[]) => {
          calls.push(String(property));
          return args.length >= 0 ? undefined : undefined;
        },
        set: () => true,
      },
    ) as never;
  });
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(200);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(300);
});

afterEach(() => {
  vi.restoreAllMocks();
});

function view(clips: readonly ReplayClip[], overrides: Partial<ReplayViewOptions> = {}): ReplayView {
  const replay = new ReplayView({
    strings: it_.replay,
    clips,
    caption: (player) => `caption ${player}`,
    label: (player) => `label ${player}`,
    color: (player) => PLAYER_COLORS[player]!,
    reducedMotion: false,
    scheduleFrame: (draw) => frames.push(draw),
    now: () => clock,
    ...overrides,
  });
  document.body.replaceChildren(replay.root);
  return replay;
}

function clipsOf(...moments: BestMoment[]): ReplayClip[] {
  return replayClips(moments, moments.map(() => ({ judgedMoves: 1 })));
}

function texts(selector: string): string[] {
  return [...document.querySelectorAll(selector)].map((element) => element.textContent ?? "");
}

describe("the replay", () => {
  it("plays one player's best move at a time, next to the dancer's", () => {
    const replay = view(clipsOf(moment(0), moment(1)));
    runFrames();
    expect(replay.animating).toBe(true);
    expect(document.querySelectorAll(".replay-pair")).toHaveLength(1);
    expect(texts(".replay-caption")).toEqual(["caption 0"]);
    expect(texts(".replay-label")).toEqual([it_.replay.dancer, "label 0"]);
    expect(document.querySelector<HTMLElement>(".replay-player")!.style.getPropertyValue("--player-color")).toBe(
      PLAYER_COLORS[0],
    );
    expect(calls).toContain("lineTo");
    expect(calls).toContain("fillText");
  });

  it("moves on to the next player's move after a few passes, and loops", () => {
    const clips = clipsOf(moment(0), moment(1));
    view(clips);
    runFrames();
    clock = passMs(clips[0]!) * REPLAY_PASSES + 1;
    runFrames();
    expect(texts(".replay-caption")).toEqual(["caption 1"]);
    clock += passMs(clips[1]!) * REPLAY_PASSES;
    runFrames();
    expect(texts(".replay-caption")).toEqual(["caption 0"]);
  });

  it("keeps animating, one frame at a time, until it is disposed", () => {
    const replay = view(clipsOf(moment(0)));
    runFrames();
    expect(frames).toHaveLength(1);
    replay.dispose();
    runFrames();
    expect(frames).toHaveLength(0);
    expect(replay.animating).toBe(false);
  });

  it("shows still frames of every player at once when the system asks for less motion", () => {
    const replay = view(clipsOf(moment(0), moment(1), moment(2)), { reducedMotion: true });
    expect(replay.animating).toBe(false);
    expect(document.querySelector(".replay")!.classList.contains("still")).toBe(true);
    expect(texts(".replay-caption")).toEqual(["caption 0", "caption 1", "caption 2"]);
    // Drawn once, then never again.
    runFrames();
    const drawn = calls.length;
    expect(drawn).toBeGreaterThan(0);
    expect(frames).toHaveLength(0);
    clock = 60_000;
    runFrames();
    expect(calls).toHaveLength(drawn);
  });

  it("draws only lines, circles and emoji: never a picture", () => {
    view(clipsOf(moment(0), moment(1)));
    for (let step = 0; step < 50; step += 1) {
      clock += 97;
      runFrames();
    }
    expect(calls.length).toBeGreaterThan(0);
    for (const call of calls) {
      expect(DRAWING_CALLS, call).toContain(call);
    }
  });

  it("lets the teacher skip it: hidden, stopped, its poses forgotten", () => {
    const onSkip = vi.fn();
    const replay = view(clipsOf(moment(0)), { onSkip });
    runFrames();
    const skip = document.querySelector<HTMLButtonElement>(".replay-skip")!;
    expect(skip.textContent).toBe(it_.replay.skip);
    skip.click();
    expect(replay.root.hidden).toBe(true);
    expect(replay.animating).toBe(false);
    expect(replay.clipCount).toBe(0);
    expect(onSkip).toHaveBeenCalledOnce();
    runFrames();
    expect(frames).toHaveLength(0);
  });

  it("wipes its canvases when disposed, so that no skeleton stays drawn", () => {
    const replay = view(clipsOf(moment(0)));
    runFrames();
    replay.dispose();
    for (const canvas of document.querySelectorAll("canvas")) {
      expect(canvas.width).toBe(0);
      expect(canvas.height).toBe(0);
    }
    expect(replay.clipCount).toBe(0);
  });

  it("shows nothing and schedules nothing without clips", () => {
    const replay = view([]);
    expect(replay.animating).toBe(false);
    expect(frames).toHaveLength(0);
    expect(document.querySelectorAll(".replay-pair")).toHaveLength(0);
  });

  it("names the replay for screen readers and hides the canvases from them", () => {
    view(clipsOf(moment(0)));
    expect(document.querySelector(".replay")!.getAttribute("aria-label")).toBe(it_.replay.title);
    for (const canvas of document.querySelectorAll("canvas")) {
      expect(canvas.getAttribute("aria-hidden")).toBe("true");
    }
  });
});

describe("replayCaption", () => {
  it("says whose best move it is, by name", () => {
    expect(replayCaption(it_.replay, [anna, null], 0, 2)).toBe("Ecco la mossa migliore di Anna!");
    expect(replayCaption(en.replay, [anna], 0, 1)).toBe("Here's Anna's best move!");
  });

  it("says the player's number when they have no name, among several", () => {
    expect(replayCaption(it_.replay, [anna, null], 1, 2)).toBe("Ecco la mossa migliore del giocatore 2!");
    expect(replayCaption(en.replay, [], 3, 4)).toBe("Here's player 4's best move!");
  });

  it("speaks to a lone player without a name", () => {
    expect(replayCaption(it_.replay, [null], 0, 1)).toBe("Ecco la tua mossa migliore!");
    expect(replayCaption(en.replay, [], 0, 1)).toBe("Here's your best move!");
  });
});

describe("replayLabel", () => {
  it("names the player's skeleton by name, by number, or as you", () => {
    expect(replayLabel(it_, [anna, null], 0, 2)).toBe("Anna");
    expect(replayLabel(it_, [anna, null], 1, 2)).toBe(it_.player(2));
    expect(replayLabel(it_, [null], 0, 1)).toBe(it_.replay.you);
  });
});

describe("replayForResults", () => {
  const options = { scheduleFrame: (draw: () => void) => frames.push(draw), now: () => clock, reducedMotion: false };

  it("replays the best moves of the players who danced, in their colours", () => {
    const replay = replayForResults(
      it_,
      { bestMoments: [moment(0), moment(1)], players: [played, played], names: [null, bea], bibs: ["green", "blue"] },
      options,
    );
    expect(replay?.clipCount).toBe(2);
    document.body.replaceChildren(replay!.root);
    runFrames();
    expect(texts(".replay-caption")).toEqual([it_.replay.numbered(1)]);
    expect(document.querySelector<HTMLElement>(".replay-player")!.style.getPropertyValue("--player-color")).toBe(
      BIB_COLORS.green,
    );
  });

  it("has no replay when nobody has a best move to show", () => {
    expect(
      replayForResults(it_, { bestMoments: [moment(0)], players: [absent], names: [null], bibs: null }, options),
    ).toBeNull();
    expect(replayForResults(it_, { bestMoments: [], players: [played], names: [null], bibs: null }, options)).toBeNull();
  });

  it("follows the system's wish for less motion by default", () => {
    vi.spyOn(window, "matchMedia").mockReturnValue({ matches: true } as MediaQueryList);
    const replay = replayForResults(
      it_,
      { bestMoments: [moment(0)], players: [played], names: [null], bibs: null },
      { scheduleFrame: options.scheduleFrame, now: options.now },
    );
    expect(replay?.root.classList.contains("still")).toBe(true);
    expect(replay?.animating).toBe(false);
  });
});

describe("hasReplay", () => {
  it("has a replay when a player who danced has a best move", () => {
    expect(hasReplay({ bestMoments: [moment(1)], players: [absent, played] })).toBe(true);
  });

  it("has none when nobody has a best move, or only players who never danced", () => {
    expect(hasReplay({ bestMoments: [], players: [played, played] })).toBe(false);
    expect(hasReplay({ bestMoments: [moment(0)], players: [absent] })).toBe(false);
  });

  it("has none for a best move of a player the round does not have", () => {
    expect(hasReplay({ bestMoments: [moment(3)], players: [played] })).toBe(false);
  });
});
