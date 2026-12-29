/**
 * The game's navigation model (ADR 0021), as pure functions: which navigation command a key
 * press is, and where the selection goes for each command, from the elements' bounding boxes.
 *
 * One cursor, the selection, is always on one element of the screen or of its open dialog. The
 * arrow keys move it to the nearest element in that direction, Enter and Space confirm it, Escape
 * and Backspace go back, PageUp and PageDown switch pages or tabs, and Tab and Shift+Tab walk the
 * elements in reading order. `navigator.ts` applies these to the page; gamepads
 * (`input/gamepad-mapping.ts`) feed the same commands, and presentation remotes send keys.
 */

/** A direction of the arrow keys. */
export type Direction = "up" | "down" | "left" | "right";

/**
 * What the players ask of the selection, whatever the input: move it in a direction, confirm it,
 * go back, switch to the previous or next page (or tab), switch the library's tabs (a gamepad's
 * triggers, which no key gives), open the options of the selection (the secondary key of a game,
 * such as a tile's options menu), or walk to the next or previous element in reading order (Tab
 * and Shift+Tab).
 */
export type NavigationCommand =
  | Direction
  | "confirm"
  | "back"
  | "previousPage"
  | "nextPage"
  | "previousTab"
  | "nextTab"
  | "options"
  | "next"
  | "previous";

/** The directions, in the order of the arrow keys' names. */
export const DIRECTIONS: readonly Direction[] = ["up", "down", "left", "right"];

/** Whether `command` moves the selection in a direction. */
export function isDirection(command: NavigationCommand): command is Direction {
  return (DIRECTIONS as readonly string[]).includes(command);
}

/**
 * The step ← or → asks of a value the selection is on (a cycler, a time stepper, a tab bar):
 * `-1` for ←, `1` for →, `undefined` for ↑ and ↓, which always move the selection.
 */
export function adjustStep(direction: Direction): -1 | 1 | undefined {
  switch (direction) {
    case "left":
      return -1;
    case "right":
      return 1;
    default:
      return undefined;
  }
}

/**
 * What the selection is on, as far as the keys are concerned: a text field, which the teacher may
 * be typing in (`editing`), or anything else (a button, a toggle, a drop-down, or nothing).
 */
export type SelectionKind =
  | { readonly kind: "control" }
  | {
      readonly kind: "textField";
      /** Whether the teacher is typing in it: the keys that edit text then edit text. */
      readonly editing: boolean;
      /** Whether it holds several lines, so that ↑ and ↓ move between them. */
      readonly multiline: boolean;
      /** Whether Enter submits its form, as typing a video address and pressing Enter does. */
      readonly submitsForm: boolean;
    };

/** The selection on anything but a text field. */
export const ON_CONTROL: SelectionKind = { kind: "control" };

/** The key press the navigation reads. */
export type KeyPress = Pick<
  KeyboardEvent,
  "key" | "altKey" | "ctrlKey" | "metaKey" | "shiftKey" | "repeat" | "isComposing"
>;

/**
 * The navigation command of a key press on `selection`; `null` for a key the navigation takes but
 * that does nothing (a held-down Enter, Space, Escape or Backspace, which would otherwise repeat);
 * `undefined` for a key the page or the browser should handle as usual (typing, F11, shortcuts).
 *
 * In a text field being edited, the keys that edit text keep doing so: ← → move the caret, Space
 * types a space, Backspace deletes, and Enter submits the field's form, if it has one. ↑ and ↓
 * leave a single-line field; Escape stops editing (the text stays), and a second Escape goes back.
 * In a text field that is selected but not edited, the arrows move on, Enter and Space start
 * editing, and Backspace still deletes, so that a hurried Backspace never throws a video away.
 * O and the context-menu key open the options of the selection, except in a text field, where O is
 * typed and the context-menu key opens the field's own menu (to paste). F5 and Shift+F5, which a
 * presentation remote sends to start a slide show, confirm (ADR 0026).
 */
export function navigationCommand(press: KeyPress, selection: SelectionKind): NavigationCommand | null | undefined {
  if (press.isComposing || press.altKey || press.ctrlKey || press.metaKey) {
    return undefined;
  }
  const typing = selection.kind === "textField" && selection.editing;
  const inTextField = selection.kind === "textField";
  if (press.key === "Tab") {
    return press.shiftKey ? "previous" : "next";
  }
  if (press.key === "F5") {
    // A presentation remote's "start the slide show", with or without Shift.
    return press.repeat ? null : "confirm";
  }
  if (press.shiftKey) {
    // Shift+arrows select text, Shift+Space types; none of them navigates.
    return undefined;
  }
  switch (press.key) {
    case "ArrowUp":
    case "Up":
      return typing && selection.multiline ? undefined : "up";
    case "ArrowDown":
    case "Down":
      return typing && selection.multiline ? undefined : "down";
    case "ArrowLeft":
    case "Left":
      return typing ? undefined : "left";
    case "ArrowRight":
    case "Right":
      return typing ? undefined : "right";
    case "Enter":
      if (typing && (selection.submitsForm || selection.multiline)) {
        return undefined;
      }
      return press.repeat ? null : "confirm";
    case " ":
    case "Spacebar":
      if (typing) {
        return undefined;
      }
      return press.repeat ? null : "confirm";
    case "Escape":
    case "Esc":
      return press.repeat ? null : "back";
    case "Backspace":
      if (inTextField) {
        return undefined;
      }
      return press.repeat ? null : "back";
    case "PageUp":
      return "previousPage";
    case "PageDown":
      return "nextPage";
    case "o":
    case "O":
    case "ContextMenu":
      if (inTextField) {
        return undefined;
      }
      return press.repeat ? null : "options";
    default:
      return undefined;
  }
}

/** Where an element is on the screen, in CSS pixels, like `getBoundingClientRect()`. */
export interface Box {
  readonly left: number;
  readonly top: number;
  readonly width: number;
  readonly height: number;
}

/**
 * How much a step aside weighs against a step ahead when choosing the nearest element: an element
 * a little further ahead but in line beats one just ahead but far aside.
 */
export const ORTHOGONAL_WEIGHT = 3;

/** Less than a pixel: two centres this close are level. */
const LEVEL = 0.5;

const right = (box: Box): number => box.left + box.width;
const bottom = (box: Box): number => box.top + box.height;
const centerX = (box: Box): number => box.left + box.width / 2;
const centerY = (box: Box): number => box.top + box.height / 2;

/** Whether `direction` is ← or →. */
function horizontal(direction: Direction): boolean {
  return direction === "left" || direction === "right";
}

/** Whether every side of `box` is a finite number and its size is not negative. */
function measurable(box: Box): boolean {
  return (
    Number.isFinite(box.left) &&
    Number.isFinite(box.top) &&
    Number.isFinite(box.width) &&
    Number.isFinite(box.height) &&
    box.width >= 0 &&
    box.height >= 0
  );
}

/** How far the centre of `to` lies past the centre of `from` in `direction` (negative: behind). */
function ahead(from: Box, to: Box, direction: Direction): number {
  switch (direction) {
    case "right":
      return centerX(to) - centerX(from);
    case "left":
      return centerX(from) - centerX(to);
    case "down":
      return centerY(to) - centerY(from);
    case "up":
      return centerY(from) - centerY(to);
  }
}

/** The gap between the facing edges of `from` and `to` in `direction`: 0 when they overlap. */
function gapAhead(from: Box, to: Box, direction: Direction): number {
  switch (direction) {
    case "right":
      return Math.max(0, to.left - right(from));
    case "left":
      return Math.max(0, from.left - right(to));
    case "down":
      return Math.max(0, to.top - bottom(from));
    case "up":
      return Math.max(0, from.top - bottom(to));
  }
}

/**
 * How much `from` and `to` overlap across `direction` (along the rows for ← →, along the columns
 * for ↑ ↓): negative for the gap between them when they do not.
 */
function overlapAcross(from: Box, to: Box, direction: Direction): number {
  return horizontal(direction)
    ? Math.min(bottom(from), bottom(to)) - Math.max(from.top, to.top)
    : Math.min(right(from), right(to)) - Math.max(from.left, to.left);
}

/**
 * Whether `to` lies in `direction` from `from`: its centre past `from`'s, and the two not mostly
 * side by side along it (overlapping by less than half the narrower one), so that an element
 * below but a little to the left is "down", never "left".
 */
function lies(from: Box, to: Box, direction: Direction): boolean {
  if (ahead(from, to, direction) <= LEVEL) {
    return false;
  }
  const along = horizontal(direction)
    ? Math.min(right(from), right(to)) - Math.max(from.left, to.left)
    : Math.min(bottom(from), bottom(to)) - Math.max(from.top, to.top);
  const narrower = horizontal(direction) ? Math.min(from.width, to.width) : Math.min(from.height, to.height);
  return along < narrower / 2;
}

/** How far apart the centres of `from` and `to` are across `direction`. */
function offsetAcross(from: Box, to: Box, direction: Direction): number {
  return horizontal(direction)
    ? Math.abs(centerY(to) - centerY(from))
    : Math.abs(centerX(to) - centerX(from));
}

/**
 * The index in `candidates` of the element the selection moves to from `from` in `direction`: of
 * those that lie that way (centre past `from`'s, and not mostly side by side with it along that
 * direction), the nearest, a step aside weighing
 * `ORTHOGONAL_WEIGHT` steps ahead, then the one most in line; `undefined` when there is none.
 * Boxes that cannot be measured are skipped. `candidates` should not hold `from` itself.
 */
export function nearestInDirection(
  from: Box,
  candidates: readonly Box[],
  direction: Direction,
): number | undefined {
  if (!measurable(from)) {
    return undefined;
  }
  let best: { index: number; score: number; offset: number } | undefined;
  candidates.forEach((to, index) => {
    if (!measurable(to) || !lies(from, to, direction)) {
      return;
    }
    const aside = Math.max(0, -overlapAcross(from, to, direction));
    const score = gapAhead(from, to, direction) + ORTHOGONAL_WEIGHT * aside;
    const offset = offsetAcross(from, to, direction);
    if (
      best === undefined ||
      score < best.score - LEVEL ||
      (Math.abs(score - best.score) <= LEVEL && offset < best.offset)
    ) {
      best = { index, score, offset };
    }
  });
  return best?.index;
}

/**
 * The index in `candidates` the selection wraps around to when nothing lies past `from` in
 * `direction`, inside a menu or a grid: of those in the same row (for ← →) or column (for ↑ ↓) as
 * `from`, the furthest the other way, then the one most in line; `undefined` when `from` is
 * alone in its row or column.
 */
export function wrapAround(from: Box, candidates: readonly Box[], direction: Direction): number | undefined {
  if (!measurable(from)) {
    return undefined;
  }
  let best: { index: number; behind: number; offset: number } | undefined;
  candidates.forEach((to, index) => {
    if (!measurable(to) || overlapAcross(from, to, direction) <= 0) {
      return;
    }
    const behind = -ahead(from, to, direction);
    if (behind <= LEVEL) {
      return;
    }
    const offset = offsetAcross(from, to, direction);
    if (
      best === undefined ||
      behind > best.behind + LEVEL ||
      (Math.abs(behind - best.behind) <= LEVEL && offset < best.offset)
    ) {
      best = { index, behind, offset };
    }
  });
  return best?.index;
}

/**
 * The indices of `boxes` in reading order, as the eye goes through a screen: row by row from the
 * top, each row from the left. A box starts a new row unless its centre lies within the height of
 * the row's first box. Boxes that cannot be measured come last, in their order.
 */
export function readingOrder(boxes: readonly Box[]): number[] {
  const measured = boxes.map((box, index) => ({ box, index })).filter(({ box }) => measurable(box));
  measured.sort((a, b) => a.box.top - b.box.top || a.box.left - b.box.left || a.index - b.index);
  const rows: { first: Box; items: { box: Box; index: number }[] }[] = [];
  for (const item of measured) {
    const row = rows.at(-1);
    if (row !== undefined && centerY(item.box) <= bottom(row.first)) {
      row.items.push(item);
    } else {
      rows.push({ first: item.box, items: [item] });
    }
  }
  const ordered = rows.flatMap((row) =>
    [...row.items].sort((a, b) => a.box.left - b.box.left || a.index - b.index).map(({ index }) => index),
  );
  const unmeasured = boxes.map((box, index) => ({ box, index })).filter(({ box }) => !measurable(box));
  return [...ordered, ...unmeasured.map(({ index }) => index)];
}

/**
 * The element `step` places from `current` in `order` (1: the next, -1: the previous), wrapping
 * around at both ends; the first (or, going back, the last) when `current` is not in it, and
 * `undefined` when `order` is empty.
 */
export function stepThrough<T>(order: readonly T[], current: T | undefined, step: 1 | -1): T | undefined {
  if (order.length === 0) {
    return undefined;
  }
  const at = current === undefined ? -1 : order.indexOf(current);
  if (at < 0) {
    return step === 1 ? order[0] : order.at(-1);
  }
  return order[(at + step + order.length) % order.length];
}
