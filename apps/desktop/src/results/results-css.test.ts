import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

import { COUNT_UP_DELAY_MS, COUNT_UP_MS, REVEAL_GAP_MS } from "./results-sequence";

const css = readFileSync(new URL("./results.css", import.meta.url), "utf8");
const replayCss = readFileSync(new URL("../replay/replay.css", import.meta.url), "utf8");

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

/** The body of the first rule of `text` whose selector list ends with `selector`. */
function rule(selector: string, text = css): string {
  const pattern = new RegExp(`(^|[\\s,}])${selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\s*\\{`, "m");
  const match = pattern.exec(text);
  expect(match, selector).not.toBeNull();
  return block(text, (match!.index ?? 0) + match![0].length - 1);
}

/** The rules that apply when the system asks for less motion. */
function reducedMotion(): string {
  const at = css.indexOf("@media (prefers-reduced-motion: reduce)");
  expect(at).toBeGreaterThan(-1);
  return block(css, css.indexOf("{", at));
}

describe("the results stylesheet", () => {
  it("never scrolls the results: one 16:9 stage whose replay band takes what is left", () => {
    const stage = rule(".results-screen");
    expect(stage).toMatch(/overflow:\s*hidden/);
    expect(stage).toMatch(/height:\s*100%/);
    expect(stage).toMatch(/grid-template-rows:\s*auto auto minmax\(0, 1fr\) auto/);
    // Nothing scrolls on its own, and nothing is stuck over the content.
    for (const text of [css, replayCss]) {
      expect(text).not.toMatch(/overflow(-y|-x)?:\s*(auto|scroll)|position:\s*sticky/);
    }
  });

  it("lays one to four players out as one row of cards", () => {
    expect(rule(".result-cards")).toMatch(/grid-template-columns:\s*repeat\(var\(--cards\), minmax\(0, 1fr\)\)/);
    expect(rule(".result-cards")).not.toMatch(/flex-wrap/);
  });

  it("keeps the sequence's keys and the menu in one band, so that nothing moves when they swap", () => {
    expect(rule(".results-bottom > .button-row")).toMatch(/grid-area:\s*1 \/ 1/);
  });

  it("lets the replay's skeletons grow and shrink with their band, never past it", () => {
    expect(rule(".replay-slot", replayCss)).toMatch(/min-height:\s*0/);
    const canvas = rule(".replay-canvas", replayCss);
    expect(canvas).toMatch(/height:\s*100%/);
    expect(canvas).toMatch(/aspect-ratio:\s*22 \/ 28/);
  });

  it("animates only transform and opacity, so that integrated graphics keep up", () => {
    const found = [...css.matchAll(/@keyframes\s+([\w-]+)\s*\{/g)];
    expect(found.map((match) => match[1])).toEqual(
      expect.arrayContaining(["finish-in", "results-rise", "medal-land", "winner-in", "winner-ring", "confetti-fly"]),
    );
    for (const match of found) {
      const body = block(css, (match.index ?? 0) + match[0].length - 1);
      for (const [, property] of body.matchAll(/([a-z-]+)\s*:/g)) {
        expect(["transform", "opacity"], match[1]).toContain(property);
      }
    }
  });

  it("hides what the places reveal while the scores count up", () => {
    expect(css).toMatch(
      /\[data-step="scores"\] \.place,\s*[^{]*\[data-step="scores"\] \.fun-title,\s*[^{]*\[data-step="scores"\] \.winner,[^{]*\{\s*opacity: 0;/,
    );
  });

  it("times the CSS steps like the view: details after the count-up, places 550 ms apart", () => {
    expect(rule('.results-screen[data-step="scores"] .seen-moves')).toContain(
      `${COUNT_UP_DELAY_MS + COUNT_UP_MS}ms`,
    );
    expect(rule('.results-screen[data-step="places"] .place')).toContain(`var(--reveal, 0) * ${REVEAL_GAP_MS}ms`);
    expect(rule('.results-screen[data-step="places"] .winner')).toContain("var(--winner-delay");
  });

  it("moves nothing when the system asks for less motion", () => {
    const calm = reducedMotion();
    for (const selector of [".round-finish-text", ".result-card", ".place", ".fun-title", ".winner", ".confetti"]) {
      expect(calm, selector).toContain(selector);
    }
    expect(calm).toMatch(/animation:\s*none !important/);
    expect(calm).toMatch(/\.winner-burst \{\s*display: none;/);
  });

  it("lets a click anywhere skip Fine!, over the round screen that lets clicks through", () => {
    const finish = rule(".round-finish");
    expect(finish).toMatch(/pointer-events:\s*auto/);
    expect(finish).toMatch(/inset:\s*0/);
  });
});
