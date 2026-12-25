import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

import type { JudgementSize } from "./feedback/emoji";

const css = readFileSync(new URL("./styles.css", import.meta.url), "utf8");

/** The text between the brace that opens at `open` and the one that closes it. */
function block(text: string, open: number): string {
  let depth = 0;
  for (let index = open; index < text.length; index += 1) {
    if (text[index] === "{") {
      depth += 1;
    } else if (text[index] === "}") {
      depth -= 1;
      if (depth === 0) {
        return text.slice(open + 1, index);
      }
    }
  }
  throw new Error("unbalanced braces");
}

/** Every `@keyframes` of the stylesheet, by name, with the properties it animates. */
function keyframes(): Map<string, Set<string>> {
  const found = new Map<string, Set<string>>();
  for (const match of css.matchAll(/@keyframes\s+([\w-]+)\s*\{/g)) {
    const body = block(css, (match.index ?? 0) + match[0].length - 1);
    const properties = new Set([...body.matchAll(/([a-z-]+)\s*:/g)].map((property) => property[1]!));
    found.set(match[1]!, properties);
  }
  return found;
}

/** The body of the first rule whose selector list ends with `selector`. */
function rule(selector: string): string {
  const pattern = new RegExp(`(^|[\\s,}])${selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\s*\\{`, "m");
  const match = pattern.exec(css);
  expect(match, selector).not.toBeNull();
  return block(css, (match!.index ?? 0) + match![0].length - 1);
}

/** The rules that apply when the system asks for less motion. */
function reducedMotion(): string {
  const at = css.indexOf("@media (prefers-reduced-motion: reduce)");
  expect(at).toBeGreaterThan(-1);
  return block(css, css.indexOf("{", at));
}

/** The judgement emoji size of each `data-judgement-size`, in vh. */
function judgementSizes(): Record<JudgementSize, number> {
  const size = (selector: string): number => {
    const at = css.indexOf(`${selector} {`);
    expect(at, selector).toBeGreaterThan(-1);
    const value = /--judgement-size:\s*([\d.]+)vh/.exec(block(css, css.indexOf("{", at)));
    expect(value, selector).not.toBeNull();
    return Number(value![1]);
  };
  return {
    large: size(".lanes"),
    medium: size('.lanes[data-judgement-size="medium"]'),
    small: size('.lanes[data-judgement-size="small"]'),
  };
}

describe("the stylesheet", () => {
  it("animates only transform (or its `scale` part) and opacity, so that integrated graphics keep up", () => {
    const animations = keyframes();
    expect(animations.size).toBeGreaterThan(0);
    for (const [name, properties] of animations) {
      for (const property of properties) {
        expect(["transform", "scale", "opacity"], `@keyframes ${name}`).toContain(property);
      }
    }
  });

  it("has the keyframes of the judgement pop, the judgement cue and the streak effects", () => {
    const animations = keyframes();
    for (const name of ["pop", "pop-spin", "pop-wobble", "pop-bounce", "cue", "grow", "glow", "burst"]) {
      expect(animations.has(name), name).toBe(true);
    }
  });

  it("calms every moving effect down when the system asks for less motion", () => {
    const calm = reducedMotion();
    for (const selector of [
      ".judgement",
      ".judgement.miss-run",
      ".streak-burst",
      ".streak-flame.grow",
      '.player-hud[data-streak-tier="3"]::after',
      ".hud-cue.flash",
    ]) {
      expect(calm, selector).toContain(selector);
    }
  });

  it("makes the judgement emoji smaller than before, and smaller still in narrower lanes", () => {
    const sizes = judgementSizes();
    // They were 25vh tall: the first hands-on test found them a bit too big.
    expect(sizes.large).toBeLessThan(25);
    // Still about a quarter of a metre on a two-metre projection, for the back of a gym.
    expect(sizes.small).toBeGreaterThanOrEqual(12);
    expect(sizes.medium).toBeLessThan(sizes.large);
    expect(sizes.small).toBeLessThan(sizes.medium);
  });

  it("dims the lane of a player the camera does not see", () => {
    expect(css).toMatch(/\.player-lane\.waiting \.player-hud \{[^}]*opacity: 0\.\d+/);
  });

  it("sizes the judgement emoji, and the miss run emoji, from the lane's size", () => {
    expect(css).toMatch(/\.judgement \{[^}]*font-size: var\(--judgement-size\)/);
    expect(css).toMatch(/\.judgement\.miss-run \{[^}]*font-size: calc\(var\(--judgement-size\)/);
  });

  it("keeps the top of a teacher screen reachable when its content is taller than the window", () => {
    const at = css.indexOf(".preparing-screen {");
    expect(at).toBeGreaterThan(-1);
    const rule = block(css, css.indexOf("{", at));
    expect(rule).toMatch(/overflow-y:\s*auto/);
    expect(rule).toMatch(/justify-content:\s*safe center/);
    expect(rule).toMatch(/align-items:\s*safe center/);
    expect(rule).not.toMatch(/(justify-content|align-items):\s*center/);
  });

  it("styles the teacher screens that still scroll with the same scrolling rule, until their own issues", () => {
    expect(css).toMatch(/(^|\n)\.preparing-screen \{/);
  });

  it("never scrolls the results: their stage is in results/results.css, out of the scrolling rule", () => {
    const rules = css.replace(/\/\*[\s\S]*?\*\//g, "");
    for (const match of rules.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
      if (match[1]!.includes(".results-screen")) {
        expect(match[2], match[1]).not.toMatch(/overflow(-y)?:\s*(auto|scroll)/);
      }
    }
    expect(rules).not.toMatch(/\.result-card\s*\{/);
  });

  it("never scrolls the home screen: the address, the library grid and the footer fit one 16:9 stage", () => {
    const home = rule(".home-screen");
    expect(home).toMatch(/overflow:\s*hidden/);
    expect(home).toMatch(/height:\s*100%/);
    expect(home).not.toMatch(/overflow-y:\s*auto/);
    // The library takes what is left between the top and the footer, never more.
    expect(home).toMatch(/grid-template-rows:\s*auto minmax\(0, 1fr\) auto/);
    expect(rule(".library")).toMatch(/grid-template-rows:[^;]*minmax\(0, 1fr\)/);
    // Four columns of two rows of tiles a page: more tiles go on more pages.
    const grid = rule(".library-grid");
    expect(grid).toMatch(/grid-template-columns:\s*repeat\(4, minmax\(0, 1fr\)\)/);
    expect(grid).toMatch(/grid-template-rows:\s*repeat\(2, minmax\(0, 1fr\)\)/);
    // No part of it scrolls on its own, and no bar is stuck over content.
    const start = css.indexOf("Home screen and library grid (ADR 0024)");
    const end = css.indexOf("A risky choice keeps a red label");
    expect(start).toBeGreaterThan(-1);
    expect(end).toBeGreaterThan(start);
    expect(css.slice(start, end)).not.toMatch(/overflow(-y)?:\s*(auto|scroll)|position:\s*sticky|max-height/);
  });

  it("grows the selected tile as a whole, its ⋯ with it, and calms its pulse and the page slide", () => {
    expect(rule(".library-tile:focus-within")).toMatch(/scale:\s*var\(--select-scale\)/);
    expect(rule(".library-tile-button:focus")).toMatch(/scale:\s*none/);
    const calm = reducedMotion();
    for (const selector of [".library-grid.turn-next", ".library-grid.turn-previous", ".library-tile:focus-within"]) {
      expect(calm, selector).toContain(selector);
    }
  });

  it("keeps the library's page arrows in place on a single page, so that the tiles keep their size", () => {
    expect(rule(".library-page-arrow.inactive")).toMatch(/visibility:\s*hidden/);
  });

  it("never scrolls the ready screen: the lobby and the dance settings fit one 16:9 stage", () => {
    const ready = rule(".ready-screen");
    expect(ready).toMatch(/overflow:\s*hidden/);
    expect(ready).toMatch(/height:\s*100%/);
    expect(ready).not.toMatch(/overflow-y:\s*auto/);
    // Their bands share the stage: the middle one takes what is left, never more.
    expect(rule(".lobby")).toMatch(/grid-template-rows:\s*auto minmax\(0, 1fr\) auto/);
    expect(rule(".settings-screen")).toMatch(/grid-template-rows:[^;]*minmax\(0, 1fr\)/);
    expect(rule(".settings-panels")).toMatch(/overflow:\s*hidden/);
    // No part of them scrolls on its own, and no bar is stuck over content.
    const start = css.indexOf("Ready screen (ADR 0022)");
    const end = css.indexOf("The choice of the reference dancer");
    expect(start).toBeGreaterThan(-1);
    expect(css.slice(start, end)).not.toMatch(/overflow(-y)?:\s*(auto|scroll)|position:\s*sticky/);
  });

  it("never lets a settings tab grow past the stage: every box down to the cards can shrink", () => {
    // The chain from the panels to the row of cards: each one shrinks, none is taller than its place.
    expect(rule(".settings-panels")).toMatch(/min-height:\s*0/);
    for (const selector of [".settings-panel", ".settings-panel-body", ".candidates", ".candidate-row"]) {
      expect(rule(selector), selector).toMatch(/min-height:\s*0/);
    }
    for (const selector of [".settings-panel", ".settings-panel-body"]) {
      expect(rule(selector), selector).toMatch(/flex:\s*1 1 auto/);
    }
    for (const selector of [".candidates", ".candidate-row"]) {
      expect(rule(selector), selector).toMatch(/flex:\s*1 1 0/);
    }
    // The setting rows and the line of actions keep their height: the row of cards gives way.
    expect(rule(".setting-row")).toMatch(/flex:\s*none/);
    expect(rule(".candidate-actions")).toMatch(/flex:\s*none/);
    expect(rule(".candidate-actions")).toMatch(/flex-wrap:\s*nowrap/);
  });

  it("sizes the candidates' pictures from the height the row leaves, never past it", () => {
    expect(rule(".candidate-row")).toMatch(/container-type:\s*size/);
    const picture = rule(".candidate-picture");
    expect(picture).toMatch(/aspect-ratio:\s*3 \/ 4/);
    // At most the card's width, and the row's height less the caption and room for the selection.
    expect(picture).toMatch(/width:\s*min\(100%, calc\(\(\d+cqh - [^)]*var\(--candidate-chrome\)\) \* 0\.75\)\)/);
    expect(rule(".candidate-track")).toMatch(/--candidate-chrome:/);
    expect(rule(".candidate-track.has-joined")).toMatch(/--candidate-chrome:/);
  });

  it("keeps the candidates' texts on one line, wide cards ending a text too long with an ellipsis", () => {
    const lines = rule(".candidate-badge");
    expect(lines).toMatch(/white-space:\s*nowrap/);
    expect(lines).toMatch(/text-overflow:\s*ellipsis/);
    expect(css).toMatch(/\.candidate-caption > \*,\s*\.candidate-badge \{/);
    expect(rule(".candidate-slot")).toMatch(/width:\s*\d+(\.\d+)?em/);
    expect(rule(".candidate-separate")).toMatch(/white-space:\s*nowrap/);
  });

  it("leaves room for the selection's outline and scale inside a settings tab, so that it is never cut", () => {
    expect(rule(".settings-panels")).toMatch(/padding-block:\s*calc\(var\(--select-width\) \+ var\(--select-offset\)\)/);
    expect(rule(".candidate-row")).toMatch(/padding-inline:/);
    // The picture leaves a share of the row's height for the 1.06 scale, and pixels for the outline.
    const room = /calc\(\((\d+)cqh - (\d+)px/.exec(rule(".candidate-picture"));
    expect(room).not.toBeNull();
    expect(100 - Number(room![1])).toBeGreaterThanOrEqual(6);
    expect(Number(room![2])).toBeGreaterThanOrEqual(22);
    // The page arrows keep their place on a single page, so that the cards keep theirs.
    expect(rule(".candidate-page-arrow.inactive")).toMatch(/visibility:\s*hidden/);
  });

  it("lays four players out as one row of four cards, in zone order", () => {
    expect(rule(".player-cards")).toMatch(/grid-template-columns:\s*repeat\(4, minmax\(0, 1fr\)\)/);
  });

  it("lets the pause menu take clicks and taps over the round screen, which lets them through", () => {
    expect(rule(".round-screen")).toMatch(/pointer-events:\s*none/);
    expect(rule(".pause-overlay")).toMatch(/pointer-events:\s*auto/);
  });

  it("makes the pause menu's choices big enough to read and hit from the back of a gym", () => {
    const choice = rule(".pause-choice");
    const size = /font-size:\s*([\d.]+)vh/.exec(choice);
    expect(size).not.toBeNull();
    expect(Number(size![1])).toBeGreaterThanOrEqual(4);
    const height = /min-height:\s*([\d.]+)vh/.exec(choice);
    expect(Number(height![1])).toBeGreaterThanOrEqual(8);
  });

  it("counts the resume countdown down calmly when the system asks for less motion", () => {
    expect(reducedMotion()).toContain(".resume-number");
  });

  it("styles no Stop button: a round only pauses", () => {
    expect(css).not.toContain(".stop-button");
  });

  it("draws one selection highlight on every control: a thick outline, a glow and a scale", () => {
    // Cyclers and tabs are buttons, steppers text fields: they all draw it the same way.
    const highlight = rule("input:focus");
    expect(css).toMatch(/button:focus,\s*summary:focus,\s*select:focus,\s*input:focus \{/);
    expect(highlight).toMatch(/outline:\s*var\(--select-width\) solid var\(--select-color\)/);
    expect(highlight).toMatch(/box-shadow:\s*var\(--select-glow\)/);
    expect(rule("button:focus")).toMatch(/scale:\s*var\(--select-scale\)/);
    // 4–6 px, growing with the window: readable on a washed-out projector.
    expect(css).toMatch(/--select-width:\s*clamp\(4px, [\d.]+vh, 6px\)/);
    expect(rule("@keyframes select-pulse")).toMatch(/scale/);
  });

  it("shows the selection on :focus, so that it stays after a click and follows the mouse", () => {
    const rules = css.replace(/\/\*[\s\S]*?\*\//g, "");
    const selectors = [...rules.matchAll(/([^{}]+)\{/g)].map((match) => match[1]!);
    expect(selectors.some((selector) => selector.includes(":focus-visible"))).toBe(false);
    expect(css).not.toContain("--focus-ring");
  });

  it("never fills a button like the cursor: primary and danger buttons have a neutral fill", () => {
    for (const selector of [".primary", ".danger", ".candidate-join", ".tap-to-play"]) {
      expect(rule(selector), selector).not.toMatch(/gradient/);
    }
    expect(rule(".danger")).toMatch(/color:\s*var\(--danger\)/);
  });

  it("marks chosen values with a ✓ badge, a different language from the cursor", () => {
    expect(rule(".candidate.selected .candidate-check")).toMatch(/display:\s*block/);
    // The tab on show is chosen, not selected: a pink tint, never the yellow cursor.
    expect(rule(".settings-tab.current")).toMatch(/background:\s*var\(--selected\)/);
    expect(rule(".settings-tab.current")).not.toMatch(/--select-/);
  });

  it("stops the selection's pulse when the system asks for less motion", () => {
    expect(reducedMotion()).toMatch(/button:focus \{\s*animation: none/);
  });

  it("marks what needs the teacher's eye with a warning-coloured badge", () => {
    expect(rule(".attention-badge")).toMatch(/background:\s*var\(--warning\)/);
    expect(rule(".settings-entry.needs-attention")).toMatch(/border-color:\s*var\(--warning\)/);
  });

  it("asks the question before leaving the lobby over the whole screen", () => {
    expect(rule(".dialog-backdrop")).toMatch(/position:\s*absolute/);
    expect(rule(".dialog-backdrop")).toMatch(/inset:\s*0/);
  });
});

describe("the idle pointer", () => {
  it("hides the pointer over every element while it is idle, whatever their own cursor", () => {
    expect(rule("html.pointer-idle *")).toMatch(/cursor:\s*none\s*!important/);
    expect(css).toMatch(/html\.pointer-idle,\s*html\.pointer-idle \*\s*\{/);
  });

  it("hides the pointer with the class the watcher sets", async () => {
    const { POINTER_IDLE_CLASS } = await import("./pointer-idle");
    expect(css).toContain(`html.${POINTER_IDLE_CLASS} *`);
  });
});
