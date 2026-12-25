/**
 * The description band: one line at the bottom of a screen that says what the selected element
 * does, as games describe the selected option, instead of a hint under every control. Elements
 * register what they mean with `describe`; the band follows the selection inside its screen.
 */

import { el } from "./dom";

/** The text of a described element, read when it is selected (it may change with its value). */
export type Description = () => string;

/** One description band, following the selection inside `area`. */
export class DescriptionBand {
  readonly root = el("p", "description-band");
  private readonly descriptions = new WeakMap<Element, Description>();
  private fallback: Description = () => "";

  constructor(private readonly area: HTMLElement) {
    this.root.setAttribute("aria-live", "polite");
    area.addEventListener("focusin", () => this.refresh());
  }

  /** Says `text` while the selection is on `element` or inside it, unless something nearer says more. */
  describe(element: Element, text: Description): void {
    this.descriptions.set(element, text);
  }

  /** What the band says when the selection is on nothing described. */
  otherwise(text: Description): void {
    this.fallback = text;
  }

  /** Says again what the selection is on: after its value changed, or the selection moved. */
  refresh(): void {
    const active = document.activeElement;
    let text: Description = this.fallback;
    for (let at = active; at !== null && this.area.contains(at); at = at.parentElement) {
      const found = this.descriptions.get(at);
      if (found !== undefined) {
        text = found;
        break;
      }
    }
    this.root.textContent = text();
  }
}
