import { describe, expect, it } from "vitest";

import { keepsFromBrowser, pageKeyFallback, roundKeyCommand, skipsFinish } from "./keys";

function key(key: string, modifiers: Partial<KeyboardEvent> = {}) {
  return { key, altKey: false, ctrlKey: false, metaKey: false, shiftKey: false, repeat: false, ...modifiers };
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

  it("pauses and resumes with a presentation remote: next and start as Space, previous and blank as Escape", () => {
    expect(roundKeyCommand(key("PageDown"))).toBe("space");
    expect(roundKeyCommand(key("F5"))).toBe("space");
    expect(roundKeyCommand(key("F5", { shiftKey: true }))).toBe("space");
    expect(roundKeyCommand(key("PageUp"))).toBe("escape");
    expect(roundKeyCommand(key("b"))).toBe("escape");
    expect(roundKeyCommand(key("B"))).toBe("escape");
    expect(roundKeyCommand(key("."))).toBe("escape");
  });

  it("ignores a held remote key, so that a stuck button never flickers the menu", () => {
    expect(roundKeyCommand(key("PageDown", { repeat: true }))).toBeUndefined();
    expect(roundKeyCommand(key("b", { repeat: true }))).toBeUndefined();
    expect(roundKeyCommand(key("F5", { ctrlKey: true }))).toBeUndefined();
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

  it("skips Fine! with a presentation remote's keys", () => {
    for (const name of ["PageDown", "PageUp", "F5", "b", "B", "."]) {
      expect(skipsFinish(key(name)), name).toBe(true);
    }
    expect(skipsFinish(key("PageDown", { repeat: true }))).toBe(false);
  });
});

describe("pageKeyFallback", () => {
  it("confirms with PageDown and goes back with PageUp on the lobby, the round and the results", () => {
    for (const screen of ["ready", "round", "results"] as const) {
      expect(pageKeyFallback(key("PageDown"), screen, false), screen).toBe("confirm");
      expect(pageKeyFallback(key("PageUp"), screen, false), screen).toBe("back");
    }
  });

  it("leaves the library's pages and the preparation alone, so that a stray PageDown starts nothing", () => {
    for (const screen of ["home", "preparing"] as const) {
      expect(pageKeyFallback(key("PageDown"), screen, false), screen).toBeUndefined();
      expect(pageKeyFallback(key("PageUp"), screen, false), screen).toBeUndefined();
    }
  });

  it("never confirms or goes back from a text field", () => {
    expect(pageKeyFallback(key("PageDown"), "ready", true)).toBeUndefined();
    expect(pageKeyFallback(key("PageUp"), "ready", true)).toBeUndefined();
  });

  it("ignores a held key's repeats and keys with a modifier", () => {
    expect(pageKeyFallback(key("PageDown", { repeat: true }), "results", false)).toBeUndefined();
    expect(pageKeyFallback(key("PageDown", { shiftKey: true }), "results", false)).toBeUndefined();
    expect(pageKeyFallback(key("PageUp", { ctrlKey: true }), "results", false)).toBeUndefined();
    expect(pageKeyFallback(key("PageUp", { altKey: true }), "results", false)).toBeUndefined();
    expect(pageKeyFallback(key("PageUp", { metaKey: true }), "results", false)).toBeUndefined();
  });

  it("gives nothing for any other key", () => {
    for (const name of ["Enter", "ArrowRight", "F5", "b", ""]) {
      expect(pageKeyFallback(key(name), "results", false), name).toBeUndefined();
    }
  });
});

describe("keepsFromBrowser", () => {
  it("keeps F5 and Shift+F5 from loading the page again", () => {
    expect(keepsFromBrowser(key("F5"))).toBe(true);
    expect(keepsFromBrowser(key("F5", { shiftKey: true }))).toBe(true);
  });

  it("leaves Ctrl+F5 and the other keys to the browser", () => {
    expect(keepsFromBrowser(key("F5", { ctrlKey: true }))).toBe(false);
    expect(keepsFromBrowser(key("F5", { altKey: true }))).toBe(false);
    expect(keepsFromBrowser(key("F11"))).toBe(false);
    expect(keepsFromBrowser(key("Escape"))).toBe(false);
  });
});
