/**
 * A few helpers to build the DOM. Text always goes in as `textContent`, never as HTML, and no
 * `style` attribute is written: the CSP only allows the app's stylesheet.
 */

/** Creates a `tag` element with `className` and `text`. */
export function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className = "",
  text = "",
): HTMLElementTagNameMap[K] {
  const element = document.createElement(tag);
  if (className !== "") {
    element.className = className;
  }
  if (text !== "") {
    element.textContent = text;
  }
  return element;
}

/** Creates a button that calls `onClick`. */
export function button(className: string, text: string, onClick: () => void): HTMLButtonElement {
  const element = el("button", className, text);
  element.type = "button";
  element.addEventListener("click", onClick);
  return element;
}

/** Shows `element` with `text`, or hides it when `text` is empty. */
export function setMessage(element: HTMLElement, text: string): void {
  element.textContent = text;
  element.hidden = text === "";
}
