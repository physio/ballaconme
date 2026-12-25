/**
 * The screens around a round, for the teacher: home (paste a URL), preparation and results. The
 * ready screen (the lobby and its dance settings) is `ready-view.ts`.
 */

import type { PreparedChoreography } from "../ipc/contract";
import {
  FUN_TITLE_EMOJI,
  JUDGEMENT_LEVELS,
  LEVEL_EMOJI,
  STREAK_EMOJI,
  WAITING_EMOJI,
  WINNER_EMOJI,
  placeMedal,
} from "../feedback/emoji";
import { progressView } from "../i18n/format";
import type { Strings } from "../i18n/strings";
import type { Screen } from "../flow/app-flow";
import { personColor } from "../overlay/skeleton";
import { funTitle } from "../round/fun-title";
import { playerLabel } from "../round/player-name";
import { rankPlayers, winners } from "../round/ranking";
import { pickerOrder } from "./candidate-picker";
import { button, el, setMessage } from "./dom";
import { onBack } from "./navigator";

type ScreenOf<N extends Screen["name"]> = Extract<Screen, { name: N }>;

function title(strings: Strings): HTMLHeadingElement {
  return el("h1", "app-title", strings.appName);
}

/** The home screen: paste a video URL, or pick a video of the library. */
export class HomeView {
  readonly root = el("section", "screen home-screen");
  /** Where the choreography library goes, under the URL field. */
  readonly librarySlot = el("div", "library-slot");
  private readonly input = el("input", "url-input");
  private readonly error = el("p", "error");

  constructor(
    strings: Strings,
    screen: ScreenOf<"home">,
    actions: { prepare(url: string): void; switchLanguage(): void },
  ) {
    const form = el("form", "url-form");
    const label = el("label", "field-label", strings.urlLabel);
    this.input.type = "url";
    this.input.id = "video-url";
    this.input.placeholder = strings.urlPlaceholder;
    this.input.value = screen.url;
    this.input.autocomplete = "off";
    this.input.spellcheck = false;
    this.input.dataset.navDefault = "";
    label.htmlFor = this.input.id;
    const submit = el("button", "primary", strings.prepare);
    submit.type = "submit";
    form.addEventListener("submit", (event) => {
      event.preventDefault();
      actions.prepare(this.input.value);
    });
    const row = el("div", "url-row");
    row.append(this.input, submit);
    form.append(label, row, this.error);
    const footer = el("footer", "screen-footer");
    footer.append(
      el("span", "hint", strings.fullscreenHint),
      button("link-button", strings.otherLanguage, () => actions.switchLanguage()),
    );
    this.root.append(
      title(strings),
      el("p", "tagline", strings.tagline),
      form,
      this.librarySlot,
      footer,
    );
    this.update(strings, screen);
  }

  update(strings: Strings, screen: ScreenOf<"home">): void {
    setMessage(this.error, screen.error === null ? "" : strings.errors[screen.error]);
  }

  /**
   * Selects the URL field, without typing in it yet: the arrow keys move on, Enter or a paste
   * starts typing.
   */
  focus(): void {
    this.input.focus();
  }
}

/**
 * The preparation screen: progress and cancel. Cancelling asks first, in the app (never with a
 * browser dialog), since preparing again takes as long: "No, continua" is selected.
 */
export class PreparingView {
  readonly root = el("section", "screen preparing-screen");
  private readonly label = el("p", "progress-label");
  private readonly detail = el("p", "progress-detail");
  private readonly track = el("div", "progress-track");
  private readonly bar = el("div", "progress-bar");
  private readonly cancel: HTMLButtonElement;
  private readonly confirm = el("div", "cancel-confirm");
  private readonly keepGoing: HTMLButtonElement;
  private readonly stop: HTMLButtonElement;

  constructor(strings: Strings, screen: ScreenOf<"preparing">, actions: { cancel(): void }) {
    this.cancel = button("secondary", strings.cancel, () => this.askToCancel());
    this.cancel.dataset.navDefault = "";
    this.track.append(this.bar);
    const question = el("h3", "cancel-confirm-title", strings.cancelPreparationQuestion);
    question.id = "cancel-preparation-title";
    this.keepGoing = button("secondary", strings.cancelPreparationNo, () => this.closeConfirm());
    this.keepGoing.dataset.navDefault = "";
    this.stop = button("danger", strings.cancelPreparationYes, () => actions.cancel());
    const buttons = el("div", "button-row");
    buttons.dataset.navWrap = "";
    buttons.append(this.keepGoing, this.stop);
    this.confirm.append(question, el("p", "cancel-confirm-warning", strings.cancelPreparationWarning), buttons);
    this.confirm.setAttribute("role", "alertdialog");
    this.confirm.setAttribute("aria-modal", "true");
    this.confirm.setAttribute("aria-labelledby", question.id);
    this.confirm.dataset.navScope = "";
    this.confirm.hidden = true;
    onBack(this.confirm, () => this.closeConfirm());
    this.root.append(
      el("h2", "screen-title", screen.reanalysis ? strings.reanalysingTitle : strings.preparingTitle),
      el("p", "url-echo", screen.title ?? screen.url),
      this.label,
      this.track,
      this.detail,
      this.cancel,
      this.confirm,
    );
    this.update(strings, screen);
  }

  update(strings: Strings, screen: ScreenOf<"preparing">): void {
    const view = progressView(screen.progress, strings);
    this.label.textContent = view.label;
    setMessage(this.detail, view.detail);
    this.track.classList.toggle("indeterminate", view.fraction === null);
    this.bar.style.transform = view.fraction === null ? "" : `scaleX(${view.fraction})`;
    this.track.setAttribute("role", "progressbar");
    if (view.fraction === null) {
      this.track.removeAttribute("aria-valuenow");
    } else {
      this.track.setAttribute("aria-valuenow", String(Math.round(view.fraction * 100)));
    }
    this.cancel.disabled = screen.cancelling;
    this.cancel.textContent = screen.cancelling ? strings.cancelling : strings.cancel;
    if (screen.cancelling) {
      this.confirm.hidden = true;
    }
  }

  /** Selects "Annulla", so that Enter (or Escape) asks to cancel. */
  focus(): void {
    this.cancel.focus();
  }

  /** Asks to confirm cancelling, with "No, continua" selected. Returns whether it asked. */
  askToCancel(): boolean {
    if (this.cancel.disabled || !this.confirm.hidden) {
      return false;
    }
    this.confirm.hidden = false;
    this.keepGoing.focus();
    return true;
  }

  /** Closes the confirmation, back on "Annulla". Returns whether it was open. */
  private closeConfirm(): boolean {
    if (this.confirm.hidden) {
      return false;
    }
    this.confirm.hidden = true;
    if (!this.cancel.disabled) {
      this.cancel.focus();
    }
    return true;
  }
}

/**
 * The name of the candidate `trackId` as the ready screen numbers them (`Person 2`), or `""` when
 * it is no candidate.
 */
export function dancerName(
  strings: Strings,
  prepared: PreparedChoreography,
  trackId: number,
): string {
  const index = pickerOrder(prepared.candidates).findIndex((c) => c.trackId === trackId);
  return index < 0 ? "" : strings.candidate(index + 1);
}

/**
 * The results screen, made to be read on the projector: with several players the winner (or the
 * players who share the win), then a card for each player, ranked by score, with their name,
 * fun title, score, best streak, moves per level and, when the camera lost them for a while,
 * how many moves it saw them in. A player the camera never saw is not ranked: their card comes
 * last, dimmed, and only says they did not play. Nor is a resting player, whose dancer did not
 * dance in the round: their card comes last, dimmed, and kindly says so. When the players
 * followed different dancers, the results say that they danced different parts, and each card
 * whom the player followed: the ranking stays one.
 */
export class ResultsView {
  readonly root = el("section", "screen results-screen");
  /** Where the replay of the players' best moves goes, between the cards and the buttons. */
  readonly replaySlot = el("div", "replay-slot");
  private readonly playAgain: HTMLButtonElement;

  constructor(
    strings: Strings,
    screen: ScreenOf<"results">,
    actions: { playAgain(): void; changePlayers(): void; newVideo(): void },
  ) {
    const label = (index: number): string =>
      playerLabel(screen.names[index], strings.player(index + 1));
    const cards = el("div", "result-cards");
    const several = screen.players.length > 1;
    const { dancers } = screen;
    const differentParts = dancers !== null && dancers.some((dancer) => dancer !== dancers[0]);
    const ranking = rankPlayers(screen.players, screen.resting);
    // Places and medals only mean something between two players who played, or more.
    const contest = ranking.filter((ranked) => ranked.place !== null).length > 1;
    cards.dataset.players = String(screen.players.length);
    for (const [rank, { place, index, player }] of ranking.entries()) {
      const card = el("article", "result-card");
      card.style.setProperty("--player-color", personColor(index, screen.bibs));
      card.style.setProperty("--rank", String(rank));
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
      card.append(
        el("p", `fun-title fun-title-${title}`, `${FUN_TITLE_EMOJI[title]} ${strings.funTitles[title]}`),
        el("div", "final-score", String(player.scorecard.score)),
        el("div", "final-score-label", strings.points),
        el("div", "best-streak", `${strings.bestStreak}: ${STREAK_EMOJI} ${player.scorecard.bestStreak}`),
        counts,
      );
      const { judgedMoves, unseenMoves } = player.scorecard;
      if (unseenMoves > 0) {
        card.append(el("p", "seen-moves", strings.seenMoves(judgedMoves, judgedMoves + unseenMoves)));
      }
      cards.append(card);
    }
    const winning = winners(screen.players, screen.resting).map(label);
    const headline = el("div", "results-headline");
    headline.append(el("h2", "screen-title results-title", strings.resultsTitle));
    if (winning.length > 0) {
      const text = winning.length === 1 ? strings.winner(winning[0] as string) : strings.tie(winning);
      headline.append(el("p", "winner", `${WINNER_EMOJI} ${text}`));
    }
    if (differentParts) {
      headline.append(el("p", "different-parts", strings.differentParts));
    }
    const buttons = el("div", "button-row");
    buttons.dataset.navWrap = "";
    this.playAgain = button("primary big", strings.playAgain, () => actions.playAgain());
    this.playAgain.dataset.navDefault = "";
    buttons.append(
      this.playAgain,
      button("secondary", strings.changePlayers, () => actions.changePlayers()),
      button("secondary", strings.newVideo, () => actions.newVideo()),
    );
    this.root.append(headline, cards, this.replaySlot, buttons);
  }

  /** Puts the focus on "Balla ancora", so that Enter dances again. */
  focus(): void {
    this.playAgain.focus();
  }
}
