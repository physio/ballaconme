/**
 * A player card of the lobby (ADR 0022): one per possible player, in one row, left to right in
 * zone order, as party games show their players. An active card is in the player's colour and
 * shows, top to bottom, the player's number and name (a text field: Enter starts typing), their
 * bib colour as a cycler among the colours no other player wears (when told apart by bib), and
 * whom they follow as a cycler (when each follows their own dancer); the last active card can be
 * removed. An inactive card is dim, with
 * "+ Aggiungi", which adds the players up to it. The card's free space is where the position
 * check of #98 will draw what the camera sees in the player's zone (poses only).
 */

import type { BibColour } from "../ipc/contract";
import type { Strings } from "../i18n/strings";
import { clipPlayerName } from "../round/player-name";
import { BIB_COLORS } from "../overlay/skeleton";
import { Cycler } from "./cycler";
import { button, el } from "./dom";

/** What a player card asks of the lobby. */
export interface PlayerCardActions {
  /** Adds the players up to this one. */
  add(index: number): void;
  /** Removes this player, the last one. */
  remove(index: number): void;
  /** Gives this player the bib `colour`, one nobody else dancing wears. */
  chooseBib(index: number, colour: BibColour): void;
  /** Makes this player follow the candidate `trackId`. */
  chooseDancer(index: number, trackId: number): void;
}

/** Whom a player follows, as the card's cycler shows it. */
export interface DancerChoice {
  /** The candidates the player may follow, in the picker's order. */
  readonly trackIds: readonly number[];
  readonly current: number;
  /** A candidate's name: "Ballerino 2". */
  readonly name: (trackId: number) => string;
  /** A candidate's snapshot, if one is loaded. */
  readonly picture: (trackId: number) => Node | null;
}

/** What a player card shows. */
export interface PlayerCardState {
  /** Whether the player dances this round. */
  readonly active: boolean;
  /** Whether the player can be removed: the last active one, of two or more. */
  readonly removable: boolean;
  /** The player's colour: their bib's when told apart by bib. */
  readonly colour: string;
  /** The player's bib colour when told apart by bib, else `null`. */
  readonly bib: BibColour | null;
  /** The bib colours the player may step to: their own and the free ones. */
  readonly bibChoices: readonly BibColour[];
  /** Whom the player follows when each follows their own dancer, else `null`. */
  readonly dancer: DancerChoice | null;
}

/** A round dot of a bib colour, for the bib cycler. */
function bibDot(colour: BibColour): HTMLElement {
  const dot = el("span", "bib-dot");
  dot.style.setProperty("--bib-color", BIB_COLORS[colour]);
  return dot;
}

/** One player card. */
export class PlayerCard {
  readonly root = el("article", "player-card");
  readonly name = el("input", "player-name-input");
  readonly bib: Cycler<BibColour>;
  readonly dancer: Cycler<number>;
  readonly addButton: HTMLButtonElement;
  readonly removeButton: HTMLButtonElement;
  private readonly active = el("div", "player-card-active");
  private dancerChoice: DancerChoice | null = null;

  constructor(
    strings: Strings,
    readonly index: number,
    name: string,
    actions: PlayerCardActions,
  ) {
    const number = index + 1;
    this.root.dataset.player = String(number);
    this.name.type = "text";
    this.name.name = `name-${number}`;
    this.name.placeholder = strings.player(number);
    this.name.value = clipPlayerName(name);
    this.name.autocomplete = "off";
    this.name.spellcheck = false;
    this.name.setAttribute("aria-label", strings.playerNameLabel(number));
    this.name.addEventListener("input", () => {
      const clipped = clipPlayerName(this.name.value);
      if (clipped !== this.name.value) {
        this.name.value = clipped;
      }
    });
    const head = el("header", "player-card-head");
    const badge = el("span", "player-number", String(number));
    badge.setAttribute("aria-hidden", "true");
    head.append(badge, this.name);
    this.bib = new Cycler<BibColour>({
      className: "bib-cycler",
      label: strings.bibLabel(number),
      text: (colour) => strings.bibColours[colour],
      picture: bibDot,
      choose: (colour) => actions.chooseBib(index, colour),
    });
    this.dancer = new Cycler<number>({
      className: "dancer-cycler",
      label: strings.dancerLabel(number),
      text: (trackId) => this.dancerChoice?.name(trackId) ?? "",
      picture: (trackId) => this.dancerChoice?.picture(trackId) ?? null,
      choose: (trackId) => actions.chooseDancer(index, trackId),
    });
    this.removeButton = button("secondary small remove-player", strings.removePlayer, () => actions.remove(index));
    this.removeButton.setAttribute("aria-label", strings.removePlayerLabel(number));
    const choices = el("div", "player-card-choices");
    choices.append(this.bib.root, this.dancer.root);
    this.active.append(head, choices, this.removeButton);
    this.addButton = button("add-player", "", () => actions.add(index));
    const addNumber = el("span", "player-number", String(number));
    addNumber.setAttribute("aria-hidden", "true");
    this.addButton.append(addNumber, el("span", "add-player-text", strings.addPlayer));
    this.addButton.setAttribute("aria-label", strings.addPlayerLabel(number));
    this.root.append(this.active, this.addButton);
  }

  /** Shows the card as `state` says. */
  show(state: PlayerCardState): void {
    this.root.classList.toggle("empty", !state.active);
    this.root.style.setProperty("--player-color", state.colour);
    this.active.hidden = !state.active;
    this.addButton.hidden = state.active;
    this.removeButton.hidden = !state.active || !state.removable;
    this.bib.root.hidden = state.bib === null;
    if (state.bib !== null) {
      this.bib.show(state.bibChoices, state.bib);
    }
    this.dancerChoice = state.dancer;
    this.dancer.root.hidden = state.dancer === null;
    if (state.dancer !== null) {
      this.dancer.show(state.dancer.trackIds, state.dancer.current);
    }
  }
}
