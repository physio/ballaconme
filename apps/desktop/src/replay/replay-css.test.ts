import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

const css = readFileSync(new URL("./replay.css", import.meta.url), "utf8");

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

describe("the replay stylesheet", () => {
  it("animates only transform and opacity, so that integrated graphics keep up", () => {
    const found = [...css.matchAll(/@keyframes\s+([\w-]+)\s*\{/g)];
    expect(found.length).toBeGreaterThan(0);
    for (const match of found) {
      const body = block(css, (match.index ?? 0) + match[0].length - 1);
      for (const [, property] of body.matchAll(/([a-z-]+)\s*:/g)) {
        expect(["transform", "opacity"], match[1]).toContain(property);
      }
    }
  });

  it("does not fade the replay in when the system asks for less motion", () => {
    const at = css.indexOf("@media (prefers-reduced-motion: reduce)");
    expect(at).toBeGreaterThan(-1);
    expect(block(css, css.indexOf("{", at))).toMatch(/\.replay \{\s*animation: none;/);
  });

  it("takes no room on the results when there is no replay", () => {
    expect(css).toMatch(/\.replay-slot:empty \{\s*display: none;/);
  });
});
