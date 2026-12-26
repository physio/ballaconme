import { describe, expect, it } from "vitest";

import {
  DEFAULT_ROUND_CHOICE,
  PLAYER_COUNTS,
  bibColours,
  parseTime,
  playerCount,
  startRoundRequest,
  freeBibs,
  withBib,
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
        ...DEFAULT_ROUND_CHOICE,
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

  it("identifies the players by zone unless told otherwise", () => {
    expect(DEFAULT_ROUND_CHOICE.identification).toBe("zones");
    expect(startRoundRequest({ ...DEFAULT_ROUND_CHOICE, players: 3 })?.bibs).toBeUndefined();
  });

  it("sends one bib colour per player when they are told apart by bib", () => {
    const choice = { ...DEFAULT_ROUND_CHOICE, identification: "bibs" as const };
    expect(startRoundRequest({ ...choice, players: 2 })).toEqual({ players: 2, bibs: ["red", "blue"] });
    expect(startRoundRequest({ ...choice, players: 1 })?.bibs).toEqual(["red"]);
    expect(startRoundRequest({ ...choice, players: 4 })?.bibs).toEqual(["red", "blue", "yellow", "green"]);
  });

  it("never sends the same bib colour twice", () => {
    const choice = {
      ...DEFAULT_ROUND_CHOICE,
      identification: "bibs" as const,
      players: 3,
      bibs: ["green", "green", "pink", "red"] as never,
    };
    expect(startRoundRequest(choice)?.bibs).toEqual(["green", "orange", "yellow"]);
  });
});

describe("bib colours", () => {
  it("keeps four different colours as they are", () => {
    expect(bibColours(["blue", "orange", "green", "red"])).toEqual(["blue", "orange", "green", "red"]);
    expect(bibColours(DEFAULT_ROUND_CHOICE.bibs)).toEqual(DEFAULT_ROUND_CHOICE.bibs);
  });

  it("replaces repeated, unknown and missing colours with unused ones", () => {
    expect(bibColours(["green", "green", "pink"])).toEqual(["green", "red", "orange", "yellow"]);
    expect(bibColours([])).toEqual(["red", "orange", "yellow", "green"]);
  });

  it("swaps colours so that every player keeps their own", () => {
    const bibs = ["red", "blue", "yellow", "green"] as const;
    expect(withBib(bibs, 2, "red")).toEqual(["yellow", "blue", "red", "green"]);
    expect(withBib(bibs, 0, "orange")).toEqual(["orange", "blue", "yellow", "green"]);
    expect(withBib(bibs, 1, "blue")).toEqual([...bibs]);
  });

  it("ignores a player who does not exist", () => {
    const bibs = ["red", "blue", "yellow", "green"] as const;
    expect(withBib(bibs, 4, "orange")).toEqual([...bibs]);
    expect(withBib(bibs, -1, "orange")).toEqual([...bibs]);
    expect(withBib(bibs, 1.5, "orange")).toEqual([...bibs]);
  });
});

describe("freeBibs", () => {
  const bibs = ["red", "blue", "yellow", "green"] as const;

  it("offers a player their own colour and those no other dancing player wears, in palette order", () => {
    expect(freeBibs(bibs, 2, 3)).toEqual(["orange", "yellow", "green"]);
    expect(freeBibs(bibs, 0, 2)).toEqual(["red", "orange", "yellow", "green"]);
  });

  it("leaves a player of four their own colour and the one left", () => {
    expect(freeBibs(bibs, 3, 4)).toEqual(["orange", "green"]);
  });

  it("offers every colour to a single player", () => {
    expect(freeBibs(bibs, 0, 1)).toEqual(["red", "orange", "yellow", "green", "blue"]);
  });

  it("counts the player asked about as dancing, even past the number of players", () => {
    expect(freeBibs(bibs, 3, 1)).toEqual(["orange", "green"]);
  });

  it("offers nothing to a player who does not exist", () => {
    expect(freeBibs(bibs, 4, 4)).toEqual([]);
    expect(freeBibs(bibs, -1, 2)).toEqual([]);
    expect(freeBibs(bibs, 0.5, 2)).toEqual([]);
  });

  it("makes invalid colours valid first", () => {
    // ["red", "red", "purple"] is read as red, orange, yellow, green: player 2 wears orange.
    expect(freeBibs(["red", "red", "purple"] as never, 1, 2)).toEqual(["orange", "yellow", "green", "blue"]);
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

describe("player names in the round choice", () => {
  it("start with nobody named, for every possible player", () => {
    expect(DEFAULT_ROUND_CHOICE.names).toEqual(["", "", "", ""]);
  });

  it("are never part of the start_round request", () => {
    const names = ["Anna", "Luca", "", ""];
    const request = startRoundRequest({ ...DEFAULT_ROUND_CHOICE, players: 2, names });
    expect(request).toEqual({ players: 2 });
    expect(JSON.stringify(request)).not.toContain("Anna");
  });
});

describe("the dancer line-up in the round choice", () => {
  it("asks for no line-up when whom the players follow was never chosen", () => {
    expect(DEFAULT_ROUND_CHOICE.dancers).toBeNull();
    expect(startRoundRequest({ ...DEFAULT_ROUND_CHOICE, players: 3 }, 7)).toEqual({ players: 3 });
  });

  it("asks for each player's dancer, one per player who dances", () => {
    expect(startRoundRequest({ ...DEFAULT_ROUND_CHOICE, players: 2, dancers: [2, 7, 9] }, 7)).toEqual({
      players: 2,
      dancers: [2, 7],
    });
  });

  it("lets two players follow the same dancer who is not the reference dancer", () => {
    expect(startRoundRequest({ ...DEFAULT_ROUND_CHOICE, players: 2, dancers: [9, 9] }, 7)?.dancers).toEqual([
      9, 9,
    ]);
  });

  it("asks for a line-up of the reference dancer when every player follows them, so that the choice is kept", () => {
    expect(startRoundRequest({ ...DEFAULT_ROUND_CHOICE, players: 2, dancers: [7, 7] }, 7)?.dancers).toEqual([7, 7]);
  });

  it("gives every player the reference dancer when the teacher chose that everyone follows the same dancer", () => {
    expect(startRoundRequest({ ...DEFAULT_ROUND_CHOICE, players: 3, dancers: "same" }, 7)?.dancers).toEqual([
      7, 7, 7,
    ]);
  });

  it("asks for no line-up for the same dancer when the reference dancer is not told, or for one player", () => {
    expect(startRoundRequest({ ...DEFAULT_ROUND_CHOICE, players: 2, dancers: "same" })?.dancers).toBeUndefined();
    expect(startRoundRequest({ ...DEFAULT_ROUND_CHOICE, players: 1, dancers: "same" }, 7)).toEqual({ players: 1 });
  });

  it("asks for no line-up for a single player", () => {
    expect(startRoundRequest({ ...DEFAULT_ROUND_CHOICE, players: 1, dancers: [9, 2] }, 7)).toEqual({ players: 1 });
  });

  it("asks for no line-up that leaves a player without a dancer", () => {
    expect(startRoundRequest({ ...DEFAULT_ROUND_CHOICE, players: 3, dancers: [9, 2] }, 7)?.dancers).toBeUndefined();
    expect(startRoundRequest({ ...DEFAULT_ROUND_CHOICE, players: 2, dancers: [] }, 7)?.dancers).toBeUndefined();
  });

  it("asks for the line-up as it is when the reference dancer is not told", () => {
    expect(startRoundRequest({ ...DEFAULT_ROUND_CHOICE, players: 2, dancers: [7, 7] })?.dancers).toEqual([7, 7]);
  });
});
