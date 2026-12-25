// @vitest-environment happy-dom

import { beforeEach, describe, expect, it } from "vitest";

import { DescriptionBand } from "./description-band";

let area: HTMLElement;
let band: DescriptionBand;

function button(text: string, parent: HTMLElement = area): HTMLButtonElement {
  const element = document.createElement("button");
  element.textContent = text;
  parent.append(element);
  return element;
}

beforeEach(() => {
  area = document.createElement("section");
  document.body.replaceChildren(area);
  band = new DescriptionBand(area);
  area.append(band.root);
});

describe("DescriptionBand", () => {
  it("says what the selected element does", () => {
    const mirror = button("Mirror");
    band.describe(mirror, () => "Copy like a mirror");
    mirror.focus();
    expect(band.root.textContent).toBe("Copy like a mirror");
  });

  it("follows the selection from one element to the next", () => {
    const first = button("First");
    const second = button("Second");
    band.describe(first, () => "one");
    band.describe(second, () => "two");
    first.focus();
    second.focus();
    expect(band.root.textContent).toBe("two");
  });

  it("uses the description of the nearest described part around the selection", () => {
    const row = document.createElement("div");
    area.append(row);
    const inner = button("Inner", row);
    band.describe(area, () => "the screen");
    band.describe(row, () => "the row");
    inner.focus();
    expect(band.root.textContent).toBe("the row");
  });

  it("says the fallback text on an element without a description, and nothing without one", () => {
    const plain = button("Plain");
    plain.focus();
    expect(band.root.textContent).toBe("");
    band.otherwise(() => "Pick a tab");
    band.refresh();
    expect(band.root.textContent).toBe("Pick a tab");
  });

  it("reads the description again after the value changed", () => {
    let on = true;
    const toggle = button("Toggle");
    band.describe(toggle, () => (on ? "on" : "off"));
    toggle.focus();
    on = false;
    band.refresh();
    expect(band.root.textContent).toBe("off");
  });

  it("ignores descriptions outside its area", () => {
    const outside = document.createElement("button");
    document.body.append(outside);
    band.describe(document.body, () => "the page");
    band.otherwise(() => "fallback");
    outside.focus();
    band.refresh();
    expect(band.root.textContent).toBe("fallback");
  });
});
