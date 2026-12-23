import { describe, expect, it } from "vitest";

import { DEFAULT_ROUND_CHOICE, parseTime, startRoundRequest } from "./round-choice";

describe("parseTime", () => {
  it("reads seconds, minutes and hours", () => {
    expect(parseTime("90")).toBe(90);
    expect(parseTime("1:30")).toBe(90);
    expect(parseTime("0:04.5")).toBe(4.5);
    expect(parseTime("1:01:30")).toBe(3690);
    expect(parseTime(" 2:05 ")).toBe(125);
  });

  it("accepts a decimal comma", () => {
    expect(parseTime("4,5")).toBe(4.5);
  });

  it("reads nothing from an empty field", () => {
    expect(parseTime("")).toBeNull();
    expect(parseTime("   ")).toBeNull();
  });

  it("refuses what is not a time", () => {
    for (const text of ["abc", "-5", "1:75", "1::30", "1:2:3:4", "1.5:30", ":30", "1:", "1e3"]) {
      expect(parseTime(text), text).toBeUndefined();
    }
  });

  it("reads zero", () => {
    expect(parseTime("0")).toBe(0);
    expect(parseTime("0:00")).toBe(0);
  });
});

describe("startRoundRequest", () => {
  it("leaves the camera and trim to the engine when nothing is chosen", () => {
    expect(startRoundRequest(DEFAULT_ROUND_CHOICE)).toEqual({ settings: { mirroring: "asIs" } });
  });

  it("asks for the chosen camera, trim and mirroring", () => {
    expect(
      startRoundRequest({ cameraIndex: 1, trimStart: "0:05", trimEnd: "2:00", mirrored: true }),
    ).toEqual({
      cameraIndex: 1,
      trim: { startSecs: 5, endSecs: 120 },
      settings: { mirroring: "mirrored" },
    });
  });

  it("sends only the trim bound that was typed", () => {
    expect(startRoundRequest({ ...DEFAULT_ROUND_CHOICE, trimEnd: "90" })?.trim).toEqual({ endSecs: 90 });
    expect(startRoundRequest({ ...DEFAULT_ROUND_CHOICE, trimStart: "0" })?.trim).toEqual({ startSecs: 0 });
  });

  it("refuses times that cannot be read", () => {
    expect(startRoundRequest({ ...DEFAULT_ROUND_CHOICE, trimStart: "soon" })).toBeUndefined();
    expect(startRoundRequest({ ...DEFAULT_ROUND_CHOICE, trimEnd: "1:99" })).toBeUndefined();
  });

  it("keeps camera 0 as an explicit choice", () => {
    expect(startRoundRequest({ ...DEFAULT_ROUND_CHOICE, cameraIndex: 0 })?.cameraIndex).toBe(0);
  });
});
