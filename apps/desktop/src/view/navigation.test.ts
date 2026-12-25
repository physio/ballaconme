import { describe, expect, it } from "vitest";

import {
  DIRECTIONS,
  ON_CONTROL,
  adjustStep,
  isDirection,
  navigationCommand,
  nearestInDirection,
  readingOrder,
  stepThrough,
  wrapAround,
  type Box,
  type KeyPress,
  type SelectionKind,
} from "./navigation";

function key(key: string, modifiers: Partial<KeyPress> = {}): KeyPress {
  return {
    key,
    altKey: false,
    ctrlKey: false,
    metaKey: false,
    shiftKey: false,
    repeat: false,
    isComposing: false,
    ...modifiers,
  };
}

function textField(editing: boolean, more: Partial<Extract<SelectionKind, { kind: "textField" }>> = {}): SelectionKind {
  return { kind: "textField", editing, multiline: false, submitsForm: false, ...more };
}

function box(left: number, top: number, width = 100, height = 40): Box {
  return { left, top, width, height };
}

describe("navigationCommand", () => {
  it("moves the selection with the arrow keys", () => {
    expect(navigationCommand(key("ArrowUp"), ON_CONTROL)).toBe("up");
    expect(navigationCommand(key("ArrowDown"), ON_CONTROL)).toBe("down");
    expect(navigationCommand(key("ArrowLeft"), ON_CONTROL)).toBe("left");
    expect(navigationCommand(key("ArrowRight"), ON_CONTROL)).toBe("right");
    expect(navigationCommand(key("Up"), ON_CONTROL)).toBe("up");
    expect(navigationCommand(key("Right"), ON_CONTROL)).toBe("right");
  });

  it("keeps moving while an arrow key is held down", () => {
    expect(navigationCommand(key("ArrowDown", { repeat: true }), ON_CONTROL)).toBe("down");
  });

  it("confirms with Enter and Space", () => {
    expect(navigationCommand(key("Enter"), ON_CONTROL)).toBe("confirm");
    expect(navigationCommand(key(" "), ON_CONTROL)).toBe("confirm");
    expect(navigationCommand(key("Spacebar"), ON_CONTROL)).toBe("confirm");
  });

  it("goes back with Escape and Backspace", () => {
    expect(navigationCommand(key("Escape"), ON_CONTROL)).toBe("back");
    expect(navigationCommand(key("Esc"), ON_CONTROL)).toBe("back");
    expect(navigationCommand(key("Backspace"), ON_CONTROL)).toBe("back");
  });

  it("switches pages with PageUp and PageDown", () => {
    expect(navigationCommand(key("PageUp"), ON_CONTROL)).toBe("previousPage");
    expect(navigationCommand(key("PageDown"), ON_CONTROL)).toBe("nextPage");
  });

  it("opens the options of the selection with O and the context-menu key", () => {
    expect(navigationCommand(key("o"), ON_CONTROL)).toBe("options");
    expect(navigationCommand(key("O"), ON_CONTROL)).toBe("options");
    expect(navigationCommand(key("ContextMenu"), ON_CONTROL)).toBe("options");
  });

  it("opens the options once for a held-down O, and never with Shift or Ctrl", () => {
    expect(navigationCommand(key("o", { repeat: true }), ON_CONTROL)).toBeNull();
    expect(navigationCommand(key("O", { shiftKey: true }), ON_CONTROL)).toBeUndefined();
    expect(navigationCommand(key("o", { ctrlKey: true }), ON_CONTROL)).toBeUndefined();
  });

  it("types O in a text field, and leaves it the context-menu key to paste", () => {
    expect(navigationCommand(key("o"), textField(true))).toBeUndefined();
    expect(navigationCommand(key("o"), textField(false))).toBeUndefined();
    expect(navigationCommand(key("ContextMenu"), textField(false))).toBeUndefined();
  });

  it("walks the reading order with Tab and Shift+Tab", () => {
    expect(navigationCommand(key("Tab"), ON_CONTROL)).toBe("next");
    expect(navigationCommand(key("Tab", { shiftKey: true }), ON_CONTROL)).toBe("previous");
    expect(navigationCommand(key("Tab"), textField(true))).toBe("next");
  });

  it("takes a held-down Enter, Space, Escape or Backspace without repeating it", () => {
    for (const name of ["Enter", " ", "Escape", "Backspace"]) {
      expect(navigationCommand(key(name, { repeat: true }), ON_CONTROL), name).toBeNull();
    }
  });

  it("leaves typing, shortcuts, F11 and modified keys to the page", () => {
    expect(navigationCommand(key("a"), ON_CONTROL)).toBeUndefined();
    expect(navigationCommand(key("F11"), ON_CONTROL)).toBeUndefined();
    expect(navigationCommand(key("F3"), ON_CONTROL)).toBeUndefined();
    expect(navigationCommand(key(""), ON_CONTROL)).toBeUndefined();
    expect(navigationCommand(key("ArrowDown", { ctrlKey: true }), ON_CONTROL)).toBeUndefined();
    expect(navigationCommand(key("Enter", { altKey: true }), ON_CONTROL)).toBeUndefined();
    expect(navigationCommand(key("Escape", { metaKey: true }), ON_CONTROL)).toBeUndefined();
    expect(navigationCommand(key("Tab", { ctrlKey: true }), ON_CONTROL)).toBeUndefined();
    expect(navigationCommand(key("ArrowLeft", { shiftKey: true }), ON_CONTROL)).toBeUndefined();
  });

  it("confirms with F5 and Shift+F5, a presentation remote's start key, once for a held key", () => {
    expect(navigationCommand(key("F5"), ON_CONTROL)).toBe("confirm");
    expect(navigationCommand(key("F5", { shiftKey: true }), ON_CONTROL)).toBe("confirm");
    expect(navigationCommand(key("F5", { repeat: true }), ON_CONTROL)).toBeNull();
  });

  it("stops typing with F5 in a text field, as Enter does in one without a form", () => {
    expect(navigationCommand(key("F5"), textField(true))).toBe("confirm");
  });

  it("leaves Ctrl+F5 to the browser, to load the page again", () => {
    expect(navigationCommand(key("F5", { ctrlKey: true }), ON_CONTROL)).toBeUndefined();
  });

  it("leaves a presentation remote's blank-screen keys B and . to the page outside a round", () => {
    expect(navigationCommand(key("b"), ON_CONTROL)).toBeUndefined();
    expect(navigationCommand(key("."), textField(true))).toBeUndefined();
  });

  it("ignores keys while an input method composes text", () => {
    expect(navigationCommand(key("Enter", { isComposing: true }), textField(true))).toBeUndefined();
    expect(navigationCommand(key("ArrowDown", { isComposing: true }), ON_CONTROL)).toBeUndefined();
  });

  it("leaves a single-line text field with the up and down arrows, even while typing", () => {
    expect(navigationCommand(key("ArrowUp"), textField(true))).toBe("up");
    expect(navigationCommand(key("ArrowDown"), textField(true))).toBe("down");
  });

  it("keeps the up and down arrows for the lines of a multi-line field being typed in", () => {
    expect(navigationCommand(key("ArrowDown"), textField(true, { multiline: true }))).toBeUndefined();
    expect(navigationCommand(key("Enter"), textField(true, { multiline: true }))).toBeUndefined();
  });

  it("moves the caret with the left and right arrows while typing", () => {
    expect(navigationCommand(key("ArrowLeft"), textField(true))).toBeUndefined();
    expect(navigationCommand(key("ArrowRight"), textField(true))).toBeUndefined();
  });

  it("moves on with every arrow from a text field selected but not typed in", () => {
    expect(navigationCommand(key("ArrowLeft"), textField(false))).toBe("left");
    expect(navigationCommand(key("ArrowRight"), textField(false))).toBe("right");
  });

  it("deletes with Backspace in a text field, typed in or not, instead of going back", () => {
    expect(navigationCommand(key("Backspace"), textField(true))).toBeUndefined();
    expect(navigationCommand(key("Backspace"), textField(false))).toBeUndefined();
  });

  it("types a space while typing, and starts typing with Space otherwise", () => {
    expect(navigationCommand(key(" "), textField(true))).toBeUndefined();
    expect(navigationCommand(key(" "), textField(false))).toBe("confirm");
  });

  it("submits a field's form with Enter, and confirms a field without a form", () => {
    expect(navigationCommand(key("Enter"), textField(true, { submitsForm: true }))).toBeUndefined();
    expect(navigationCommand(key("Enter"), textField(true))).toBe("confirm");
    expect(navigationCommand(key("Enter"), textField(false, { submitsForm: true }))).toBe("confirm");
  });

  it("asks to go back with Escape from a text field, typed in or not", () => {
    expect(navigationCommand(key("Escape"), textField(true))).toBe("back");
    expect(navigationCommand(key("Escape"), textField(false))).toBe("back");
  });
});

describe("isDirection", () => {
  it("tells the four directions from the other commands", () => {
    for (const direction of DIRECTIONS) {
      expect(isDirection(direction)).toBe(true);
    }
    for (const command of ["confirm", "back", "previousPage", "nextPage", "next", "previous"] as const) {
      expect(isDirection(command)).toBe(false);
    }
  });
});

describe("adjustStep", () => {
  it("steps a value back with the left arrow and on with the right arrow", () => {
    expect(adjustStep("left")).toBe(-1);
    expect(adjustStep("right")).toBe(1);
  });

  it("leaves the up and down arrows to move the selection", () => {
    expect(adjustStep("up")).toBeUndefined();
    expect(adjustStep("down")).toBeUndefined();
  });

  it("gives every direction either a step or nothing, never zero", () => {
    for (const direction of DIRECTIONS) {
      expect([-1, 1, undefined]).toContain(adjustStep(direction));
    }
  });
});

describe("nearestInDirection", () => {
  // A row of three buttons, and a wide button below the first two.
  const row = [box(0, 0), box(120, 0), box(240, 0)];
  const below = box(0, 100, 200);

  it("moves selection to the nearest button on the right", () => {
    expect(nearestInDirection(row[0]!, [row[2]!, row[1]!], "right")).toBe(1);
  });

  it("moves selection to the nearest button on the left", () => {
    expect(nearestInDirection(row[2]!, [row[0]!, row[1]!], "left")).toBe(1);
  });

  it("moves selection down to the element below, and back up to the one most in line", () => {
    expect(nearestInDirection(row[1]!, [row[0]!, row[2]!, below], "down")).toBe(2);
    expect(nearestInDirection(below, row, "up")).toBe(0);
  });

  it("prefers an element in line a little further away to a nearer one far aside", () => {
    const from = box(0, 0);
    const inLine = box(0, 200);
    const aside = box(400, 60);
    expect(nearestInDirection(from, [aside, inLine], "down")).toBe(1);
  });

  it("never moves left to an element below that is mostly under the selection", () => {
    // "Balla" of the last library entry, and the language button below it, a little to the left.
    const dance = box(717, 552, 100, 47);
    const language = box(710, 652, 80, 34);
    const copyLink = box(344, 592, 59, 21);
    expect(nearestInDirection(dance, [language, copyLink], "left")).toBe(1);
    expect(nearestInDirection(dance, [language, copyLink], "down")).toBe(0);
  });

  it("still moves to a neighbour that the selection's highlight slightly overlaps", () => {
    // The selected button grows by 6 %: its edge goes past its neighbour's.
    expect(nearestInDirection(box(819, 437, 185, 41), [box(1000, 438, 93, 38)], "right")).toBe(0);
  });

  it("goes into the next row of a grid in the same column", () => {
    const grid = [box(0, 0), box(120, 0), box(240, 0), box(0, 60), box(120, 60), box(240, 60)];
    expect(nearestInDirection(grid[1]!, grid.filter((_, at) => at !== 1), "down")).toBe(3);
    expect(nearestInDirection(grid[5]!, grid.slice(0, 5), "up")).toBe(2);
  });

  it("finds nothing past the edge of the screen", () => {
    expect(nearestInDirection(row[2]!, [row[0]!, row[1]!], "right")).toBeUndefined();
    expect(nearestInDirection(row[0]!, [row[1]!, row[2]!], "up")).toBeUndefined();
  });

  it("finds nothing on an empty screen or with a single element", () => {
    expect(nearestInDirection(row[0]!, [], "down")).toBeUndefined();
  });

  it("never moves to an element level with the selection, such as one on top of it", () => {
    expect(nearestInDirection(row[0]!, [box(0, 0)], "right")).toBeUndefined();
    expect(nearestInDirection(row[0]!, [box(0.2, 0.2)], "down")).toBeUndefined();
  });

  it("skips boxes that cannot be measured", () => {
    const broken = { left: Number.NaN, top: 0, width: 100, height: 40 };
    const negative = { left: 120, top: 0, width: -5, height: 40 };
    expect(nearestInDirection(row[0]!, [broken, negative, row[2]!], "right")).toBe(2);
    expect(nearestInDirection(broken, row, "right")).toBeUndefined();
  });

  it("picks the one most in line among elements equally far ahead", () => {
    const from = box(100, 0);
    expect(nearestInDirection(from, [box(0, 100), box(90, 100), box(200, 100)], "down")).toBe(1);
  });
});

describe("wrapAround", () => {
  const menu = [box(0, 0, 200), box(0, 60, 200), box(0, 120, 200)];

  it("wraps from the last item of a menu to the first, and back", () => {
    expect(wrapAround(menu[2]!, menu.slice(0, 2), "down")).toBe(0);
    expect(wrapAround(menu[0]!, menu.slice(1), "up")).toBe(1);
  });

  it("wraps from the end of a row to its start", () => {
    const row = [box(0, 0), box(120, 0), box(240, 0)];
    expect(wrapAround(row[2]!, row.slice(0, 2), "right")).toBe(0);
    expect(wrapAround(row[0]!, row.slice(1), "left")).toBe(1);
  });

  it("stays when the selection is alone in its row", () => {
    expect(wrapAround(box(0, 0), [box(0, 100), box(200, 200)], "right")).toBeUndefined();
    expect(wrapAround(box(0, 0), [], "down")).toBeUndefined();
  });

  it("wraps only to elements behind the selection", () => {
    expect(wrapAround(box(0, 0), [box(120, 0)], "right")).toBeUndefined();
  });

  it("skips boxes that cannot be measured", () => {
    const broken = { left: 0, top: Number.POSITIVE_INFINITY, width: 100, height: 40 };
    expect(wrapAround(menu[2]!, [broken, menu[1]!], "down")).toBe(1);
    expect(wrapAround(broken, menu, "down")).toBeUndefined();
  });
});

describe("readingOrder", () => {
  it("reads row by row from the top, each row from the left", () => {
    // Given out of order: the second row's right button, the first row, then the second's left.
    const boxes = [box(240, 100), box(120, 0), box(0, 0), box(0, 100)];
    expect(readingOrder(boxes)).toEqual([2, 1, 3, 0]);
  });

  it("puts a button centred in a tall card before a link at the card's bottom", () => {
    // A library entry: "Balla" in the middle of the card, "Copia link" low in its text column.
    const dance = box(500, 20, 100, 40);
    const copyLink = box(150, 70, 80, 20);
    expect(readingOrder([copyLink, dance])).toEqual([1, 0]);
  });

  it("keeps elements of slightly different heights in one row", () => {
    expect(readingOrder([box(200, 4, 100, 30), box(0, 0, 100, 50)])).toEqual([1, 0]);
  });

  it("is empty for an empty screen, and the one element for a single one", () => {
    expect(readingOrder([])).toEqual([]);
    expect(readingOrder([box(0, 0)])).toEqual([0]);
  });

  it("puts boxes that cannot be measured last", () => {
    const broken = { left: Number.NaN, top: 0, width: 1, height: 1 };
    expect(readingOrder([broken, box(0, 0)])).toEqual([1, 0]);
  });
});

describe("stepThrough", () => {
  it("steps to the next and the previous element", () => {
    expect(stepThrough(["a", "b", "c"], "b", 1)).toBe("c");
    expect(stepThrough(["a", "b", "c"], "b", -1)).toBe("a");
  });

  it("wraps around at both ends", () => {
    expect(stepThrough(["a", "b", "c"], "c", 1)).toBe("a");
    expect(stepThrough(["a", "b", "c"], "a", -1)).toBe("c");
  });

  it("starts at the first going forward and at the last going back when nothing is selected", () => {
    expect(stepThrough(["a", "b", "c"], undefined, 1)).toBe("a");
    expect(stepThrough(["a", "b", "c"], "z", -1)).toBe("c");
  });

  it("finds nothing in an empty list, and stays on a single element", () => {
    expect(stepThrough([], undefined, 1)).toBeUndefined();
    expect(stepThrough(["a"], "a", 1)).toBe("a");
  });
});
