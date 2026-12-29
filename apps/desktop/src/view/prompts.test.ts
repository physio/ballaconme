import { describe, expect, it } from "vitest";

import { DIRECTIONS } from "./navigation";
import {
  PROMPT_PLACES,
  gamepadGlyphs,
  glyphsFor,
  isPromptPlace,
  keyboardGlyphs,
  promptsFor,
  samePrompts,
  type Prompt,
  type PromptCommand,
  type PromptState,
} from "./prompts";

const NAMES = { pageUp: "PagSu", pageDown: "PagGiù", space: "Spazio" };
const glyphs = keyboardGlyphs(NAMES);

/** The prompts of a state, as the bar reads them: "↵ confirm · Esc back". */
function read(state: Partial<PromptState> & Pick<PromptState, "place">): string {
  return promptsFor({ selection: "none", pages: "none", ...state })
    .map((prompt) => `${prompt.commands.map((command) => glyphs.glyph(command)).join(" ")} ${prompt.label}`)
    .join(" · ");
}

describe("promptsFor", () => {
  it("shows dance and options on a library tile, and the pages when the grid has several", () => {
    expect(read({ place: "home", selection: "tile" })).toBe("↵ dance · O options · Esc menu");
    expect(read({ place: "home", selection: "tile", pages: "pages" })).toBe(
      "↵ dance · O options · PagSu PagGiù page · Esc menu",
    );
  });

  it("shows the options prompt only on a library tile", () => {
    for (const selection of ["control", "field", "value", "tab", "none"] as const) {
      expect(read({ place: "home", selection }), selection).not.toContain("options");
    }
  });

  it("opens the game menu with back on the home screen, where there is nothing to go back to", () => {
    expect(read({ place: "home", selection: "control" })).toBe("↵ confirm · Esc menu");
    expect(read({ place: "home" })).toBe("Esc menu");
  });

  it("invites to type on a text field selected but not typed in", () => {
    expect(read({ place: "home", selection: "field" })).toBe("↵ type · Esc menu");
    expect(read({ place: "lobby", selection: "field", pages: "settings" })).toBe(
      "↵ type · PagGiù settings · Esc back",
    );
  });

  it("shows only how to stop typing while typing", () => {
    expect(read({ place: "lobby", selection: "typing", pages: "settings" })).toBe("↵ done");
  });

  it("shows submit and done while typing in a field with a form", () => {
    const prompts = promptsFor({ place: "home", selection: "typingForm", pages: "pages" });
    expect(prompts).toEqual([
      { commands: ["submit"], label: "submit" },
      { commands: ["back"], label: "done" },
    ]);
  });

  it("opens the dance settings with PageDown from the lobby, and goes back from it", () => {
    expect(read({ place: "lobby", selection: "control", pages: "settings" })).toBe(
      "↵ confirm · PagGiù settings · Esc back",
    );
  });

  it("switches tabs with PageUp and PageDown in the settings, but on the tab bar where ← → say it", () => {
    expect(read({ place: "settings", selection: "value", pages: "tabs" })).toBe(
      "← → change · PagSu PagGiù tab · Esc back",
    );
    expect(read({ place: "settings", selection: "tab", pages: "tabs" })).toBe("← → tab · Esc back");
  });

  it("offers to separate a joined candidate card, but not while picking the cards to join", () => {
    expect(read({ place: "settings", selection: "joinedCard", pages: "tabs" })).toBe(
      "↵ confirm · O separate · PagSu PagGiù tab · Esc back",
    );
    expect(read({ place: "join", selection: "joinedCard" })).toBe("↵ confirm · Esc cancel");
  });

  it("switches the library's tabs with the triggers on the home screen, when they show", () => {
    expect(read({ place: "home", selection: "tile", tabs: true })).toBe("↵ dance · O options ·   dances · Esc menu");
    expect(promptsFor({ place: "home", selection: "none", pages: "none", tabs: true })).toContainEqual({
      commands: ["previousTab", "nextTab"],
      label: "dances",
    });
    expect(read({ place: "home", selection: "tile" })).not.toContain("dances");
    expect(read({ place: "home", selection: "tile", tabs: false })).not.toContain("dances");
  });

  it("never prompts the tabs' triggers in a dialog over the home screen, nor on another screen", () => {
    for (const place of ["menu", "question", "lobby", "settings"] as const) {
      expect(read({ place, selection: "control", tabs: true }), place).not.toContain("dances");
    }
  });

  it("dances a community tile with Enter, which has no options", () => {
    expect(read({ place: "home", selection: "danceTile" })).toBe("↵ dance · Esc menu");
    expect(read({ place: "home", selection: "danceTile", pages: "pages", tabs: true })).toBe(
      "↵ dance · PagSu PagGiù page ·   dances · Esc menu",
    );
  });

  it("never shows page prompts in a dialog or a mode, whatever the page around declares", () => {
    for (const place of ["join", "question", "menu", "preparing", "pauseMenu", "resultsMenu"] as const) {
      expect(read({ place, selection: "control", pages: "pages" }), place).not.toContain("PagSu");
    }
  });

  it("labels back after where it goes in each place", () => {
    expect(read({ place: "preparing", selection: "control" })).toBe("↵ confirm · Esc cancel");
    expect(read({ place: "question", selection: "control" })).toBe("↵ confirm · Esc no");
    expect(read({ place: "menu", selection: "control" })).toBe("↵ confirm · Esc close");
    expect(read({ place: "pauseMenu", selection: "control" })).toBe("↵ confirm · Esc resume");
    expect(read({ place: "quitQuestion", selection: "control" })).toBe("↵ confirm · Esc no");
    expect(read({ place: "resultsMenu", selection: "control" })).toBe("↵ confirm · Esc library");
  });

  it("moves the results sequence on with Enter, and skips it with back", () => {
    expect(read({ place: "resultsSequence", selection: "control" })).toBe("↵ next · Esc skip");
    expect(read({ place: "resultsSequence" })).toBe("Esc skip");
  });

  it("shows only the pause key while dancing, whatever the selection", () => {
    for (const selection of ["none", "control", "typing", "typingForm"] as const) {
      expect(promptsFor({ place: "dance", selection, pages: "pages" }), selection).toEqual([
        { commands: ["pause"], label: "pause" },
      ]);
    }
  });

  it("shows only back to the menu during the resume countdown", () => {
    expect(read({ place: "resuming", selection: "control" })).toBe("Esc menu");
  });

  it("shows nothing where the keys do nothing", () => {
    expect(promptsFor({ place: "none", selection: "control", pages: "pages" })).toEqual([]);
  });

  it("gives every place a list of prompts with one or two keys each", () => {
    for (const place of PROMPT_PLACES) {
      for (const prompt of promptsFor({ place, selection: "control", pages: "pages" })) {
        expect(prompt.commands.length, `${place} ${prompt.label}`).toBeGreaterThanOrEqual(1);
        expect(prompt.commands.length, `${place} ${prompt.label}`).toBeLessThanOrEqual(2);
      }
    }
  });
});

describe("isPromptPlace", () => {
  it("knows every place", () => {
    for (const place of PROMPT_PLACES) {
      expect(isPromptPlace(place)).toBe(true);
    }
  });

  it("refuses unknown names, other types and the empty string", () => {
    for (const value of ["Home", "", "round", undefined, null, 3, {}]) {
      expect(isPromptPlace(value), String(value)).toBe(false);
    }
  });
});

describe("samePrompts", () => {
  const confirm: Prompt = { commands: ["confirm"], label: "confirm" };
  const back: Prompt = { commands: ["back"], label: "back" };

  it("finds equal lists equal, empty ones included", () => {
    expect(samePrompts([confirm, back], [{ ...confirm }, { ...back }])).toBe(true);
    expect(samePrompts([], [])).toBe(true);
  });

  it("tells lists apart by length, order, label or keys", () => {
    expect(samePrompts([confirm], [confirm, back])).toBe(false);
    expect(samePrompts([confirm, back], [back, confirm])).toBe(false);
    expect(samePrompts([confirm], [{ commands: ["confirm"], label: "dance" }])).toBe(false);
    expect(samePrompts([confirm], [{ commands: ["submit"], label: "confirm" }])).toBe(false);
    expect(
      samePrompts(
        [{ commands: ["left", "right"], label: "change" }],
        [{ commands: ["left"], label: "change" }],
      ),
    ).toBe(false);
  });
});

describe("keyboardGlyphs", () => {
  const every: PromptCommand[] = [
    ...DIRECTIONS,
    "confirm",
    "back",
    "previousPage",
    "nextPage",
    "options",
    "next",
    "previous",
    "pause",
    "submit",
  ];

  it("draws the keys players know: Enter, Escape, the arrows and O", () => {
    expect(glyphs.device).toBe("keyboard");
    expect(glyphs.glyph("confirm")).toBe("↵");
    expect(glyphs.glyph("submit")).toBe("↵");
    expect(glyphs.glyph("back")).toBe("Esc");
    expect(glyphs.glyph("options")).toBe("O");
    expect(["up", "down", "left", "right"].map((command) => glyphs.glyph(command as PromptCommand))).toEqual([
      "↑",
      "↓",
      "←",
      "→",
    ]);
  });

  it("names PageUp, PageDown and Space as the language does", () => {
    expect(glyphs.glyph("previousPage")).toBe("PagSu");
    expect(glyphs.glyph("nextPage")).toBe("PagGiù");
    expect(glyphs.glyph("pause")).toBe("Spazio");
    const english = keyboardGlyphs({ pageUp: "PgUp", pageDown: "PgDn", space: "Space" });
    expect([english.glyph("previousPage"), english.glyph("nextPage"), english.glyph("pause")]).toEqual([
      "PgUp",
      "PgDn",
      "Space",
    ]);
  });

  it("has a glyph and the keyboard shortcuts of every command", () => {
    for (const command of every) {
      expect(glyphs.glyph(command), command).not.toBe("");
      expect(glyphs.shortcuts(command), command).toMatch(/^\S/);
    }
  });

  it("lists every key of a command, as the navigator reads them", () => {
    expect(glyphs.shortcuts("confirm")).toBe("Enter Space");
    expect(glyphs.shortcuts("back")).toBe("Escape Backspace");
    expect(glyphs.shortcuts("pause")).toBe("Space Escape");
    expect(glyphs.shortcuts("previous")).toBe("Shift+Tab");
  });

  it("keeps empty key names empty rather than inventing any", () => {
    const blank = keyboardGlyphs({ pageUp: "", pageDown: "", space: "" });
    expect(blank.glyph("nextPage")).toBe("");
    expect(blank.glyph("confirm")).toBe("↵");
  });
});

describe("gamepadGlyphs", () => {
  const PAD = { south: "bottom", east: "right", west: "left" };
  const pad = gamepadGlyphs(PAD);

  it("draws confirm, back and options as the face buttons of the standard layout, by position", () => {
    expect(pad.device).toBe("gamepad");
    expect([pad.face("confirm"), pad.face("submit"), pad.face("back"), pad.face("options")]).toEqual([
      "south",
      "south",
      "east",
      "west",
    ]);
    // Named by position for assistive technologies, never by a brand's letters.
    expect([pad.glyph("confirm"), pad.glyph("back"), pad.glyph("options")]).toEqual(["bottom", "right", "left"]);
  });

  it("draws the shoulder buttons, the D-pad and Start as most pads print them", () => {
    expect([pad.glyph("previousPage"), pad.glyph("nextPage"), pad.glyph("pause")]).toEqual(["L", "R", "Start"]);
    expect([pad.glyph("left"), pad.glyph("right")]).toEqual(["←", "→"]);
    for (const command of ["previousPage", "nextPage", "pause", "left", "up"] as const) {
      expect(pad.face(command), command).toBeNull();
    }
  });

  it("keeps the keyboard's shortcuts, which still work while a gamepad is used", () => {
    expect(pad.shortcuts("confirm")).toBe(keyboardGlyphs(NAMES).shortcuts("confirm"));
    expect(pad.shortcuts("pause")).toBe("Space Escape");
  });

  it("never uses a face button for the keyboard", () => {
    for (const command of ["confirm", "back", "options", "submit"] as const) {
      expect(glyphs.face(command), command).toBeNull();
    }
  });

  it("has a glyph for every command, even those no button gives", () => {
    expect(pad.glyph("next")).toBe("Tab");
    expect(pad.glyph("previous")).toBe("⇧ Tab");
  });

  it("draws the triggers, which switch the library's tabs, as L2 and R2", () => {
    expect([pad.glyph("previousTab"), pad.glyph("nextTab")]).toEqual(["L2", "R2"]);
    expect(pad.has("previousTab") && pad.has("nextTab")).toBe(true);
    expect(pad.face("nextTab")).toBeNull();
  });

  it("has a key for every command", () => {
    for (const command of ["confirm", "back", "previousPage", "previousTab", "nextTab", "pause", "next"] as const) {
      expect(pad.has(command), command).toBe(true);
    }
  });
});

describe("keyboardGlyphs and the triggers", () => {
  it("has no key for the library's tabs: the arrows reach the tab bar instead", () => {
    expect(glyphs.has("previousTab")).toBe(false);
    expect(glyphs.has("nextTab")).toBe(false);
    expect(glyphs.glyph("nextTab")).toBe("");
    expect(glyphs.shortcuts("previousTab")).toBe("");
  });

  it("has a key for every other command", () => {
    for (const command of ["confirm", "back", "left", "previousPage", "nextPage", "options", "pause", "submit"] as const) {
      expect(glyphs.has(command), command).toBe(true);
    }
  });
});

describe("glyphsFor", () => {
  const names = { keyNames: NAMES, padButtons: { south: "s", east: "e", west: "w" } };

  it("gives the glyphs of the input device used last", () => {
    expect(glyphsFor("keyboard", names).glyph("nextPage")).toBe("PagGiù");
    expect(glyphsFor("gamepad", names).glyph("nextPage")).toBe("R");
    expect(glyphsFor("gamepad", names).glyph("confirm")).toBe("s");
  });
});
