/**
 * The results screen, as a game's results sequence on one 16:9 stage that never scrolls
 * (ADR 0023). After "Fine!" (on the round screen), it goes through three steps:
 *
 * 1. **Scores**: "Che ballo!" and one card per player in one row, in zone order from the left;
 *    each card rises and its score counts up from 0, then the best streak and the moves per level.
 * 2. **Places**: the medals land on the cards from the last place to the first, each with the
 *    player's fun title, then the winner (or the players who share the win) is announced with a
 *    burst. A lone player, or a single player who played, gets a fun title and no medal.
 * 3. **End**: the replay of the best moves (ADR 0020) below the cards, and the results menu:
 *    "Balla ancora" (selected), "Cambia giocatori", "Altro ballo". It waits for the teacher.
 *
 * Enter or Space on "Avanti", or a click on the screen, moves on to the next step at any time;
 * "Salta", Escape or Backspace jump to the end. With `prefers-reduced-motion` the results open at
 * the end, nothing counting or moving. A player the camera never saw is not ranked: their card,
 * dimmed, says they did not play. Nor is a resting player, whose dancer did not dance in the
 * round: their card, dimmed, kindly says so. When the players followed different dancers, the
 * results say that they danced different parts, and each card whom the player followed: the
 * ranking stays one.
 */

import {
  FUN_TITLE_EMOJI,
  JUDGEMENT_LEVELS,
  LEVEL_EMOJI,
  STREAK_EMOJI,
  WAITING_EMOJI,
  WINNER_EMOJI,
  placeMedal,
} from "../feedback/emoji";
import type { Strings } from "../i18n/strings";
import type { Screen } from "../flow/app-flow";
import { personColor } from "../overlay/skeleton";
import { funTitle } from "../round/fun-title";
import { playerLabel } from "../round/player-name";
import { rankPlayers, winners } from "../round/ranking";
import { button, el } from "../view/dom";
import { dancerName } from "../view/setup-views";
import {
  CARD_STAGGER_MS,
  countUp,
  nextStep,
  revealGroups,
  stepMs,
  winnerDelayMs,
  type Reveal,
  type ResultsStep,
} from "./results-sequence";

type ResultsScreen = Extract<Screen, { name: "results" }>;

/** What the results menu asks of the flow. */
export interface ResultsActions {
  playAgain(): void;
  changePlayers(): void;
  /** Back to the library, to dance another video. */
  otherDance(): void;
}

/** The replay of the best moves, as the results show it at their end. */
export interface ResultsReplay {
  readonly root: HTMLElement;
  /** Stops it and forgets its poses. */
  dispose(): void;
}

/** What the results sequence runs on. */
export interface ResultsViewOptions {
  /** Asks for `draw` to run before the next repaint, like `requestAnimationFrame`. */
  readonly scheduleFrame: (draw: () => void) => void;
  /** Milliseconds on a monotonic clock, like `performance.now`. */
  readonly now: () => number;
  /** Whether the system asks for less motion: the results open at their end. */
  readonly reducedMotion: boolean;
  /** Whether a replay will show at the end, so that the stage keeps room for it. */
  readonly hasReplay: boolean;
  /**
   * Makes the replay of the best moves when the end shows, or `null` when there is none;
   * `onSkip` is called once the teacher skipped it.
   */
  readonly replay: (onSkip: () => void) => ResultsReplay | null;
}

/** How many confetti pieces burst around the winner: a few, cheap to animate. */
export const CONFETTI_PIECES = 10;

/** A score that counts up on its card. */
interface CountingScore {
  readonly element: HTMLElement;
  readonly final: number;
}

/** The results screen. */
export class ResultsView {
  readonly root = el("section", "screen results-screen");
  /** Where the replay of the players' best moves goes, between the cards and the menu. */
  readonly replaySlot = el("div", "replay-slot");
  private readonly options: ResultsViewOptions;
  private readonly playAgainButton: HTMLButtonElement;
  private readonly nextButton: HTMLButtonElement;
  private readonly sequenceKeys = el("div", "button-row results-sequence-keys");
  private readonly menu = el("div", "button-row results-menu");
  private readonly scores: CountingScore[] = [];
  private readonly reveal: Reveal;
  private current: ResultsStep = "scores";
  private stepStartedAt: number | undefined;
  private replay: ResultsReplay | null = null;
  private disposed = false;

  constructor(
    strings: Strings,
    screen: ResultsScreen,
    actions: ResultsActions,
    options: ResultsViewOptions,
  ) {
    this.options = options;
    const label = (index: number): string =>
      playerLabel(screen.names[index], strings.player(index + 1));
    const several = screen.players.length > 1;
    const { dancers } = screen;
    const differentParts = dancers !== null && dancers.some((dancer) => dancer !== dancers[0]);
    const ranking = rankPlayers(screen.players, screen.resting);
    const placeOf = new Map(ranking.map((ranked) => [ranked.index, ranked.place]));
    // Zone order, from the left, as the players stand: the medals tell the ranking.
    const places = screen.players.map((_, index) => placeOf.get(index) ?? null);
    const groups = revealGroups(places);
    // Places and medals only mean something between two players who played, or more.
    const contest = places.filter((place) => place !== null).length > 1;
    const winning = winners(screen.players, screen.resting).map(label);
    this.reveal = {
      groups: new Set(groups.filter((group) => group !== null)).size,
      winner: winning.length > 0,
    };

    const cards = el("div", "result-cards");
    cards.dataset.players = String(screen.players.length);
    cards.style.setProperty("--cards", String(Math.max(screen.players.length, 1)));
    for (const [index, player] of screen.players.entries()) {
      const place = places[index] ?? null;
      const card = el("article", "result-card");
      card.dataset.player = String(index);
      card.style.setProperty("--player-color", personColor(index, screen.bibs));
      card.style.setProperty("--stagger", `${index * CARD_STAGGER_MS}ms`);
      const group = groups[index];
      if (group !== null && group !== undefined) {
        card.style.setProperty("--reveal", String(group));
      }
      const heading = el("h3", "player-name");
      if (contest && place !== null) {
        card.classList.toggle("first-place", place === 1);
        const medal = placeMedal(place);
        const placeBadge = el("span", "place", medal ?? strings.place(place));
        if (medal !== undefined) {
          placeBadge.setAttribute("role", "img");
          placeBadge.setAttribute("aria-label", strings.place(place));
        }
        heading.append(placeBadge);
      }
      heading.append(el("span", "player-label", label(index)));
      if (several || screen.names[index]) {
        card.append(heading);
      }
      const dancer = differentParts ? dancers[index] : undefined;
      if (dancer !== undefined) {
        const name = dancerName(strings, screen.setup.prepared, dancer);
        if (name !== "") {
          card.append(el("p", "followed-dancer", strings.followedDancer(name)));
        }
      }
      if (place === null && screen.resting.includes(index)) {
        // Their dancer did not dance in the round: nothing to judge, nothing to replay.
        card.classList.add("absent", "rested");
        card.append(el("p", "rested-throughout", strings.restedThroughout));
        cards.append(card);
        continue;
      }
      if (place === null) {
        card.classList.add("absent");
        card.append(el("p", "did-not-play", `${WAITING_EMOJI} ${strings.didNotPlay}`));
        cards.append(card);
        continue;
      }
      const title = funTitle(player);
      const counts = el("ul", "judgement-counts");
      for (const level of JUDGEMENT_LEVELS) {
        const item = el("li", `count count-${level}`);
        item.title = strings.levels[level];
        const emoji = el("span", "count-emoji", LEVEL_EMOJI[level]);
        emoji.setAttribute("role", "img");
        emoji.setAttribute("aria-label", strings.levels[level]);
        item.append(emoji, el("span", "count-number", String(player.counts[level])));
        counts.append(item);
      }
      const final = player.scorecard.score;
      const score = el("div", "final-score", String(final));
      this.scores.push({ element: score, final });
      const scoreLine = el("div", "score-line");
      scoreLine.append(score, el("div", "final-score-label", strings.points));
      const details = el("div", "result-details");
      details.append(
        el("div", "best-streak", `${strings.bestStreak}: ${STREAK_EMOJI} ${player.scorecard.bestStreak}`),
        counts,
      );
      card.append(
        el("p", `fun-title fun-title-${title}`, `${FUN_TITLE_EMOJI[title]} ${strings.funTitles[title]}`),
        scoreLine,
        details,
      );
      const { judgedMoves, unseenMoves } = player.scorecard;
      if (unseenMoves > 0) {
        card.append(el("p", "seen-moves", strings.seenMoves(judgedMoves, judgedMoves + unseenMoves)));
      }
      cards.append(card);
    }

    const headline = el("header", "results-headline");
    headline.append(el("h2", "screen-title results-title", strings.resultsTitle));
    if (winning.length > 0) {
      const text = winning.length === 1 ? strings.winner(winning[0] as string) : strings.tie(winning);
      const winner = el("p", "winner", `${WINNER_EMOJI} ${text}`);
      // A long tie gets smaller type, so that it keeps to one line and leaves room for the replay.
      winner.dataset.length = winnerLength(text);
      winner.append(burst());
      headline.append(winner);
    } else {
      headline.classList.add("no-winner");
    }
    if (differentParts) {
      headline.append(el("p", "different-parts", strings.differentParts));
    }
    this.root.style.setProperty("--winner-delay", `${winnerDelayMs(this.reveal)}ms`);

    this.nextButton = button("secondary results-next", strings.resultsNext, () => this.advance());
    this.nextButton.setAttribute("aria-keyshortcuts", "Enter Space");
    const skip = button("secondary results-skip", strings.resultsSkip, () => this.skip());
    skip.setAttribute("aria-keyshortcuts", "Escape");
    this.sequenceKeys.dataset.navWrap = "";
    this.sequenceKeys.append(this.nextButton, skip);
    this.playAgainButton = button("primary big", strings.playAgain, () => actions.playAgain());
    this.menu.dataset.navWrap = "";
    this.menu.append(
      this.playAgainButton,
      button("secondary", strings.changePlayers, () => actions.changePlayers()),
      button("secondary", strings.otherDance, () => actions.otherDance()),
    );
    const bottom = el("div", "results-bottom");
    bottom.append(this.sequenceKeys, this.menu);

    this.root.classList.toggle("with-replay", options.hasReplay);
    this.root.append(headline, cards, this.replaySlot, bottom);
    // A click on the stage, not on a button, moves on as Enter does.
    this.root.addEventListener("click", (event) => {
      if (this.current !== "end" && !(event.target instanceof Element && event.target.closest("button"))) {
        this.advance();
      }
    });

    if (options.reducedMotion) {
      this.show("end");
    } else {
      this.show("scores");
      options.scheduleFrame(() => this.frame());
    }
  }

  /** The step on show. */
  get step(): ResultsStep {
    return this.current;
  }

  /**
   * Moves on to the next step, the one on show finished at once (its scores counted, its places
   * landed). Returns whether it moved: the end is the last step.
   */
  advance(): boolean {
    if (this.current === "end" || this.disposed) {
      return false;
    }
    this.show(nextStep(this.current));
    return true;
  }

  /** Jumps to the end, the menu. Returns whether it jumped: not when the end is on show. */
  skip(): boolean {
    if (this.current === "end" || this.disposed) {
      return false;
    }
    this.show("end");
    return true;
  }

  /** Selects what Enter should press: "Avanti" during the sequence, "Balla ancora" at its end. */
  focus(): void {
    (this.current === "end" ? this.playAgainButton : this.nextButton).focus();
  }

  /** Stops the sequence and the replay, which forgets its poses: the screen is going away. */
  dispose(): void {
    this.disposed = true;
    this.replay?.dispose();
    this.replay = null;
  }

  private show(step: ResultsStep): void {
    const hadFocus = this.root.contains(document.activeElement);
    this.current = step;
    this.stepStartedAt = undefined;
    this.root.dataset.step = step;
    // Enter moves on and back skips during the sequence; the menu goes back to the library.
    this.root.dataset.prompts = step === "end" ? "resultsMenu" : "resultsSequence";
    if (step !== "scores") {
      for (const { element, final } of this.scores) {
        element.textContent = String(final);
      }
    } else {
      this.showScores(0);
    }
    const end = step === "end";
    this.sequenceKeys.hidden = end;
    this.menu.hidden = !end;
    if (end) {
      delete this.nextButton.dataset.navDefault;
      this.playAgainButton.dataset.navDefault = "";
      this.showReplay();
      if (hadFocus || document.activeElement === null || document.activeElement === document.body) {
        this.focus();
      }
    } else {
      this.nextButton.dataset.navDefault = "";
    }
  }

  private showScores(elapsedMs: number): void {
    for (const { element, final } of this.scores) {
      const shown = String(countUp(final, elapsedMs));
      if (element.textContent !== shown) {
        element.textContent = shown;
      }
    }
  }

  private showReplay(): void {
    if (this.replay !== null || this.disposed) {
      return;
    }
    this.replay = this.options.replay(() => {
      // The replay is gone: "Balla ancora" again, and its poses forgotten.
      this.replay = null;
      this.focus();
    });
    if (this.replay !== null) {
      this.replaySlot.append(this.replay.root);
    }
  }

  /** One animation frame of the sequence: the count-up, and the next step when it is time. */
  private frame(): void {
    if (this.disposed || this.current === "end") {
      return;
    }
    const now = this.options.now();
    this.stepStartedAt ??= now;
    const elapsed = now - this.stepStartedAt;
    if (this.current === "scores") {
      this.showScores(elapsed);
    }
    const step = elapsed >= stepMs(this.current, this.reveal) ? nextStep(this.current) : this.current;
    if (step !== this.current) {
      this.show(step);
    }
    if (step !== "end") {
      this.options.scheduleFrame(() => this.frame());
    }
  }
}

/** How long the winner's announcement `text` is, for its type size. */
export function winnerLength(text: string): "short" | "long" | "veryLong" {
  const characters = [...text].length;
  if (characters > LONG_WINNER * 1.6) {
    return "veryLong";
  }
  return characters > LONG_WINNER ? "long" : "short";
}

/** The characters of a winner's announcement past which it gets smaller type. */
export const LONG_WINNER = 26;

/** The burst around the winner's name: a ring and a few confetti pieces, drawn by the stylesheet. */
function burst(): HTMLElement {
  const root = el("span", "winner-burst");
  root.setAttribute("aria-hidden", "true");
  for (let piece = 0; piece < CONFETTI_PIECES; piece += 1) {
    const confetti = el("span", "confetti");
    confetti.style.setProperty("--piece", String(piece));
    root.append(confetti);
  }
  return root;
}
