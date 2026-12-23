import { describe, expect, it } from "vitest";

import { roundKeyCommand } from "./keys";

function key(key: string, modifiers: Partial<KeyboardEvent> = {}) {
  return { key, altKey: false, ctrlKey: false, metaKey: false, repeat: false, ...modifiers };
}

describe("roundKeyCommand", () => {
  it("pauses and resumes on Space", () => {
    expect(roundKeyCommand(key(" "))).toBe("togglePause");
    expect(roundKeyCommand(key("Spacebar"))).toBe("togglePause");
  });

  it("ignores other keys", () => {
    expect(roundKeyCommand(key("p"))).toBeUndefined();
    expect(roundKeyCommand(key("Enter"))).toBeUndefined();
    expect(roundKeyCommand(key(""))).toBeUndefined();
  });

  it("ignores modified and held-down presses", () => {
    expect(roundKeyCommand(key(" ", { ctrlKey: true }))).toBeUndefined();
    expect(roundKeyCommand(key(" ", { altKey: true }))).toBeUndefined();
    expect(roundKeyCommand(key(" ", { repeat: true }))).toBeUndefined();
  });
});
