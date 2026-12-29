/**
 * The ready screen (ADR 0022): the **lobby** of a party game, and its **dance settings** screen.
 *
 * The lobby is one 16:9 screen that never scrolls, in three bands: on top the video (its picture
 * and title when the library knows them, its length and dance segments) and the entry to the dance
 * settings with a line that sums them up and a "!" badge when they need the teacher's eye; in the
 * middle a player card per possible player, in one row in zone order; at the bottom a description
 * of the selected element and "Si balla!", selected by default. Escape (or Backspace, or the back
 * button) asks, in the app, before going back to the library; PageDown opens the dance settings.
 *
 * The dance settings are a tabbed screen of their own (`settings-tabs.ts`): whom to follow (the
 * candidate picker and each player following their own dancer), the mirror, how players are told
 * apart, the webcam and the dance trim. Escape goes back to the lobby, on the settings entry.
 *
 * Both are views of the flow's one ready screen: the teacher's choices live here until the round
 * starts, as they did in the form before. With several players and a video that shows several
 * dancers, each player follows their own dancer by default, shown on their card, unless the
 * teacher chose that everyone follows the same dancer. The dancer line-up starts as the line-up
 * proposal and follows it, as the number of players, the reference dancer or the mirroring
 * change, until the teacher changes a player's dancer.
 */

import {
  MAX_PLAYERS,
  type BibColour,
  type CameraInfo,
  type Mirroring,
  type PreparedChoreography,
} from "../ipc/contract";
import { formatClock, formatSegments } from "../i18n/format";
import type { Strings } from "../i18n/strings";
import type { Screen } from "../flow/app-flow";
import type { ShownSnapshot, SnapshotsState } from "../flow/candidate-snapshots";
import {
  fitLineup,
  followCandidates,
  followsOwnDancers,
  offersSeveralDancers,
  proposeLineup,
  sameLineup,
} from "../flow/dancer-lineup";
import {
  bibColours,
  freeBibs,
  playerCount,
  startRoundRequest,
  withBib,
  type DancerChoice,
  type Identification,
  type RoundChoice,
} from "../flow/round-choice";
import { restingPlayers } from "../flow/resting-players";
import { personColor } from "../overlay/skeleton";
import { CandidatePicker, pickerOrder, snapshotPicture, type Repeat } from "./candidate-picker";
import { Cycler } from "./cycler";
import { DescriptionBand } from "./description-band";
import { button, el, setMessage } from "./dom";
import { onBack, onPage } from "./navigator";
import { PlayerCard } from "./player-card";
import {
  DANCE_SETTINGS_TABS,
  badgedTabs,
  restingWarning,
  settingsSummary,
  tabsNeedingAttention,
  type DanceSettingsTab,
} from "./ready-summary";
import { SettingsScreen, settingRow } from "./settings-tabs";
import { dancerName } from "./setup-views";
import { TimeStepper } from "./time-stepper";

type ReadyScreen = Extract<Screen, { name: "ready" }>;

/**
 * After a re-analysis, the teacher's choices it could not carry over to the fresh choreography: a
 * warning for each kind, shown on the "whom to follow" tab. None after a plain preparation, or
 * when every choice was carried over (the lobby says so instead).
 */
export function carriedOverWarnings(strings: Strings, prepared: PreparedChoreography): HTMLLIElement[] {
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
      el("li", "warning carried-over", strings.carriedOverPlayerDancersDropped(carried.playerDancersDropped)),
    );
  }
  return notes;
}

/** What the ready screen asks of the flow. */
export interface ReadyActions {
  start(choice: RoundChoice): void;
  selectReferenceDancer(trackId: number): void;
  selectReferenceMirroring(mirroring: Mirroring): void;
  joinCandidates(trackIds: number[]): void;
  separateCandidate(trackId: number): void;
  reloadCameras(): void;
  /** Goes back to the library, once the teacher confirmed. */
  newVideo(): void;
}

/** What the lobby shows of the video, when the library knows it. */
export interface VideoFacts {
  readonly title: string | null;
  /** The video's picture, as on its library tile, or `null`. */
  readonly picture: HTMLElement | null;
}

/** Where the selection goes when the lobby opens: "Si balla!", or the first player card. */
export type LobbySelection = "start" | "players";

/** The ready screen: the lobby, the dance settings screen and the question before leaving. */
export class ReadyView {
  readonly root = el("section", "screen ready-screen");
  private readonly strings: Strings;
  private readonly lobby = el("div", "lobby");
  private readonly info = el("ul", "video-info");
  private readonly settingsEntry: HTMLButtonElement;
  private readonly settingsOverview = el("span", "settings-entry-summary");
  private readonly settingsCheck = el("span", "settings-entry-check");
  private readonly settingsBadge = el("span", "attention-badge", "!");
  private readonly cards: PlayerCard[] = [];
  private readonly lobbyDescription: DescriptionBand;
  private readonly cameraMessage = el("p", "camera-message");
  private readonly error = el("p", "error");
  private readonly notice = el("p", "notice");
  private readonly start: HTMLButtonElement;
  private readonly settings: SettingsScreen<DanceSettingsTab>;
  private readonly settingsError = el("p", "error settings-error");
  private readonly candidates: CandidatePicker;
  private readonly ownDancersRow: HTMLElement;
  private readonly ownDancers: Cycler<boolean>;
  private readonly mirror: Cycler<Mirroring>;
  private readonly identification: Cycler<Identification>;
  private readonly camera: Cycler<number>;
  private readonly cameraNote = el("li", "camera-note");
  private readonly trimStart: TimeStepper;
  private readonly trimEnd: TimeStepper;
  private readonly segmentsNote = el("li", "segments-note");
  /** On the trim tab: which players would rest all round with the trim and dancers chosen. */
  private readonly restingNote = el("li", "resting-note warning");
  /** The same, in one line among the lobby's messages. */
  private readonly restingMessage = el("p", "warning resting-warning");
  /** The resting players foreseen last, to badge the trim tab again when they change. */
  private shownResting = "";
  private readonly leave = el("div", "dialog-backdrop leave-lobby");
  private readonly stay: HTMLButtonElement;
  /** What was selected before the question to leave, to select again when the teacher stays. */
  private beforeLeave: HTMLElement | null = null;

  /** How many players dance. */
  private players: number;
  private identificationMode: Identification;
  /** The bib colour of each possible player, all different. */
  private bibs: BibColour[];
  /** The webcam chosen, by index, or `null` for the engine's default. */
  private cameraIndex: number | null;
  private shownCameras: readonly CameraInfo[] | null | undefined;
  private mirroring: Mirroring;
  /**
   * The dancer line-up, at least one per player who dances (those of players who no longer dance
   * kept for when they dance again), for when each player follows their own dancer.
   */
  private dancers: number[] = [];
  /**
   * Whether the teacher chose that each player follows their own dancer (`"own"`) or that
   * everyone follows the reference dancer (`"same"`), or `null` when they did not choose: each
   * follows their own when the video shows several dancers (`followsOwnDancers`).
   */
  private ownChoice: "own" | "same" | null;
  /** Whether the teacher changed a player's dancer, so that the line-up proposal no longer applies. */
  private dancersEdited = false;
  /** The prepared choreography the dancer line-up was made for. */
  private lineupPrepared: PreparedChoreography;
  private shownPrepared: PreparedChoreography | undefined;
  private shownSnapshots: ReadonlyMap<number, ShownSnapshot | null> = new Map();
  /** The last screen shown, for what needs the teacher's eye. */
  private lastScreen: ReadyScreen;
  /** The settings tabs the teacher opened, and those opened in the visit going on. */
  private readonly seenTabs = new Set<DanceSettingsTab>();
  private readonly visitedTabs = new Set<DanceSettingsTab>();
  /** Whether "Si balla!" should take the selection as soon as it can be pressed. */
  private focusWanted = false;
  private firstSelection: LobbySelection;

  constructor(
    strings: Strings,
    screen: ReadyScreen,
    actions: ReadyActions,
    options: { repeat?: Repeat; facts?: VideoFacts; select?: LobbySelection } = {},
  ) {
    const { choice } = screen.setup;
    this.strings = strings;
    this.lastScreen = screen;
    this.lineupPrepared = screen.setup.prepared;
    this.players = playerCount(choice.players);
    this.identificationMode = choice.identification;
    this.bibs = bibColours(choice.bibs);
    this.cameraIndex = choice.cameraIndex;
    this.mirroring = screen.setup.prepared.mirroring;
    this.ownChoice = choice.dancers === null ? null : choice.dancers === "same" ? "same" : "own";
    this.firstSelection = options.select ?? "start";

    // The lobby: the video and the settings entry, the player cards, "Si balla!".
    const top = el("header", "lobby-top");
    const back = button("secondary back-button", strings.back, () => this.askToLeave());
    const video = el("div", "lobby-video");
    if (options.facts?.picture) {
      video.append(options.facts.picture);
    }
    const videoText = el("div", "lobby-video-text");
    videoText.append(el("h2", "screen-title", strings.readyTitle));
    const title = options.facts?.title;
    if (title) {
      videoText.append(el("p", "lobby-video-title", title));
    }
    videoText.append(this.info);
    video.append(videoText);
    this.settingsEntry = button("settings-entry", "", () => this.openSettings());
    const entryTitle = el("span", "settings-entry-title", `⚙ ${strings.danceSettings}`);
    this.settingsBadge.setAttribute("aria-hidden", "true");
    entryTitle.append(this.settingsBadge);
    this.settingsEntry.append(entryTitle, this.settingsOverview, this.settingsCheck);
    top.append(back, video, this.settingsEntry);

    const row = el("div", "player-cards");
    for (let index = 0; index < MAX_PLAYERS; index += 1) {
      const card = new PlayerCard(strings, index, choice.names[index] ?? "", {
        add: (at) => this.setPlayers(at + 1, at),
        remove: (at) => this.setPlayers(at, at),
        chooseBib: (at, colour) => {
          this.bibs = withBib(this.bibs, at, colour);
          this.showPlayers();
        },
        chooseDancer: (at, trackId) => this.chooseDancer(at, trackId),
      });
      card.name.addEventListener("input", () => this.showResting());
      this.cards.push(card);
      row.append(card.root);
    }

    this.start = button("primary big", strings.start, () => actions.start(this.choice()));
    this.start.dataset.navDefault = "";
    const bottom = el("footer", "lobby-bottom");
    this.lobbyDescription = new DescriptionBand(this.lobby);
    const messages = el("div", "lobby-messages");
    messages.append(this.cameraMessage, this.notice, this.restingMessage, this.error);
    bottom.append(this.lobbyDescription.root, messages, this.start);
    this.lobby.append(top, row, bottom);
    this.describeLobby();
    // Back from the lobby asks first; PageDown opens the dance settings.
    onBack(this.lobby, () => this.askToLeave());
    onPage(this.lobby, (step) => step === 1 && this.openSettings());
    this.lobby.dataset.prompts = "lobby";
    this.lobby.dataset.promptPages = "settings";

    // The dance settings screen.
    this.settings = new SettingsScreen<DanceSettingsTab>({
      className: "dance-settings",
      title: strings.danceSettings,
      backLabel: strings.back,
      tabs: DANCE_SETTINGS_TABS.map((id) => ({ id, label: strings.settingsTabs[id] })),
      back: () => this.closeSettings(),
      shown: (id) => this.visitedTabs.add(id),
    });
    this.settings.root.hidden = true;
    this.candidates = new CandidatePicker(
      strings,
      {
        select: (trackId) => actions.selectReferenceDancer(trackId),
        join: (trackIds) => actions.joinCandidates(trackIds),
        separate: (trackId) => actions.separateCandidate(trackId),
      },
      options.repeat,
    );
    this.ownDancers = new Cycler<boolean>({
      className: "own-dancers-cycler",
      label: strings.ownDancers,
      text: (on) => (on ? strings.yes : strings.no),
      choose: (on) => this.switchOwnDancers(on),
    });
    this.ownDancersRow = settingRow(strings.ownDancers, this.ownDancers.root);
    this.ownDancersRow.classList.add("own-dancers");
    // The switch has a fixed place above the cards, whatever their number and state (#127).
    this.settings.panel("follow").append(this.ownDancersRow, this.candidates.root);

    this.mirror = new Cycler<Mirroring>({
      className: "mirror-cycler",
      label: strings.mirrorLegend,
      text: (mirroring) => (mirroring === "mirrored" ? strings.mirrorOn : strings.mirrorOff),
      choose: (mirroring) => {
        this.mirroring = mirroring;
        this.settings.description.refresh();
        actions.selectReferenceMirroring(mirroring);
      },
    });
    const mirrorRow = settingRow(strings.mirrorLegend, this.mirror.root);
    mirrorRow.classList.add("mirror");
    this.settings.panel("mirror").append(mirrorRow);

    this.identification = new Cycler<Identification>({
      className: "identification-cycler",
      label: strings.identificationLegend,
      text: (mode) => (mode === "bibs" ? strings.byBib : strings.byZone),
      choose: (mode) => {
        this.identificationMode = mode;
        this.showPlayers();
        this.settings.description.refresh();
      },
    });
    this.identification.show(["zones", "bibs"], this.identificationMode);
    const identificationRow = settingRow(strings.identificationLegend, this.identification.root);
    identificationRow.classList.add("identification");
    this.settings.panel("players").append(identificationRow);

    this.camera = new Cycler<number>({
      className: "camera-cycler",
      label: strings.cameraLabel,
      text: (index) => this.shownCameras?.find((camera) => camera.index === index)?.name ?? "",
      choose: (index) => {
        this.cameraIndex = index;
        this.showOverview();
      },
    });
    this.camera.root.id = "camera";
    const reload = button("secondary small reload-cameras", strings.reloadCameras, () => actions.reloadCameras());
    const cameraRow = settingRow(strings.cameraLabel, this.camera.root, reload);
    cameraRow.classList.add("webcam");
    this.settings.panel("webcam").append(cameraRow);

    const stepper = (id: string, edge: "start" | "end", placeholder: string): TimeStepper =>
      new TimeStepper({
        id,
        edge,
        placeholder,
        durationSecs: () => this.lineupPrepared.durationSecs,
        changed: () => this.showOverview(),
      });
    this.trimStart = stepper("trim-start", "start", strings.trimStartPlaceholder);
    this.trimEnd = stepper("trim-end", "end", strings.trimEndPlaceholder);
    this.trimStart.value = choice.trimStart;
    this.trimEnd.value = choice.trimEnd;
    const trim = el("div", "trim");
    trim.append(
      settingRow(strings.trimStart, this.trimStart.root),
      settingRow(strings.trimEnd, this.trimEnd.root),
    );
    this.settings.panel("trim").append(trim);
    this.settings.root.append(this.settingsError);
    this.describeSettings();

    // The question before leaving for the library: "No, resta" is selected; Escape says no.
    const dialog = el("div", "game-dialog");
    const question = el("h3", "game-dialog-title", strings.leaveLobbyQuestion);
    question.id = "leave-lobby-title";
    this.stay = button("secondary", strings.leaveLobbyNo, () => this.closeLeave());
    this.stay.dataset.navDefault = "";
    const go = button("danger", strings.leaveLobbyYes, () => actions.newVideo());
    const answers = el("div", "button-row");
    answers.dataset.navWrap = "";
    answers.append(this.stay, go);
    dialog.append(question, el("p", "game-dialog-text", strings.leaveLobbyWarning), answers);
    dialog.setAttribute("role", "alertdialog");
    dialog.setAttribute("aria-modal", "true");
    dialog.setAttribute("aria-labelledby", question.id);
    this.leave.append(dialog);
    this.leave.dataset.navScope = "";
    this.leave.dataset.prompts = "question";
    this.leave.hidden = true;
    onBack(this.leave, () => this.closeLeave());

    this.root.append(this.lobby, this.settings.root, this.leave);
    const { prepared } = screen.setup;
    if (Array.isArray(choice.dancers)) {
      // A line-up other than the proposal for as many players is the teacher's.
      const dancers = followCandidates(choice.dancers, prepared.candidates, prepared.referenceDancer);
      this.dancers = fitLineup(dancers, this.proposal(prepared));
      this.dancersEdited = !sameLineup(
        dancers,
        proposeLineup(prepared.candidates, prepared.referenceDancer, dancers.length, prepared.mirroring),
      );
    } else {
      this.dancers = this.proposal(prepared);
    }
    this.showPlayers();
    this.update(strings, screen);
  }

  /** What the description band of the lobby says about each element. */
  private describeLobby(): void {
    const strings = this.strings;
    const band = this.lobbyDescription;
    const players = (): string =>
      this.identificationMode === "bibs" ? strings.bibsHint : this.players >= 2 ? strings.playersHint : "";
    band.otherwise(players);
    band.describe(this.settingsEntry, () => strings.danceSettingsHint);
    for (const card of this.cards) {
      band.describe(card.name, () => strings.playerNamesHint);
      band.describe(card.bib.root, () => strings.bibHint);
      band.describe(card.dancer.root, () => strings.dancerHint);
      band.describe(card.addButton, players);
      band.describe(card.removeButton, players);
    }
  }

  /** What the description band of the dance settings says about each row, and each tab. */
  private describeSettings(): void {
    const strings = this.strings;
    const band = this.settings.description;
    const mirror = (): string => (this.mirroring === "mirrored" ? strings.mirrorOnHint : strings.mirrorOffHint);
    const identification = (): string =>
      this.identificationMode === "bibs" ? strings.bibsHint : strings.playersHint;
    const byTab: Record<DanceSettingsTab, () => string> = {
      follow: () => strings.candidatesHint,
      mirror,
      players: identification,
      webcam: () => strings.cameraHint,
      trim: () => strings.trimHint,
    };
    band.otherwise(() => byTab[this.settings.current]());
    band.describe(this.candidates.root, () => {
      const hint = this.candidates.picking ? strings.joinHint : strings.candidatesHint;
      // On a card, its facts first: how long the person is on screen, what it joins.
      const facts = this.candidates.selectedFacts();
      return facts === null ? hint : `${facts}. ${hint}`;
    });
    band.describe(this.ownDancersRow, () => strings.ownDancersHint);
    band.describe(this.mirror.root, mirror);
    band.describe(this.identification.root, identification);
    band.describe(this.camera.root.parentElement as HTMLElement, () => strings.cameraHint);
    band.describe(this.trimStart.root.closest(".trim") ?? this.trimStart.root, () => strings.trimHint);
    for (const element of this.candidates.root.querySelectorAll<HTMLElement>(".candidate-same")) {
      band.describe(element, () => strings.samePersonHint);
    }
    for (const element of this.candidates.root.querySelectorAll<HTMLElement>(".candidate-toggle")) {
      band.describe(element, () => strings.briefCandidatesHint);
    }
  }

  /** The line-up proposal for `prepared` and the players who dance. */
  private proposal(prepared: PreparedChoreography): number[] {
    return proposeLineup(prepared.candidates, prepared.referenceDancer, this.players, prepared.mirroring);
  }

  /** Makes `players` players dance, and selects the card at `select` (its name, or its "+ Aggiungi"). */
  private setPlayers(players: number, select: number): void {
    this.players = playerCount(players);
    this.showPlayers();
    const card = this.cards[Math.min(select, this.players - 1)] ?? this.cards[0];
    if (card === undefined) {
      return;
    }
    const target = select < this.players ? card.name : (this.cards[select]?.addButton ?? card.name);
    target.focus();
  }

  /** Gives each player their own dancer, as proposed, or lets them all follow the reference dancer. */
  private switchOwnDancers(on: boolean): void {
    this.ownChoice = on ? "own" : "same";
    if (on) {
      this.dancers = this.proposal(this.lineupPrepared);
      this.dancersEdited = false;
    }
    this.showPlayers();
  }

  /** The teacher chose `trackId` for the player at `index`. */
  private chooseDancer(index: number, trackId: number): void {
    if (!this.followsOwnDancers() || !Number.isInteger(trackId)) {
      return;
    }
    this.dancers = this.dancers.map((dancer, at) => (at === index ? trackId : dancer));
    this.dancersEdited = true;
    this.showPlayers();
  }

  /**
   * Makes the dancer line-up fit `prepared` and the players who dance: the line-up proposal until
   * the teacher changed a dancer, else the teacher's dancers, following the candidates.
   */
  private fitDancers(prepared: PreparedChoreography): void {
    this.lineupPrepared = prepared;
    const proposal = this.proposal(prepared);
    this.dancers = this.dancersEdited
      ? fitLineup(followCandidates(this.dancers, prepared.candidates, prepared.referenceDancer), proposal)
      : proposal;
  }

  /** Whether the players may each follow their own dancer: two of them or more, and several people. */
  private offersOwnDancers(): boolean {
    return this.players >= 2 && offersSeveralDancers(this.lineupPrepared.candidates);
  }

  /** Whether each player follows their own dancer: as chosen, or by default (`followsOwnDancers`). */
  private followsOwnDancers(): boolean {
    return followsOwnDancers(this.ownChoice, this.players, this.lineupPrepared.candidates);
  }

  /**
   * Shows a card for each possible player: those who dance in their colour (their bib's, by bib),
   * with their name, their bib and whom they follow; the others dim, ready to be added.
   */
  private showPlayers(): void {
    this.fitDancers(this.lineupPrepared);
    const byBib = this.identificationMode === "bibs";
    const offered = this.offersOwnDancers();
    const own = this.followsOwnDancers();
    const dancers = own ? this.dancers : null;
    const listed = pickerOrder(this.lineupPrepared.candidates).map((candidate) => candidate.trackId);
    for (const card of this.cards) {
      const active = card.index < this.players;
      const dancer = dancers?.[card.index];
      card.show({
        active,
        removable: active && card.index === this.players - 1 && this.players > 1,
        colour: personColor(card.index, byBib ? this.bibs : null),
        bib: byBib ? (this.bibs[card.index] ?? null) : null,
        bibChoices: freeBibs(this.bibs, card.index, this.players),
        dancer:
          dancer === undefined
            ? null
            : {
                trackIds: listed,
                current: dancer,
                name: (trackId) => dancerName(this.strings, this.lineupPrepared, trackId),
                picture: (trackId) => this.dancerPicture(trackId),
              },
      });
    }
    this.lobby.dataset.players = String(this.players);
    this.ownDancersRow.hidden = !offered;
    this.ownDancers.show([false, true], own);
    this.identification.show(["zones", "bibs"], this.identificationMode);
    this.showOverview();
    this.lobbyDescription.refresh();
  }

  /** The snapshot of the candidate `trackId`, once loaded, for a player's dancer. */
  private dancerPicture(trackId: number): Node | null {
    const snapshot = this.shownSnapshots.get(trackId);
    if (!snapshot) {
      return null;
    }
    const picture = snapshotPicture(snapshot, () => picture.remove());
    return picture;
  }

  /** Sums the dance settings up on the lobby's entry, with what needs the teacher's eye. */
  private showOverview(): void {
    const prepared = this.lineupPrepared;
    const cameras = this.shownCameras ?? null;
    const camera = cameras?.find((info) => info.index === this.cameraIndex);
    const several = prepared.candidates.length >= 2;
    const parts = settingsSummary(this.strings, {
      referenceName: several ? dancerName(this.strings, prepared, prepared.referenceDancer) : null,
      ownDancers: this.followsOwnDancers(),
      mirroring: this.mirroring,
      identification: this.identificationMode,
      trimStart: this.trimStart.value,
      trimEnd: this.trimEnd.value,
      cameraName: cameras !== null && cameras.length > 1 ? (camera?.name ?? null) : null,
    });
    this.settingsOverview.textContent = parts.join(" · ");
    this.showAttention();
  }

  /** The players who would rest for the whole round with the choices as they stand. */
  private foreseenResting(): number[] {
    const request = startRoundRequest(this.choice(), this.lineupPrepared.referenceDancer);
    return request === undefined ? [] : restingPlayers(this.lineupPrepared, request);
  }

  /**
   * Warns the teacher about the players who would rest all round: a note on the trim tab and a
   * line in the lobby. Returns them.
   */
  private showResting(): number[] {
    const resting = this.foreseenResting();
    const names = this.cards.map((card) => card.name.value);
    const warning = restingWarning(this.strings, resting, names);
    this.restingNote.textContent = warning;
    this.settings.setNotes("trim", warning === "" ? [this.segmentsNote] : [this.segmentsNote, this.restingNote]);
    setMessage(this.restingMessage, restingWarning(this.strings, resting, names, true));
    return resting;
  }

  /** Marks the settings entry and the tabs that need the teacher's eye. */
  private showAttention(): void {
    const screen = this.lastScreen;
    const resting = this.showResting();
    // Other players resting is something new to check, even on a trim tab seen before.
    const restingKey = resting.join(",");
    if (restingKey !== this.shownResting) {
      this.shownResting = restingKey;
      this.seenTabs.delete("trim");
    }
    const attention = tabsNeedingAttention(screen.setup.prepared, screen.setup.cameras, screen.error, resting);
    this.settings.setAttention(badgedTabs(attention, this.seenTabs));
    const tabs = this.settings.needingAttention;
    this.settingsBadge.hidden = tabs.length === 0;
    this.settingsEntry.classList.toggle("needs-attention", tabs.length > 0);
    setMessage(
      this.settingsCheck,
      tabs.length === 0 ? "" : this.strings.settingsToCheck(tabs.map((tab) => this.strings.settingsTabs[tab])),
    );
  }

  /** The choices as they stand. */
  choice(): RoundChoice {
    return {
      cameraIndex: this.cameraIndex,
      players: this.players,
      identification: this.identificationMode,
      bibs: this.bibs,
      names: this.cards.map((card) => card.name.value),
      dancers: this.dancerChoice(),
      trimStart: this.trimStart.value,
      trimEnd: this.trimEnd.value,
    };
  }

  /**
   * Whom the players follow, for the round and the next visit of the lobby: the teacher's choice
   * that everyone follows the same dancer; else the line-up of the players who dance, when the
   * video offers several dancers and each player follows their own (or may, once a second player
   * dances); else nothing chosen.
   */
  private dancerChoice(): DancerChoice {
    if (this.ownChoice === "same") {
      return "same";
    }
    const own = followsOwnDancers(this.ownChoice, Math.max(this.players, 2), this.lineupPrepared.candidates);
    return own ? this.dancers.slice(0, this.players) : null;
  }

  /** What the lobby says about the video, and the notes of the settings tabs. */
  private showInfo(strings: Strings, prepared: PreparedChoreography): void {
    const items = [el("li", "", strings.videoLength(formatClock(prepared.durationSecs)))];
    if (prepared.fromStore) {
      items.push(el("li", "", strings.fromStore));
    }
    if (prepared.analysisOrigin === "colleagues") {
      // A colleague chose no reference dancer for this class: the teacher checks who we follow.
      items.push(el("li", "from-colleagues", strings.fromColleagues));
    }
    const warnings = carriedOverWarnings(strings, prepared);
    if (prepared.carriedOver !== null && warnings.length === 0) {
      items.push(el("li", "carried-over", strings.carriedOverAll));
    }
    const segments = prepared.danceSegments.length > 0;
    const segmentsText = segments
      ? strings.danceSegments(formatSegments(prepared.danceSegments))
      : strings.noDanceSegments;
    items.push(el("li", segments ? "dance-segments" : "warning", segmentsText));
    this.info.replaceChildren(...items);
    this.settings.setNotes("follow", warnings);
    this.segmentsNote.textContent = segmentsText;
    this.segmentsNote.className = segments ? "segments-note" : "segments-note warning";
    this.showResting();
  }

  /** Shows the candidate snapshots loaded so far, instead of the candidates' skeletons. */
  showSnapshots(state: SnapshotsState): void {
    this.candidates.showSnapshots(state.snapshots);
    this.shownSnapshots = state.snapshots;
    this.showPlayers();
  }

  update(strings: Strings, screen: ReadyScreen): void {
    const { cameras, prepared } = screen.setup;
    this.lastScreen = screen;
    if (prepared !== this.shownPrepared) {
      this.shownPrepared = prepared;
      this.showInfo(strings, prepared);
      this.fitDancers(prepared);
    }
    this.candidates.update(prepared, screen.selecting, screen.regrouping);
    this.settings.setTabHidden("follow", prepared.candidates.length < 2);
    this.mirroring = screen.savingMirroring ?? prepared.mirroring;
    this.mirror.show(["mirrored", "asIs"], this.mirroring);
    this.mirror.disabled = screen.savingMirroring !== null || screen.selecting !== null || screen.regrouping;
    if (cameras !== this.shownCameras) {
      this.shownCameras = cameras;
      const indices = (cameras ?? []).map((camera) => camera.index);
      if (this.cameraIndex === null || !indices.includes(this.cameraIndex)) {
        this.cameraIndex = indices[0] ?? this.cameraIndex;
      }
      this.camera.show(indices, this.cameraIndex ?? undefined);
    }
    this.camera.root.hidden = cameras === null || cameras.length === 0;
    const cameraText = screen.camerasLoading ? strings.camerasLoading : cameras?.length === 0 ? strings.noCamera : "";
    setMessage(this.cameraMessage, cameraText);
    this.cameraNote.textContent = cameraText;
    this.cameraNote.className = cameras?.length === 0 ? "camera-note warning" : "camera-note";
    this.settings.setNotes("webcam", cameraText === "" ? [] : [this.cameraNote]);
    const errorText = screen.error === null ? "" : strings.errors[screen.error];
    setMessage(this.error, errorText);
    setMessage(this.settingsError, errorText);
    setMessage(this.notice, screen.stopped ? strings.roundStopped : "");
    this.start.disabled =
      screen.camerasLoading ||
      cameras?.length === 0 ||
      screen.selecting !== null ||
      screen.savingMirroring !== null ||
      screen.regrouping;
    this.showPlayers();
    this.takeWantedFocus();
  }

  /** Whether the dance settings screen is on show. */
  get settingsOpen(): boolean {
    return !this.settings.root.hidden;
  }

  /** Opens the dance settings, on the first tab that needs the teacher's eye. */
  openSettings(): boolean {
    if (this.settingsOpen || !this.leave.hidden) {
      return false;
    }
    this.visitedTabs.clear();
    this.lobby.hidden = true;
    this.settings.root.hidden = false;
    this.settings.open();
    return true;
  }

  /** Back from the dance settings to the lobby, on the settings entry. */
  closeSettings(): void {
    if (!this.settingsOpen) {
      return;
    }
    for (const tab of this.visitedTabs) {
      this.seenTabs.add(tab);
    }
    this.settings.root.hidden = true;
    this.lobby.hidden = false;
    this.showAttention();
    this.settingsEntry.focus();
  }

  /** Asks, in the app, before going back to the library: "No, resta" is selected. */
  private askToLeave(): boolean {
    if (!this.leave.hidden) {
      return false;
    }
    const active = document.activeElement;
    this.beforeLeave = active instanceof HTMLElement && this.lobby.contains(active) ? active : null;
    this.leave.hidden = false;
    this.stay.focus();
    return true;
  }

  /** Closes the question, staying, on what was selected before it. Returns whether it was open. */
  private closeLeave(): boolean {
    if (this.leave.hidden) {
      return false;
    }
    this.leave.hidden = true;
    const back = this.beforeLeave;
    this.beforeLeave = null;
    if (back !== null && back.isConnected && !back.closest("[hidden]") && !(back as HTMLButtonElement).disabled) {
      back.focus();
    } else {
      this.focusLobby();
    }
    return true;
  }

  /** Selects "Si balla!" once it can be pressed, unless the teacher went elsewhere meanwhile. */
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

  /** Selects the lobby's default: "Si balla!", as soon as it can be pressed. */
  private focusLobby(): void {
    this.focusWanted = true;
    this.takeWantedFocus();
  }

  /**
   * Puts the selection where the lobby opens: on "Si balla!", so that Enter starts the round (as
   * soon as it can be pressed, while the webcams are being listed), or on the first player card,
   * when the teacher came to change the players.
   */
  focus(): void {
    if (this.firstSelection === "players") {
      this.firstSelection = "start";
      this.cards[0]?.name.focus();
      return;
    }
    this.focusLobby();
  }
}
