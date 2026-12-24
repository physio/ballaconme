/**
 * The screens around a round, for the teacher: home (paste a URL), preparation, ready (choose
 * the camera and the dance trim) and results.
 */

import {
  BIB_COLOURS,
  MAX_PLAYERS,
  type BibColour,
  type CameraInfo,
  type Mirroring,
  type PreparedChoreography,
} from "../ipc/contract";
import {
  FUN_TITLE_EMOJI,
  JUDGEMENT_LEVELS,
  LEVEL_EMOJI,
  STREAK_EMOJI,
  WAITING_EMOJI,
  WINNER_EMOJI,
  placeMedal,
} from "../feedback/emoji";
import { formatClock, formatSegments, progressView } from "../i18n/format";
import type { Strings } from "../i18n/strings";
import type { Screen } from "../flow/app-flow";
import type { SnapshotsState } from "../flow/candidate-snapshots";
import {
  PLAYER_COUNTS,
  bibColours,
  playerCount,
  withBib,
  type Identification,
  type RoundChoice,
} from "../flow/round-choice";
import { BIB_COLORS, personColor } from "../overlay/skeleton";
import { funTitle } from "../round/fun-title";
import { clipPlayerName, playerLabel } from "../round/player-name";
import { rankPlayers, winners } from "../round/ranking";
import { CandidatePicker, type Repeat } from "./candidate-picker";
import { button, el, setMessage } from "./dom";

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

  /** Puts the cursor in the URL field. */
  focus(): void {
    this.input.focus();
  }
}

/** The preparation screen: progress and cancel. */
export class PreparingView {
  readonly root = el("section", "screen preparing-screen");
  private readonly label = el("p", "progress-label");
  private readonly detail = el("p", "progress-detail");
  private readonly track = el("div", "progress-track");
  private readonly bar = el("div", "progress-bar");
  private readonly cancel: HTMLButtonElement;

  constructor(strings: Strings, screen: ScreenOf<"preparing">, actions: { cancel(): void }) {
    this.cancel = button("secondary", strings.cancel, () => actions.cancel());
    this.track.append(this.bar);
    this.root.append(
      el("h2", "screen-title", screen.reanalysis ? strings.reanalysingTitle : strings.preparingTitle),
      el("p", "url-echo", screen.title ?? screen.url),
      this.label,
      this.track,
      this.detail,
      this.cancel,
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
  }
}

/**
 * After a re-analysis, which of the teacher's choices were carried over to the fresh
 * choreography: one note when all were, a warning for each kind that was not. None after a
 * plain preparation.
 */
export function carriedOverNotes(strings: Strings, prepared: PreparedChoreography): HTMLLIElement[] {
  const carried = prepared.carriedOver;
  if (carried === null) {
    return [];
  }
  const notes: HTMLLIElement[] = [];
  if (!carried.referenceDancer) {
    notes.push(el("li", "warning carried-over", strings.carriedOverReferenceLost));
  }
  if (carried.joinsDropped > 0) {
    notes.push(el("li", "warning carried-over", strings.carriedOverJoinsDropped(carried.joinsDropped)));
  }
  return notes.length > 0 ? notes : [el("li", "carried-over", strings.carriedOverAll)];
}

/** What the ready screen asks of the flow. */
export interface ReadyActions {
  start(choice: RoundChoice): void;
  selectReferenceDancer(trackId: number): void;
  selectReferenceMirroring(mirroring: Mirroring): void;
  joinCandidates(trackIds: number[]): void;
  separateCandidate(trackId: number): void;
  reloadCameras(): void;
  newVideo(): void;
}

/**
 * The ready screen: what was prepared, whom to follow when the video shows several people,
 * whether to copy them like a mirror, how many players dance and how they are told apart (by
 * column, or by the colour of their bib), each player's name, the camera and the dance trim.
 */
export class ReadyView {
  readonly root = el("section", "screen ready-screen");
  private readonly info = el("ul", "video-info");
  private readonly candidates: CandidatePicker;
  private shownPrepared: PreparedChoreography | undefined;
  private readonly playerInputs: HTMLInputElement[];
  private readonly identificationInputs: Readonly<Record<Identification, HTMLInputElement>>;
  private readonly playerRows: HTMLElement[] = [];
  private readonly nameInputs: HTMLInputElement[] = [];
  private readonly bibRows: HTMLElement[] = [];
  private readonly bibSelects: HTMLSelectElement[] = [];
  private readonly bibsHint = el("p", "hint bibs-hint");
  /** The bib colour of each possible player, all different. */
  private bibs: BibColour[];
  private readonly cameraSelect = el("select", "camera-select");
  private readonly cameraMessage = el("p", "camera-message");
  private readonly trimStart = el("input", "time-input");
  private readonly trimEnd = el("input", "time-input");
  private readonly mirror = el("input", "switch-input");
  private readonly mirrorState = el("span", "switch-state");
  private readonly mirrorHint = el("p", "hint");
  private readonly error = el("p", "error");
  private readonly notice = el("p", "notice");
  private readonly start: HTMLButtonElement;
  private shownCameras: readonly CameraInfo[] | null | undefined;

  constructor(
    strings: Strings,
    screen: ScreenOf<"ready">,
    actions: ReadyActions,
    repeat?: Repeat,
  ) {
    const { choice } = screen.setup;
    this.candidates = new CandidatePicker(
      strings,
      {
        select: (trackId) => actions.selectReferenceDancer(trackId),
        join: (trackIds) => actions.joinCandidates(trackIds),
        separate: (trackId) => actions.separateCandidate(trackId),
      },
      repeat,
    );

    const players = el("fieldset", "players");
    players.append(el("legend", "field-label", strings.playersLegend));
    const options = el("div", "player-counts");
    this.playerInputs = PLAYER_COUNTS.map((count) => {
      const option = el("label", "player-count");
      const input = el("input");
      input.type = "radio";
      input.name = "players";
      input.value = String(count);
      input.checked = count === playerCount(choice.players);
      input.addEventListener("change", () => this.showPlayers());
      option.title = strings.playerCount(count);
      option.append(input, el("span", "", String(count)));
      options.append(option);
      return input;
    });
    players.append(options, el("p", "hint", strings.playersHint));

    const identification = el("fieldset", "identification");
    identification.append(el("legend", "field-label", strings.identificationLegend));
    const modes = el("div", "identification-modes");
    const modeInput = (mode: Identification, text: string): HTMLInputElement => {
      const option = el("label", "identification-mode");
      const input = el("input");
      input.type = "radio";
      input.name = "identification";
      input.value = mode;
      input.checked = choice.identification === mode;
      input.addEventListener("change", () => this.showPlayers());
      option.append(input, el("span", "", text));
      modes.append(option);
      return input;
    };
    this.identificationInputs = {
      zones: modeInput("zones", strings.byZone),
      bibs: modeInput("bibs", strings.byBib),
    };
    this.bibs = bibColours(choice.bibs);
    this.bibsHint.textContent = strings.bibsHint;
    identification.append(modes, this.bibsHint);

    const lineup = el("fieldset", "lineup");
    lineup.append(el("legend", "field-label", strings.playerNamesLegend));
    const playerRows = el("div", "player-rows");
    for (let index = 0; index < MAX_PLAYERS; index += 1) {
      const row = el("div", "player-row");
      const name = el("input", "player-name-input");
      name.type = "text";
      name.name = `name-${index + 1}`;
      name.placeholder = strings.player(index + 1);
      name.value = clipPlayerName(choice.names[index] ?? "");
      name.autocomplete = "off";
      name.spellcheck = false;
      name.setAttribute("aria-label", strings.playerNameLabel(index + 1));
      name.addEventListener("input", () => {
        const clipped = clipPlayerName(name.value);
        if (clipped !== name.value) {
          name.value = clipped;
        }
      });
      const bibChoice = el("label", "bib-choice");
      const select = el("select", "bib-select");
      select.name = `bib-${index + 1}`;
      select.setAttribute("aria-label", strings.bibLabel(index + 1));
      select.append(
        ...BIB_COLOURS.map((colour) => {
          const option = el("option", "", strings.bibColours[colour]);
          option.value = colour;
          return option;
        }),
      );
      select.addEventListener("change", () => {
        const colour = BIB_COLOURS.find((bib) => bib === select.value);
        if (colour !== undefined) {
          this.bibs = withBib(this.bibs, index, colour);
        }
        this.showPlayers();
      });
      bibChoice.append(select);
      row.append(el("span", "player-swatch"), name, bibChoice);
      this.playerRows.push(row);
      this.nameInputs.push(name);
      this.bibRows.push(bibChoice);
      this.bibSelects.push(select);
      playerRows.append(row);
    }
    lineup.append(playerRows, el("p", "hint", strings.playerNamesHint));

    const cameraField = el("div", "field");
    const cameraLabel = el("label", "field-label", strings.cameraLabel);
    this.cameraSelect.id = "camera";
    cameraLabel.htmlFor = this.cameraSelect.id;
    const cameraRow = el("div", "camera-row");
    cameraRow.append(
      this.cameraSelect,
      button("secondary small", strings.reloadCameras, () => actions.reloadCameras()),
    );
    cameraField.append(cameraLabel, cameraRow, this.cameraMessage);

    const trim = el("fieldset", "trim");
    trim.append(el("legend", "field-label", strings.trimLegend));
    for (const [input, text, value, id] of [
      [this.trimStart, strings.trimStart, choice.trimStart, "trim-start"],
      [this.trimEnd, strings.trimEnd, choice.trimEnd, "trim-end"],
    ] as const) {
      const label = el("label", "time-label", text);
      input.id = id;
      input.inputMode = "decimal";
      input.placeholder = strings.trimPlaceholder;
      input.value = value;
      label.htmlFor = id;
      trim.append(label, input);
    }

    const mirror = el("fieldset", "mirror");
    const toggle = el("label", "switch");
    this.mirror.type = "checkbox";
    this.mirror.id = "mirror";
    this.mirror.setAttribute("role", "switch");
    this.mirror.addEventListener("change", () =>
      actions.selectReferenceMirroring(this.mirror.checked ? "mirrored" : "asIs"),
    );
    toggle.append(this.mirror, el("span", "switch-track"), this.mirrorState);
    mirror.append(el("legend", "field-label", strings.mirrorLegend), toggle, this.mirrorHint);

    this.start = button("primary big", strings.start, () => actions.start(this.choice()));
    const buttons = el("div", "button-row");
    buttons.append(this.start, button("secondary", strings.newVideo, () => actions.newVideo()));

    this.root.append(
      el("h2", "screen-title", strings.readyTitle),
      this.info,
      this.candidates.root,
      mirror,
      players,
      identification,
      lineup,
      cameraField,
      trim,
      this.notice,
      this.error,
      buttons,
    );
    this.showPlayers();
    this.update(strings, screen);
  }

  /** The number of players checked. */
  private checkedPlayers(): number {
    return playerCount(Number(this.playerInputs.find((input) => input.checked)?.value ?? "1"));
  }

  /**
   * Shows a row for each player who dances, in their colour, with their name and, when they are
   * told apart by bib, their bib colour.
   */
  private showPlayers(): void {
    const byBib = this.identificationInputs.bibs.checked;
    const players = this.checkedPlayers();
    this.playerRows.forEach((row, index) => {
      row.hidden = index >= players;
      row.style.setProperty("--player-color", personColor(index, byBib ? this.bibs : null));
    });
    this.bibRows.forEach((row, index) => {
      row.hidden = !byBib || index >= players;
    });
    this.bibSelects.forEach((select, index) => {
      const colour = this.bibs[index] as BibColour;
      select.value = colour;
      select.parentElement?.style.setProperty("--bib-color", BIB_COLORS[colour]);
    });
    this.bibsHint.hidden = !byBib;
  }

  /** The choices as they stand in the form. */
  choice(): RoundChoice {
    const index = Number.parseInt(this.cameraSelect.value, 10);
    return {
      cameraIndex: Number.isInteger(index) ? index : null,
      players: this.checkedPlayers(),
      identification: this.identificationInputs.bibs.checked ? "bibs" : "zones",
      bibs: this.bibs,
      names: this.nameInputs.map((input) => input.value),
      trimStart: this.trimStart.value,
      trimEnd: this.trimEnd.value,
    };
  }

  private showInfo(strings: Strings, prepared: PreparedChoreography): void {
    const items = [el("li", "", strings.videoLength(formatClock(prepared.durationSecs)))];
    if (prepared.fromStore) {
      items.push(el("li", "", strings.fromStore));
    }
    items.push(...carriedOverNotes(strings, prepared));
    items.push(
      prepared.danceSegments.length > 0
        ? el("li", "", strings.danceSegments(formatSegments(prepared.danceSegments)))
        : el("li", "warning", strings.noDanceSegments),
    );
    this.info.replaceChildren(...items);
  }

  /** Shows the candidate snapshots loaded so far, instead of the candidates' skeletons. */
  showSnapshots(state: SnapshotsState): void {
    this.candidates.showSnapshots(state.snapshots);
  }

  update(strings: Strings, screen: ScreenOf<"ready">): void {
    const { cameras, choice, prepared } = screen.setup;
    if (prepared !== this.shownPrepared) {
      this.shownPrepared = prepared;
      this.showInfo(strings, prepared);
    }
    this.candidates.update(prepared, screen.selecting, screen.regrouping);
    this.showMirroring(strings, screen.savingMirroring ?? prepared.mirroring);
    this.mirror.disabled =
      screen.savingMirroring !== null || screen.selecting !== null || screen.regrouping;
    if (cameras !== this.shownCameras) {
      this.shownCameras = cameras;
      this.cameraSelect.replaceChildren(
        ...(cameras ?? []).map((camera) => {
          const option = el("option", "", camera.name);
          option.value = String(camera.index);
          return option;
        }),
      );
      if (choice.cameraIndex !== null) {
        this.cameraSelect.value = String(choice.cameraIndex);
      }
    }
    this.cameraSelect.hidden = cameras === null || cameras.length === 0;
    setMessage(
      this.cameraMessage,
      screen.camerasLoading ? strings.camerasLoading : cameras?.length === 0 ? strings.noCamera : "",
    );
    setMessage(this.error, screen.error === null ? "" : strings.errors[screen.error]);
    setMessage(this.notice, screen.stopped ? strings.roundStopped : "");
    this.start.disabled =
      screen.camerasLoading ||
      cameras?.length === 0 ||
      screen.selecting !== null ||
      screen.savingMirroring !== null ||
      screen.regrouping;
  }

  /** Shows the switch on for `mirrored`, with what it means for the players. */
  private showMirroring(strings: Strings, mirroring: Mirroring): void {
    const mirrored = mirroring === "mirrored";
    this.mirror.checked = mirrored;
    this.mirrorState.textContent = mirrored ? strings.mirrorOn : strings.mirrorOff;
    this.mirrorHint.textContent = mirrored ? strings.mirrorOnHint : strings.mirrorOffHint;
  }

  /** Puts the focus on the start button. */
  focus(): void {
    this.start.focus();
  }
}

/**
 * The results screen, made to be read on the projector: with several players the winner (or the
 * players who share the win), then a card for each player, ranked by score, with their name,
 * fun title, score, best streak, moves per level and, when the camera lost them for a while,
 * how many moves it saw them in. A player the camera never saw is not ranked: their card comes
 * last, dimmed, and only says they did not play.
 */
export class ResultsView {
  readonly root = el("section", "screen results-screen");

  constructor(
    strings: Strings,
    screen: ScreenOf<"results">,
    actions: { playAgain(): void; changePlayers(): void; newVideo(): void },
  ) {
    const label = (index: number): string =>
      playerLabel(screen.names[index], strings.player(index + 1));
    const cards = el("div", "result-cards");
    const several = screen.players.length > 1;
    const ranking = rankPlayers(screen.players);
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
    const winning = winners(screen.players).map(label);
    const headline = el("div", "results-headline");
    headline.append(el("h2", "screen-title results-title", strings.resultsTitle));
    if (winning.length > 0) {
      const text = winning.length === 1 ? strings.winner(winning[0] as string) : strings.tie(winning);
      headline.append(el("p", "winner", `${WINNER_EMOJI} ${text}`));
    }
    const buttons = el("div", "button-row");
    buttons.append(
      button("primary big", strings.playAgain, () => actions.playAgain()),
      button("secondary", strings.changePlayers, () => actions.changePlayers()),
      button("secondary", strings.newVideo, () => actions.newVideo()),
    );
    this.root.append(headline, cards, buttons);
  }
}
