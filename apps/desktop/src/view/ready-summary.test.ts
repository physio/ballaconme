import { describe, expect, it } from "vitest";

import type { PreparedChoreography } from "../ipc/contract";
import { samplePreparedChoreography, sampleReanalysedChoreography } from "../ipc/fake-engine";
import { stringsFor } from "../i18n/strings";
import { foldedNeedAttention, foldedSummary, restingWarning, type FoldedSettings } from "./ready-summary";

const it_ = stringsFor("it");
const en = stringsFor("en");

const DEFAULTS: FoldedSettings = {
  referenceName: "Persona 1",
  ownDancers: false,
  mirroring: "mirrored",
  identification: "zones",
  trimStart: "",
  trimEnd: "",
  cameraName: "Integrated Camera",
};

describe("foldedSummary", () => {
  it("sums the defaults up in a few words each, in the order of the settings", () => {
    expect(foldedSummary(it_, DEFAULTS)).toEqual([
      "Segue: Persona 1",
      "Specchio acceso",
      "Ognuno nella sua colonna",
      "Tutto il video",
      "Integrated Camera",
    ]);
  });

  it("follows the teacher's changes, in English too", () => {
    expect(
      foldedSummary(en, {
        ...DEFAULTS,
        referenceName: "Person 2",
        mirroring: "asIs",
        identification: "bibs",
        trimStart: " 0:30 ",
        trimEnd: "2:40",
      }),
    ).toEqual(["Follows: Person 2", "Mirror off", "With bibs", "From 0:30 to 2:40", "Integrated Camera"]);
  });

  it("says that each player follows their own dancer instead of naming one", () => {
    expect(foldedSummary(it_, { ...DEFAULTS, ownDancers: true })[0]).toBe(it_.ownDancers);
  });

  it("names nobody to follow when the video shows a single person", () => {
    expect(foldedSummary(it_, { ...DEFAULTS, referenceName: null })[0]).toBe("Specchio acceso");
    expect(foldedSummary(it_, { ...DEFAULTS, referenceName: "" })[0]).toBe("Specchio acceso");
  });

  it("sums up a trim with only a start or only an end", () => {
    expect(foldedSummary(it_, { ...DEFAULTS, trimStart: "10" })).toContain("Da 10");
    expect(foldedSummary(it_, { ...DEFAULTS, trimEnd: "1:00" })).toContain("Fino a 1:00");
  });

  it("treats a trim of blanks as the whole video", () => {
    expect(foldedSummary(it_, { ...DEFAULTS, trimStart: "  ", trimEnd: " " })).toContain("Tutto il video");
  });

  it("leaves the webcam out when there is none to name", () => {
    expect(foldedSummary(it_, { ...DEFAULTS, cameraName: null })).toHaveLength(4);
    expect(foldedSummary(it_, { ...DEFAULTS, cameraName: " " })).toHaveLength(4);
  });
});

describe("foldedNeedAttention", () => {
  /** A video from the library: its choices were made before. */
  function fromStore(changes: Partial<PreparedChoreography> = {}): PreparedChoreography {
    return { ...samplePreparedChoreography(), fromStore: true, ...changes };
  }

  it("keeps the settings folded for a video of the library with nothing to fix", () => {
    expect(foldedNeedAttention(fromStore(), [{ index: 0, name: "Cam" }], null)).toBe(false);
  });

  it("keeps them folded while the webcams are still being listed", () => {
    expect(foldedNeedAttention(fromStore(), null, null)).toBe(false);
  });

  it("unfolds them for a video prepared for the first time that shows several people", () => {
    expect(foldedNeedAttention(samplePreparedChoreography(), null, null)).toBe(true);
  });

  it("keeps them folded for a video prepared for the first time that shows one person", () => {
    const prepared = samplePreparedChoreography();
    const single = { ...prepared, candidates: prepared.candidates.slice(0, 1) };
    expect(foldedNeedAttention(single, null, null)).toBe(false);
  });

  it("keeps them folded after a re-analysis that carried every choice over", () => {
    expect(foldedNeedAttention(sampleReanalysedChoreography(), null, null)).toBe(false);
  });

  it("unfolds them when a re-analysis could not carry a choice over", () => {
    const reanalysed = sampleReanalysedChoreography();
    const carried = reanalysed.carriedOver!;
    for (const lost of [
      { ...carried, referenceDancer: false },
      { ...carried, joinsDropped: 1 },
      { ...carried, playerDancersDropped: 2 },
    ]) {
      expect(foldedNeedAttention({ ...reanalysed, carriedOver: lost }, null, null)).toBe(true);
    }
  });

  it("unfolds them when nothing to dance was found, so that the trim can be set", () => {
    expect(foldedNeedAttention(fromStore({ danceSegments: [] }), null, null)).toBe(true);
  });

  it("unfolds them when the trim leaves a player's dancer without any dancing", () => {
    expect(foldedNeedAttention(fromStore(), null, null, [1])).toBe(true);
    expect(foldedNeedAttention(fromStore(), null, null, [])).toBe(false);
  });

  it("unfolds them when no webcam is found", () => {
    expect(foldedNeedAttention(fromStore(), [], null)).toBe(true);
  });

  it("unfolds them for an error that only a folded setting fixes, not for others", () => {
    for (const code of ["trimText", "invalidTrim", "noDanceSegment", "cameraUnavailable"] as const) {
      expect(foldedNeedAttention(fromStore(), null, code), code).toBe(true);
    }
    for (const code of ["nameTooLong", "internal", "busy"] as const) {
      expect(foldedNeedAttention(fromStore(), null, code), code).toBe(false);
    }
  });
});

describe("restingWarning", () => {
  it("says nothing when every player dances", () => {
    expect(restingWarning(it_, [], ["Anna", "Luca"])).toBe("");
  });

  it("names the resting player by the name typed for them", () => {
    expect(restingWarning(it_, [1], ["Anna", "Luca"])).toBe(
      "La persona seguita da Luca non balla in questa parte del video: Luca starà a guardare. " +
        "Cambia la persona da seguire o dove iniziare e finire.",
    );
    expect(restingWarning(en, [0], ["Anna"])).toBe(
      "The dancer Anna follows does not dance in this part of the video: Anna will watch. " +
        "Change whom to follow or where to start and end.",
    );
  });

  it("calls a player without a name by their number, and lists several players", () => {
    expect(restingWarning(it_, [0, 2], ["", "Luca", "  "])).toBe(
      "Le persone seguite da Giocatore 1 e Giocatore 3 non ballano in questa parte del video: " +
        "staranno a guardare. Cambia le persone da seguire o dove iniziare e finire.",
    );
    expect(restingWarning(en, [1, 3], [])).toContain("Player 2 and Player 4 follow do not dance");
  });
});
