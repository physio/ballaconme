/**
 * The gamepad mapping (ADR 0026), as pure functions: which game command each button of a gamepad
 * gives, which direction the D-pad and the left stick hold, and when a held direction repeats, as
 * a held arrow key does. `gamepad-input.ts` reads the pads on animation frames and feeds these.
 *
 * The buttons follow the browser's standard gamepad layout ("standard" mapping): the bottom face
 * button confirms, the right one goes back, the left one opens the selection's options, the
 * shoulder buttons switch pages or tabs, the triggers switch the library's tabs (ADR 0033), Back goes back and Start pauses a round (and confirms
 * elsewhere). A gamepad only ever drives the menus and the pause, never the scoring.
 */

import { DIRECTIONS, type Direction, type NavigationCommand } from "../view/navigation";

/**
 * What a gamepad asks of the game: a navigation command (ADR 0021), or `start`, the Start button,
 * which pauses or resumes a round and confirms everywhere else.
 */
export type GamepadCommand = NavigationCommand | "start";

/** The buttons of the standard layout that give a command, by their index. */
export const GAMEPAD_BUTTONS: ReadonlyMap<number, Exclude<GamepadCommand, Direction>> = new Map([
  [0, "confirm"], // bottom face button
  [1, "back"], // right face button
  [2, "options"], // left face button
  [4, "previousPage"], // left shoulder button
  [5, "nextPage"], // right shoulder button
  [6, "previousTab"], // left trigger
  [7, "nextTab"], // right trigger
  [8, "back"], // Back (Select, View)
  [9, "start"], // Start (Menu)
]);

/** The D-pad's buttons of the standard layout, by their index. */
export const DPAD_BUTTONS: ReadonlyMap<number, Direction> = new Map([
  [12, "up"],
  [13, "down"],
  [14, "left"],
  [15, "right"],
]);

/**
 * How far the left stick must lean, from 0 (centre) to 1 (all the way), before it holds a
 * direction: a worn stick that rests a little off centre never moves the selection.
 */
export const STICK_DEAD_ZONE = 0.5;

/** How long a direction must be held before it repeats, in milliseconds, as a held arrow key. */
export const REPEAT_DELAY_MS = 400;

/** How often a held direction repeats after the first delay, in milliseconds. */
export const REPEAT_INTERVAL_MS = 150;

/** What a gamepad holds at one moment: which buttons are pressed, and where its axes lean. */
export interface PadSnapshot {
  /** Whether each button is pressed, by its index in the standard layout. */
  readonly buttons: readonly boolean[];
  /** Each axis from -1 to 1: the left stick's horizontal (0, right is positive) and vertical (1, down is positive) first. */
  readonly axes: readonly number[];
}

/**
 * The direction the left stick holds: the axis that leans furthest, once past the dead zone (the
 * vertical one on a tie); `undefined` in the dead zone, and for an axis that is not a number.
 */
export function stickDirection(x: number, y: number, deadZone = STICK_DEAD_ZONE): Direction | undefined {
  const across = Number.isFinite(x) ? Math.abs(x) : 0;
  const along = Number.isFinite(y) ? Math.abs(y) : 0;
  if (Math.max(across, along) < deadZone) {
    return undefined;
  }
  if (along >= across) {
    return y < 0 ? "up" : "down";
  }
  return x < 0 ? "left" : "right";
}

/** The directions `pad` holds, with its D-pad or its left stick, in the order of `DIRECTIONS`. */
export function heldDirections(pad: PadSnapshot): Direction[] {
  const held = new Set<Direction>();
  for (const [index, direction] of DPAD_BUTTONS) {
    if (pad.buttons[index] === true) {
      held.add(direction);
    }
  }
  const stick = stickDirection(pad.axes[0] ?? 0, pad.axes[1] ?? 0);
  if (stick !== undefined) {
    held.add(stick);
  }
  return DIRECTIONS.filter((direction) => held.has(direction));
}

/** The direction a pad holds and when it repeats next (`Infinity`: never, until let go). */
export interface DirectionHold {
  readonly direction: Direction;
  readonly nextAt: number;
}

/**
 * One step of a held direction's repeat, at `now` (milliseconds) with `held` held: a direction
 * that starts being held fires at once and again after `REPEAT_DELAY_MS`, then every
 * `REPEAT_INTERVAL_MS`, as a held arrow key does. Only one direction is held at a time: the one
 * held already wins over one added to it (a thumb rolling across the D-pad), and of several
 * pressed together the first of `DIRECTIONS`. After a stalled frame it fires once, never a burst.
 */
export function repeatStep(
  hold: DirectionHold | null,
  held: readonly Direction[],
  now: number,
): { readonly hold: DirectionHold | null; readonly fire: Direction | undefined } {
  const first = held[0];
  if (first === undefined) {
    return { hold: null, fire: undefined };
  }
  if (hold !== null && held.includes(hold.direction)) {
    if (now >= hold.nextAt) {
      return { hold: { direction: hold.direction, nextAt: now + REPEAT_INTERVAL_MS }, fire: hold.direction };
    }
    return { hold, fire: undefined };
  }
  return { hold: { direction: first, nextAt: now + REPEAT_DELAY_MS }, fire: first };
}

/** What the game remembers of a pad between two reads. */
export interface PadState {
  readonly buttons: readonly boolean[];
  readonly hold: DirectionHold | null;
}

/**
 * Reads `pad` at `now` after `previous`: the commands of the buttons pressed since (in the order
 * of their index), then the held direction's, if it fires. A pad seen for the first time (just
 * connected, or woken by a press) gives nothing: what it holds already, such as the button that
 * woke it, waits to be let go and pressed again, so that connecting never presses anything.
 */
export function readPad(
  previous: PadState | undefined,
  pad: PadSnapshot,
  now: number,
): { readonly state: PadState; readonly commands: GamepadCommand[] } {
  const held = heldDirections(pad);
  if (previous === undefined) {
    const first = held[0];
    return {
      state: { buttons: pad.buttons, hold: first === undefined ? null : { direction: first, nextAt: Infinity } },
      commands: [],
    };
  }
  const commands: GamepadCommand[] = [];
  for (const [index, command] of GAMEPAD_BUTTONS) {
    if (pad.buttons[index] === true && previous.buttons[index] !== true) {
      commands.push(command);
    }
  }
  const { hold, fire } = repeatStep(previous.hold, held, now);
  if (fire !== undefined) {
    commands.push(fire);
  }
  return { state: { buttons: pad.buttons, hold }, commands };
}

/** A pad as the browser lists it: its slot (`Gamepad.index`) and what it holds. */
export interface IndexedPad extends PadSnapshot {
  readonly index: number;
}

/**
 * Reads every connected pad at `now`: any pad drives the menus, each read on its own (so that two
 * teachers' pads never hide each other's presses). Pads no longer listed (disconnected, even in
 * the middle of a press) are forgotten and give nothing more.
 */
export function readPads(
  states: ReadonlyMap<number, PadState>,
  pads: readonly IndexedPad[],
  now: number,
): { readonly states: Map<number, PadState>; readonly commands: GamepadCommand[] } {
  const next = new Map<number, PadState>();
  const commands: GamepadCommand[] = [];
  for (const pad of [...pads].sort((a, b) => a.index - b.index)) {
    if (next.has(pad.index)) {
      continue;
    }
    const read = readPad(states.get(pad.index), pad, now);
    next.set(pad.index, read.state);
    commands.push(...read.commands);
  }
  return { states: next, commands };
}

/** Where the game is, as far as a gamepad's Start, A and B are concerned. */
export type GamepadContext =
  /** Any screen but a round: the menus. */
  | "menus"
  /** A round, playing, counting down or paused. */
  | "round"
  /** "Fine!" at the end of a round. */
  | "finish";

/** What a gamepad command does where the game is. */
export type GamepadAction =
  | { readonly kind: "navigate"; readonly command: NavigationCommand }
  /** Acts on the pause as Escape does: pauses, resumes from the menu, leaves the quit question. */
  | { readonly kind: "pause" }
  | { readonly kind: "skipFinish" };

/**
 * What `command` does in `context`:
 * - in the menus, Start confirms, as on a game's title screen, and everything else navigates;
 * - during a round, Start and back act on the pause as Escape does (pause, resume from the menu,
 *   leave the quit question); the rest navigates the pause menu, and does nothing while the round
 *   plays, since the Pause button is never selected;
 * - on "Fine!", Start, confirm and back skip it; the rest does nothing.
 */
export function gamepadAction(command: GamepadCommand, context: GamepadContext): GamepadAction | undefined {
  switch (context) {
    case "menus":
      return { kind: "navigate", command: command === "start" ? "confirm" : command };
    case "round":
      return command === "start" || command === "back" ? { kind: "pause" } : { kind: "navigate", command };
    case "finish":
      return command === "start" || command === "confirm" || command === "back" ? { kind: "skipFinish" } : undefined;
  }
}
