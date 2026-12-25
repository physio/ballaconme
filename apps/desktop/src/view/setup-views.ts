/**
 * The screens around a round, for the teacher: home (paste a URL), preparation, ready (choose
 * the camera and the dance trim) and results.
 */

import {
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
import type { ShownSnapshot, SnapshotsState } from "../flow/candidate-snapshots";
import {
  fitLineup,
  followCandidates,
  offersSeveralDancers,
  proposeLineup,
  sameLineup,
} from "../flow/dancer-lineup";
import {
  PLAYER_COUNTS,
  bibColours,
  playerCount,
  startRoundRequest,
  withBib,
  type Identification,
  type RoundChoice,
} from "../flow/round-choice";
import { restingPlayers } from "../flow/resting-players";
import { personColor } from "../overlay/skeleton";
import { funTitle } from "../round/fun-title";
import { clipPlayerName, playerLabel } from "../round/player-name";
import { rankPlayers, winners } from "../round/ranking";
import { CandidatePicker, pickerOrder, snapshotPicture, type Repeat } from "./candidate-picker";
import { BibPicker } from "./bib-picker";
import { button, el, setMessage } from "./dom";
import { onBack } from "./navigator";
import { foldedNeedAttention, foldedSummary, restingWarning } from "./ready-summary";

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
  if (carried.playerDancersDropped > 0) {
    notes.push(
      el(
        "li",
        "warning carried-over",
        strings.carriedOverPlayerDancersDropped(carried.playerDancersDropped),
      ),
    );
  }
  return notes.length > 0 ? notes : [el("li", "carried-over", strings.carriedOverAll)];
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
 * The ready screen: a round starts with one click. On top what was prepared; then how many
 * players dance, with a card each for their name and, when they are told apart by bib, their bib
 * colour (and whom they follow, when each follows their own dancer); the start button stays in
 * view at the bottom.
 *
 * Settings changed rarely are folded under "Altre impostazioni", with a line that sums them up:
 * whom to follow when the video shows several people (and whether each player follows their own
 * dancer), the mirror, how the players are told apart, the webcam and the dance trim. They unfold
 * by themselves when they need the teacher's eye (see `foldedNeedAttention`).
 *
 * The dancer line-up starts as the line-up proposal and follows it, as the number of players,
 * the reference dancer or the mirroring change, until the teacher changes a player's dancer.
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
  private readonly bibPickers: BibPicker[] = [];
  private readonly zonesHint = el("p", "hint zones-hint");
  private readonly bibsHint = el("p", "hint bibs-hint");
  private readonly ownDancersField = el("div", "own-dancers");
  private readonly ownDancers = el("input", "switch-input");
  private readonly ownDancersHint = el("p", "hint own-dancers-hint");
  private readonly dancerRows: HTMLElement[] = [];
  private readonly dancerSelects: HTMLSelectElement[] = [];
  private readonly dancerThumbs: HTMLElement[] = [];
  /** The folded settings, and the line that sums them up. */
  private readonly folded = el("details", "more-settings");
  private readonly foldedOverview = el("span", "more-settings-overview");
  /**
   * The dancer line-up, at least one per player who dances (those of players who no longer dance
   * kept for when they dance again), or `null` when all follow the reference dancer.
   */
  private dancers: number[] | null;
  /** Whether the teacher changed a player's dancer, so that the line-up proposal no longer applies. */
  private dancersEdited: boolean;
  /** The prepared choreography the dancer line-up was made for. */
  private lineupPrepared: PreparedChoreography;
  /** The candidates the dancer choices list. */
  private listedCandidates: PreparedChoreography["candidates"] | undefined;
  private shownSnapshots: ReadonlyMap<number, ShownSnapshot | null> = new Map();
  private readonly strings: Strings;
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
  /** Warns when the dance trim and the dancers chosen would leave players resting all round. */
  private readonly restingNote = el("p", "warning resting-warning");
  private readonly start: HTMLButtonElement;
  private shownCameras: readonly CameraInfo[] | null | undefined;
  /** Whether the start button should take the focus as soon as it can be pressed. */
  private focusWanted = false;

  constructor(
    strings: Strings,
    screen: ScreenOf<"ready">,
    actions: ReadyActions,
    repeat?: Repeat,
  ) {
    const { choice } = screen.setup;
    this.strings = strings;
    this.lineupPrepared = screen.setup.prepared;
    this.dancers = choice.dancers === null ? null : [...choice.dancers];
    this.dancersEdited = false;
    this.candidates = new CandidatePicker(
      strings,
      {
        select: (trackId) => actions.selectReferenceDancer(trackId),
        join: (trackIds) => actions.joinCandidates(trackIds),
        separate: (trackId) => actions.separateCandidate(trackId),
      },
      repeat,
    );

    const players = el("fieldset", "players setting");
    players.append(el("legend", "field-label", strings.playersLegend));
    const options = el("div", "player-counts");
    options.dataset.navWrap = "";
    this.playerInputs = PLAYER_COUNTS.map((count) => {
      const option = el("label", "player-count");
      const input = el("input");
      input.type = "radio";
      input.name = "players";
      input.value = String(count);
      input.checked = count === playerCount(choice.players);
      input.setAttribute("aria-label", strings.playerCount(count));
      input.addEventListener("change", () => this.showPlayers());
      option.title = strings.playerCount(count);
      const number = el("span", "", String(count));
      number.setAttribute("aria-hidden", "true");
      option.append(input, number);
      options.append(option);
      return input;
    });
    players.append(options);

    this.bibs = bibColours(choice.bibs);
    const lineup = el("fieldset", "lineup setting");
    lineup.append(el("legend", "field-label", strings.playerNamesLegend));
    const playerRows = el("div", "player-rows");
    for (let index = 0; index < MAX_PLAYERS; index += 1) {
      const row = el("div", "player-row");
      const head = el("div", "player-row-head");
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
        this.showRestingWarning();
      });
      head.append(el("span", "player-swatch"), name);
      const bibs = new BibPicker(strings, index, (colour) => {
        this.bibs = withBib(this.bibs, index, colour);
        this.showPlayers();
      });
      const dancerChoice = el("label", "dancer-choice");
      const thumb = el("span", "dancer-thumb");
      const dancer = el("select", "dancer-select");
      dancer.name = `dancer-${index + 1}`;
      dancer.setAttribute("aria-label", strings.dancerLabel(index + 1));
      dancer.addEventListener("change", () => this.chooseDancer(index, Number(dancer.value)));
      dancerChoice.append(thumb, dancer);
      row.append(head, bibs.root, dancerChoice);
      this.dancerRows.push(dancerChoice);
      this.dancerSelects.push(dancer);
      this.dancerThumbs.push(thumb);
      this.playerRows.push(row);
      this.nameInputs.push(name);
      this.bibPickers.push(bibs);
      playerRows.append(row);
    }
    this.zonesHint.textContent = strings.playersHint;
    this.bibsHint.textContent = strings.bibsHint;
    lineup.append(
      playerRows,
      this.zonesHint,
      this.bibsHint,
      el("p", "hint names-hint", strings.playerNamesHint),
    );

    // The folded settings.
    const ownDancersToggle = el("label", "switch");
    this.ownDancers.type = "checkbox";
    this.ownDancers.id = "own-dancers";
    this.ownDancers.setAttribute("role", "switch");
    this.ownDancers.addEventListener("change", () => this.switchOwnDancers(this.ownDancers.checked));
    ownDancersToggle.append(
      this.ownDancers,
      el("span", "switch-track"),
      el("span", "switch-state", strings.ownDancers),
    );
    this.ownDancersHint.textContent = strings.ownDancersHint;
    this.ownDancersField.append(ownDancersToggle, this.ownDancersHint);
    this.candidates.root.classList.add("setting");
    this.candidates.root.append(this.ownDancersField);

    const mirror = el("fieldset", "mirror setting");
    const toggle = el("label", "switch");
    this.mirror.type = "checkbox";
    this.mirror.id = "mirror";
    this.mirror.setAttribute("role", "switch");
    this.mirror.addEventListener("change", () =>
      actions.selectReferenceMirroring(this.mirror.checked ? "mirrored" : "asIs"),
    );
    toggle.append(this.mirror, el("span", "switch-track"), this.mirrorState);
    mirror.append(el("legend", "field-label", strings.mirrorLegend), toggle, this.mirrorHint);

    const identification = el("fieldset", "identification setting");
    identification.append(el("legend", "field-label", strings.identificationLegend));
    const modes = el("div", "identification-modes");
    modes.dataset.navWrap = "";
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
    identification.append(modes);

    const cameraField = el("div", "field setting");
    const cameraLabel = el("label", "field-label", strings.cameraLabel);
    this.cameraSelect.id = "camera";
    cameraLabel.htmlFor = this.cameraSelect.id;
    this.cameraSelect.addEventListener("change", () => this.showFoldedOverview());
    const cameraRow = el("div", "camera-row");
    cameraRow.append(
      this.cameraSelect,
      button("secondary small", strings.reloadCameras, () => actions.reloadCameras()),
    );
    cameraField.append(cameraLabel, cameraRow);

    const trim = el("fieldset", "trim setting");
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
      input.addEventListener("input", () => this.showFoldedOverview());
      label.htmlFor = id;
      trim.append(label, input);
    }

    const summary = el("summary", "more-settings-summary");
    summary.append(el("span", "more-settings-title", strings.moreSettings), this.foldedOverview);
    const settings = el("div", "more-settings-body");
    settings.append(this.candidates.root, mirror, identification, cameraField, trim);
    this.folded.append(summary, settings);
    // Back from inside the folded settings folds them, on their line.
    onBack(settings, () => {
      if (!this.folded.open) {
        return false;
      }
      this.folded.open = false;
      summary.focus();
      return true;
    });

    this.start = button("primary big", strings.start, () => actions.start(this.choice()));
    this.start.dataset.navDefault = "";
    const buttons = el("div", "button-row");
    buttons.dataset.navWrap = "";
    buttons.append(this.start, button("secondary", strings.newVideo, () => actions.newVideo()));
    const actionBar = el("div", "action-bar");
    actionBar.dataset.navSticky = "";
    actionBar.append(this.cameraMessage, this.notice, this.restingNote, this.error, buttons);

    const header = el("header", "ready-header");
    header.append(el("h2", "screen-title", strings.readyTitle), this.info);
    this.root.append(header, players, lineup, this.folded, actionBar);
    if (this.dancers !== null) {
      // A line-up other than the proposal for as many players is the teacher's.
      const { prepared } = screen.setup;
      const dancers = followCandidates(this.dancers, prepared.candidates, prepared.referenceDancer);
      this.dancers = fitLineup(dancers, this.proposal(prepared));
      this.dancersEdited = !sameLineup(
        dancers,
        proposeLineup(prepared.candidates, prepared.referenceDancer, dancers.length, prepared.mirroring),
      );
    }
    this.showPlayers();
    this.update(strings, screen);
  }

  /** The line-up proposal for `prepared` and the players checked. */
  private proposal(prepared: PreparedChoreography): number[] {
    return proposeLineup(
      prepared.candidates,
      prepared.referenceDancer,
      this.checkedPlayers(),
      prepared.mirroring,
    );
  }

  /** Gives each player their own dancer, as proposed, or lets them all follow the reference dancer. */
  private switchOwnDancers(on: boolean): void {
    this.dancers = on ? this.proposal(this.lineupPrepared) : null;
    this.dancersEdited = false;
    this.showDancers();
  }

  /** The teacher chose `trackId` for the player at `index`. */
  private chooseDancer(index: number, trackId: number): void {
    if (this.dancers === null || !Number.isInteger(trackId)) {
      return;
    }
    this.dancers = this.dancers.map((dancer, at) => (at === index ? trackId : dancer));
    this.dancersEdited = true;
    this.showDancers();
  }

  /**
   * Makes the dancer line-up fit `prepared` and the players checked: the line-up proposal until
   * the teacher changed a dancer, else the teacher's dancers, following the candidates.
   */
  private fitDancers(prepared: PreparedChoreography): void {
    this.lineupPrepared = prepared;
    if (this.dancers === null) {
      return;
    }
    const proposal = this.proposal(prepared);
    this.dancers = this.dancersEdited
      ? fitLineup(followCandidates(this.dancers, prepared.candidates, prepared.referenceDancer), proposal)
      : proposal;
  }

  /** Whether the players may each follow their own dancer: two of them or more, and several people. */
  private offersOwnDancers(): boolean {
    return this.checkedPlayers() >= 2 && offersSeveralDancers(this.lineupPrepared.candidates);
  }

  /** Shows the switch of the dancer line-up and, when on, whom each player follows. */
  private showDancers(): void {
    const prepared = this.lineupPrepared;
    const offered = this.offersOwnDancers();
    const dancers = offered ? this.dancers : null;
    this.ownDancersField.hidden = !offered;
    this.ownDancers.checked = dancers !== null;
    this.ownDancersHint.hidden = dancers === null;
    if (this.listedCandidates !== prepared.candidates) {
      this.listedCandidates = prepared.candidates;
      const listed = pickerOrder(prepared.candidates);
      for (const select of this.dancerSelects) {
        select.replaceChildren(
          ...listed.map((candidate, at) => {
            const option = el("option", "", this.strings.candidate(at + 1));
            option.value = String(candidate.trackId);
            return option;
          }),
        );
      }
    }
    const players = this.checkedPlayers();
    this.dancerRows.forEach((row, index) => {
      const dancer = dancers?.[index];
      row.hidden = dancer === undefined || index >= players;
      const thumb = this.dancerThumbs[index] as HTMLElement;
      if (dancer === undefined) {
        thumb.replaceChildren();
        return;
      }
      (this.dancerSelects[index] as HTMLSelectElement).value = String(dancer);
      const snapshot = this.shownSnapshots.get(dancer);
      thumb.replaceChildren(
        ...(snapshot ? [snapshotPicture(snapshot, () => thumb.replaceChildren())] : []),
      );
    });
    this.showFoldedOverview();
  }

  /** The number of players checked. */
  private checkedPlayers(): number {
    return playerCount(Number(this.playerInputs.find((input) => input.checked)?.value ?? "1"));
  }

  /**
   * Shows a card for each player who dances, in their colour, with their name and, when they are
   * told apart by bib, their bib colour.
   */
  private showPlayers(): void {
    const byBib = this.identificationInputs.bibs.checked;
    const players = this.checkedPlayers();
    this.playerRows.forEach((row, index) => {
      row.hidden = index >= players;
      row.style.setProperty("--player-color", personColor(index, byBib ? this.bibs : null));
    });
    this.bibPickers.forEach((picker, index) => {
      picker.root.hidden = !byBib || index >= players;
      picker.show(this.bibs, players);
    });
    this.bibsHint.hidden = !byBib;
    this.zonesHint.hidden = byBib || players < 2;
    this.fitDancers(this.lineupPrepared);
    this.showDancers();
  }

  /** Sums the folded settings up on their folded line. */
  private showFoldedOverview(): void {
    const prepared = this.lineupPrepared;
    const cameras = this.shownCameras ?? null;
    const camera = cameras?.find((info) => String(info.index) === this.cameraSelect.value);
    const several = prepared.candidates.length >= 2;
    const parts = foldedSummary(this.strings, {
      referenceName: several ? dancerName(this.strings, prepared, prepared.referenceDancer) : null,
      ownDancers: this.offersOwnDancers() && this.dancers !== null,
      mirroring: this.mirror.checked ? "mirrored" : "asIs",
      identification: this.identificationInputs.bibs.checked ? "bibs" : "zones",
      trimStart: this.trimStart.value,
      trimEnd: this.trimEnd.value,
      cameraName: cameras !== null && cameras.length > 1 ? (camera?.name ?? null) : null,
    });
    this.foldedOverview.textContent = parts.join(" · ");
    this.showRestingWarning();
  }

  /** The players who would rest for the whole round with the choices as they stand. */
  private foreseenResting(): number[] {
    const request = startRoundRequest(this.choice(), this.lineupPrepared.referenceDancer);
    return request === undefined ? [] : restingPlayers(this.lineupPrepared, request);
  }

  /** Warns the teacher, by the start button, about the players who would rest all round. */
  private showRestingWarning(): void {
    const names = this.nameInputs.map((input) => input.value);
    setMessage(this.restingNote, restingWarning(this.strings, this.foreseenResting(), names));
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
      dancers:
        this.offersOwnDancers() && this.dancers !== null
          ? this.dancers.slice(0, this.checkedPlayers())
          : null,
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
    this.shownSnapshots = state.snapshots;
    this.showDancers();
  }

  update(strings: Strings, screen: ScreenOf<"ready">): void {
    const { cameras, choice, prepared } = screen.setup;
    if (prepared !== this.shownPrepared) {
      this.shownPrepared = prepared;
      this.showInfo(strings, prepared);
      this.fitDancers(prepared);
      this.showDancers();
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
    // Unfolded by itself when it needs the teacher's eye; never folded again by itself.
    if (foldedNeedAttention(prepared, cameras, screen.error, this.foreseenResting())) {
      this.folded.open = true;
    }
    this.showFoldedOverview();
    this.takeWantedFocus();
  }

  /** Focuses the start button once it can be pressed, unless the teacher went elsewhere. */
  private takeWantedFocus(): void {
    if (!this.focusWanted || this.start.disabled) {
      return;
    }
    this.focusWanted = false;
    const active = document.activeElement;
    if (active === null || active === document.body || !this.root.contains(active)) {
      this.start.focus();
    }
  }

  /** Shows the switch on for `mirrored`, with what it means for the players. */
  private showMirroring(strings: Strings, mirroring: Mirroring): void {
    const mirrored = mirroring === "mirrored";
    this.mirror.checked = mirrored;
    this.mirrorState.textContent = mirrored ? strings.mirrorOn : strings.mirrorOff;
    this.mirrorHint.textContent = mirrored ? strings.mirrorOnHint : strings.mirrorOffHint;
  }

  /**
   * Puts the focus on the start button, so that Enter starts the round; when it cannot be pressed
   * yet (the webcams are being listed), as soon as it can.
   */
  focus(): void {
    this.focusWanted = true;
    this.takeWantedFocus();
  }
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
