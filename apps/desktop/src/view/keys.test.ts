import { describe, expect, it } from "vitest";

import { roundKeyCommand, skipsFinish } from "./keys";

function key(key: string, modifiers: Partial<KeyboardEvent> = {}) {
  return { key, altKey: false, ctrlKey: false, metaKey: false, repeat: false, ...modifiers };
}

describe("roundKeyCommand", () => {
  it("acts on the pause with Space", () => {
    expect(roundKeyCommand(key(" "))).toBe("space");
    expect(roundKeyCommand(key("Spacebar"))).toBe("space");
  });

  it("acts on the pause with Escape, instead of leaving full screen", () => {
    expect(roundKeyCommand(key("Escape"))).toBe("escape");
    expect(roundKeyCommand(key("Esc"))).toBe("escape");
  });

  it("shows and hides the developer overlay on F3", () => {
    expect(roundKeyCommand(key("F3"))).toBe("toggleDeveloperOverlay");
    expect(roundKeyCommand(key("F3", { ctrlKey: true }))).toBeUndefined();
    expect(roundKeyCommand(key("F3", { repeat: true }))).toBeUndefined();
  });

  it("ignores other keys", () => {
    expect(roundKeyCommand(key("p"))).toBeUndefined();
    expect(roundKeyCommand(key("Enter"))).toBeUndefined();
    expect(roundKeyCommand(key(""))).toBeUndefined();
    expect(roundKeyCommand(key("F2"))).toBeUndefined();
    expect(roundKeyCommand(key("F11"))).toBeUndefined();
  });

  it("ignores modified and held-down presses, so that holding Space never flickers the menu", () => {
    expect(roundKeyCommand(key(" ", { ctrlKey: true }))).toBeUndefined();
    expect(roundKeyCommand(key(" ", { altKey: true }))).toBeUndefined();
    expect(roundKeyCommand(key(" ", { repeat: true }))).toBeUndefined();
    expect(roundKeyCommand(key("Escape", { repeat: true }))).toBeUndefined();
    expect(roundKeyCommand(key("Escape", { metaKey: true }))).toBeUndefined();
  });
});

describe("skipsFinish", () => {
  it("skips Fine! with Enter, Space or Escape", () => {
    for (const name of ["Enter", " ", "Spacebar", "Escape", "Esc"]) {
      expect(skipsFinish(key(name)), name).toBe(true);
    }
  });

  it("ignores a held key's repeats and keys with a modifier", () => {
    expect(skipsFinish(key("Enter", { repeat: true }))).toBe(false);
    expect(skipsFinish(key(" ", { ctrlKey: true }))).toBe(false);
    expect(skipsFinish(key("Escape", { altKey: true }))).toBe(false);
    expect(skipsFinish(key("Enter", { metaKey: true }))).toBe(false);
  });

  it("ignores every other key, F3 and the arrows included", () => {
    for (const name of ["F3", "ArrowDown", "Backspace", "p", ""]) {
      expect(skipsFinish(key(name)), name).toBe(false);
    }
  });
});
