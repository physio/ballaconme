// @vitest-environment happy-dom

import { describe, expect, it } from "vitest";

import { BIB_COLOURS, type BibColour } from "../ipc/contract";
import { stringsFor } from "../i18n/strings";
import { BIB_COLORS } from "../overlay/skeleton";
import { BibPicker, bibWearer } from "./bib-picker";

const it_ = stringsFor("it");
const BIBS: BibColour[] = ["red", "blue", "yellow", "green"];

describe("bibWearer", () => {
  it("finds the player who wears a colour", () => {
    expect(bibWearer(BIBS, "blue", 4)).toBe(1);
    expect(bibWearer(BIBS, "red", 1)).toBe(0);
  });

  it("frees the colour of a player who does not dance this round", () => {
    expect(bibWearer(BIBS, "green", 3)).toBeNull();
    expect(bibWearer(BIBS, "blue", 1)).toBeNull();
  });

  it("finds nobody for a colour no player wears, or with no players", () => {
    expect(bibWearer(BIBS, "orange", 4)).toBeNull();
    expect(bibWearer(BIBS, "red", 0)).toBeNull();
    expect(bibWearer([], "red", 4)).toBeNull();
  });
});

describe("BibPicker", () => {
  function picker(index = 0): { view: BibPicker; chosen: BibColour[] } {
    const chosen: BibColour[] = [];
    const view = new BibPicker(it_, index, (colour) => chosen.push(colour));
    document.body.replaceChildren(view.root);
    return { view, chosen };
  }

  function swatch(view: BibPicker, colour: BibColour): HTMLElement {
    return view.root.querySelector<HTMLElement>(`[data-colour="${colour}"]`)!;
  }

  it("offers the five colours as a group of big swatches, in palette order", () => {
    const { view } = picker();
    expect(view.root.getAttribute("role")).toBe("radiogroup");
    expect(view.root.getAttribute("aria-label")).toBe(it_.bibLabel(1));
    const inputs = [...view.root.querySelectorAll<HTMLInputElement>("input[type=radio]")];
    expect(inputs.map((input) => input.value)).toEqual([...BIB_COLOURS]);
    expect(new Set(inputs.map((input) => input.name))).toEqual(new Set(["bib-1"]));
    for (const colour of BIB_COLOURS) {
      expect(swatch(view, colour).style.getPropertyValue("--bib-color")).toBe(BIB_COLORS[colour]);
    }
  });

  it("rings and ticks the player's own colour", () => {
    const { view } = picker(1);
    view.show(BIBS, 2);
    expect(swatch(view, "blue").classList.contains("selected")).toBe(true);
    expect(swatch(view, "blue").textContent).toBe("✓");
    expect(view.root.querySelector<HTMLInputElement>("input:checked")?.value).toBe("blue");
    expect(view.root.querySelectorAll(".selected")).toHaveLength(1);
  });

  it("marks the colours other dancing players wear with their number, and says so", () => {
    const { view } = picker(0);
    view.show(BIBS, 3);
    expect(swatch(view, "blue").classList.contains("taken")).toBe(true);
    expect(swatch(view, "blue").textContent).toBe("2");
    expect(swatch(view, "yellow").textContent).toBe("3");
    expect(swatch(view, "blue").querySelector("input")?.getAttribute("aria-label")).toBe(
      it_.bibTakenBy("Blu", 2),
    );
    // Player 4 does not dance: green is free.
    expect(swatch(view, "green").classList.contains("taken")).toBe(false);
    expect(swatch(view, "green").textContent).toBe("");
    expect(swatch(view, "orange").querySelector("input")?.getAttribute("aria-label")).toBe("Arancione");
  });

  it("tells which colour the teacher chose, taken or not", () => {
    const { view, chosen } = picker(0);
    view.show(BIBS, 2);
    for (const colour of ["orange", "blue"] as const) {
      const input = swatch(view, colour).querySelector("input")!;
      input.checked = true;
      input.dispatchEvent(new Event("change"));
    }
    expect(chosen).toEqual(["orange", "blue"]);
  });

  it("shows a fresh choice again when shown with new colours", () => {
    const { view } = picker(0);
    view.show(BIBS, 2);
    view.show(["blue", "red", "yellow", "green"], 2);
    expect(view.root.querySelector<HTMLInputElement>("input:checked")?.value).toBe("blue");
    expect(swatch(view, "red").textContent).toBe("2");
    expect(swatch(view, "red").classList.contains("selected")).toBe(false);
  });
});
