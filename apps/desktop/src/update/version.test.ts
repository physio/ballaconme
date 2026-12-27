import { describe, expect, it } from "vitest";

import { compareVersions, isNewerVersion, parseVersion, type Version } from "./version";

function version(text: string): Version {
  const parsed = parseVersion(text);
  if (parsed === null) {
    throw new Error(`${text} is no version`);
  }
  return parsed;
}

describe("parseVersion", () => {
  it("reads a release and a pre-release with numeric and alphanumeric identifiers", () => {
    expect(parseVersion("0.2.0")).toEqual({ major: 0, minor: 2, patch: 0, preRelease: [] });
    expect(parseVersion("0.1.0-alpha.2")).toEqual({
      major: 0,
      minor: 1,
      patch: 0,
      preRelease: ["alpha", 2],
    });
  });

  it("allows a tag's leading v, spaces around and build metadata, which it ignores", () => {
    expect(parseVersion(" v1.2.3+build.7 ")).toEqual({ major: 1, minor: 2, patch: 3, preRelease: [] });
  });

  it("refuses what is no version", () => {
    for (const text of ["", "1", "1.2", "1.2.3.4", "01.2.3", "1.2.3-", "1.2.3-alpha..1", "1.2.3-01", "latest", "1.2.x"]) {
      expect(parseVersion(text), text).toBeNull();
    }
  });
});

describe("compareVersions", () => {
  it("orders the alphas of a version, then the version itself", () => {
    expect(compareVersions(version("0.1.0-alpha.2"), version("0.1.0-alpha.1"))).toBeGreaterThan(0);
    expect(compareVersions(version("0.1.0"), version("0.1.0-alpha.2"))).toBeGreaterThan(0);
    expect(compareVersions(version("0.1.0-alpha.2"), version("0.1.0"))).toBeLessThan(0);
  });

  it("follows the precedence example of semantic versioning, step by step", () => {
    const ordered = [
      "1.0.0-alpha",
      "1.0.0-alpha.1",
      "1.0.0-alpha.beta",
      "1.0.0-beta",
      "1.0.0-beta.2",
      "1.0.0-beta.11",
      "1.0.0-rc.1",
      "1.0.0",
      "1.0.1",
      "1.1.0",
      "2.0.0",
    ];
    for (let index = 1; index < ordered.length; index += 1) {
      const before = version(ordered[index - 1]!);
      const after = version(ordered[index]!);
      expect(compareVersions(after, before), `${ordered[index]} > ${ordered[index - 1]}`).toBe(1);
      expect(compareVersions(before, after)).toBe(-1);
    }
  });

  it("compares numeric identifiers by value, not as text", () => {
    expect(compareVersions(version("0.1.0-alpha.10"), version("0.1.0-alpha.9"))).toBe(1);
    expect(compareVersions(version("0.10.0"), version("0.9.0"))).toBe(1);
  });

  it("gives the same precedence to versions that differ only in build metadata", () => {
    expect(compareVersions(version("0.1.0+2"), version("0.1.0+1"))).toBe(0);
    expect(compareVersions(version("v0.1.0-alpha.1"), version("0.1.0-alpha.1"))).toBe(0);
  });
});

describe("isNewerVersion", () => {
  it("finds a later alpha or the release newer", () => {
    expect(isNewerVersion("0.1.0-alpha.2", "0.1.0-alpha.1")).toBe(true);
    expect(isNewerVersion("0.1.0", "0.1.0-alpha.2")).toBe(true);
  });

  it("never finds the same or an older version newer", () => {
    expect(isNewerVersion("0.1.0-alpha.2", "0.1.0-alpha.2")).toBe(false);
    expect(isNewerVersion("0.1.0-alpha.1", "0.1.0-alpha.2")).toBe(false);
  });

  it("finds nothing newer when either side is no version", () => {
    expect(isNewerVersion("0.2.0", "")).toBe(false);
    expect(isNewerVersion("garbage", "0.1.0")).toBe(false);
  });
});
