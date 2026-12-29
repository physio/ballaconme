// @vitest-environment happy-dom

import { beforeEach, describe, expect, it } from "vitest";

import { OPEN_PAUSE_MENU } from "../flow/pause-menu";
import { stringsFor } from "../i18n/strings";
import { EDITING_CLASS } from "./navigator";
import { PromptBar, promptSelection, readPromptState, roundPromptPlace } from "./prompt-bar";
import { gamepadGlyphs, keyboardGlyphs, promptsFor, type PromptCommand } from "./prompts";

const it_ = stringsFor("it");
const en = stringsFor("en");

beforeEach(() => {
  document.body.replaceChildren();
});

/** An element of `tag`, with `attributes`, appended to `parent`. */
function add<K extends keyof HTMLElementTagNameMap>(
  parent: HTMLElement,
  tag: K,
  attributes: Record<string, string> = {},
): HTMLElementTagNameMap[K] {
  const element = document.createElement(tag);
  for (const [name, value] of Object.entries(attributes)) {
    element.setAttribute(name, value);
  }
  parent.append(element);
  return element;
}

describe("roundPromptPlace", () => {
  const dancing = { finish: null, pause: null, stopping: false, over: false };

  it("shows the pause key while dancing", () => {
    expect(roundPromptPlace(dancing)).toBe("dance");
  });

  it("follows the pause menu, its quit question and the resume countdown", () => {
    expect(roundPromptPlace({ ...dancing, pause: OPEN_PAUSE_MENU })).toBe("pauseMenu");
    expect(roundPromptPlace({ ...dancing, pause: { kind: "menu", confirmingQuit: true } })).toBe(
      "quitQuestion",
    );
    expect(roundPromptPlace({ ...dancing, pause: { kind: "resuming", secondsLeft: 3 } })).toBe("resuming");
  });

  it("shows nothing on Fine!, once the round is over or while it stops, even paused", () => {
    expect(roundPromptPlace({ ...dancing, finish: { at: 1 } })).toBe("none");
    expect(roundPromptPlace({ ...dancing, over: true })).toBe("none");
    expect(roundPromptPlace({ ...dancing, stopping: true, pause: OPEN_PAUSE_MENU })).toBe("none");
  });
});

describe("promptSelection", () => {
  it("is on nothing without a selection", () => {
    expect(promptSelection(null)).toBe("none");
  });

  it("is on a control for a plain button", () => {
    expect(promptSelection(add(document.body, "button"))).toBe("control");
  });

  it("is on a tile inside a part with options, and on a joined card when the options separate", () => {
    const grid = add(document.body, "div", { "data-prompt-options": "" });
    expect(promptSelection(add(grid, "button"))).toBe("tile");
    const card = add(document.body, "button", { "data-prompt-options": "separate" });
    expect(promptSelection(card)).toBe("joinedCard");
  });

  it("is on a community tile, which Enter dances without options", () => {
    const grid = add(document.body, "div", { "data-prompt-options": "none" });
    expect(promptSelection(add(grid, "button"))).toBe("danceTile");
  });

  it("is on a value inside a cycler, and on the tabs inside a tab bar", () => {
    const cycler = add(document.body, "div", { "data-prompt-adjust": "value" });
    expect(promptSelection(add(cycler, "button"))).toBe("value");
    const tabs = add(document.body, "div", { "data-prompt-adjust": "tab" });
    expect(promptSelection(add(tabs, "button"))).toBe("tab");
  });

  it("tells a text field selected from one typed in, and one whose form Enter submits", () => {
    const field = add(document.body, "input", { type: "text" });
    expect(promptSelection(field)).toBe("field");
    field.classList.add(EDITING_CLASS);
    expect(promptSelection(field)).toBe("typing");
    const form = add(document.body, "form");
    const address = add(form, "input", { type: "url" });
    address.classList.add(EDITING_CLASS);
    expect(promptSelection(address)).toBe("typingForm");
  });

  it("takes a time stepper's field, selected but not typed in, for a value ← → change", () => {
    const stepper = add(document.body, "input", { type: "text", "data-prompt-adjust": "value" });
    expect(promptSelection(stepper)).toBe("value");
  });

  it("takes a checkbox for a control, not a text field", () => {
    expect(promptSelection(add(document.body, "input", { type: "checkbox" }))).toBe("control");
  });
});

describe("readPromptState", () => {
  it("shows nothing without a scope", () => {
    expect(readPromptState(null, null)).toEqual({ place: "none", selection: "none", pages: "none" });
  });

  it("reads the screen's place and pages, and what the selection is on", () => {
    const screen = add(document.body, "section", { "data-prompts": "home" });
    const library = add(screen, "div", { "data-prompt-pages": "pages" });
    const grid = add(library, "div", { "data-prompt-options": "" });
    const tile = add(grid, "button");
    expect(readPromptState(screen, tile)).toEqual({ place: "home", selection: "tile", pages: "pages" });
  });

  it("takes the innermost place around the selection: a mode inside the screen wins", () => {
    const screen = add(document.body, "section", { "data-prompts": "settings", "data-prompt-pages": "tabs" });
    const picker = add(screen, "fieldset", { "data-prompts": "join" });
    const card = add(picker, "button");
    const other = add(screen, "button");
    expect(readPromptState(screen, card)).toMatchObject({ place: "join", pages: "tabs" });
    expect(readPromptState(screen, other)).toMatchObject({ place: "settings", pages: "tabs" });
  });

  it("finds the place that shows inside the scope when nothing is selected", () => {
    const screen = add(document.body, "section");
    const hidden = add(screen, "div", { "data-prompts": "question", hidden: "" });
    add(hidden, "button");
    add(screen, "div", { "data-prompts": "lobby", "data-prompt-pages": "settings" });
    expect(readPromptState(screen, document.body)).toEqual({
      place: "lobby",
      selection: "none",
      pages: "settings",
    });
  });

  it("ignores a selection outside the scope, such as the screen behind an open dialog", () => {
    const screen = add(document.body, "section", { "data-prompts": "home" });
    const outside = add(screen, "button");
    const dialog = add(document.body, "div", { "data-prompts": "menu" });
    expect(readPromptState(dialog, outside)).toEqual({ place: "menu", selection: "none", pages: "none" });
  });

  it("shows nothing for a scope without a place, or with an unknown one", () => {
    const bare = add(document.body, "section");
    expect(readPromptState(bare, null).place).toBe("none");
    const unknown = add(document.body, "section", { "data-prompts": "somewhere" });
    expect(readPromptState(unknown, null).place).toBe("none");
  });

  it("reads the library's tabs from the screen around the selection", () => {
    const screen = add(document.body, "section", { "data-prompts": "home", "data-prompt-tabs": "" });
    const tile = add(screen, "button");
    expect(readPromptState(screen, tile)).toEqual({ place: "home", selection: "control", pages: "none", tabs: true });
    const dialog = add(screen, "div", { "data-prompts": "menu" });
    expect(readPromptState(screen, add(dialog, "button"))).toMatchObject({ place: "menu", tabs: true });
  });

  it("has no tabs where none is declared, or only on a hidden part", () => {
    const screen = add(document.body, "section", { "data-prompts": "home" });
    add(screen, "div", { "data-prompt-tabs": "", hidden: "" });
    expect(readPromptState(screen, null)).not.toHaveProperty("tabs");
  });

  it("treats an unknown page declaration as no pages", () => {
    const screen = add(document.body, "section", { "data-prompts": "home", "data-prompt-pages": "scroll" });
    expect(readPromptState(screen, null).pages).toBe("none");
  });
});

describe("PromptBar", () => {
  const glyphs = keyboardGlyphs(it_.keyNames);
  let ran: PromptCommand[];
  let bar: PromptBar;

  beforeEach(() => {
    ran = [];
    bar = new PromptBar(it_, glyphs, (command) => ran.push(command));
    document.body.append(bar.root);
  });

  /** The bar as the players read it. */
  function text(): string {
    return [...bar.root.children].map((prompt) => prompt.textContent).join(" · ");
  }

  it("is hidden until there is something to show", () => {
    expect(bar.root.hidden).toBe(true);
    expect(bar.root.getAttribute("aria-label")).toBe(it_.promptBarLabel);
    expect(bar.device).toBe("keyboard");
  });

  it("draws each prompt as its keycaps and its label, in the language of the UI", () => {
    bar.show(promptsFor({ place: "settings", selection: "value", pages: "tabs" }), "settings");
    expect(bar.root.hidden).toBe(false);
    expect(text()).toBe(
      `←→${it_.prompts.change} · ${it_.keyNames.pageUp}${it_.keyNames.pageDown}${it_.prompts.tab} · Esc${it_.prompts.back}`,
    );
    expect([...bar.root.querySelectorAll("kbd.keycap")].map((key) => key.textContent)).toEqual([
      "←",
      "→",
      it_.keyNames.pageUp,
      it_.keyNames.pageDown,
      "Esc",
    ]);
  });

  it("runs the command of a prompt clicked, one key or either of two", () => {
    bar.show(promptsFor({ place: "home", selection: "tile", pages: "pages" }), "home");
    const button = (command: string) =>
      bar.root.querySelector<HTMLButtonElement>(`button[data-command="${command}"]`)!;
    button("confirm").click();
    button("options").click();
    button("nextPage").click();
    button("previousPage").click();
    expect(ran).toEqual(["confirm", "options", "nextPage", "previousPage"]);
  });

  it("keeps the selection where it is when a prompt is pressed, and never takes it", () => {
    bar.show([{ commands: ["back"], label: "back" }], "lobby");
    const button = bar.root.querySelector("button")!;
    const press = new MouseEvent("mousedown", { bubbles: true, cancelable: true });
    button.dispatchEvent(press);
    expect(press.defaultPrevented).toBe(true);
    expect(button.tabIndex).toBe(-1);
  });

  it("tells assistive technologies the keys and what they do", () => {
    bar.show([{ commands: ["pause"], label: "pause" }], "dance");
    const button = bar.root.querySelector("button")!;
    expect(button.getAttribute("aria-label")).toBe(`${it_.keyNames.space} ${it_.prompts.pause}`);
    expect(button.getAttribute("aria-keyshortcuts")).toBe("Space Escape");
  });

  it("sits in a corner while dancing and along the bottom elsewhere", () => {
    bar.show([{ commands: ["pause"], label: "pause" }], "dance");
    expect(bar.root.dataset.layout).toBe("corner");
    bar.show([{ commands: ["pause"], label: "pause" }], "pauseMenu");
    expect(bar.root.dataset.layout).toBe("band");
  });

  it("hides again when the prompts empty", () => {
    bar.show([{ commands: ["confirm"], label: "confirm" }], "home");
    bar.show([], "none");
    expect(bar.root.hidden).toBe(true);
    expect(bar.root.children).toHaveLength(0);
  });

  it("keeps its buttons when the same prompts show again", () => {
    bar.show([{ commands: ["confirm"], label: "confirm" }], "home");
    const before = bar.root.querySelector("button");
    bar.show([{ commands: ["confirm"], label: "confirm" }], "home");
    expect(bar.root.querySelector("button")).toBe(before);
  });

  it("draws a gamepad's face buttons as a diamond, the one to press filled, and its other buttons as text", () => {
    bar.setGlyphs(gamepadGlyphs(it_.padButtons));
    bar.show(promptsFor({ place: "home", selection: "tile", pages: "pages" }), "home");
    expect(bar.root.dataset.device).toBe("gamepad");
    const keycap = (command: string) =>
      bar.root.querySelector<HTMLElement>(`[data-command="${command}"] .keycap`)!;
    expect(keycap("confirm").dataset.face).toBe("south");
    expect(keycap("options").dataset.face).toBe("west");
    expect(keycap("back").dataset.face).toBe("east");
    expect([...keycap("confirm").querySelectorAll(".face-dot")].map((dot) => (dot as HTMLElement).dataset.at)).toEqual([
      "north",
      "east",
      "south",
      "west",
    ]);
    expect(keycap("confirm").title).toBe(it_.padButtons.south);
    expect(bar.root.querySelector('[data-command="confirm"]')!.getAttribute("aria-label")).toBe(
      `${it_.padButtons.south} ${it_.prompts.dance}`,
    );
    expect([keycap("previousPage").textContent, keycap("nextPage").textContent]).toEqual(["L", "R"]);
    expect(keycap("nextPage").classList.contains("face-button")).toBe(false);
  });

  it("shows the triggers that switch the library's tabs with a gamepad only", () => {
    const prompts = promptsFor({ place: "home", selection: "tile", pages: "none", tabs: true });
    bar.show(prompts, "home");
    expect(bar.root.querySelector('[data-command="nextTab"]')).toBeNull();
    expect(text()).not.toContain(it_.prompts.dances);
    bar.setGlyphs(gamepadGlyphs(it_.padButtons));
    const keys = [...bar.root.querySelectorAll('[data-command$="Tab"] .keycap')].map((key) => key.textContent);
    expect(keys).toEqual(["L2", "R2"]);
    expect(text()).toContain(it_.prompts.dances);
    expect(bar.root.querySelector('[data-command="nextTab"]')?.hasAttribute("aria-keyshortcuts")).toBe(false);
    bar.root.querySelector<HTMLButtonElement>('[data-command="nextTab"]')?.click();
    expect(ran).toEqual(["nextTab"]);
  });

  it("hides when the device has none of the keys of its prompts", () => {
    bar.show([{ commands: ["previousTab", "nextTab"], label: "dances" }], "home");
    expect(bar.root.hidden).toBe(true);
    bar.setGlyphs(gamepadGlyphs(it_.padButtons));
    expect(bar.root.hidden).toBe(false);
  });

  it("switches back to the keyboard's keys", () => {
    bar.show([{ commands: ["confirm"], label: "confirm" }], "home");
    bar.setGlyphs(gamepadGlyphs(it_.padButtons));
    bar.setGlyphs(glyphs);
    expect(bar.root.dataset.device).toBe("keyboard");
    expect(bar.root.querySelector(".face-button")).toBeNull();
    expect(text()).toBe(`↵${it_.prompts.confirm}`);
  });

  it("switches the labels and the key names with the language", () => {
    bar.show([{ commands: ["nextPage"], label: "settings" }], "lobby");
    bar.setStrings(en);
    bar.setGlyphs(keyboardGlyphs(en.keyNames));
    expect(text()).toBe(`${en.keyNames.pageDown}${en.prompts.settings}`);
    expect(bar.root.getAttribute("aria-label")).toBe(en.promptBarLabel);
  });
});
