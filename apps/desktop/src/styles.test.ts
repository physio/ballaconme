import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

import type { JudgementSize } from "./feedback/emoji";

const css = readFileSync(new URL("./styles.css", import.meta.url), "utf8");
const resultsCss = readFileSync(new URL("./results/results.css", import.meta.url), "utf8");
const replayCss = readFileSync(new URL("./replay/replay.css", import.meta.url), "utf8");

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

  it("never scrolls the loading screen: the picture and the dancer take what the lines leave", () => {
    const loading = rule(".loading-screen");
    expect(loading).toMatch(/overflow:\s*hidden/);
    expect(loading).toMatch(/height:\s*100%/);
    expect(loading).toMatch(/grid-template-rows:\s*auto minmax\(0, 1fr\)/);
    expect(rule(".loading-stage")).toMatch(/min-height:\s*0/);
    const start = css.indexOf("The loading screen (ADR 0030)");
    const end = css.indexOf("Ready screen (ADR 0022)");
    expect(start).toBeGreaterThan(-1);
    expect(end).toBeGreaterThan(start);
    expect(css.slice(start, end)).not.toMatch(/overflow(-y)?:\s*(auto|scroll)|position:\s*sticky/);
  });

  it("dances the loading dancer one frame at a time, and holds its first pose with less motion", () => {
    expect(rule(".dancer-frame")).toMatch(/animation:\s*dancer-step [\d.]+s steps\(1, end\) infinite/);
    expect(keyframes().get("dancer-step")).toEqual(new Set(["opacity"]));
    const calm = reducedMotion();
    expect(calm).toMatch(/\.dancer-frame,[^{]*\{[^}]*animation:\s*none/);
    expect(calm).toMatch(/\.dancer-frame:first-child \{[^}]*opacity:\s*1/);
  });

  it("brings the lobby in after the loading with a rise, only a fade with less motion", () => {
    expect(rule(".screen.arrive")).toMatch(/animation:\s*arrive \d+ms/);
    expect(keyframes().get("arrive")).toEqual(new Set(["opacity", "transform"]));
    expect(reducedMotion()).toMatch(/\.screen\.arrive \{[^}]*animation-name:\s*fade-in/);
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

  it("never scrolls the home screen: the address and the library grid fit one 16:9 stage", () => {
    const home = rule(".home-screen");
    expect(home).toMatch(/overflow:\s*hidden/);
    expect(home).toMatch(/height:\s*100%/);
    expect(home).not.toMatch(/overflow-y:\s*auto/);
    // The library takes what is left under the top, never more: the prompt bar has its own band.
    expect(home).toMatch(/grid-template-rows:\s*auto minmax\(0, 1fr\)\s*;/);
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

  it("marks a tile ready in its picture's top-left corner, on one line, clear of the ⋯ in the other", () => {
    const ready = rule(".library-tile-ready");
    expect(ready).toMatch(/position:\s*absolute/);
    expect(ready).toMatch(/left:\s*0\.4rem/);
    expect(ready).toMatch(/top:\s*0\.4rem/);
    expect(ready).toMatch(/white-space:\s*nowrap/);
    expect(ready).toMatch(/text-overflow:\s*ellipsis/);
    expect(ready).toMatch(/max-width:\s*calc\(100% - 8 \* var\(--su\) - 1rem\)/);
    expect(rule(".library-tile-options")).toMatch(/right:/);
  });

  it("keeps the game menu's question and status as wide as its choices, never wider than the stage", () => {
    for (const selector of [".game-menu-question", ".game-menu-status", ".game-menu-version"]) {
      expect(rule(selector), selector).toMatch(/width:\s*min\(80vw, calc\(70 \* var\(--su\)\)\)/);
    }
  });

  it("shows the app version in the game menu at the smallest readable size, breaking a long one", () => {
    const version = rule(".game-menu-version");
    expect(version).toMatch(/font-size:\s*var\(--text-min\)/);
    expect(version).toMatch(/overflow-wrap:\s*anywhere/);
    expect(version).toMatch(/color:\s*var\(--muted\)/);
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
    // The join badge sits on the card's corner: it takes no room from the picture.
    expect(css).not.toMatch(/\.candidate-track\.has-joined/);
    expect(rule(".candidate-separate")).toMatch(/position:\s*absolute/);
    expect(rule(".candidate-slot")).toMatch(/position:\s*relative/);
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

/** The 720p stage, the smallest the type scale is checked at: 1 % of its height is 7.2 px. */
const STAGE_720P = { vh: 7.2, vw: 12.8 };

/** The custom properties of `:root`, by name, as written. */
function tokens(): Map<string, string> {
  const root = block(css, css.indexOf("{", css.indexOf(":root")));
  return new Map([...root.matchAll(/(--[\w-]+):\s*([^;]+);/g)].map((match) => [match[1]!, match[2]!.trim()]));
}

/**
 * The size in pixels of a CSS length at the 720p stage, as far as the stylesheets write them:
 * numbers, `px`, `vh`, `vw`, `var()` of a token, `calc()` of products and sums, `min()` and
 * `max()`. `null` for what depends on the parent (`em`, `%`, `inherit`).
 */
function pixels(value: string, known: Map<string, string>, judgementSize = "12.5vh"): number | null {
  const text = value.trim();
  if (/^(inherit|[\d.]+(em|%))$/.test(text)) {
    return null;
  }
  const evaluate = (expression: string): number => {
    let source = expression
      .replace(/var\((--[\w-]+)\)/g, (_, name: string) => {
        const token = name === "--judgement-size" ? judgementSize : known.get(name);
        if (token === undefined) {
          throw new Error(`unknown token ${name}`);
        }
        return `(${token})`;
      })
      .replace(/calc\(/g, "(");
    for (let guard = 0; guard < 20 && /var\(|calc\(/.test(source); guard += 1) {
      source = source
        .replace(/var\((--[\w-]+)\)/g, (_, name: string) => `(${known.get(name) ?? "NaN"})`)
        .replace(/calc\(/g, "(");
    }
    source = source
      .replace(/([\d.]+)px/g, "$1")
      .replace(/([\d.]+)vh/g, `($1*${STAGE_720P.vh})`)
      .replace(/([\d.]+)vw/g, `($1*${STAGE_720P.vw})`)
      .replace(/min\(/g, "Math.min(")
      .replace(/max\(/g, "Math.max(");
    expect(source, expression).toMatch(/^[\d.\s()*/+\-,Mathminax]+$/);
    return Number(new Function(`return ${source};`)());
  };
  return evaluate(text);
}

/** Every `font-size` of a stylesheet, with the selector of its rule. */
function fontSizes(sheet: string): { selector: string; value: string }[] {
  const found: { selector: string; value: string }[] = [];
  for (const match of sheet.matchAll(/font-size:\s*([^;]+);/g)) {
    const before = sheet.slice(0, match.index);
    const open = before.lastIndexOf("{");
    const selector = before
      .slice(before.lastIndexOf("}", open) + 1, open)
      .replace(/\/\*[\s\S]*?\*\//g, "")
      .trim();
    found.push({ selector, value: match[1]!.trim() });
  }
  return found;
}

describe("the type scale (ADR 0025)", () => {
  const known = tokens();
  const minimum = pixels("var(--text-min)", known)!;

  it("measures type in stage units: 1 % of the height of the largest 16:9 stage the window holds", () => {
    expect(known.get("--su")).toBe("min(1vh, 0.5625vw)");
    // 3 units: 21.6 px at 720p, a line a class reads from the back of a gym.
    expect(minimum).toBeCloseTo(21.6, 5);
  });

  it("orders the type scale from the minimum up, titles and names from 5 units", () => {
    const sizes = ["--text-min", "--text-s", "--text-m", "--text-l", "--text-name", "--text-xl", "--text-display"].map(
      (name) => pixels(`var(${name})`, known)!,
    );
    for (let index = 1; index < sizes.length; index += 1) {
      expect(sizes[index], `step ${index}`).toBeGreaterThanOrEqual(sizes[index - 1]!);
    }
    expect(pixels("var(--text-name)", known)).toBeGreaterThanOrEqual(5 * STAGE_720P.vh);
  });

  it("writes no text smaller than the minimum in any stylesheet, the developers' overlay aside", () => {
    const sheets = { "styles.css": css, "results.css": resultsCss, "replay.css": replayCss };
    for (const [name, sheet] of Object.entries(sheets)) {
      const sizes = fontSizes(sheet);
      expect(sizes.length, name).toBeGreaterThan(0);
      for (const { selector, value } of sizes) {
        const size = pixels(value, known);
        if (size === null) {
          // Relative to the parent's size: never smaller than it.
          expect(/^inherit$/.test(value) || Number.parseFloat(value) >= 1, `${name} ${selector}: ${value}`).toBe(
            true,
          );
          continue;
        }
        expect(size, `${name} ${selector}: ${value}`).toBeGreaterThanOrEqual(minimum - 1e-9);
      }
    }
    // The `font` shorthand only resets fonts to the parent's, but for the overlay players never see.
    for (const match of css.matchAll(/(?<![-\w])font:\s*([^;]+);/g)) {
      const before = css.slice(0, match.index);
      const selector = before
        .slice(before.lastIndexOf("}", before.lastIndexOf("{")) + 1, before.lastIndexOf("{"))
        .replace(/\/\*[\s\S]*?\*\//g, "")
        .trim();
      expect(match[1] === "inherit" || selector === ".developer-overlay", selector).toBe(true);
    }
  });

  it("makes the titles, the player names, the scores and Si balla! 5 units or more", () => {
    const five = 5 * STAGE_720P.vh;
    for (const selector of [".screen-title", ".primary.big", ".score"]) {
      const value = /font-size:\s*([^;]+);/.exec(rule(selector));
      expect(value, selector).not.toBeNull();
      expect(pixels(value![1]!, known), selector).toBeGreaterThanOrEqual(five);
    }
    for (const selector of [".player-name", ".final-score"]) {
      const at = resultsCss.indexOf(`${selector} {`);
      expect(at, selector).toBeGreaterThan(-1);
      const value = /font-size:\s*([^;]+);/.exec(block(resultsCss, resultsCss.indexOf("{", at)));
      expect(pixels(value![1]!, known), selector).toBeGreaterThanOrEqual(five);
    }
  });

  it("works the judgement's run label out from the smallest emoji at the minimum or more", () => {
    expect(pixels("calc(var(--judgement-size) * 0.26)", known, "12.5vh")).toBeGreaterThanOrEqual(minimum);
  });

  it("evaluates the lengths it checks, and refuses those it cannot", () => {
    expect(pixels("calc(3 * var(--su))", known)).toBeCloseTo(21.6, 5);
    expect(pixels("5vh", known)).toBeCloseTo(36, 5);
    expect(pixels("1.5em", known)).toBeNull();
    expect(pixels("inherit", known)).toBeNull();
    expect(() => pixels("var(--no-such-token)", known)).toThrow();
  });

  it("keeps a band for the prompt bar under every screen but the round's, which it overlays", () => {
    expect(known.get("--prompt-bar-height")).toMatch(/var\(--su\)/);
    expect(rule(".screen-layer")).toMatch(/inset:\s*0 0 var\(--prompt-bar-height\)/);
    expect(rule('#app[data-screen="round"] .screen-layer')).toMatch(/inset:\s*0/);
    const bar = rule(".prompt-bar");
    expect(bar).toMatch(/position:\s*absolute/);
    expect(bar).toMatch(/height:\s*var\(--prompt-bar-height\)/);
    expect(bar).toMatch(/font-size:\s*var\(--text-s\)/);
    expect(bar).not.toMatch(/var\(--muted\)/);
  });

  it("draws the prompt bar's keycaps as light keys, readable on the dark band", () => {
    const keycap = rule(".keycap");
    expect(keycap).toMatch(/background:\s*var\(--text\)/);
    expect(keycap).toMatch(/color:\s*var\(--bg-deep\)/);
  });

  it("keeps the muted text light enough to read on a projector", () => {
    const muted = known.get("--muted")!;
    expect(muted).toMatch(/^#[0-9a-f]{6}$/i);
    const channels = [1, 3, 5].map((at) => Number.parseInt(muted.slice(at, at + 2), 16));
    expect(Math.min(...channels), muted).toBeGreaterThanOrEqual(0xc8);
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
