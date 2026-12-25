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
  it("animates only transform and opacity, so that integrated graphics keep up", () => {
    const animations = keyframes();
    expect(animations.size).toBeGreaterThan(0);
    for (const [name, properties] of animations) {
      for (const property of properties) {
        expect(["transform", "opacity"], `@keyframes ${name}`).toContain(property);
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
      ".winner",
      ".result-card",
      ".result-card.first-place",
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
    const at = css.indexOf(".results-screen {");
    expect(at).toBeGreaterThan(-1);
    const rule = block(css, css.indexOf("{", at));
    expect(rule).toMatch(/overflow-y:\s*auto/);
    expect(rule).toMatch(/justify-content:\s*safe center/);
    expect(rule).toMatch(/align-items:\s*safe center/);
    expect(rule).not.toMatch(/(justify-content|align-items):\s*center/);
  });

  it("styles every teacher screen with the same scrolling rule", () => {
    expect(css).toMatch(/\.home-screen,\s*\.preparing-screen,\s*\.ready-screen,\s*\.results-screen \{/);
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

  it("keeps the start button of the ready screen in view while the settings scroll", () => {
    expect(rule(".action-bar")).toMatch(/position:\s*sticky/);
  });

  it("styles no Stop button: a round only pauses", () => {
    expect(css).not.toContain(".stop-button");
  });

  it("gives every control the same focus ring", () => {
    expect(css).toMatch(/--focus-ring:\s*3px solid var\(--warning\)/);
    for (const selector of [
      "button:focus-visible",
      ".identification-mode input:focus-visible + span",
      ".switch-input:focus-visible + .switch-track",
      ".bib-input:focus-visible + .bib-dot",
      ".more-settings-summary:focus-visible",
    ]) {
      expect(rule(selector), selector).toMatch(/outline:\s*var\(--focus-ring\)/);
    }
  });

  it("makes the bib swatches big, and marks the chosen one and those of other players", () => {
    expect(css).toMatch(/--bib-size:\s*clamp\(2\.6rem/);
    expect(rule(".bib-swatch.selected .bib-dot")).toMatch(/border-color:\s*#fff/);
    expect(rule(".bib-swatch.taken .bib-dot")).toMatch(/opacity:\s*0\.\d+/);
  });
});
