// @vitest-environment happy-dom

import { beforeEach, describe, expect, it } from "vitest";

import { Cycler, cycle } from "./cycler";
import { Navigator } from "./navigator";

describe("cycle", () => {
  const values = ["red", "green", "blue"] as const;

  it("steps to the next and the previous value", () => {
    expect(cycle(values, "red", 1)).toBe("green");
    expect(cycle(values, "blue", -1)).toBe("green");
  });

  it("wraps around at both ends", () => {
    expect(cycle(values, "blue", 1)).toBe("red");
    expect(cycle(values, "red", -1)).toBe("blue");
  });

  it("starts from the first value when the current one is not in the list", () => {
    expect(cycle(["a", "b"], "z", 1)).toBe("a");
    expect(cycle(["a", "b"], undefined, -1)).toBe("a");
  });

  it("has nothing to give from an empty list", () => {
    expect(cycle([], "a", 1)).toBeUndefined();
  });

  it("stays on the only value of a single-value list", () => {
    expect(cycle(["only"], "only", 1)).toBe("only");
    expect(cycle(["only"], "only", -1)).toBe("only");
  });
});

describe("Cycler", () => {
  let chosen: string[];
  let cycler: Cycler<string>;

  function arrow(step: "previous" | "next"): HTMLElement {
    return cycler.root.querySelector<HTMLElement>(`.cycler-${step}`)!;
  }

  beforeEach(() => {
    document.body.replaceChildren();
    chosen = [];
    cycler = new Cycler<string>({
      className: "colour",
      label: "Colour",
      text: (value) => value.toUpperCase(),
      picture: (value) => {
        if (value === "none") {
          return null;
        }
        const dot = document.createElement("i");
        dot.className = `dot-${value}`;
        return dot;
      },
      choose: (value) => chosen.push(value),
    });
    cycler.show(["red", "green", "none"], "green");
    document.body.append(cycler.root);
  });

  it("is one button showing the value, its picture and both arrows", () => {
    expect(cycler.root.tagName).toBe("BUTTON");
    expect(cycler.root.className).toBe("cycler colour");
    expect(cycler.root.querySelector(".cycler-text")!.textContent).toBe("GREEN");
    expect(cycler.root.querySelector(".dot-green")).not.toBeNull();
    expect(arrow("previous").textContent).toBe("◀");
    expect(arrow("next").textContent).toBe("▶");
    expect(cycler.root.dataset.value).toBe("green");
    expect(cycler.root.getAttribute("aria-label")).toBe("Colour: GREEN");
  });

  it("steps on with a click on the value, and each way with the arrows", () => {
    cycler.root.click();
    expect(cycler.value).toBe("none");
    arrow("previous").click();
    expect(cycler.value).toBe("green");
    arrow("next").click();
    arrow("next").click();
    expect(cycler.value).toBe("red");
    expect(chosen).toEqual(["none", "green", "none", "red"]);
  });

  it("hides the picture of a value that has none", () => {
    cycler.show(["none"], "none");
    const picture = cycler.root.querySelector<HTMLElement>(".cycler-picture")!;
    expect(picture.hidden).toBe(true);
    expect(picture.childElementCount).toBe(0);
  });

  it("shows the first value when told of one it does not have", () => {
    cycler.show(["red", "green"], "purple");
    expect(cycler.value).toBe("red");
    expect(chosen).toEqual([]);
  });

  it("does nothing, and says so, with a single value or none", () => {
    cycler.show(["red"], "red");
    expect(cycler.step(1)).toBe(false);
    expect(cycler.root.classList.contains("single")).toBe(true);
    cycler.show([], undefined);
    expect(cycler.step(-1)).toBe(false);
    expect(cycler.value).toBeUndefined();
    expect(cycler.root.getAttribute("aria-label")).toBe("Colour");
    expect(chosen).toEqual([]);
  });

  it("changes nothing while disabled", () => {
    cycler.disabled = true;
    expect(cycler.disabled).toBe(true);
    expect(cycler.step(1)).toBe(false);
    expect(cycler.value).toBe("green");
  });

  it("takes the left and right arrows of the game's navigation, keeping the selection", () => {
    const screen = document.createElement("section");
    const neighbour = document.createElement("button");
    screen.append(cycler.root, neighbour);
    document.body.replaceChildren(screen);
    const navigator = new Navigator({
      root: screen,
      screen: () => screen,
      measure: (element) => ({ left: element === neighbour ? 200 : 0, top: 0, width: 100, height: 40 }),
    });
    cycler.root.focus();
    navigator.run("right");
    expect(cycler.value).toBe("none");
    navigator.run("left");
    navigator.run("left");
    expect(cycler.value).toBe("red");
    expect(document.activeElement).toBe(cycler.root);
    // With a single value, → moves on to the neighbour.
    cycler.show(["red"], "red");
    navigator.run("right");
    expect(document.activeElement).toBe(neighbour);
  });
});
