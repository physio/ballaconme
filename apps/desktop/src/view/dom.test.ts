// @vitest-environment happy-dom

import { describe, expect, it } from "vitest";

import { button, el, setMessage } from "./dom";

describe("el", () => {
  it("creates an element with a class and text", () => {
    const element = el("p", "error", "Oops");
    expect(element.tagName).toBe("P");
    expect(element.className).toBe("error");
    expect(element.textContent).toBe("Oops");
  });

  it("puts text in as text, never as HTML", () => {
    const element = el("div", "", "<img src=x>");
    expect(element.childElementCount).toBe(0);
    expect(element.textContent).toBe("<img src=x>");
  });

  it("leaves out an empty class and text", () => {
    const element = el("span");
    expect(element.hasAttribute("class")).toBe(false);
    expect(element.textContent).toBe("");
  });
});

describe("button", () => {
  it("creates a plain button that calls back on click", () => {
    let clicks = 0;
    const element = button("primary", "Go", () => (clicks += 1));
    expect(element.type).toBe("button");
    element.click();
    expect(clicks).toBe(1);
  });

  it("does not call back while disabled", () => {
    let clicks = 0;
    const element = button("primary", "Go", () => (clicks += 1));
    element.disabled = true;
    element.click();
    expect(clicks).toBe(0);
  });
});

describe("setMessage", () => {
  it("shows a message and hides an empty one", () => {
    const element = el("p");
    setMessage(element, "Hello");
    expect(element.hidden).toBe(false);
    expect(element.textContent).toBe("Hello");
    setMessage(element, "");
    expect(element.hidden).toBe(true);
    expect(element.textContent).toBe("");
  });
});
