/**
 * The input device the teacher used last (ADR 0026): the keyboard (a presentation remote is one)
 * or a gamepad. The button prompts (#106) show the keys or the gamepad's buttons after it.
 */

/** An input device that drives the game: the keyboard (and remotes) or a gamepad. */
export type InputDevice = "keyboard" | "gamepad";

/** The input device used last, which says when it changes. */
export class LastInputDevice {
  private device: InputDevice;
  private readonly listeners = new Set<(device: InputDevice) => void>();

  constructor(initial: InputDevice = "keyboard") {
    this.device = initial;
  }

  /** The input device used last. */
  get current(): InputDevice {
    return this.device;
  }

  /** Notes that `device` was just used; tells the listeners when that is a change. */
  use(device: InputDevice): void {
    if (device === this.device) {
      return;
    }
    this.device = device;
    for (const listener of [...this.listeners]) {
      listener(device);
    }
  }

  /** Calls `listener` with each new input device. Returns how to stop. */
  subscribe(listener: (device: InputDevice) => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }
}
