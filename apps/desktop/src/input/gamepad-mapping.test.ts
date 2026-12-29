import { describe, expect, it } from "vitest";

import {
  DPAD_BUTTONS,
  GAMEPAD_BUTTONS,
  REPEAT_DELAY_MS,
  REPEAT_INTERVAL_MS,
  STICK_DEAD_ZONE,
  gamepadAction,
  heldDirections,
  readPad,
  readPads,
  repeatStep,
  stickDirection,
  type GamepadCommand,
  type IndexedPad,
  type PadSnapshot,
  type PadState,
} from "./gamepad-mapping";

/** A standard pad with `pressed` buttons down and its left stick at `axes`. */
function pad(pressed: readonly number[] = [], axes: readonly number[] = [0, 0, 0, 0]): PadSnapshot {
  const buttons = Array.from({ length: 17 }, (_, index) => pressed.includes(index));
  return { buttons, axes };
}

function indexed(index: number, pressed: readonly number[] = [], axes?: readonly number[]): IndexedPad {
  return { index, ...pad(pressed, axes) };
}

/** A pad already seen, holding nothing. */
const IDLE: PadState = { buttons: pad().buttons, hold: null };

/** The commands of pressing `button` on an idle pad. */
function pressing(button: number): GamepadCommand[] {
  return readPad(IDLE, pad([button]), 0).commands;
}

describe("the gamepad's buttons", () => {
  it("confirm with the bottom face button and go back with the right one", () => {
    expect(pressing(0)).toEqual(["confirm"]);
    expect(pressing(1)).toEqual(["back"]);
  });

  it("open the options with the left face button", () => {
    expect(pressing(2)).toEqual(["options"]);
  });

  it("switch pages or tabs with the shoulder buttons", () => {
    expect(pressing(4)).toEqual(["previousPage"]);
    expect(pressing(5)).toEqual(["nextPage"]);
  });

  it("go back with Back and give Start its own command", () => {
    expect(pressing(8)).toEqual(["back"]);
    expect(pressing(9)).toEqual(["start"]);
  });

  it("move with the D-pad", () => {
    expect(pressing(12)).toEqual(["up"]);
    expect(pressing(13)).toEqual(["down"]);
    expect(pressing(14)).toEqual(["left"]);
    expect(pressing(15)).toEqual(["right"]);
  });

  it("switch the library's tabs with the triggers", () => {
    expect(pressing(6)).toEqual(["previousTab"]);
    expect(pressing(7)).toEqual(["nextTab"]);
  });

  it("leave the top face button, the stick presses and the home button unmapped", () => {
    for (const button of [3, 10, 11, 16, 40]) {
      expect(pressing(button), `button ${button}`).toEqual([]);
    }
  });

  it("map every button to one command only, the D-pad apart from the rest", () => {
    for (const index of DPAD_BUTTONS.keys()) {
      expect(GAMEPAD_BUTTONS.has(index)).toBe(false);
    }
  });

  it("give a command once per press, not while held, and again after a release", () => {
    const pressed = readPad(IDLE, pad([0]), 0);
    expect(pressed.commands).toEqual(["confirm"]);
    const held = readPad(pressed.state, pad([0]), 1000);
    expect(held.commands).toEqual([]);
    const released = readPad(held.state, pad(), 1016);
    expect(released.commands).toEqual([]);
    expect(readPad(released.state, pad([0]), 1032).commands).toEqual(["confirm"]);
  });

  it("give both commands, in the order of the buttons, for two buttons pressed at once", () => {
    expect(readPad(IDLE, pad([1, 0]), 0).commands).toEqual(["confirm", "back"]);
    expect(readPad(IDLE, pad([9, 5]), 0).commands).toEqual(["nextPage", "start"]);
  });

  it("give the buttons first, then the direction, when both are pressed at once", () => {
    expect(readPad(IDLE, pad([0, 13]), 0).commands).toEqual(["confirm", "down"]);
  });

  it("press nothing when a pad is first seen, though a button woke it", () => {
    const first = readPad(undefined, pad([0, 13]), 0);
    expect(first.commands).toEqual([]);
    // Held from the connection: neither the button nor the direction fires while held.
    const later = readPad(first.state, pad([0, 13]), REPEAT_DELAY_MS * 10);
    expect(later.commands).toEqual([]);
    // Let go and pressed again, they do.
    const released = readPad(later.state, pad(), REPEAT_DELAY_MS * 11);
    expect(readPad(released.state, pad([0, 13]), REPEAT_DELAY_MS * 12).commands).toEqual(["confirm", "down"]);
  });

  it("read a pad with fewer buttons than the standard layout, without a D-pad", () => {
    const small: PadSnapshot = { buttons: [true, false], axes: [] };
    expect(readPad(IDLE, small, 0).commands).toEqual(["confirm"]);
    expect(readPad({ buttons: [], hold: null }, { buttons: [], axes: [] }, 0).commands).toEqual([]);
  });
});

describe("stickDirection", () => {
  it("holds the direction the stick leans to, past the dead zone", () => {
    expect(stickDirection(0, -1)).toBe("up");
    expect(stickDirection(0, 0.9)).toBe("down");
    expect(stickDirection(-0.8, 0.1)).toBe("left");
    expect(stickDirection(0.7, -0.2)).toBe("right");
  });

  it("holds nothing in the dead zone, so that a worn stick resting off centre moves nothing", () => {
    expect(stickDirection(0, 0)).toBeUndefined();
    expect(stickDirection(0.3, -0.3)).toBeUndefined();
    expect(stickDirection(STICK_DEAD_ZONE - 0.01, 0)).toBeUndefined();
  });

  it("holds a direction from the edge of the dead zone", () => {
    expect(stickDirection(STICK_DEAD_ZONE, 0)).toBe("right");
    expect(stickDirection(0, -STICK_DEAD_ZONE)).toBe("up");
  });

  it("takes the axis that leans furthest on a diagonal, the vertical one on a tie", () => {
    expect(stickDirection(0.9, 0.6)).toBe("right");
    expect(stickDirection(0.6, -0.9)).toBe("up");
    expect(stickDirection(0.7, 0.7)).toBe("down");
    expect(stickDirection(-0.7, -0.7)).toBe("up");
  });

  it("ignores an axis that is not a number", () => {
    expect(stickDirection(Number.NaN, Number.NaN)).toBeUndefined();
    expect(stickDirection(Number.NaN, 0.8)).toBe("down");
    expect(stickDirection(-0.8, Number.POSITIVE_INFINITY)).toBe("left");
  });
});

describe("heldDirections", () => {
  it("holds what the D-pad and the stick hold, once each, in the order up, down, left, right", () => {
    expect(heldDirections(pad([15, 12]))).toEqual(["up", "right"]);
    expect(heldDirections(pad([13], [0, 1]))).toEqual(["down"]);
    expect(heldDirections(pad([12], [-1, 0]))).toEqual(["up", "left"]);
  });

  it("holds nothing for an idle pad, or one without axes", () => {
    expect(heldDirections(pad())).toEqual([]);
    expect(heldDirections({ buttons: [], axes: [] })).toEqual([]);
  });

  it("reads only the left stick, never the right one", () => {
    expect(heldDirections(pad([], [0, 0, 1, 1]))).toEqual([]);
  });
});

describe("repeatStep", () => {
  it("fires a direction as soon as it is held", () => {
    expect(repeatStep(null, ["down"], 100)).toEqual({
      hold: { direction: "down", nextAt: 100 + REPEAT_DELAY_MS },
      fire: "down",
    });
  });

  it("repeats a held direction after the delay, then at the repeat rate, as a held arrow key", () => {
    let hold = repeatStep(null, ["right"], 0).hold;
    const fired: number[] = [];
    for (let now = 0; now <= 1000; now += 10) {
      const step = repeatStep(hold, ["right"], now);
      hold = step.hold;
      if (step.fire !== undefined) {
        fired.push(now);
      }
    }
    expect(fired).toEqual([
      REPEAT_DELAY_MS,
      REPEAT_DELAY_MS + REPEAT_INTERVAL_MS,
      REPEAT_DELAY_MS + 2 * REPEAT_INTERVAL_MS,
      REPEAT_DELAY_MS + 3 * REPEAT_INTERVAL_MS,
      REPEAT_DELAY_MS + 4 * REPEAT_INTERVAL_MS,
    ]);
  });

  it("does not repeat a moment before the delay is over, and does at its very end", () => {
    const hold = repeatStep(null, ["up"], 0).hold;
    expect(repeatStep(hold, ["up"], REPEAT_DELAY_MS - 1).fire).toBeUndefined();
    expect(repeatStep(hold, ["up"], REPEAT_DELAY_MS).fire).toBe("up");
  });

  it("fires once, never a burst, after a stalled frame", () => {
    const hold = repeatStep(null, ["left"], 0).hold;
    const late = repeatStep(hold, ["left"], 5000);
    expect(late.fire).toBe("left");
    expect(late.hold?.nextAt).toBe(5000 + REPEAT_INTERVAL_MS);
    expect(repeatStep(late.hold, ["left"], 5001).fire).toBeUndefined();
  });

  it("forgets the direction once let go, and fires at once when held again", () => {
    const hold = repeatStep(null, ["down"], 0).hold;
    const released = repeatStep(hold, [], 50);
    expect(released).toEqual({ hold: null, fire: undefined });
    expect(repeatStep(released.hold, ["down"], 60).fire).toBe("down");
  });

  it("fires the new direction at once when the pad switches to another", () => {
    const hold = repeatStep(null, ["down"], 0).hold;
    expect(repeatStep(hold, ["right"], 10)).toEqual({
      hold: { direction: "right", nextAt: 10 + REPEAT_DELAY_MS },
      fire: "right",
    });
  });

  it("keeps the direction held already when a thumb rolls onto a second one", () => {
    const hold = repeatStep(null, ["down"], 0).hold;
    const rolled = repeatStep(hold, ["down", "right"], 10);
    expect(rolled.fire).toBeUndefined();
    expect(rolled.hold?.direction).toBe("down");
    // Once the first is let go, the second fires.
    expect(repeatStep(rolled.hold, ["right"], 20).fire).toBe("right");
  });

  it("takes the first of two directions pressed at once", () => {
    expect(repeatStep(null, ["up", "left"], 0).fire).toBe("up");
  });

  it("never repeats a direction held since the pad was first seen", () => {
    const hold = { direction: "up" as const, nextAt: Infinity };
    expect(repeatStep(hold, ["up"], Number.MAX_SAFE_INTEGER).fire).toBeUndefined();
  });
});

describe("readPads", () => {
  it("lets any pad drive the menus, each read on its own", () => {
    const seen = readPads(new Map(), [indexed(0), indexed(1)], 0);
    const pressed = readPads(seen.states, [indexed(0, [0]), indexed(1, [1])], 16);
    expect(pressed.commands).toEqual(["confirm", "back"]);
  });

  it("never hides one pad's press behind another pad holding the same button", () => {
    const seen = readPads(new Map(), [indexed(0), indexed(1)], 0);
    const first = readPads(seen.states, [indexed(0, [0]), indexed(1)], 16);
    expect(first.commands).toEqual(["confirm"]);
    const second = readPads(first.states, [indexed(0, [0]), indexed(1, [0])], 32);
    expect(second.commands).toEqual(["confirm"]);
  });

  it("reads the pads in the order of their slots, whatever the order of the list", () => {
    const seen = readPads(new Map(), [indexed(2), indexed(0)], 0);
    expect(readPads(seen.states, [indexed(2, [1]), indexed(0, [0])], 16).commands).toEqual(["confirm", "back"]);
  });

  it("forgets a pad disconnected in the middle of a press, and its repeat with it", () => {
    const seen = readPads(new Map(), [indexed(0)], 0);
    const holding = readPads(seen.states, [indexed(0, [13])], 16);
    expect(holding.commands).toEqual(["down"]);
    const gone = readPads(holding.states, [], REPEAT_DELAY_MS + 100);
    expect(gone.commands).toEqual([]);
    expect(gone.states.size).toBe(0);
    // Back with the D-pad still held: a pad seen afresh presses nothing.
    expect(readPads(gone.states, [indexed(0, [13])], REPEAT_DELAY_MS + 200).commands).toEqual([]);
  });

  it("gives nothing without a pad", () => {
    expect(readPads(new Map(), [], 0)).toEqual({ states: new Map(), commands: [] });
  });

  it("reads a slot listed twice once", () => {
    const seen = readPads(new Map(), [indexed(0)], 0);
    expect(readPads(seen.states, [indexed(0, [0]), indexed(0, [0])], 16).commands).toEqual(["confirm"]);
  });
});

describe("gamepadAction", () => {
  it("navigates in the menus, Start confirming as on a title screen", () => {
    expect(gamepadAction("start", "menus")).toEqual({ kind: "navigate", command: "confirm" });
    for (const command of ["up", "confirm", "back", "nextPage", "options"] as const) {
      expect(gamepadAction(command, "menus")).toEqual({ kind: "navigate", command });
    }
  });

  it("acts on the pause with Start and back during a round, as Escape does", () => {
    expect(gamepadAction("start", "round")).toEqual({ kind: "pause" });
    expect(gamepadAction("back", "round")).toEqual({ kind: "pause" });
  });

  it("moves through the pause menu with the rest during a round", () => {
    expect(gamepadAction("down", "round")).toEqual({ kind: "navigate", command: "down" });
    expect(gamepadAction("confirm", "round")).toEqual({ kind: "navigate", command: "confirm" });
  });

  it("skips Fine! with Start, confirm and back, and does nothing else then", () => {
    for (const command of ["start", "confirm", "back"] as const) {
      expect(gamepadAction(command, "finish")).toEqual({ kind: "skipFinish" });
    }
    for (const command of ["up", "nextPage", "options"] as const) {
      expect(gamepadAction(command, "finish")).toBeUndefined();
    }
  });
});
