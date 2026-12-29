// @vitest-environment happy-dom

import { beforeEach, describe, expect, it } from "vitest";

import type { Box } from "./navigation";
import {
  BACK_EVENT,
  EDITING_CLASS,
  MOVE_EVENT,
  Navigator,
  OPTIONS_EVENT,
  PAGE_EVENT,
  TAB_EVENT,
  isTextField,
  onAdjust,
  onBack,
  onMove,
  onOptions,
  onPage,
  onTab,
} from "./navigator";

/** Where each element is: tests place them by hand, since happy-dom lays nothing out. */
let boxes: Map<Element, Box>;
let root: HTMLElement;
let screen: HTMLElement;
let navigator: Navigator;

function place<E extends HTMLElement>(element: E, left: number, top: number, width = 100, height = 40): E {
  boxes.set(element, { left, top, width, height });
  return element;
}

function button(text: string, left: number, top: number): HTMLButtonElement {
  const element = document.createElement("button");
  element.type = "button";
  element.textContent = text;
  return place(element, left, top);
}

function textInput(left: number, top: number): HTMLInputElement {
  const input = document.createElement("input");
  input.type = "text";
  return place(input, left, top, 300);
}

function key(name: string, init: KeyboardEventInit = {}): KeyboardEvent {
  return new KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true, ...init });
}

function press(name: string, init: KeyboardEventInit = {}): { handled: boolean; event: KeyboardEvent } {
  const event = key(name, init);
  return { handled: navigator.handleKey(event), event };
}

function active(): string {
  return (document.activeElement as HTMLElement | null)?.textContent ?? "";
}

beforeEach(() => {
  boxes = new Map();
  root = document.createElement("main");
  screen = document.createElement("section");
  root.append(screen);
  document.body.replaceChildren(root);
  navigator = new Navigator({
    root,
    screen: () => screen,
    measure: (element) => boxes.get(element) ?? { left: 0, top: 0, width: 0, height: 0 },
  });
});

describe("the arrow keys", () => {
  it("moves selection to the nearest button on the right, and back left", () => {
    const [a, b, c] = [button("A", 0, 0), button("B", 120, 0), button("C", 240, 0)];
    screen.append(a, b, c);
    a.focus();
    expect(press("ArrowRight").handled).toBe(true);
    expect(active()).toBe("B");
    press("ArrowRight");
    expect(active()).toBe("C");
    press("ArrowLeft");
    expect(active()).toBe("B");
  });

  it("follows the layout, not the page's order", () => {
    // "Copia link" comes first in the page, below and left of "Balla".
    const link = button("Copia link", 0, 80);
    const dance = button("Balla", 300, 20);
    const next = button("Balla 2", 300, 140);
    screen.append(link, dance, next);
    dance.focus();
    press("ArrowDown");
    expect(active()).toBe("Balla 2");
    press("ArrowUp");
    press("ArrowLeft");
    expect(active()).toBe("Copia link");
  });

  it("selects the default first when nothing is selected, without moving past it", () => {
    const first = button("First", 0, 0);
    const primary = button("Primary", 0, 60);
    primary.dataset.navDefault = "";
    screen.append(first, primary);
    expect(press("ArrowUp").handled).toBe(true);
    expect(active()).toBe("Primary");
  });

  it("selects the first element in reading order when there is no default", () => {
    screen.append(button("Below", 0, 100), button("Top right", 200, 0), button("Top left", 0, 0));
    press("ArrowDown");
    expect(active()).toBe("Top left");
  });

  it("does nothing on an empty screen, and lets the page have the key", () => {
    expect(press("ArrowDown").handled).toBe(false);
    expect(press("Enter").handled).toBe(false);
    expect(press("Tab").handled).toBe(false);
  });

  it("stays on a single element", () => {
    const only = button("Only", 0, 0);
    screen.append(only);
    only.focus();
    expect(press("ArrowRight").handled).toBe(true);
    expect(document.activeElement).toBe(only);
  });

  it("skips disabled, hidden, folded and skipped elements", () => {
    const from = button("From", 0, 0);
    const disabled = button("Disabled", 120, 0);
    disabled.disabled = true;
    const hidden = button("Hidden", 240, 0);
    const wrapper = document.createElement("div");
    wrapper.hidden = true;
    wrapper.append(hidden);
    const details = document.createElement("details");
    const summary = place(document.createElement("summary"), 360, 0);
    summary.textContent = "More";
    const folded = button("Folded", 480, 0);
    details.append(summary, folded);
    const skipped = button("Skipped", 600, 0);
    skipped.dataset.navSkip = "";
    const unmeasured = document.createElement("button");
    unmeasured.textContent = "Not laid out";
    const target = button("Target", 720, 0);
    screen.append(from, disabled, wrapper, details, skipped, unmeasured, target);
    from.focus();
    press("ArrowRight");
    expect(active()).toBe("More");
    press("ArrowRight");
    expect(active()).toBe("Target");
    details.open = true;
    press("ArrowLeft");
    expect(active()).toBe("Folded");
  });

  it("wraps around inside a menu marked for it", () => {
    const menu = document.createElement("div");
    menu.dataset.navWrap = "";
    const items = [button("One", 0, 0), button("Two", 0, 60), button("Three", 0, 120)];
    menu.append(...items);
    screen.append(menu);
    items[2]!.focus();
    press("ArrowDown");
    expect(active()).toBe("One");
    press("ArrowUp");
    expect(active()).toBe("Three");
  });

  it("does not wrap around on a screen, outside menus and grids", () => {
    const items = [button("One", 0, 0), button("Two", 0, 60)];
    screen.append(...items);
    items[1]!.focus();
    expect(press("ArrowDown").handled).toBe(true);
    expect(active()).toBe("Two");
  });

  it("selects the label's control for a hidden radio button, measured by its label", () => {
    const label = place(document.createElement("label"), 120, 0);
    const radio = document.createElement("input");
    radio.type = "radio";
    radio.name = "players";
    label.append(radio);
    const from = button("From", 0, 0);
    screen.append(from, label);
    from.focus();
    press("ArrowRight");
    expect(document.activeElement).toBe(radio);
    expect(radio.checked).toBe(false);
  });
});

describe("a bar stuck to the bottom of a scrolling screen", () => {
  function setup(): { above: HTMLButtonElement; start: HTMLButtonElement } {
    // "Behind" scrolls behind the bar, further down than the bar on screen.
    const above = button("Above", 0, 100);
    const behind = button("Behind", 0, 700);
    const bar = document.createElement("div");
    bar.dataset.navSticky = "";
    const start = button("Start", 0, 600);
    bar.append(start);
    screen.append(above, behind, bar);
    return { above, start };
  }

  it("is reached from the content only when nothing else lies that way", () => {
    const { above } = setup();
    above.focus();
    press("ArrowDown");
    expect(active()).toBe("Behind");
    boxes.set(document.activeElement!, { left: 0, top: 500, width: 100, height: 40 });
    press("ArrowDown");
    expect(active()).toBe("Start");
  });

  it("is left only upwards, never into what scrolls behind it", () => {
    const { start } = setup();
    start.focus();
    press("ArrowDown");
    expect(active()).toBe("Start");
    press("ArrowUp");
    expect(active()).toBe("Above");
  });

  it("comes last for Tab", () => {
    const { above } = setup();
    above.focus();
    press("Tab");
    expect(active()).toBe("Behind");
    press("Tab");
    expect(active()).toBe("Start");
  });
});

describe("the edges of a screen", () => {
  it("scroll the screen to its top or bottom when nothing lies further that way", () => {
    const tops: number[] = [];
    screen.scrollTo = ((options: ScrollToOptions) => tops.push(options.top ?? Number.NaN)) as typeof screen.scrollTo;
    const only = button("Only", 0, 0);
    screen.append(only);
    only.focus();
    press("ArrowUp");
    press("ArrowDown");
    press("ArrowLeft");
    expect(tops).toEqual([0, screen.scrollHeight]);
  });
});

describe("dialogs and menus", () => {
  it("keeps the selection inside the dialog on show, wrapping around", () => {
    const outside = button("Outside", 0, 200);
    const dialog = document.createElement("div");
    dialog.dataset.navScope = "";
    const yes = button("Yes", 0, 0);
    const no = button("No", 120, 0);
    no.dataset.navDefault = "";
    dialog.append(yes, no);
    screen.append(outside, dialog);
    expect(navigator.scope()).toBe(dialog);
    press("ArrowDown");
    expect(active()).toBe("No");
    press("ArrowDown");
    expect(active()).toBe("No");
    press("ArrowRight");
    expect(active()).toBe("Yes");
    press("Tab");
    expect(active()).toBe("No");
    press("Tab");
    expect(active()).toBe("Yes");
  });

  it("goes back to the screen once the dialog hides", () => {
    const dialog = document.createElement("div");
    dialog.dataset.navScope = "";
    dialog.hidden = true;
    screen.append(dialog);
    expect(navigator.scope()).toBe(screen);
  });
});

describe("confirming", () => {
  it("presses the selected button with Enter and Space", () => {
    let presses = 0;
    const go = button("Go", 0, 0);
    go.addEventListener("click", () => (presses += 1));
    screen.append(go);
    go.focus();
    const enter = press("Enter");
    expect(enter.handled).toBe(true);
    expect(enter.event.defaultPrevented).toBe(true);
    press(" ");
    expect(presses).toBe(2);
  });

  it("presses nothing on a held-down Enter", () => {
    let presses = 0;
    const go = button("Go", 0, 0);
    go.addEventListener("click", () => (presses += 1));
    screen.append(go);
    go.focus();
    expect(press("Enter", { repeat: true }).handled).toBe(true);
    expect(presses).toBe(0);
  });

  it("only selects the default when nothing is selected: a stray Enter presses nothing", () => {
    let presses = 0;
    const go = button("Go", 0, 0);
    go.addEventListener("click", () => (presses += 1));
    screen.append(go);
    expect(press("Enter").handled).toBe(true);
    expect(presses).toBe(0);
    expect(active()).toBe("Go");
  });

  it("chooses the selected radio button and toggles a switch", () => {
    const radio = document.createElement("input");
    radio.type = "radio";
    const toggle = document.createElement("input");
    toggle.type = "checkbox";
    const labels = [radio, toggle].map((input, at) => {
      const label = place(document.createElement("label"), at * 120, 0);
      label.append(input);
      return label;
    });
    screen.append(...labels);
    radio.focus();
    press("Enter");
    expect(radio.checked).toBe(true);
    toggle.focus();
    press(" ");
    expect(toggle.checked).toBe(true);
    press(" ");
    expect(toggle.checked).toBe(false);
  });

  it("opens a drop-down's picker", () => {
    const select = place(document.createElement("select"), 0, 0);
    let opened = 0;
    select.showPicker = () => {
      opened += 1;
    };
    screen.append(select);
    select.focus();
    expect(press("Enter").handled).toBe(true);
    expect(opened).toBe(1);
  });

  it("still takes Enter when a drop-down cannot open its picker", () => {
    const select = place(document.createElement("select"), 0, 0);
    select.showPicker = () => {
      throw new Error("not allowed");
    };
    screen.append(select);
    select.focus();
    expect(press("Enter").handled).toBe(true);
  });
});

describe("text fields", () => {
  it("are selected without typing, and the arrows move on", () => {
    const field = textInput(0, 0);
    const right = button("Right", 400, 0);
    screen.append(field, right);
    field.focus();
    expect(field.classList.contains(EDITING_CLASS)).toBe(false);
    press("ArrowRight");
    expect(active()).toBe("Right");
  });

  it("start typing with Enter, and stop with Escape, keeping the text", () => {
    const field = textInput(0, 0);
    screen.append(field);
    field.focus();
    press("Enter");
    expect(field.classList.contains(EDITING_CLASS)).toBe(true);
    // ← → move the caret now.
    expect(press("ArrowLeft").handled).toBe(false);
    field.value = "Anna";
    expect(press("Escape").handled).toBe(true);
    expect(field.classList.contains(EDITING_CLASS)).toBe(false);
    expect(field.value).toBe("Anna");
    expect(document.activeElement).toBe(field);
  });

  it("go back with a second Escape", () => {
    const field = textInput(0, 0);
    screen.append(field);
    let backs = 0;
    onBack(screen, () => {
      backs += 1;
      return true;
    });
    field.focus();
    press("Enter");
    press("Escape");
    expect(backs).toBe(0);
    press("Escape");
    expect(backs).toBe(1);
  });

  it("start typing with any text typed or pasted, and with a click", () => {
    const field = textInput(0, 0);
    screen.append(field);
    field.focus();
    field.dispatchEvent(new Event("input", { bubbles: true }));
    expect(field.classList.contains(EDITING_CLASS)).toBe(true);
    field.blur();
    expect(field.classList.contains(EDITING_CLASS)).toBe(false);
    field.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
    expect(field.classList.contains(EDITING_CLASS)).toBe(true);
  });

  it("are left with the up and down arrows while typing", () => {
    const field = textInput(0, 0);
    const below = button("Below", 0, 60);
    screen.append(field, below);
    field.focus();
    press("Enter");
    press("ArrowDown");
    expect(active()).toBe("Below");
    expect(field.classList.contains(EDITING_CLASS)).toBe(false);
  });

  it("keep Backspace for deleting text, never for going back", () => {
    const field = textInput(0, 0);
    screen.append(field);
    let backs = 0;
    onBack(screen, () => {
      backs += 1;
      return true;
    });
    field.focus();
    expect(press("Backspace").handled).toBe(false);
    press("Enter");
    expect(press("Backspace").handled).toBe(false);
    expect(backs).toBe(0);
  });

  it("let Enter submit their form while typing", () => {
    const form = document.createElement("form");
    const field = textInput(0, 0);
    form.append(field);
    screen.append(form);
    field.focus();
    press("Enter");
    expect(press("Enter").handled).toBe(false);
  });

  it("tells text fields from read-only ones and other inputs", () => {
    const text = document.createElement("input");
    const url = document.createElement("input");
    url.type = "url";
    const readOnly = document.createElement("input");
    readOnly.readOnly = true;
    const radio = document.createElement("input");
    radio.type = "radio";
    expect(isTextField(text)).toBe(true);
    expect(isTextField(url)).toBe(true);
    expect(isTextField(document.createElement("textarea"))).toBe(true);
    expect(isTextField(readOnly)).toBe(false);
    expect(isTextField(radio)).toBe(false);
    expect(isTextField(document.createElement("button"))).toBe(false);
    expect(isTextField(null)).toBe(false);
  });
});

describe("going back", () => {
  it("asks the innermost part that can go back, then the screen", () => {
    const calls: string[] = [];
    const mode = document.createElement("div");
    const inner = button("Inner", 0, 0);
    mode.append(inner);
    screen.append(mode);
    let inMode = true;
    onBack(mode, () => {
      calls.push("mode");
      const was = inMode;
      inMode = false;
      return was;
    });
    onBack(screen, () => {
      calls.push("screen");
      return true;
    });
    inner.focus();
    press("Escape");
    press("Backspace");
    expect(calls).toEqual(["mode", "mode", "screen"]);
  });

  it("goes back from the screen when nothing is selected", () => {
    let backs = 0;
    onBack(screen, () => {
      backs += 1;
      return true;
    });
    expect(press("Escape").handled).toBe(true);
    expect(backs).toBe(1);
  });

  it("does nothing where nothing goes back, and lets the page have the key", () => {
    const only = button("Only", 0, 0);
    screen.append(only);
    only.focus();
    const escape = press("Escape");
    expect(escape.handled).toBe(false);
    expect(escape.event.defaultPrevented).toBe(false);
  });

  it("stops listening when asked", () => {
    let backs = 0;
    const stop = onBack(screen, () => {
      backs += 1;
      return true;
    });
    stop();
    expect(press("Escape").handled).toBe(false);
    expect(backs).toBe(0);
  });

  it("does nothing without a screen", () => {
    const lone = new Navigator({ root, screen: () => null });
    expect(lone.run("back")).toBe(false);
    expect(lone.run("down")).toBe(false);
    expect(lone.run("confirm")).toBe(false);
    expect(lone.scope()).toBeNull();
  });
});

describe("pages", () => {
  it("asks for the previous and next page", () => {
    const steps: unknown[] = [];
    screen.addEventListener(PAGE_EVENT, (event) => {
      steps.push((event as CustomEvent).detail);
      event.preventDefault();
    });
    expect(press("PageDown").handled).toBe(true);
    expect(press("PageUp").handled).toBe(true);
    expect(steps).toEqual([1, -1]);
  });

  it("lets the page scroll where there are no pages", () => {
    expect(press("PageDown").handled).toBe(false);
  });

  it("switches pages through onPage, the innermost part first", () => {
    const panel = document.createElement("div");
    const inside = button("Inside", 0, 0);
    panel.append(inside);
    screen.append(panel);
    inside.focus();
    const outer: number[] = [];
    const inner: number[] = [];
    onPage(screen, (step) => {
      outer.push(step);
      return true;
    });
    onPage(panel, (step) => {
      inner.push(step);
      return step === 1;
    });
    expect(press("PageDown").handled).toBe(true);
    expect(press("PageUp").handled).toBe(true);
    expect(inner).toEqual([1, -1]);
    // The panel only pages forward: back, the screen does.
    expect(outer).toEqual([-1]);
  });

  it("ignores a page event without a step", () => {
    let calls = 0;
    onPage(screen, () => {
      calls += 1;
      return true;
    });
    const event = new CustomEvent(PAGE_EVENT, { bubbles: true, cancelable: true, detail: 0 });
    screen.dispatchEvent(event);
    expect(calls).toBe(0);
    expect(event.defaultPrevented).toBe(false);
  });

  it("stops listening to pages when asked", () => {
    const stop = onPage(screen, () => true);
    stop();
    expect(press("PageDown").handled).toBe(false);
  });
});

describe("the library's tabs", () => {
  it("switch through onTab with a gamepad's triggers, from the selection", () => {
    const inside = button("Inside", 0, 0);
    screen.append(inside);
    inside.focus();
    const steps: number[] = [];
    onTab(screen, (step) => {
      steps.push(step);
      return true;
    });
    expect(navigator.run("nextTab")).toBe(true);
    expect(navigator.run("previousTab")).toBe(true);
    expect(steps).toEqual([1, -1]);
  });

  it("do nothing where no part has tabs, and never flip pages", () => {
    const pages: number[] = [];
    onPage(screen, (step) => {
      pages.push(step);
      return true;
    });
    expect(navigator.run("nextTab")).toBe(false);
    expect(pages).toEqual([]);
  });

  it("ignore a tab event without a step", () => {
    let calls = 0;
    onTab(screen, () => {
      calls += 1;
      return true;
    });
    const event = new CustomEvent(TAB_EVENT, { bubbles: true, cancelable: true, detail: "next" });
    screen.dispatchEvent(event);
    expect(calls).toBe(0);
  });
});

describe("a part that moves the selection itself", () => {
  it("takes every arrow before the nearest element is looked for", () => {
    const grid = document.createElement("div");
    const [a, b, c] = [button("A", 0, 0), button("B", 120, 0), button("C", 240, 0)];
    grid.append(a, b, c);
    screen.append(grid);
    const asked: string[] = [];
    onMove(grid, (direction) => {
      asked.push(direction);
      c.focus();
      return true;
    });
    a.focus();
    expect(press("ArrowRight").handled).toBe(true);
    expect(active()).toBe("C");
    press("ArrowDown");
    press("ArrowUp");
    press("ArrowLeft");
    expect(asked).toEqual(["right", "down", "up", "left"]);
  });

  it("lets the selection move to the nearest element when the part does not move it", () => {
    const grid = document.createElement("div");
    const tile = button("Tile", 0, 100);
    grid.append(tile);
    const above = button("Above", 0, 0);
    screen.append(above, grid);
    onMove(grid, () => false);
    tile.focus();
    expect(press("ArrowUp").handled).toBe(true);
    expect(active()).toBe("Above");
  });

  it("is asked after the value the selection is on, which keeps ← and → first", () => {
    const value = button("Value", 0, 0);
    screen.append(value, button("Next", 120, 0));
    const order: string[] = [];
    onAdjust(value, () => {
      order.push("adjust");
      return true;
    });
    onMove(screen, () => {
      order.push("move");
      return true;
    });
    value.focus();
    press("ArrowRight");
    press("ArrowDown");
    expect(order).toEqual(["adjust", "move"]);
  });

  it("ignores a move event without a direction, and stops listening when asked", () => {
    let calls = 0;
    const stop = onMove(screen, () => {
      calls += 1;
      return true;
    });
    const event = new CustomEvent(MOVE_EVENT, { bubbles: true, cancelable: true, detail: "sideways" });
    screen.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(false);
    stop();
    const a = button("A", 0, 0);
    screen.append(a, button("B", 120, 0));
    a.focus();
    press("ArrowRight");
    expect(calls).toBe(0);
    expect(active()).toBe("B");
  });
});

describe("options", () => {
  it("opens the options of the selection with O and the context-menu key", () => {
    const tile = button("Tile", 0, 0);
    screen.append(tile);
    tile.focus();
    let opened = 0;
    onOptions(tile, () => {
      opened += 1;
      return true;
    });
    expect(press("o").handled).toBe(true);
    expect(press("ContextMenu").handled).toBe(true);
    expect(opened).toBe(2);
  });

  it("asks the innermost part first, then the parts around it", () => {
    const panel = document.createElement("div");
    const inside = button("Inside", 0, 0);
    panel.append(inside);
    screen.append(panel);
    inside.focus();
    const asked: string[] = [];
    onOptions(screen, () => {
      asked.push("screen");
      return true;
    });
    onOptions(panel, () => {
      asked.push("panel");
      return false;
    });
    expect(press("o").handled).toBe(true);
    expect(asked).toEqual(["panel", "screen"]);
  });

  it("does nothing where nothing has options, and lets the page have the key", () => {
    const a = button("A", 0, 0);
    screen.append(a);
    a.focus();
    const { handled, event } = press("o");
    expect(handled).toBe(false);
    expect(event.defaultPrevented).toBe(false);
  });

  it("leaves O to a text field, where it is typed", () => {
    const field = textInput(0, 0);
    screen.append(field);
    let opened = 0;
    onOptions(screen, () => {
      opened += 1;
      return true;
    });
    field.focus();
    expect(press("o").handled).toBe(false);
    expect(opened).toBe(0);
  });

  it("is sent from the selection and stops listening when asked", () => {
    const a = button("A", 0, 0);
    screen.append(a);
    a.focus();
    const targets: EventTarget[] = [];
    screen.addEventListener(OPTIONS_EVENT, (event) => targets.push(event.target!));
    const stop = onOptions(screen, () => true);
    press("o");
    expect(targets).toEqual([a]);
    stop();
    expect(press("o").handled).toBe(false);
  });
});

describe("values changed with the left and right arrows", () => {
  it("lets the selected value take left and right, keeping the selection on it", () => {
    const left = button("Left", 0, 0);
    const value = button("Value", 120, 0);
    const right = button("Right", 240, 0);
    screen.append(left, value, right);
    const steps: number[] = [];
    onAdjust(value, (step) => {
      steps.push(step);
      return true;
    });
    value.focus();
    expect(press("ArrowRight").handled).toBe(true);
    expect(press("ArrowLeft").handled).toBe(true);
    expect(steps).toEqual([1, -1]);
    expect(active()).toBe("Value");
  });

  it("never asks the value about up and down, which move the selection", () => {
    const value = button("Value", 0, 0);
    const below = button("Below", 0, 80);
    screen.append(value, below);
    const steps: number[] = [];
    onAdjust(value, (step) => {
      steps.push(step);
      return true;
    });
    value.focus();
    press("ArrowDown");
    expect(active()).toBe("Below");
    expect(steps).toEqual([]);
  });

  it("moves the selection when the value does not take the step", () => {
    const value = button("Value", 0, 0);
    const right = button("Right", 120, 0);
    screen.append(value, right);
    onAdjust(value, () => false);
    value.focus();
    press("ArrowRight");
    expect(active()).toBe("Right");
  });

  it("lets a part around the selection take the step, such as a tab bar", () => {
    const bar = document.createElement("div");
    const tab = button("Tab", 0, 0);
    bar.append(tab);
    screen.append(bar, button("Other", 120, 0));
    const steps: number[] = [];
    onAdjust(bar, (step) => {
      steps.push(step);
      return true;
    });
    tab.focus();
    press("ArrowRight");
    expect(steps).toEqual([1]);
    expect(active()).toBe("Tab");
  });

  it("selects the default first when nothing is selected, changing nothing", () => {
    const value = button("Value", 0, 0);
    value.dataset.navDefault = "";
    screen.append(value);
    let steps = 0;
    onAdjust(value, () => {
      steps += 1;
      return true;
    });
    press("ArrowRight");
    expect(active()).toBe("Value");
    expect(steps).toBe(0);
  });

  it("leaves the caret to the arrows while the teacher types", () => {
    const field = textInput(0, 0);
    screen.append(field);
    let steps = 0;
    onAdjust(field, () => {
      steps += 1;
      return true;
    });
    field.focus();
    press("Enter");
    expect(press("ArrowRight").handled).toBe(false);
    expect(steps).toBe(0);
    press("Escape");
    expect(press("ArrowRight").handled).toBe(true);
    expect(steps).toBe(1);
  });
});

describe("Tab", () => {
  it("walks the elements in reading order, wrapping around", () => {
    // In the page: "Copia link", "Balla", "Elimina"; on screen "Balla" and "Elimina" come first.
    const link = button("Copia link", 0, 80);
    const dance = button("Balla", 300, 20);
    const remove = button("Elimina", 420, 20);
    screen.append(link, dance, remove);
    dance.focus();
    press("Tab");
    expect(active()).toBe("Elimina");
    press("Tab");
    expect(active()).toBe("Copia link");
    press("Tab");
    expect(active()).toBe("Balla");
    press("Tab", { shiftKey: true });
    expect(active()).toBe("Copia link");
  });
});

describe("the mouse", () => {
  function hover(target: Element, pointerType = "mouse"): void {
    target.dispatchEvent(new PointerEvent("pointermove", { bubbles: true, pointerType }));
  }

  it("selects what it hovers, so that mouse and keys share one selection", () => {
    const [a, b] = [button("A", 0, 0), button("B", 120, 0)];
    screen.append(a, b);
    a.focus();
    hover(b);
    expect(active()).toBe("B");
  });

  it("selects a hidden radio button by hovering its label", () => {
    const label = place(document.createElement("label"), 0, 0);
    const radio = document.createElement("input");
    radio.type = "radio";
    const text = document.createElement("span");
    text.textContent = "2";
    label.append(radio, text);
    screen.append(label);
    hover(text);
    expect(document.activeElement).toBe(radio);
  });

  it("never takes the keys away from a teacher who is typing", () => {
    const field = textInput(0, 0);
    const other = button("Other", 400, 0);
    screen.append(field, other);
    field.focus();
    press("Enter");
    hover(other);
    expect(document.activeElement).toBe(field);
  });

  it("ignores touch, and elements outside the open dialog or disabled", () => {
    const outside = button("Outside", 0, 100);
    const disabled = button("Disabled", 120, 100);
    disabled.disabled = true;
    const dialog = document.createElement("div");
    dialog.dataset.navScope = "";
    const inside = button("Inside", 0, 0);
    dialog.append(inside);
    screen.append(outside, disabled, dialog);
    inside.focus();
    hover(outside);
    hover(disabled);
    hover(inside.parentElement!);
    expect(active()).toBe("Inside");
    const plain = button("Plain", 200, 0);
    dialog.append(plain);
    hover(plain, "touch");
    expect(active()).toBe("Inside");
  });

  it("keeps the selection on a click on the background", () => {
    const a = button("A", 0, 0);
    const picture = document.createElement("div");
    screen.append(a, picture);
    a.focus();
    const down = new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 });
    picture.dispatchEvent(down);
    expect(down.defaultPrevented).toBe(true);
    const onButton = new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 });
    a.dispatchEvent(onButton);
    expect(onButton.defaultPrevented).toBe(false);
    const right = new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 2 });
    picture.dispatchEvent(right);
    expect(right.defaultPrevented).toBe(false);
  });
});

describe("restore", () => {
  it("selects again the element selected last once the focus got lost", () => {
    const a = button("A", 0, 0);
    screen.append(a);
    a.focus();
    a.blur();
    expect(document.activeElement).toBe(document.body);
    navigator.restore();
    expect(document.activeElement).toBe(a);
  });

  it("leaves the selection alone when something is selected, or the last one is gone", () => {
    const [a, b] = [button("A", 0, 0), button("B", 120, 0)];
    screen.append(a, b);
    a.focus();
    b.focus();
    navigator.restore();
    expect(active()).toBe("B");
    b.blur();
    b.remove();
    navigator.restore();
    expect(document.activeElement).toBe(document.body);
  });
});

describe("the back event", () => {
  it("is sent from the selection and bubbles up to the screen", () => {
    const inner = button("Inner", 0, 0);
    screen.append(inner);
    inner.focus();
    let from: EventTarget | null = null;
    screen.addEventListener(BACK_EVENT, (event) => {
      from = event.target;
    });
    navigator.run("back");
    expect(from).toBe(inner);
  });
});
