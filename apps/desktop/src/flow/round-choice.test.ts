import { describe, expect, it } from "vitest";

import {
  DEFAULT_ROUND_CHOICE,
  PLAYER_COUNTS,
  parseTime,
  playerCount,
  startRoundRequest,
} from "./round-choice";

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
    expect(startRoundRequest(DEFAULT_ROUND_CHOICE)).toEqual({ players: 1 });
  });

  it("asks for the chosen camera and trim", () => {
    expect(
      startRoundRequest({
        cameraIndex: 1,
        players: 3,
        trimStart: "0:05",
        trimEnd: "2:00",
      }),
    ).toEqual({
      cameraIndex: 1,
      players: 3,
      trim: { startSecs: 5, endSecs: 120 },
    });
  });

  it("leaves the reference mirroring to the choreography", () => {
    expect(startRoundRequest(DEFAULT_ROUND_CHOICE)?.settings).toBeUndefined();
  });

  it("sends only the trim bound that was typed", () => {
    expect(startRoundRequest({ ...DEFAULT_ROUND_CHOICE, trimEnd: "90" })?.trim).toEqual({ endSecs: 90 });
    expect(startRoundRequest({ ...DEFAULT_ROUND_CHOICE, trimStart: "0" })?.trim).toEqual({ startSecs: 0 });
  });

  it("refuses times that cannot be read", () => {
    expect(startRoundRequest({ ...DEFAULT_ROUND_CHOICE, trimStart: "soon" })).toBeUndefined();
    expect(startRoundRequest({ ...DEFAULT_ROUND_CHOICE, trimEnd: "1:99" })).toBeUndefined();
  });

  it("asks for one to four players", () => {
    for (const players of [1, 2, 3, 4]) {
      expect(startRoundRequest({ ...DEFAULT_ROUND_CHOICE, players })?.players).toBe(players);
    }
  });

  it("falls back to one player for a number of players the engine would refuse", () => {
    for (const players of [0, 5, -1, 2.5, Number.NaN]) {
      expect(startRoundRequest({ ...DEFAULT_ROUND_CHOICE, players })?.players, String(players)).toBe(1);
    }
  });

  it("keeps camera 0 as an explicit choice", () => {
    expect(startRoundRequest({ ...DEFAULT_ROUND_CHOICE, cameraIndex: 0 })?.cameraIndex).toBe(0);
  });
});

describe("playerCount", () => {
  it("offers one to four players", () => {
    expect(PLAYER_COUNTS).toEqual([1, 2, 3, 4]);
  });

  it("keeps a whole number of players from one to four", () => {
    expect(playerCount(1)).toBe(1);
    expect(playerCount(4)).toBe(4);
  });

  it("makes anything else one player", () => {
    expect(playerCount(0)).toBe(1);
    expect(playerCount(5)).toBe(1);
    expect(playerCount(Number.POSITIVE_INFINITY)).toBe(1);
  });
});
