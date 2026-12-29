/**
 * The **prompt bar** (ADR 0025): a band along the bottom of every screen that shows the keys that
 * work there and what they do, as console games show their button prompts ("↵ Conferma ·
 * Esc Indietro · PagGiù Impostazioni"). The prompts come from `prompts.ts`, out of the place the
 * screens declare and the selection; each keycap is also a button, so that a click or a tap does
 * what the key does.
 *
 * The screens declare what the prompts need with attributes, next to the handlers of the keys:
 * - `data-prompts`: the place (a screen, a dialog over it, a mode of it), one of `PROMPT_PLACES`;
 *   the innermost one around the selection wins;
 * - `data-prompt-pages`: what PageUp and PageDown do there (`pages`, `tabs`, `settings`);
 * - `data-prompt-adjust`: a value ← → change (`value`), or a tab bar (`tab`);
 * - `data-prompt-options`: a part whose elements have options (the library grid's tiles),
 *   `separate` on a candidate card the options key separates, or `none` on tiles Enter dances
 *   without options (the community library's);
 * - `data-prompt-tabs`: the library's tabs show (ADR 0033), which a gamepad's triggers switch.
 * The round screen's place comes from the flow instead (`roundPromptPlace`).
 */

import type { PauseMenu } from "../flow/pause-menu";
import type { Strings } from "../i18n/strings";
import { el } from "./dom";
import { EDITING_CLASS, isTextField } from "./navigator";
import {
  isPromptPlace,
  samePrompts,
  type GlyphSet,
  type Prompt,
  type PromptCommand,
  type PromptPages,
  type PromptPlace,
  type PromptSelection,
  type PromptState,
} from "./prompts";

/** The prompt state where nothing shows: no screen. */
const NOWHERE: PromptState = { place: "none", selection: "none", pages: "none" };

/** What the round screen's prompts depend on. */
export interface RoundPromptFacts {
  /** "Fine!" over the last frame, or `null`. */
  readonly finish: unknown;
  readonly pause: PauseMenu | null;
  /** Whether the round is being stopped, to quit or restart. */
  readonly stopping: boolean;
  /** Whether the round is over (finished, failed or stopped). */
  readonly over: boolean;
}

/**
 * The place of the round screen: the dance (countdown included) until it is over, then nothing;
 * the pause menu, its quit question or the resume countdown while paused; nothing while the round
 * stops.
 */
export function roundPromptPlace(round: RoundPromptFacts): PromptPlace {
  if (round.finish !== null || round.over || round.stopping) {
    return "none";
  }
  if (round.pause === null) {
    return "dance";
  }
  if (round.pause.kind === "resuming") {
    return "resuming";
  }
  return round.pause.confirmingQuit ? "quitQuestion" : "pauseMenu";
}

/** Whether `element` and none of its ancestors is hidden. */
function shown(element: Element): boolean {
  return element.closest("[hidden]") === null;
}

/** The first element of `root` (itself included) that matches `selector` and shows. */
function firstShown(root: HTMLElement, selector: string): HTMLElement | null {
  if (root.matches(selector)) {
    return root;
  }
  return [...root.querySelectorAll<HTMLElement>(selector)].find(shown) ?? null;
}

/** What the selection is on, for the prompts. */
export function promptSelection(selected: HTMLElement | null): PromptSelection {
  if (selected === null) {
    return "none";
  }
  const adjust = selected.closest<HTMLElement>("[data-prompt-adjust]");
  if (isTextField(selected)) {
    if (selected.classList.contains(EDITING_CLASS)) {
      return selected.form !== null ? "typingForm" : "typing";
    }
    return adjust !== null ? "value" : "field";
  }
  if (adjust !== null) {
    return adjust.dataset.promptAdjust === "tab" ? "tab" : "value";
  }
  const options = selected.closest<HTMLElement>("[data-prompt-options]");
  if (options !== null) {
    switch (options.dataset.promptOptions) {
      case "separate":
        return "joinedCard";
      case "none":
        return "danceTile";
      default:
        return "tile";
    }
  }
  return "control";
}

/** What PageUp and PageDown do, as `data-prompt-pages` declares it. */
function pagesOf(value: string | undefined): PromptPages {
  return value === "pages" || value === "tabs" || value === "settings" ? value : "none";
}

/**
 * The prompt state of a screen other than the round, read from the page: the place around the
 * selection (or the first one that shows in `scope`, when nothing in it is selected), what its
 * PageUp and PageDown do, and what the selection is on. `scope` is the navigator's: the open dialog
 * or the screen.
 */
export function readPromptState(scope: HTMLElement | null, active: Element | null): PromptState {
  if (scope === null) {
    return NOWHERE;
  }
  const selected = active instanceof HTMLElement && active !== scope && scope.contains(active) ? active : null;
  const placeElement =
    (selected ?? scope).closest<HTMLElement>("[data-prompts]") ?? firstShown(scope, "[data-prompts]");
  const place = placeElement?.dataset.prompts;
  if (placeElement === null || !isPromptPlace(place)) {
    return NOWHERE;
  }
  const pagesElement =
    placeElement.closest<HTMLElement>("[data-prompt-pages]") ?? firstShown(placeElement, "[data-prompt-pages]");
  const state: PromptState = {
    place,
    selection: promptSelection(selected),
    pages: pagesOf(pagesElement?.dataset.promptPages),
  };
  const tabs = placeElement.closest("[data-prompt-tabs]") ?? firstShown(placeElement, "[data-prompt-tabs]");
  return tabs === null ? state : { ...state, tabs: true };
}

/** The bar: the prompts of the place, drawn as keycaps and labels; a click on one runs its command. */
export class PromptBar {
  readonly root = el("nav", "prompt-bar");
  private strings: Strings;
  private glyphs: GlyphSet;
  private prompts: readonly Prompt[] = [];
  private place: PromptPlace = "none";

  constructor(
    strings: Strings,
    glyphs: GlyphSet,
    private readonly run: (command: PromptCommand) => void,
  ) {
    this.strings = strings;
    this.glyphs = glyphs;
    this.root.dataset.layout = "band";
    // A click on a prompt keeps the selection where it is: the command acts on it.
    this.root.addEventListener("mousedown", (event) => event.preventDefault());
    this.draw();
  }

  /** The input device whose keys show. */
  get device(): GlyphSet["device"] {
    return this.glyphs.device;
  }

  /** Shows `prompts`, for `place`: in a corner while dancing, along the bottom otherwise. */
  show(prompts: readonly Prompt[], place: PromptPlace): void {
    if (samePrompts(prompts, this.prompts) && place === this.place) {
      return;
    }
    this.prompts = prompts;
    this.place = place;
    this.draw();
  }

  /** Switches the language of the labels. */
  setStrings(strings: Strings): void {
    this.strings = strings;
    this.draw();
  }

  /** Switches the glyphs, to those of the input device used last. */
  setGlyphs(glyphs: GlyphSet): void {
    this.glyphs = glyphs;
    this.draw();
  }

  private draw(): void {
    this.root.setAttribute("aria-label", this.strings.promptBarLabel);
    this.root.dataset.layout = this.place === "dance" ? "corner" : "band";
    this.root.dataset.device = this.glyphs.device;
    // A prompt whose keys the device lacks (the triggers on a keyboard) does not show.
    const shown = this.prompts.filter((prompt) => prompt.commands.every((command) => this.glyphs.has(command)));
    this.root.replaceChildren(...shown.map((prompt) => this.prompt(prompt)));
    this.root.hidden = shown.length === 0;
  }

  /** One prompt: a button with its key and label, or its two keys as buttons and its label. */
  private prompt(prompt: Prompt): HTMLElement {
    const label = this.strings.prompts[prompt.label];
    const [only] = prompt.commands;
    if (prompt.commands.length === 1 && only !== undefined) {
      const button = this.key(only, label, "prompt");
      button.append(el("span", "prompt-label", label));
      return button;
    }
    const group = el("span", "prompt");
    group.append(
      ...prompt.commands.map((command) => this.key(command, label, "prompt-key")),
      el("span", "prompt-label", label),
    );
    return group;
  }

  /**
   * The keycap of `command`: its glyph, or for a gamepad's face button a diamond of four dots, the
   * one to press filled, named by its position for assistive technologies.
   */
  private keycap(command: PromptCommand, glyph: string): HTMLElement {
    const face = this.glyphs.face(command);
    if (face === null) {
      return el("kbd", "keycap", glyph);
    }
    const keycap = el("kbd", "keycap face-button");
    keycap.dataset.face = face;
    keycap.title = glyph;
    for (const at of ["north", "east", "south", "west"]) {
      const dot = el("span", "face-dot");
      dot.dataset.at = at;
      keycap.append(dot);
    }
    return keycap;
  }

  /** A keycap button that runs `command`. */
  private key(command: PromptCommand, label: string, className: string): HTMLButtonElement {
    const glyph = this.glyphs.glyph(command);
    const button = el("button", className);
    button.type = "button";
    button.tabIndex = -1;
    button.dataset.command = command;
    button.setAttribute("aria-label", `${glyph} ${label}`);
    const shortcuts = this.glyphs.shortcuts(command);
    if (shortcuts !== "") {
      button.setAttribute("aria-keyshortcuts", shortcuts);
    }
    button.append(this.keycap(command, glyph));
    button.addEventListener("click", () => this.run(command));
    return button;
  }
}
