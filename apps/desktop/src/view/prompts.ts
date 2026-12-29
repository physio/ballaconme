/**
 * The prompt bar's model (ADR 0025), as pure functions: which **prompts** ("↵ Conferma",
 * "Esc Indietro", "PagSu PagGiù Scheda") the players see for where they are and what the
 * selection is on, and the glyph of each key.
 *
 * A prompt is a navigation command (ADR 0021), or one of the two commands the screens add to them
 * (pausing a round, submitting the field typed in), with a label. The prompts are worked out from
 * the same state that decides what the keys do: the place (a screen, its dialog or its mode, as
 * the screen declares it) and the kind of element selected. The bar draws them with the glyphs of
 * the input device used last: the keyboard's keys, or a gamepad's buttons (ADR 0026).
 */

import type { InputDevice } from "../input/input-device";
import type { NavigationCommand } from "./navigation";

/**
 * What a prompt asks for: a navigation command, pausing the round (Space or Escape while dancing),
 * or submitting the form of the text field typed in (Enter in the video's address).
 */
export type PromptCommand = NavigationCommand | "pause" | "submit";

/** What a prompt says it does, one word or two, in the language of the UI (`Strings.prompts`). */
export const PROMPT_LABELS = [
  "confirm",
  "dance",
  "next",
  "type",
  "submit",
  "done",
  "change",
  "options",
  "separate",
  "page",
  "tab",
  "settings",
  "back",
  "cancel",
  "close",
  "no",
  "resume",
  "menu",
  "skip",
  "library",
  "dances",
  "pause",
] as const;

/** A label of a prompt. */
export type PromptLabel = (typeof PROMPT_LABELS)[number];

/** One prompt of the bar: its keys, each one a command, and what they do. */
export interface Prompt {
  /** One key, or two that do the same thing both ways (PageUp PageDown, ← →). */
  readonly commands: readonly PromptCommand[];
  readonly label: PromptLabel;
}

/**
 * Where the players are, as far as the keys are concerned: a screen, a dialog over it, or a mode
 * of it. Screens declare theirs with `data-prompts`; the round screen's come from the flow.
 */
export const PROMPT_PLACES = [
  /** The home screen: the address field and the library grid. Back opens the game menu. */
  "home",
  /** The preparation: back asks to cancel it. */
  "preparing",
  /** The lobby: PageDown opens the dance settings, back asks to go back to the library. */
  "lobby",
  /** The settings screen: PageUp and PageDown switch tabs, back goes to the lobby. */
  "settings",
  /** Picking the cards of the same person: back cancels the picking. */
  "join",
  /** A question with a safe answer: back says no. */
  "question",
  /** A menu over the screen, such as a tile's options: back closes it. */
  "menu",
  /** The countdown and the dance: only the pause key. */
  "dance",
  /** The pause menu: back resumes. */
  "pauseMenu",
  /** The question before quitting a round: back says no. */
  "quitQuestion",
  /** The resume countdown: back goes back to the pause menu. */
  "resuming",
  /** The results sequence: Enter moves on a step, back skips to the results menu. */
  "resultsSequence",
  /** The results menu: back goes to the library. */
  "resultsMenu",
  /** The download of an update of the app (ADR 0031): back cancels it. */
  "updating",
  /** Nowhere the keys do anything: "Fine!", a round stopping. The bar hides. */
  "none",
] as const;

/** A place of the prompts. */
export type PromptPlace = (typeof PROMPT_PLACES)[number];

/** Whether `value` names a place of the prompts. */
export function isPromptPlace(value: unknown): value is PromptPlace {
  return (PROMPT_PLACES as readonly unknown[]).includes(value);
}

/**
 * What the selection is on, for the keys: nothing; a button or anything else Enter presses; a
 * library tile (Enter dances it, O opens its options); a community tile (Enter dances it, no
 * options); a candidate card joined from several parts
 * (O separates it); a value ← → change (a cycler, a time stepper); a tab bar (← → switch tabs); a
 * text field selected but not typed in; a text field typed in, where Enter stops typing; or one
 * whose form Enter submits (the video's address).
 */
export type PromptSelection =
  | "none"
  | "control"
  | "tile"
  | "danceTile"
  | "joinedCard"
  | "value"
  | "tab"
  | "field"
  | "typing"
  | "typingForm";

/**
 * What PageUp and PageDown do in a place: nothing, flip pages (the library grid), switch tabs (the
 * settings screen) or open the dance settings (PageDown in the lobby).
 */
export type PromptPages = "none" | "pages" | "tabs" | "settings";

/** Everything the prompts depend on. */
export interface PromptState {
  readonly place: PromptPlace;
  readonly selection: PromptSelection;
  readonly pages: PromptPages;
  /**
   * Whether the library's tabs show ("I miei balli", "Dai colleghi"; ADR 0033), which a gamepad's
   * triggers switch from anywhere on the home screen. Absent: no tabs.
   */
  readonly tabs?: boolean;
}

/** What back does in each place, or `null` where it does nothing worth a prompt. */
const BACK: Readonly<Record<PromptPlace, PromptLabel | null>> = {
  home: "menu",
  preparing: "cancel",
  lobby: "back",
  settings: "back",
  join: "cancel",
  question: "no",
  menu: "close",
  dance: null,
  pauseMenu: "resume",
  quitQuestion: "no",
  resuming: "menu",
  resultsSequence: "skip",
  resultsMenu: "library",
  updating: "cancel",
  none: null,
};

/** The places whose pages (or tabs) PageUp and PageDown switch. Dialogs and modes have none. */
const PAGED: ReadonlySet<PromptPlace> = new Set(["home", "lobby", "settings"]);

/**
 * The prompts of `state`, in the order of the bar: the confirm key (or the value's ← →), the
 * options, the pages, then back. Only keys that do something there are prompted, so that the bar
 * never promises what a key does not do:
 * - while typing, only Enter (stops typing, or submits the address) and Escape (stops typing);
 * - while dancing, only the pause key; during the resume countdown, only back to the menu;
 * - nothing at all on "Fine!" or while a round stops;
 * - Enter where the selection is on something it presses, labelled for what it does (a tile
 *   dances, a text field starts typing, the results sequence moves on);
 * - ← → on a value or a tab bar, O on a tile or a joined candidate card (but while picking the
 *   cards to join), PageUp/PageDown on a screen with pages or tabs;
 * - Escape where back goes somewhere, labelled with where.
 */
export function promptsFor(state: PromptState): Prompt[] {
  const { place, selection } = state;
  if (place === "none") {
    return [];
  }
  if (place === "dance") {
    return [{ commands: ["pause"], label: "pause" }];
  }
  if (place === "resuming") {
    // Counting down to resume: the pause keys go back to the menu, nothing else does anything.
    return [{ commands: ["back"], label: "menu" }];
  }
  if (selection === "typing") {
    return [{ commands: ["confirm"], label: "done" }];
  }
  if (selection === "typingForm") {
    return [
      { commands: ["submit"], label: "submit" },
      { commands: ["back"], label: "done" },
    ];
  }
  const prompts: Prompt[] = [];
  switch (selection) {
    case "control":
      prompts.push({ commands: ["confirm"], label: place === "resultsSequence" ? "next" : "confirm" });
      break;
    case "tile":
      prompts.push({ commands: ["confirm"], label: "dance" }, { commands: ["options"], label: "options" });
      break;
    case "danceTile":
      prompts.push({ commands: ["confirm"], label: "dance" });
      break;
    case "joinedCard":
      prompts.push({ commands: ["confirm"], label: "confirm" });
      if (place !== "join") {
        // While picking the cards to join, nothing separates.
        prompts.push({ commands: ["options"], label: "separate" });
      }
      break;
    case "field":
      prompts.push({ commands: ["confirm"], label: "type" });
      break;
    case "value":
      prompts.push({ commands: ["left", "right"], label: "change" });
      break;
    case "tab":
      prompts.push({ commands: ["left", "right"], label: "tab" });
      break;
    case "none":
      break;
  }
  if (PAGED.has(place)) {
    const pages = pagePrompt(state.pages, selection);
    if (pages !== null) {
      prompts.push(pages);
    }
  }
  if (place === "home" && state.tabs === true) {
    // The triggers switch the library's tabs: only a gamepad has them (`GlyphSet.has`).
    prompts.push({ commands: ["previousTab", "nextTab"], label: "dances" });
  }
  const back = BACK[place];
  if (back !== null) {
    prompts.push({ commands: ["back"], label: back });
  }
  return prompts;
}

/** The prompt of PageUp and PageDown, if they do something; none for tabs on the tab bar itself. */
function pagePrompt(pages: PromptPages, selection: PromptSelection): Prompt | null {
  switch (pages) {
    case "pages":
      return { commands: ["previousPage", "nextPage"], label: "page" };
    case "tabs":
      // On the tab bar, ← → already say it.
      return selection === "tab" ? null : { commands: ["previousPage", "nextPage"], label: "tab" };
    case "settings":
      return { commands: ["nextPage"], label: "settings" };
    case "none":
      return null;
  }
}

/** Whether two lists of prompts say the same, so that the bar is drawn again only when they differ. */
export function samePrompts(a: readonly Prompt[], b: readonly Prompt[]): boolean {
  return (
    a.length === b.length &&
    a.every(
      (prompt, index) =>
        prompt.label === b[index]?.label &&
        prompt.commands.length === b[index].commands.length &&
        prompt.commands.every((command, at) => command === b[index]?.commands[at]),
    )
  );
}

/** A gamepad's face button, by its position in the diamond: bottom, right or left. */
export type FaceButton = "south" | "east" | "west";

/** How the keys (or buttons) of one input device are drawn on the bar's keycaps. */
export interface GlyphSet {
  readonly device: InputDevice;
  /**
   * The keycap of `command`: "↵", "Esc", "PagGiù" on a keyboard; "L", "Start" on a gamepad. For a
   * face button, the name of its position ("pulsante in basso"), for assistive technologies: the
   * keycap draws it (`face`).
   */
  glyph(command: PromptCommand): string;
  /** The face button of `command`, drawn as a diamond of four dots with its own filled; else `null`. */
  face(command: PromptCommand): FaceButton | null;
  /** Every key that gives `command`, for assistive technologies (`aria-keyshortcuts`). */
  shortcuts(command: PromptCommand): string;
  /** Whether the device has a key for `command`: a keyboard has no triggers. */
  has(command: PromptCommand): boolean;
}

/** The names of the keyboard keys that differ between languages. */
export interface KeyboardKeyNames {
  readonly pageUp: string;
  readonly pageDown: string;
  readonly space: string;
}

/** The keycap of each command on a keyboard, but those named per language. */
const KEYBOARD: Readonly<
  Record<Exclude<PromptCommand, "previousPage" | "nextPage" | "previousTab" | "nextTab" | "pause">, string>
> = {
  up: "↑",
  down: "↓",
  left: "←",
  right: "→",
  confirm: "↵",
  submit: "↵",
  back: "Esc",
  options: "O",
  next: "Tab",
  previous: "⇧ Tab",
};

/** The keys of each command on a keyboard, as `aria-keyshortcuts` names them. */
const KEYBOARD_SHORTCUTS: Readonly<Record<PromptCommand, string>> = {
  up: "ArrowUp",
  down: "ArrowDown",
  left: "ArrowLeft",
  right: "ArrowRight",
  confirm: "Enter Space",
  submit: "Enter",
  back: "Escape Backspace",
  previousPage: "PageUp",
  nextPage: "PageDown",
  previousTab: "",
  nextTab: "",
  options: "O ContextMenu",
  next: "Tab",
  previous: "Shift+Tab",
  pause: "Space Escape",
};

/**
 * The keyboard's glyphs: arrows, "↵" for Enter (Space confirms too), "Esc" for back (Backspace
 * too), "O" for the options, and PageUp, PageDown and Space as the language names them.
 */
export function keyboardGlyphs(names: KeyboardKeyNames): GlyphSet {
  return {
    device: "keyboard",
    glyph(command) {
      switch (command) {
        case "previousPage":
          return names.pageUp;
        case "nextPage":
          return names.pageDown;
        case "pause":
          return names.space;
        case "previousTab":
        case "nextTab":
          // No key: the arrows reach the tab bar instead.
          return "";
        default:
          return KEYBOARD[command];
      }
    },
    face: () => null,
    shortcuts: (command) => KEYBOARD_SHORTCUTS[command],
    has: (command) => command !== "previousTab" && command !== "nextTab",
  };
}

/** The names of a gamepad's face buttons by position, in the language of the UI. */
export type GamepadButtonNames = Readonly<Record<FaceButton, string>>;

/**
 * The face button of each command on a gamepad, after the standard layout's buttons
 * (`input/gamepad-mapping.ts`): the bottom one confirms, the right one goes back, the left one
 * opens the options.
 */
const FACE: Partial<Readonly<Record<PromptCommand, FaceButton>>> = {
  confirm: "south",
  submit: "south",
  back: "east",
  options: "west",
};

/**
 * The keycap of the other commands on a gamepad: the D-pad's arrows, "L" and "R" for the left and
 * right shoulder buttons, which switch pages, "L2" and "R2" for the triggers, which switch the
 * library's tabs, and Start, which pauses a round. Tab and Shift+Tab have no button: they keep the
 * keyboard's names.
 */
const GAMEPAD: Readonly<Record<Exclude<PromptCommand, "confirm" | "submit" | "back" | "options">, string>> = {
  up: "↑",
  down: "↓",
  left: "←",
  right: "→",
  previousPage: "L",
  nextPage: "R",
  previousTab: "L2",
  nextTab: "R2",
  pause: "Start",
  next: "Tab",
  previous: "⇧ Tab",
};

/**
 * A gamepad's glyphs (ADR 0026): its buttons by position, never by a brand's letters or symbols.
 * The keyboard's keys still work while a gamepad is used, so assistive technologies are told the
 * same keys as on a keyboard.
 */
export function gamepadGlyphs(names: GamepadButtonNames): GlyphSet {
  return {
    device: "gamepad",
    glyph(command) {
      const face = FACE[command];
      if (face !== undefined) {
        return names[face];
      }
      return GAMEPAD[command as keyof typeof GAMEPAD];
    },
    face: (command) => FACE[command] ?? null,
    shortcuts: (command) => KEYBOARD_SHORTCUTS[command],
    has: () => true,
  };
}

/** The glyphs of `device`: the keyboard's keys, or the gamepad's buttons, as the language names them. */
export function glyphsFor(
  device: InputDevice,
  names: { readonly keyNames: KeyboardKeyNames; readonly padButtons: GamepadButtonNames },
): GlyphSet {
  return device === "gamepad" ? gamepadGlyphs(names.padButtons) : keyboardGlyphs(names.keyNames);
}
