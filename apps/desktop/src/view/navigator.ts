/**
 * Applies the game's navigation model (`navigation.ts`, ADR 0021) to the page: one selection, the
 * focused element, moved by the navigation commands within the current screen or its open dialog,
 * and moved by the mouse as well, so that the selection is always where the last input was.
 *
 * The screens tell the navigator what it needs through attributes:
 * - `data-nav-scope`: a dialog or a menu over the screen; while it shows, the selection stays in
 *   it (the last one on show wins) and wraps around inside it;
 * - `data-nav-wrap`: a menu, a row of buttons or a grid inside which the selection wraps around;
 * - `data-nav-default`: the element selected when nothing is;
 * - `data-nav-sticky`: a bar stuck to the bottom over content that scrolls (no screen has one
 *   since the ready screen stopped scrolling): the arrows reach it only when nothing else lies
 *   that way, leave it only upwards, and Tab reaches it last;
 * - `data-nav-skip`: an element the commands never select, such as the round's Pause button,
 *   which Space and Escape already press.
 *
 * Going back is an event (`BACK_EVENT`) sent from the selection up to the screen: the innermost
 * part that can go back (a mode, a dialog, the settings screen, then the screen) does, with
 * `onBack`. Pages and tabs work the same way, with `PAGE_EVENT` and `onPage`, and so do the
 * options of the selection (O, the context-menu key), with `OPTIONS_EVENT` and `onOptions`. A value
 * the selection is on (a cycler, a time stepper, a tab bar) takes ← and → for itself with
 * `onAdjust` (`ADJUST_EVENT`); ↑ and ↓ always move the selection. A part that lays its elements out
 * in pages (the library grid) moves the selection itself with `onMove` (`MOVE_EVENT`), before the
 * nearest element in that direction is looked for.
 */

import {
  adjustStep,
  isDirection,
  nearestInDirection,
  navigationCommand,
  readingOrder,
  stepThrough,
  wrapAround,
  ON_CONTROL,
  type Box,
  type Direction,
  type KeyPress,
  type NavigationCommand,
  type SelectionKind,
} from "./navigation";

/** The event that asks the selection's screen, or the innermost part of it that can, to go back. */
export const BACK_EVENT = "navigation-back";

/** The event that asks for the previous (`detail: -1`) or the next (`detail: 1`) page or tab. */
export const PAGE_EVENT = "navigation-page";

/**
 * The event that asks for the previous (`detail: -1`) or the next (`detail: 1`) tab of the
 * library ("I miei balli", "Dai colleghi"): a gamepad's triggers, anywhere on the home screen.
 */
export const TAB_EVENT = "navigation-tab";

/**
 * The event that asks the selection to change its value by one step: `detail: -1` for ←, `1` for
 * →. Sent before ← or → moves the selection; when a part handles it, the selection stays.
 */
export const ADJUST_EVENT = "navigation-adjust";

/**
 * The event that asks the part around the selection to move it in a direction itself (`detail`:
 * `"up"`, `"down"`, `"left"` or `"right"`), such as a grid of pages; sent after `ADJUST_EVENT`.
 * When no part does, the selection moves to the nearest element in that direction.
 */
export const MOVE_EVENT = "navigation-move";

/** The event that asks the selection, or the part around it, to open its options. */
export const OPTIONS_EVENT = "navigation-options";

/** Where an element is on the screen; `getBoundingClientRect` in the page. */
export type Measure = (element: Element) => Box;

/** What can take the focus. */
const FOCUSABLE =
  'button, input:not([type="hidden"]), select, textarea, summary, a[href], [tabindex]:not([tabindex="-1"])';

/** The kinds of `<input>` the teacher types in. */
const TEXT_INPUTS = new Set(["", "text", "url", "search", "email", "tel", "password", "number"]);

/** The class of a text field the teacher is typing in: the caret shows. */
export const EDITING_CLASS = "editing";

/**
 * Calls `handler` when the player asks to go back from inside `element`; `handler` returns whether
 * it went back. The innermost handler that goes back wins. Returns how to stop listening.
 */
export function onBack(element: HTMLElement, handler: () => boolean): () => void {
  const listener = (event: Event): void => {
    if (event.defaultPrevented) {
      return;
    }
    if (handler()) {
      event.preventDefault();
      event.stopPropagation();
    }
  };
  element.addEventListener(BACK_EVENT, listener);
  return () => element.removeEventListener(BACK_EVENT, listener);
}

/**
 * Calls `handler` with the step (`-1` or `1`) when the player asks for the previous or next page
 * or tab from inside `element`; `handler` returns whether it switched. The innermost handler that
 * switches wins. Returns how to stop listening.
 */
export function onPage(element: HTMLElement, handler: (step: -1 | 1) => boolean): () => void {
  return onStep(element, PAGE_EVENT, handler);
}

/**
 * Calls `handler` with the step (`-1` or `1`) when the player asks for the previous or next tab of
 * the library from inside `element` (a gamepad's triggers); `handler` returns whether it switched.
 * Returns how to stop listening.
 */
export function onTab(element: HTMLElement, handler: (step: -1 | 1) => boolean): () => void {
  return onStep(element, TAB_EVENT, handler);
}

/**
 * Calls `handler` with the step (`-1` for ←, `1` for →) when the selection, inside `element`,
 * should change its value instead of moving; `handler` returns whether it changed it (or holds
 * the keys anyway). The innermost handler that does wins. Returns how to stop listening.
 */
export function onAdjust(element: HTMLElement, handler: (step: -1 | 1) => boolean): () => void {
  return onStep(element, ADJUST_EVENT, handler);
}

/**
 * Calls `handler` with the direction when the selection, inside `element`, is about to move;
 * `handler` returns whether it moved the selection itself. The innermost handler that does wins;
 * otherwise the selection moves to the nearest element that way. Returns how to stop listening.
 */
export function onMove(element: HTMLElement, handler: (direction: Direction) => boolean): () => void {
  const listener = (event: Event): void => {
    const direction = (event as CustomEvent<unknown>).detail;
    if (event.defaultPrevented || typeof direction !== "string" || !isDirection(direction as Direction)) {
      return;
    }
    if (handler(direction as Direction)) {
      event.preventDefault();
      event.stopPropagation();
    }
  };
  element.addEventListener(MOVE_EVENT, listener);
  return () => element.removeEventListener(MOVE_EVENT, listener);
}

/**
 * Calls `handler` when the player asks for the options of the selection inside `element`;
 * `handler` returns whether it opened them. The innermost handler that does wins. Returns how to
 * stop listening.
 */
export function onOptions(element: HTMLElement, handler: () => boolean): () => void {
  const listener = (event: Event): void => {
    if (event.defaultPrevented) {
      return;
    }
    if (handler()) {
      event.preventDefault();
      event.stopPropagation();
    }
  };
  element.addEventListener(OPTIONS_EVENT, listener);
  return () => element.removeEventListener(OPTIONS_EVENT, listener);
}

/** Listens to the step events `type` (`detail` is `-1` or `1`) inside `element`. */
function onStep(element: HTMLElement, type: string, handler: (step: -1 | 1) => boolean): () => void {
  const listener = (event: Event): void => {
    const step = (event as CustomEvent<unknown>).detail;
    if (event.defaultPrevented || (step !== -1 && step !== 1)) {
      return;
    }
    if (handler(step)) {
      event.preventDefault();
      event.stopPropagation();
    }
  };
  element.addEventListener(type, listener);
  return () => element.removeEventListener(type, listener);
}

/** Whether `element` is a field the teacher types text in (not a read-only one). */
export function isTextField(element: Element | null): element is HTMLInputElement | HTMLTextAreaElement {
  if (element instanceof HTMLTextAreaElement) {
    return !element.readOnly;
  }
  return element instanceof HTMLInputElement && TEXT_INPUTS.has(element.type) && !element.readOnly;
}

/** Whether `element` is stuck over the scrolling content of its screen (`data-nav-sticky`). */
function isStuck(element: Element): boolean {
  return element.closest("[data-nav-sticky]") !== null;
}

/** The element the selection highlight is drawn on: a hidden radio button's or switch's label. */
function shownPart(element: Element): Element {
  if (element instanceof HTMLInputElement && (element.type === "radio" || element.type === "checkbox")) {
    return element.closest("label") ?? element;
  }
  return element;
}

/** What the navigator works on. */
export interface NavigatorOptions {
  /** Where the screens are drawn: the navigator listens to the mouse there. */
  readonly root: HTMLElement;
  /** The screen on show, or `null`. */
  readonly screen: () => HTMLElement | null;
  /** Where an element is; `getBoundingClientRect` by default. */
  readonly measure?: Measure;
}

/** The one selection of the game, moved by the navigation commands and the mouse. */
export class Navigator {
  private readonly root: HTMLElement;
  private readonly screen: () => HTMLElement | null;
  private readonly measure: Measure;
  /** The text field the teacher is typing in, or `null`. */
  private editing: HTMLElement | null = null;
  /** The element selected last, to select again when the focus got lost (a re-drawn list). */
  private lastSelected: HTMLElement | null = null;

  constructor(options: NavigatorOptions) {
    this.root = options.root;
    this.screen = options.screen;
    this.measure = options.measure ?? ((element) => element.getBoundingClientRect());
    this.root.addEventListener("focusin", (event) => this.focused(event.target));
    this.root.addEventListener("focusout", (event) => {
      if (event.target === this.editing) {
        this.stopEditing();
      }
    });
    this.root.addEventListener("input", (event) => {
      if (isTextField(event.target as Element) && event.target === document.activeElement) {
        this.startEditing(event.target as HTMLElement);
      }
    });
    this.root.addEventListener("pointerdown", (event) => {
      const target = event.target as Element | null;
      if (isTextField(target)) {
        // A click in a text field is for typing.
        this.startEditing(target);
      }
    });
    this.root.addEventListener("mousedown", (event) => this.keepSelection(event));
    this.root.addEventListener("pointermove", (event) => this.hover(event));
  }

  /** The element selected, if it is one the navigation can select, or `undefined`. */
  get selected(): HTMLElement | undefined {
    const active = document.activeElement;
    return active instanceof HTMLElement && this.isSelectable(active) ? active : undefined;
  }

  /**
   * Handles a key press: runs its navigation command, if it has one, and returns whether it did
   * something, so that the page does not act on it as well.
   */
  handleKey(event: KeyboardEvent): boolean {
    const command = navigationCommand(event as KeyPress, this.selectionKind());
    if (command === undefined) {
      return false;
    }
    const handled = command === null || this.run(command);
    if (handled) {
      event.preventDefault();
    }
    return handled;
  }

  /**
   * Runs a navigation command, from the keyboard or any other input. Returns whether it did
   * something: going back where nothing goes back, or a page key where there are no pages, does
   * nothing.
   */
  run(command: NavigationCommand): boolean {
    if (isDirection(command)) {
      return this.move(command);
    }
    switch (command) {
      case "confirm":
        return this.confirm();
      case "back":
        return this.back();
      case "previousPage":
      case "nextPage":
        return this.page(command === "nextPage" ? 1 : -1);
      case "previousTab":
      case "nextTab":
        return this.send(TAB_EVENT, command === "nextTab" ? 1 : -1);
      case "options":
        return this.send(OPTIONS_EVENT, undefined);
      case "next":
      case "previous":
        return this.step(command === "next" ? 1 : -1);
    }
  }

  /**
   * Selects again the element selected last when the selection got lost (the focus is nowhere),
   * as long as it can still be selected. For re-drawn parts of a screen, and buttons that were
   * disabled for a moment.
   */
  restore(): void {
    const active = document.activeElement;
    if (active !== null && active !== document.body && active.isConnected) {
      return;
    }
    const last = this.lastSelected;
    if (last !== null && this.isSelectable(last) && this.scope()?.contains(last)) {
      this.select(last, false);
    }
  }

  /** Selects `element`, scrolling it into view when `scroll`. */
  select(element: HTMLElement, scroll = true): void {
    element.focus({ preventScroll: true });
    if (scroll) {
      shownPart(element).scrollIntoView?.({ block: "nearest", inline: "nearest" });
    }
  }

  /** The dialog or menu the selection stays in, or the screen; `null` when there is no screen. */
  scope(): HTMLElement | null {
    const screen = this.screen();
    if (screen === null) {
      return null;
    }
    const scopes = [...screen.querySelectorAll<HTMLElement>("[data-nav-scope]")].filter(
      (scope) => !scope.closest("[hidden]"),
    );
    return scopes.at(-1) ?? screen;
  }

  /** The elements of the current scope the selection can go to, in the page's order. */
  stops(scope: HTMLElement | null = this.scope()): HTMLElement[] {
    if (scope === null) {
      return [];
    }
    return [...scope.querySelectorAll<HTMLElement>(FOCUSABLE)].filter((element) => this.isSelectable(element));
  }

  /** What the selection is on, for the keys. */
  private selectionKind(): SelectionKind {
    const active = document.activeElement;
    if (!isTextField(active)) {
      return ON_CONTROL;
    }
    return {
      kind: "textField",
      editing: this.editing === active,
      multiline: active instanceof HTMLTextAreaElement,
      submitsForm: active.form !== null,
    };
  }

  /** Whether the selection can be on `element`: shown, enabled, and not skipped. */
  private isSelectable(element: HTMLElement): boolean {
    if (!element.isConnected || !this.root.contains(element) || !element.matches(FOCUSABLE)) {
      return false;
    }
    if ((element as HTMLButtonElement).disabled === true || element.closest("[hidden], [inert], [data-nav-skip]")) {
      return false;
    }
    const folded = element.closest("details:not([open])");
    if (folded !== null && !(element.tagName === "SUMMARY" && element.parentElement === folded)) {
      return false;
    }
    const box = this.measure(shownPart(element));
    return box.width > 0 || box.height > 0;
  }

  /** The element to select when nothing is: the scope's default, the last selected, or the first. */
  private fallback(stops: readonly HTMLElement[], scope: HTMLElement): HTMLElement | undefined {
    const preferred = scope.querySelector<HTMLElement>("[data-nav-default]");
    if (preferred !== null && stops.includes(preferred)) {
      return preferred;
    }
    if (this.lastSelected !== null && stops.includes(this.lastSelected)) {
      return this.lastSelected;
    }
    return this.inReadingOrder(stops)[0];
  }

  /** `stops` in reading order, those stuck over the content (`data-nav-sticky`) last. */
  private inReadingOrder(stops: readonly HTMLElement[]): HTMLElement[] {
    const ordered = (part: readonly HTMLElement[]): HTMLElement[] =>
      readingOrder(part.map((stop) => this.measure(shownPart(stop)))).map((index) => part[index] as HTMLElement);
    return [...ordered(stops.filter((stop) => !isStuck(stop))), ...ordered(stops.filter(isStuck))];
  }

  /** Moves the selection in `direction`; selects the default first when nothing is selected. */
  private move(direction: Direction): boolean {
    const scope = this.scope();
    const stops = this.stops(scope);
    if (scope === null || stops.length === 0) {
      return false;
    }
    const current = this.selected;
    if (current === undefined || !stops.includes(current)) {
      const fallback = this.fallback(stops, scope);
      if (fallback !== undefined) {
        this.select(fallback);
      }
      return true;
    }
    // ← and → change the value the selection is on, if it has one (a cycler, a stepper).
    const step = adjustStep(direction);
    if (step !== undefined && this.dispatch(current, ADJUST_EVENT, step)) {
      return true;
    }
    // A grid of pages moves the selection itself, across its pages.
    if (this.dispatch(current, MOVE_EVENT, direction)) {
      return true;
    }
    const others = stops.filter((stop) => stop !== current);
    const from = this.measure(shownPart(current));
    // What is stuck to the bottom over the scrolling content (the ready screen's action bar)
    // comes after it: from the content, it is reached only when nothing else lies that way, and
    // from it only ↑ leads back into the content (never into what scrolls behind it).
    const stuck = others.filter(isStuck);
    const passes = !isStuck(current)
      ? [others.filter((stop) => !isStuck(stop)), stuck]
      : direction === "up"
        ? [others]
        : [stuck];
    for (const pass of passes) {
      const ahead = nearestInDirection(
        from,
        pass.map((stop) => this.measure(shownPart(stop))),
        direction,
      );
      if (ahead !== undefined) {
        this.select(pass[ahead] as HTMLElement);
        return true;
      }
    }
    // Nothing that way: wrap around inside the menu, the row or the grid, if any.
    const group = current.closest<HTMLElement>("[data-nav-wrap]") ?? (scope.hasAttribute("data-nav-scope") ? scope : null);
    if (group !== null && scope.contains(group)) {
      const inGroup = others.filter((stop) => group.contains(stop));
      const wrapped = wrapAround(
        from,
        inGroup.map((stop) => this.measure(shownPart(stop))),
        direction,
      );
      if (wrapped !== undefined) {
        this.select(inGroup[wrapped] as HTMLElement);
        return true;
      }
    }
    if (direction === "up" || direction === "down") {
      // At the top or the bottom: show the rest of the screen there, such as its title.
      const screen = this.screen();
      screen?.scrollTo?.({ top: direction === "up" ? 0 : screen.scrollHeight });
    }
    return true;
  }

  /** Walks to the next (`1`) or previous (`-1`) element in reading order, wrapping around. */
  private step(step: 1 | -1): boolean {
    const stops = this.stops();
    const next = stepThrough(this.inReadingOrder(stops), this.selected, step);
    if (next === undefined) {
      return false;
    }
    this.select(next);
    return true;
  }

  /**
   * Confirms the selection: presses the button, toggles the switch, chooses the radio button,
   * opens the drop-down, or starts and stops typing in a text field. With nothing selected, it
   * only selects the default: a stray Enter never presses anything unseen.
   */
  private confirm(): boolean {
    const scope = this.scope();
    const stops = this.stops(scope);
    const current = this.selected;
    if (current === undefined || !stops.includes(current)) {
      const fallback = scope === null ? undefined : this.fallback(stops, scope);
      if (fallback === undefined) {
        return false;
      }
      this.select(fallback);
      return true;
    }
    if (isTextField(current)) {
      if (this.editing === current) {
        this.stopEditing();
      } else {
        this.startEditing(current);
      }
      return true;
    }
    if (current instanceof HTMLSelectElement) {
      try {
        current.showPicker();
      } catch {
        // Without a picker, the drop-down still opens with Alt+↓ or the mouse.
      }
      return true;
    }
    current.click();
    return true;
  }

  /**
   * Goes back: stops typing first; otherwise asks the innermost part of the screen that can go
   * back. Returns whether anything went back.
   */
  private back(): boolean {
    const active = document.activeElement;
    if (active instanceof HTMLElement && active === this.editing) {
      this.stopEditing();
      return true;
    }
    return this.send(BACK_EVENT, undefined);
  }

  /** Asks for the previous or next page or tab. */
  private page(step: 1 | -1): boolean {
    return this.send(PAGE_EVENT, step);
  }

  /** Sends `type` from the selection, or from the scope when nothing in it is selected. */
  private send(type: string, detail: unknown): boolean {
    const scope = this.scope();
    if (scope === null) {
      return false;
    }
    const active = document.activeElement;
    const from = active instanceof HTMLElement && scope.contains(active) ? active : scope;
    return this.dispatch(from, type, detail);
  }

  /** Sends `type` from `from`, up the page; returns whether a part handled it. */
  private dispatch(from: HTMLElement, type: string, detail: unknown): boolean {
    const event = new CustomEvent(type, { bubbles: true, cancelable: true, detail });
    from.dispatchEvent(event);
    return event.defaultPrevented;
  }

  private startEditing(field: HTMLElement): void {
    if (this.editing === field) {
      return;
    }
    this.stopEditing();
    this.editing = field;
    field.classList.add(EDITING_CLASS);
  }

  private stopEditing(): void {
    this.editing?.classList.remove(EDITING_CLASS);
    this.editing = null;
  }

  private focused(target: EventTarget | null): void {
    if (!(target instanceof HTMLElement)) {
      return;
    }
    if (target !== this.editing) {
      this.stopEditing();
    }
    if (target.matches(FOCUSABLE)) {
      this.lastSelected = target;
    }
  }

  /** The element the mouse is over that the selection could go to, if any. */
  private underPointer(target: EventTarget | null): HTMLElement | null {
    if (!(target instanceof Element)) {
      return null;
    }
    const label = target.closest("label");
    const control = label === null ? null : (label.control ?? label.querySelector("input, select, textarea"));
    if (control instanceof HTMLElement) {
      return control;
    }
    return target.closest<HTMLElement>(FOCUSABLE);
  }

  /** Mouse and keyboard share one selection: hovering an element selects it. */
  private hover(event: PointerEvent): void {
    if (event.pointerType !== undefined && event.pointerType !== "" && event.pointerType !== "mouse") {
      return;
    }
    const target = this.underPointer(event.target);
    const active = document.activeElement;
    if (target === null || target === active) {
      return;
    }
    if (this.editing !== null && this.editing === active) {
      // Never take the keys away from a teacher who is typing.
      return;
    }
    if (this.isSelectable(target) && this.scope()?.contains(target)) {
      this.select(target, false);
    }
  }

  /**
   * A click on nothing that can be selected (the background, a picture, a text) keeps the
   * selection where it was, instead of losing it. Clicks on scroll bars still scroll.
   */
  private keepSelection(event: MouseEvent): void {
    if (event.button !== 0) {
      return;
    }
    const target = event.target;
    if (!(target instanceof Element) || this.underPointer(target) !== null || target.closest("label")) {
      return;
    }
    if (target.clientWidth > 0 && (event.offsetX > target.clientWidth || event.offsetY > target.clientHeight)) {
      return;
    }
    event.preventDefault();
  }
}
