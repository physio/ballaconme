import { describe, expect, it } from "vitest";

import { appVersion } from "./app-version";

describe("appVersion", () => {
  it("tells the version the app was built with", async () => {
    const version = appVersion(async () => "0.1.0", () => undefined);
    await expect(version()).resolves.toBe("0.1.0");
  });

  it("asks the app once, however often the game menu is drawn again", async () => {
    let reads = 0;
    const version = appVersion(async () => {
      reads += 1;
      return "0.1.0-alpha.1";
    }, () => undefined);
    expect(reads).toBe(0);
    const answers = await Promise.all([version(), version(), version()]);
    expect(answers).toEqual(["0.1.0-alpha.1", "0.1.0-alpha.1", "0.1.0-alpha.1"]);
    expect(reads).toBe(1);
  });

  it("tells no version when the app cannot be asked, warning once", async () => {
    const warnings: unknown[] = [];
    const failure = new Error("not allowed: core:app:allow-version");
    const version = appVersion(() => Promise.reject(failure), (reason) => warnings.push(reason));
    await expect(version()).resolves.toBeNull();
    await expect(version()).resolves.toBeNull();
    expect(warnings).toEqual([failure]);
  });

  it("tells no version when asking throws at once, as outside Tauri", async () => {
    const warnings: unknown[] = [];
    const version = appVersion(() => {
      throw new TypeError("window.__TAURI_INTERNALS__ is undefined");
    }, (reason) => warnings.push(reason));
    await expect(version()).resolves.toBeNull();
    expect(warnings).toHaveLength(1);
  });

  it("trims the version, and tells none for an empty or blank one", async () => {
    await expect(appVersion(async () => " 0.2.0\n", () => undefined)()).resolves.toBe("0.2.0");
    await expect(appVersion(async () => "", () => undefined)()).resolves.toBeNull();
    await expect(appVersion(async () => "   ", () => undefined)()).resolves.toBeNull();
    // Not a text, as a binding gone wrong could answer: none.
    await expect(appVersion(async () => undefined as unknown as string, () => undefined)()).resolves.toBeNull();
  });
});
