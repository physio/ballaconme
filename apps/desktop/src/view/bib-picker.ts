/**
 * The bib colour of one player on the ready screen: the five colours as big round swatches, the
 * player's own one ringed and ticked. A colour another player wears carries that player's
 * number; choosing it swaps the two players' colours, so that no two players ever share one.
 * The swatches are radio buttons: the arrow keys move the selection through them (wrapping
 * around), Enter or Space chooses the selected one.
 */

import { BIB_COLOURS, type BibColour } from "../ipc/contract";
import type { Strings } from "../i18n/strings";
import { BIB_COLORS } from "../overlay/skeleton";
import { el } from "./dom";

/**
 * Who wears `colour` among the first `players` of `bibs`, by player index, or `null` when none
 * does. Players who do not dance this round do not count: their colour is free.
 */
export function bibWearer(bibs: readonly BibColour[], colour: BibColour, players: number): number | null {
  const index = bibs.indexOf(colour);
  return index >= 0 && index < players ? index : null;
}

/** The bib swatches of the player at `index`. */
export class BibPicker {
  readonly root = el("div", "bib-choice");
  private readonly inputs: HTMLInputElement[];
  private readonly owners: HTMLElement[];
  private readonly swatches: HTMLElement[];

  constructor(
    private readonly strings: Strings,
    private readonly index: number,
    choose: (colour: BibColour) => void,
  ) {
    this.root.setAttribute("role", "radiogroup");
    this.root.dataset.navWrap = "";
    this.root.setAttribute("aria-label", strings.bibLabel(index + 1));
    this.inputs = [];
    this.owners = [];
    this.swatches = BIB_COLOURS.map((colour) => {
      const swatch = el("label", "bib-swatch");
      swatch.style.setProperty("--bib-color", BIB_COLORS[colour]);
      swatch.dataset.colour = colour;
      const input = el("input", "bib-input");
      input.type = "radio";
      input.name = `bib-${index + 1}`;
      input.value = colour;
      input.setAttribute("aria-label", strings.bibColours[colour]);
      input.addEventListener("change", () => {
        if (input.checked) {
          choose(colour);
        }
      });
      const dot = el("span", "bib-dot");
      dot.setAttribute("aria-hidden", "true");
      const owner = el("span", "bib-owner");
      owner.setAttribute("aria-hidden", "true");
      dot.append(owner);
      swatch.append(input, dot);
      this.inputs.push(input);
      this.owners.push(owner);
      return swatch;
    });
    this.root.append(...this.swatches);
  }

  /** Shows the player's colour in `bibs` and who wears the others, among `players` players. */
  show(bibs: readonly BibColour[], players: number): void {
    const own = bibs[this.index];
    BIB_COLOURS.forEach((colour, at) => {
      const input = this.inputs[at] as HTMLInputElement;
      const swatch = this.swatches[at] as HTMLElement;
      const owner = this.owners[at] as HTMLElement;
      const mine = colour === own;
      const wearer = mine ? null : bibWearer(bibs, colour, players);
      input.checked = mine;
      swatch.classList.toggle("selected", mine);
      swatch.classList.toggle("taken", wearer !== null);
      owner.textContent = mine ? "✓" : wearer === null ? "" : String(wearer + 1);
      const name = this.strings.bibColours[colour];
      const label = wearer === null ? name : this.strings.bibTakenBy(name, wearer + 1);
      input.setAttribute("aria-label", label);
      swatch.title = label;
    });
  }
}
