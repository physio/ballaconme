import { describe, expect, it } from "vitest";

import { LastInputDevice } from "./input-device";

describe("LastInputDevice", () => {
  it("starts with the keyboard", () => {
    expect(new LastInputDevice().current).toBe("keyboard");
  });

  it("follows the device used last and tells its listeners", () => {
    const device = new LastInputDevice();
    const heard: string[] = [];
    device.subscribe((next) => heard.push(next));
    device.use("gamepad");
    expect(device.current).toBe("gamepad");
    device.use("keyboard");
    expect(heard).toEqual(["gamepad", "keyboard"]);
  });

  it("says nothing when the same device is used again", () => {
    const device = new LastInputDevice("gamepad");
    const heard: string[] = [];
    device.subscribe((next) => heard.push(next));
    device.use("gamepad");
    device.use("gamepad");
    expect(heard).toEqual([]);
  });

  it("stops telling a listener that unsubscribed, even from inside a notification", () => {
    const device = new LastInputDevice();
    const heard: string[] = [];
    const stop = device.subscribe((next) => {
      heard.push(next);
      stop();
    });
    device.use("gamepad");
    device.use("keyboard");
    expect(heard).toEqual(["gamepad"]);
  });
});
