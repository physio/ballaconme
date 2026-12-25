// @vitest-environment happy-dom

import { beforeEach, describe, expect, it } from "vitest";

import { samplePreparedChoreography } from "../ipc/fake-engine";
import { stringsFor } from "../i18n/strings";
import type { Screen } from "../flow/app-flow";
import { DEFAULT_ROUND_CHOICE } from "../flow/round-choice";
import { initialRoundState, type PlayerView } from "../round/round-state";
import type { PlayerName } from "../round/player-name";
import { el } from "../view/dom";
import {
  COUNT_UP_DELAY_MS,
  COUNT_UP_MS,
  placesStepMs,
  scoresStepMs,
  winnerDelayMs,
} from "./results-sequence";
import {
  CONFETTI_PIECES,
  LONG_WINNER,
  ResultsView,
  winnerLength,
  type ResultsReplay,
  type ResultsViewOptions,
} from "./results-view";

const it_ = stringsFor("it");

type ResultsScreen = Extract<Screen, { name: "results" }>;

/** A player who scored `score`, or one the camera never saw when `score` is `null`. */
function player(score: number | null): PlayerView {
  const fresh = initialRoundState(1).players[0]!;
  return {
    ...fresh,
    scorecard: {
      player: 0,
      score: score ?? 0,
      streak: 0,
      bestStreak: score === null ? 0 : 3,
      judgedMoves: score === null ? 0 : 4,
      unseenMoves: score === null ? 4 : 0,
    },
    counts: { perfect: score === null ? 0 : 2, good: 1, ok: 1, miss: 0 },
  };
}

function resultsOf(scores: readonly (number | null)[], more: Partial<ResultsScreen> = {}): ResultsScreen {
  return {
    name: "results",
    setup: { prepared: samplePreparedChoreography(), cameras: [], choice: DEFAULT_ROUND_CHOICE },
    players: scores.map(player),
    bibs: null,
    names: scores.map(() => null),
    dancers: null,
    resting: [],
    bestMoments: [],
    ...more,
  };
}

let frames: (() => void)[];
let clock: number;
let replays: { skip: () => void; disposed: boolean }[];
let pressed: string[];

/** Runs the frames scheduled so far, once each, `ms` later on the clock. */
function frameAfter(ms: number): void {
  clock += ms;
  for (const frame of frames.splice(0)) {
    frame();
  }
}

function view(
  screen: ResultsScreen,
  options: Partial<ResultsViewOptions> & { withReplay?: boolean } = {},
): ResultsView {
  const withReplay = options.withReplay ?? true;
  const created = new ResultsView(
    it_,
    screen,
    {
      playAgain: () => pressed.push("playAgain"),
      changePlayers: () => pressed.push("changePlayers"),
      otherDance: () => pressed.push("otherDance"),
    },
    {
      scheduleFrame: (draw) => frames.push(draw),
      now: () => clock,
      reducedMotion: false,
      hasReplay: withReplay,
      replay: (onSkip): ResultsReplay | null => {
        if (!withReplay) {
          return null;
        }
        const replay = { skip: onSkip, disposed: false };
        replays.push(replay);
        return { root: el("section", "replay"), dispose: () => void (replay.disposed = true) };
      },
      ...options,
    },
  );
  document.body.replaceChildren(created.root);
  created.focus();
  return created;
}

function texts(root: HTMLElement, selector: string): string[] {
  return [...root.querySelectorAll<HTMLElement>(selector)].map((element) => element.textContent ?? "");
}

function shown(element: Element | null): boolean {
  return element !== null && element.closest("[hidden]") === null;
}

function focused(): string {
  return document.activeElement?.textContent ?? "";
}

beforeEach(() => {
  frames = [];
  clock = 1000;
  replays = [];
  pressed = [];
});

describe("the results sequence", () => {
  it("opens on the scores, with Avanti selected and the menu not yet shown", () => {
    const results = view(results2());
    expect(results.step).toBe("scores");
    expect(results.root.dataset.step).toBe("scores");
    expect(focused()).toBe(it_.resultsNext);
    expect(shown(results.root.querySelector(".results-next"))).toBe(true);
    expect(shown(results.root.querySelector(".results-menu"))).toBe(false);
    expect(replays).toHaveLength(0);
  });

  it("counts each score up from 0 to its final score", () => {
    const results = view(results2());
    expect(texts(results.root, ".final-score")).toEqual(["0", "0"]);
    frameAfter(0);
    frameAfter(COUNT_UP_DELAY_MS + COUNT_UP_MS / 2);
    const middle = texts(results.root, ".final-score").map(Number);
    expect(middle[0]).toBeGreaterThan(0);
    expect(middle[0]).toBeLessThan(1200);
    expect(middle[1]).toBeLessThan(800);
    frameAfter(COUNT_UP_MS / 2);
    expect(texts(results.root, ".final-score")).toEqual(["1200", "800"]);
    expect(results.step).toBe("scores");
  });

  it("goes on by itself to the places, then to the end, where the menu waits", () => {
    const results = view(results2());
    frameAfter(0);
    frameAfter(scoresStepMs());
    expect(results.step).toBe("places");
    expect(focused()).toBe(it_.resultsNext);
    frameAfter(0);
    frameAfter(placesStepMs({ groups: 2, winner: true }));
    expect(results.step).toBe("end");
    expect(shown(results.root.querySelector(".results-menu"))).toBe(true);
    expect(shown(results.root.querySelector(".results-next"))).toBe(false);
    expect(focused()).toBe(it_.playAgain);
    expect(replays).toHaveLength(1);
    // The end waits: no frame asked for any more.
    expect(frames).toHaveLength(0);
  });

  it("moves on one step with Avanti, the step on show finished at once", () => {
    const results = view(results2());
    (results.root.querySelector(".results-next") as HTMLButtonElement).click();
    expect(results.step).toBe("places");
    expect(texts(results.root, ".final-score")).toEqual(["1200", "800"]);
    expect(focused()).toBe(it_.resultsNext);
    (results.root.querySelector(".results-next") as HTMLButtonElement).click();
    expect(results.step).toBe("end");
    expect(focused()).toBe(it_.playAgain);
    expect(results.advance()).toBe(false);
  });

  it("moves on with a click anywhere on the stage, but not twice for a click on a button", () => {
    const results = view(results2());
    results.root.querySelector<HTMLElement>(".result-card")!.click();
    expect(results.step).toBe("places");
    results.root.querySelector<HTMLButtonElement>(".results-next")!.click();
    expect(results.step).toBe("end");
    results.root.querySelector<HTMLElement>(".result-card")!.click();
    expect(results.step).toBe("end");
    expect(pressed).toEqual([]);
  });

  it("jumps to the end with Salta, and has nothing to skip there", () => {
    const results = view(results2());
    results.root.querySelector<HTMLButtonElement>(".results-skip")!.click();
    expect(results.step).toBe("end");
    expect(texts(results.root, ".final-score")).toEqual(["1200", "800"]);
    expect(focused()).toBe(it_.playAgain);
    expect(results.skip()).toBe(false);
    // A frame asked for before the skip does nothing.
    frameAfter(10_000);
    expect(results.step).toBe("end");
    expect(replays).toHaveLength(1);
  });

  it("opens at the end at once when the system asks for less motion: nothing counts", () => {
    const results = view(results2(), { reducedMotion: true });
    expect(results.step).toBe("end");
    expect(texts(results.root, ".final-score")).toEqual(["1200", "800"]);
    expect(focused()).toBe(it_.playAgain);
    expect(frames).toHaveLength(0);
    expect(replays).toHaveLength(1);
  });

  it("offers the menu's three choices, Balla ancora first", () => {
    const results = view(results2());
    results.skip();
    const menu = [...results.root.querySelectorAll<HTMLButtonElement>(".results-menu button")];
    expect(menu.map((choice) => choice.textContent)).toEqual([it_.playAgain, it_.changePlayers, it_.otherDance]);
    expect(menu[0]!.dataset.navDefault).toBe("");
    expect(results.root.querySelector<HTMLElement>(".results-next")!.dataset.navDefault).toBeUndefined();
    for (const choice of menu) {
      choice.click();
    }
    expect(pressed).toEqual(["playAgain", "changePlayers", "otherDance"]);
  });

  it("selects Balla ancora again once the teacher skips the replay", () => {
    const results = view(results2());
    results.skip();
    (document.activeElement as HTMLElement).blur();
    replays[0]!.skip();
    expect(focused()).toBe(it_.playAgain);
  });

  it("stops the sequence and forgets the replay when the screen goes away", () => {
    const results = view(results2());
    results.skip();
    results.dispose();
    expect(replays[0]!.disposed).toBe(true);
    expect(results.advance()).toBe(false);
    const running = view(results2());
    running.dispose();
    frameAfter(scoresStepMs() + 1);
    expect(running.step).toBe("scores");
    expect(frames).toHaveLength(0);
  });

  it("keeps room for the replay only when there is one, and makes none without it", () => {
    const withReplay = view(results2());
    expect(withReplay.root.classList.contains("with-replay")).toBe(true);
    const without = view(results2(), { withReplay: false });
    expect(without.root.classList.contains("with-replay")).toBe(false);
    without.skip();
    expect(without.replaySlot.children).toHaveLength(0);
    expect(focused()).toBe(it_.playAgain);
  });
});

describe("the places", () => {
  it("land from the last place to the first, players who share one together", () => {
    const results = view(resultsOf([300, 100, 300, 50]));
    const reveal = [...results.root.querySelectorAll<HTMLElement>(".result-card")].map((card) =>
      card.style.getPropertyValue("--reveal"),
    );
    // Places 1, 3, 1, 4: the fourth lands first, then the third, then both firsts.
    expect(reveal).toEqual(["2", "1", "2", "0"]);
    expect(results.root.style.getPropertyValue("--winner-delay")).toBe(`${winnerDelayMs({ groups: 3 })}ms`);
  });

  it("give a player who did not play no place to land", () => {
    const results = view(resultsOf([null, 200, 100]));
    const cards = [...results.root.querySelectorAll<HTMLElement>(".result-card")];
    expect(cards[0]!.style.getPropertyValue("--reveal")).toBe("");
    expect(cards[0]!.classList.contains("absent")).toBe(true);
    expect(cards.map((card) => card.style.getPropertyValue("--player-color") !== "")).toEqual([true, true, true]);
  });

  it("announce the winner with a burst of a few confetti, the text unchanged", () => {
    const results = view(resultsOf([100, 500], { names: [null, "Luca" as PlayerName] }));
    const winner = results.root.querySelector<HTMLElement>(".winner")!;
    expect(winner.textContent).toBe(`🏆 ${it_.winner("Luca")}`);
    expect(winner.querySelectorAll(".confetti")).toHaveLength(CONFETTI_PIECES);
    expect(winner.querySelector(".winner-burst")!.getAttribute("aria-hidden")).toBe("true");
    expect(winner.dataset.length).toBe("short");
  });

  it("set a long tie in smaller type, so that it keeps to one line", () => {
    const names = ["Mariaelisabetta", "Giovannibattista", "Anna"].map((name) => name as PlayerName);
    const results = view(resultsOf([300, 300, 300], { names }));
    const winner = results.root.querySelector<HTMLElement>(".winner")!;
    expect(winner.textContent).toBe(`🏆 ${it_.tie(names)}`);
    expect(winner.dataset.length).toBe("veryLong");
  });


  it("give a lone player a fun title, no medal and no winner, under a bigger title", () => {
    const results = view(resultsOf([900]));
    expect(results.root.querySelector(".place")).toBeNull();
    expect(results.root.querySelector(".winner")).toBeNull();
    expect(results.root.querySelector(".results-headline")!.classList.contains("no-winner")).toBe(true);
    expect(results.root.querySelector(".fun-title")).not.toBeNull();
    expect(results.root.querySelector<HTMLElement>(".result-card")!.style.getPropertyValue("--reveal")).toBe("0");
    frameAfter(0);
    frameAfter(scoresStepMs());
    frameAfter(0);
    frameAfter(placesStepMs({ groups: 1, winner: false }));
    expect(results.step).toBe("end");
  });

  it("go by quickly when nobody played: nothing to reveal", () => {
    const results = view(resultsOf([null, null]));
    expect(results.root.querySelector(".final-score")).toBeNull();
    frameAfter(0);
    frameAfter(scoresStepMs());
    frameAfter(0);
    frameAfter(placesStepMs({ groups: 0, winner: false }));
    expect(results.step).toBe("end");
  });

  it("lay four players out in one row, in zone order, rising one after the other", () => {
    const results = view(resultsOf([400, 300, 200, 100]));
    const cards = results.root.querySelector<HTMLElement>(".result-cards")!;
    expect(cards.dataset.players).toBe("4");
    expect(cards.style.getPropertyValue("--cards")).toBe("4");
    const stagger = [...cards.querySelectorAll<HTMLElement>(".result-card")].map((card) =>
      card.style.getPropertyValue("--stagger"),
    );
    expect(stagger).toEqual(["0ms", "120ms", "240ms", "360ms"]);
    expect(texts(results.root, ".place")).toEqual(["🥇", "🥈", "🥉", it_.place(4)]);
  });
});

function results2(): ResultsScreen {
  return resultsOf([1200, 800]);
}

describe("winnerLength", () => {
  it("keeps a short announcement short", () => {
    expect(winnerLength(it_.winner("Anna"))).toBe("short");
    expect(winnerLength("x".repeat(LONG_WINNER))).toBe("short");
  });

  it("makes longer ones long, then very long", () => {
    expect(winnerLength("x".repeat(LONG_WINNER + 1))).toBe("long");
    expect(winnerLength("x".repeat(Math.ceil(LONG_WINNER * 1.6) + 1))).toBe("veryLong");
  });

  it("counts an emoji as one character, and nothing as short", () => {
    expect(winnerLength("🦁".repeat(LONG_WINNER))).toBe("short");
    expect(winnerLength("")).toBe("short");
  });
});
