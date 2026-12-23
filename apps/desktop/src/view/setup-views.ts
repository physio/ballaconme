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
import { JUDGEMENT_LEVELS, LEVEL_EMOJI, STREAK_EMOJI } from "../feedback/emoji";
import { formatClock, formatSegments, progressView } from "../i18n/format";
import type { Strings } from "../i18n/strings";
import type { Screen } from "../flow/app-flow";
import {
  PLAYER_COUNTS,
  bibColours,
  playerCount,
  withBib,
  type Identification,
  type RoundChoice,
} from "../flow/round-choice";
import { BIB_COLORS, personColor } from "../overlay/skeleton";
import { rankPlayers } from "../round/ranking";
import { CandidatePicker, type Repeat } from "./candidate-picker";
import { button, el, setMessage } from "./dom";

type ScreenOf<N extends Screen["name"]> = Extract<Screen, { name: N }>;

function title(strings: Strings): HTMLHeadingElement {
  return el("h1", "app-title", strings.appName);
}

/** The home screen: paste a video URL. */
export class HomeView {
  readonly root = el("section", "screen home-screen");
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
    this.root.append(title(strings), el("p", "tagline", strings.tagline), form, footer);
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
      el("h2", "screen-title", strings.preparingTitle),
      el("p", "url-echo", screen.url),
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

/** What the ready screen asks of the flow. */
export interface ReadyActions {
  start(choice: RoundChoice): void;
  selectReferenceDancer(trackId: number): void;
  selectReferenceMirroring(mirroring: Mirroring): void;
  reloadCameras(): void;
  newVideo(): void;
}

/**
 * The ready screen: what was prepared, whom to follow when the video shows several people,
 * whether to copy them like a mirror, how many players dance and how they are told apart (by
 * column, or by the colour of their bib), the camera and the dance trim.
 */
export class ReadyView {
  readonly root = el("section", "screen ready-screen");
  private readonly info = el("ul", "video-info");
  private readonly candidates: CandidatePicker;
  private shownPrepared: PreparedChoreography | undefined;
  private readonly playerInputs: HTMLInputElement[];
  private readonly identificationInputs: Readonly<Record<Identification, HTMLInputElement>>;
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
      (trackId) => actions.selectReferenceDancer(trackId),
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
      input.addEventListener("change", () => this.showIdentification());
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
      input.addEventListener("change", () => this.showIdentification());
      option.append(input, el("span", "", text));
      modes.append(option);
      return input;
    };
    this.identificationInputs = {
      zones: modeInput("zones", strings.byZone),
      bibs: modeInput("bibs", strings.byBib),
    };
    this.bibs = bibColours(choice.bibs);
    const bibChoices = el("div", "bib-choices");
    for (let index = 0; index < MAX_PLAYERS; index += 1) {
      const row = el("label", "bib-choice");
      const select = el("select", "bib-select");
      select.name = `bib-${index + 1}`;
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
        this.showBibs();
      });
      row.append(el("span", "bib-swatch"), el("span", "bib-player", strings.player(index + 1)), select);
      this.bibRows.push(row);
      this.bibSelects.push(select);
      bibChoices.append(row);
    }
    this.bibsHint.textContent = strings.bibsHint;
    identification.append(modes, bibChoices, this.bibsHint);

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
      cameraField,
      trim,
      this.notice,
      this.error,
      buttons,
    );
    this.showBibs();
    this.showIdentification();
    this.update(strings, screen);
  }

  /** The number of players checked. */
  private checkedPlayers(): number {
    return playerCount(Number(this.playerInputs.find((input) => input.checked)?.value ?? "1"));
  }

  /** Shows a bib colour for each player when they are told apart by bib. */
  private showIdentification(): void {
    const byBib = this.identificationInputs.bibs.checked;
    const players = this.checkedPlayers();
    this.bibRows.forEach((row, index) => {
      row.hidden = !byBib || index >= players;
    });
    this.bibsHint.hidden = !byBib;
  }

  /** Shows the bib colour chosen for each player, with a swatch of it. */
  private showBibs(): void {
    this.bibSelects.forEach((select, index) => {
      const colour = this.bibs[index] as BibColour;
      select.value = colour;
      select.parentElement?.style.setProperty("--bib-color", BIB_COLORS[colour]);
    });
  }

  /** The choices as they stand in the form. */
  choice(): RoundChoice {
    const index = Number.parseInt(this.cameraSelect.value, 10);
    return {
      cameraIndex: Number.isInteger(index) ? index : null,
      players: this.checkedPlayers(),
      identification: this.identificationInputs.bibs.checked ? "bibs" : "zones",
      bibs: this.bibs,
      trimStart: this.trimStart.value,
      trimEnd: this.trimEnd.value,
    };
  }

  private showInfo(strings: Strings, prepared: PreparedChoreography): void {
    const items = [el("li", "", strings.videoLength(formatClock(prepared.durationSecs)))];
    if (prepared.fromStore) {
      items.push(el("li", "", strings.fromStore));
    }
    items.push(
      prepared.danceSegments.length > 0
        ? el("li", "", strings.danceSegments(formatSegments(prepared.danceSegments)))
        : el("li", "warning", strings.noDanceSegments),
    );
    this.info.replaceChildren(...items);
  }

  update(strings: Strings, screen: ScreenOf<"ready">): void {
    const { cameras, choice, prepared } = screen.setup;
    if (prepared !== this.shownPrepared) {
      this.shownPrepared = prepared;
      this.showInfo(strings, prepared);
    }
    this.candidates.update(prepared, screen.selecting);
    this.showMirroring(strings, screen.savingMirroring ?? prepared.mirroring);
    this.mirror.disabled = screen.savingMirroring !== null || screen.selecting !== null;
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
      screen.savingMirroring !== null;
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
 * The results screen: score, best streak and moves per level for each player, ranked by score
 * when several players danced.
 */
export class ResultsView {
  readonly root = el("section", "screen results-screen");

  constructor(
    strings: Strings,
    screen: ScreenOf<"results">,
    actions: { playAgain(): void; settings(): void; newVideo(): void },
  ) {
    const cards = el("div", "result-cards");
    const several = screen.players.length > 1;
    for (const { place, index, player } of rankPlayers(screen.players)) {
      const card = el("article", "result-card");
      card.style.setProperty("--player-color", personColor(index, screen.bibs));
      if (several) {
        card.classList.toggle("first-place", place === 1);
        const heading = el("h3", "player-name");
        heading.append(
          el("span", "place", strings.place(place)),
          el("span", "", strings.player(index + 1)),
        );
        card.append(heading);
      }
      const counts = el("ul", "judgement-counts");
      for (const level of JUDGEMENT_LEVELS) {
        const item = el("li", `count count-${level}`);
        const emoji = el("span", "count-emoji", LEVEL_EMOJI[level]);
        emoji.setAttribute("role", "img");
        emoji.setAttribute("aria-label", level);
        item.append(emoji, el("span", "count-number", String(player.counts[level])));
        counts.append(item);
      }
      card.append(
        el("div", "final-score", String(player.scorecard.score)),
        el("div", "final-score-label", strings.points),
        el("div", "best-streak", `${strings.bestStreak}: ${STREAK_EMOJI} ${player.scorecard.bestStreak}`),
        counts,
      );
      cards.append(card);
    }
    const buttons = el("div", "button-row");
    buttons.append(
      button("primary big", strings.playAgain, () => actions.playAgain()),
      button("secondary", strings.settings, () => actions.settings()),
      button("secondary", strings.newVideo, () => actions.newVideo()),
    );
    this.root.append(el("h2", "screen-title results-title", strings.resultsTitle), cards, buttons);
  }
}
