import { describe, expect, it } from "vitest";

import {
  MAX_PLAYER_NAME_LENGTH,
  cleanPlayerName,
  clipPlayerName,
  parsePlayerName,
  playerLabel,
  playerNameLength,
  playerNames,
  type PlayerName,
} from "./player-name";

function nameOf(text: string): string | undefined {
  const result = parsePlayerName(text);
  return result.ok ? result.name : undefined;
}

describe("parsePlayerName", () => {
  it("takes a typed name as it is", () => {
    expect(nameOf("Anna")).toBe("Anna");
    expect(nameOf("Luca B.")).toBe("Luca B.");
  });

  it("trims the name and makes every run of spaces one", () => {
    expect(nameOf("  Sofia   Maria \t ")).toBe("Sofia Maria");
  });

  it("refuses an empty name or one of spaces only", () => {
    expect(parsePlayerName("")).toEqual({ ok: false, problem: "empty" });
    expect(parsePlayerName("   \t\n ")).toEqual({ ok: false, problem: "empty" });
  });

  it("refuses a name of invisible characters only", () => {
    expect(parsePlayerName("\u200b\u202e\u0000")).toEqual({ ok: false, problem: "empty" });
  });

  it("accepts names of exactly the longest length and refuses one character more", () => {
    const longest = "a".repeat(MAX_PLAYER_NAME_LENGTH);
    expect(nameOf(longest)).toBe(longest);
    expect(parsePlayerName(`${longest}b`)).toEqual({ ok: false, problem: "tooLong" });
  });

  it("counts the length after cleaning, so surrounding spaces never make a name too long", () => {
    const longest = "a".repeat(MAX_PLAYER_NAME_LENGTH);
    expect(nameOf(`   ${longest}   `)).toBe(longest);
  });

  it("accepts a one-character name", () => {
    expect(nameOf("X")).toBe("X");
  });

  it("accepts accents, other scripts and emoji", () => {
    expect(nameOf("Nicolò")).toBe("Nicolò");
    expect(nameOf("Zoë 🦄")).toBe("Zoë 🦄");
    expect(nameOf("Алёна")).toBe("Алёна");
    expect(nameOf("美咲")).toBe("美咲");
  });

  it("counts an emoji sequence as one character and keeps it whole", () => {
    const family = "👨‍👩‍👧";
    const flag = "🇮🇹";
    const name = family.repeat(MAX_PLAYER_NAME_LENGTH / 2) + flag.repeat(MAX_PLAYER_NAME_LENGTH / 2);
    expect(nameOf(name)).toBe(name);
    expect(parsePlayerName(`${name}${flag}`)).toEqual({ ok: false, problem: "tooLong" });
  });

  it("drops control and direction override characters", () => {
    expect(nameOf("An\u0007na")).toBe("Anna");
    expect(nameOf("\u202eLuca\u202c")).toBe("Luca");
    expect(nameOf("Sa\u200bra")).toBe("Sara");
  });

  it("turns newlines and tabs into single spaces", () => {
    expect(nameOf("Anna\nMaria")).toBe("Anna Maria");
    expect(nameOf("Anna\t\tMaria")).toBe("Anna Maria");
  });

  it("keeps markup as plain text", () => {
    expect(nameOf("<b>Leo</b>")).toBe("<b>Leo</b>");
  });
});

describe("cleanPlayerName and playerNameLength", () => {
  it("keeps the joiner of emoji sequences", () => {
    expect(cleanPlayerName("👩‍💻")).toBe("👩‍💻");
    expect(playerNameLength("👩‍💻")).toBe(1);
  });

  it("counts nothing in an empty text", () => {
    expect(cleanPlayerName("")).toBe("");
    expect(playerNameLength("")).toBe(0);
  });

  it("counts a letter with a combining accent as one character", () => {
    expect(playerNameLength("e\u0301")).toBe(1);
  });
});

describe("clipPlayerName", () => {
  it("leaves a name that fits as typed, trailing space included", () => {
    expect(clipPlayerName("Anna ")).toBe("Anna ");
    expect(clipPlayerName("")).toBe("");
  });

  it("cuts what does not fit", () => {
    const longest = "a".repeat(MAX_PLAYER_NAME_LENGTH);
    expect(clipPlayerName(`${longest}bcd`)).toBe(longest);
  });

  it("counts spaces between words, as the name will hold them", () => {
    const clipped = clipPlayerName("a b c d e f g h i j k l m n o");
    expect(parsePlayerName(clipped).ok).toBe(true);
    expect(playerNameLength(cleanPlayerName(clipped))).toBe(MAX_PLAYER_NAME_LENGTH - 1);
  });

  it("never cuts an emoji in half", () => {
    const flag = "🇮🇹";
    const clipped = clipPlayerName(flag.repeat(MAX_PLAYER_NAME_LENGTH + 3));
    expect(clipped).toBe(flag.repeat(MAX_PLAYER_NAME_LENGTH));
  });

  it("does not count leading spaces or invisible characters", () => {
    const longest = "a".repeat(MAX_PLAYER_NAME_LENGTH);
    expect(clipPlayerName(`  \u200b${longest}b`)).toBe(`  \u200b${longest}`);
  });
});

describe("playerNames", () => {
  it("gives each player of the round their name, by player index", () => {
    expect(playerNames(["Anna", "Luca", "Sara", "Leo"], 2)).toEqual(["Anna", "Luca"]);
  });

  it("leaves a player without a name when their field is empty", () => {
    expect(playerNames(["", "  Luca ", "", ""], 3)).toEqual([null, "Luca", null]);
  });

  it("refuses the names when one of the players' is too long", () => {
    const tooLong = "a".repeat(MAX_PLAYER_NAME_LENGTH + 1);
    expect(playerNames(["Anna", tooLong], 2)).toBeUndefined();
  });

  it("ignores what was typed for players who do not dance", () => {
    const tooLong = "a".repeat(MAX_PLAYER_NAME_LENGTH + 1);
    expect(playerNames(["Anna", tooLong], 1)).toEqual(["Anna"]);
  });

  it("gives players beyond the typed texts no name", () => {
    expect(playerNames([], 4)).toEqual([null, null, null, null]);
  });

  it("keeps the number of players between 1 and 4", () => {
    expect(playerNames(["Anna"], 0)).toEqual(["Anna"]);
    expect(playerNames(["Anna"], Number.NaN)).toEqual(["Anna"]);
    expect(playerNames(["a", "b", "c", "d", "e"], 9)).toEqual(["a", "b", "c", "d"]);
  });

  it("allows two players with the same name", () => {
    expect(playerNames(["Leo", "Leo"], 2)).toEqual(["Leo", "Leo"]);
  });
});

describe("playerLabel", () => {
  it("calls a player by their name", () => {
    expect(playerLabel("Anna" as PlayerName, "Player 1")).toBe("Anna");
  });

  it("calls a player without a name by the fallback", () => {
    expect(playerLabel(null, "Player 2")).toBe("Player 2");
    expect(playerLabel(undefined, "Player 3")).toBe("Player 3");
  });
});
