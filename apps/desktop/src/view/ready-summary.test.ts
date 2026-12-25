import { describe, expect, it } from "vitest";

import type { PreparedChoreography } from "../ipc/contract";
import { samplePreparedChoreography, sampleReanalysedChoreography } from "../ipc/fake-engine";
import { stringsFor } from "../i18n/strings";
import {
  badgedTabs,
  settingsSummary,
  tabsNeedingAttention,
  type Attention,
  type DanceSettings,
  type DanceSettingsTab,
} from "./ready-summary";

const it_ = stringsFor("it");
const en = stringsFor("en");

const DEFAULTS: DanceSettings = {
  referenceName: "Persona 1",
  ownDancers: false,
  mirroring: "mirrored",
  identification: "zones",
  trimStart: "",
  trimEnd: "",
  cameraName: "Integrated Camera",
};

describe("settingsSummary", () => {
  it("sums the defaults up in a few words each, in the order of the settings", () => {
    expect(settingsSummary(it_, DEFAULTS)).toEqual([
      "Segue: Persona 1",
      "Specchio acceso",
      "Ognuno nella sua colonna",
      "Tutto il video",
      "Integrated Camera",
    ]);
  });

  it("follows the teacher's changes, in English too", () => {
    expect(
      settingsSummary(en, {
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
    expect(settingsSummary(it_, { ...DEFAULTS, ownDancers: true })[0]).toBe(it_.ownDancers);
  });

  it("names nobody to follow when the video shows a single person", () => {
    expect(settingsSummary(it_, { ...DEFAULTS, referenceName: null })[0]).toBe("Specchio acceso");
    expect(settingsSummary(it_, { ...DEFAULTS, referenceName: "" })[0]).toBe("Specchio acceso");
  });

  it("sums up a trim with only a start or only an end", () => {
    expect(settingsSummary(it_, { ...DEFAULTS, trimStart: "10" })).toContain("Da 10");
    expect(settingsSummary(it_, { ...DEFAULTS, trimEnd: "1:00" })).toContain("Fino a 1:00");
  });

  it("treats a trim of blanks as the whole video", () => {
    expect(settingsSummary(it_, { ...DEFAULTS, trimStart: "  ", trimEnd: " " })).toContain("Tutto il video");
  });

  it("leaves the webcam out when there is none to name", () => {
    expect(settingsSummary(it_, { ...DEFAULTS, cameraName: null })).toHaveLength(4);
    expect(settingsSummary(it_, { ...DEFAULTS, cameraName: " " })).toHaveLength(4);
  });
});

describe("tabsNeedingAttention", () => {
  /** A video from the library: its choices were made before. */
  function fromStore(changes: Partial<PreparedChoreography> = {}): PreparedChoreography {
    return { ...samplePreparedChoreography(), fromStore: true, ...changes };
  }

  function tabs(attention: ReadonlyMap<DanceSettingsTab, Attention>): [DanceSettingsTab, Attention][] {
    return [...attention];
  }

  it("needs nothing for a video of the library with nothing to fix", () => {
    expect(tabs(tabsNeedingAttention(fromStore(), [{ index: 0, name: "Cam" }], null))).toEqual([]);
  });

  it("needs nothing while the webcams are still being listed", () => {
    expect(tabs(tabsNeedingAttention(fromStore(), null, null))).toEqual([]);
  });

  it("asks to check whom to follow for a video prepared for the first time that shows several people", () => {
    expect(tabs(tabsNeedingAttention(samplePreparedChoreography(), null, null))).toEqual([["follow", "check"]]);
  });

  it("asks nothing for a video prepared for the first time that shows one person", () => {
    const prepared = samplePreparedChoreography();
    const single = { ...prepared, candidates: prepared.candidates.slice(0, 1) };
    expect(tabs(tabsNeedingAttention(single, null, null))).toEqual([]);
  });

  it("asks nothing after a re-analysis that carried every choice over", () => {
    expect(tabs(tabsNeedingAttention(sampleReanalysedChoreography(), null, null))).toEqual([]);
  });

  it("asks to check whom to follow when a re-analysis could not carry a choice over", () => {
    const reanalysed = sampleReanalysedChoreography();
    const carried = reanalysed.carriedOver!;
    for (const lost of [
      { ...carried, referenceDancer: false },
      { ...carried, joinsDropped: 1 },
      { ...carried, playerDancersDropped: 2 },
    ]) {
      expect(tabs(tabsNeedingAttention({ ...reanalysed, carriedOver: lost }, null, null))).toEqual([
        ["follow", "check"],
      ]);
    }
  });

  it("asks to fix the trim when nothing to dance was found", () => {
    expect(tabs(tabsNeedingAttention(fromStore({ danceSegments: [] }), null, null))).toEqual([["trim", "fix"]]);
  });

  it("asks to fix the webcam when none is found", () => {
    expect(tabs(tabsNeedingAttention(fromStore(), [], null))).toEqual([["webcam", "fix"]]);
  });

  it("points an error at the tab that fixes it, and ignores the others", () => {
    for (const code of ["trimText", "invalidTrim", "noDanceSegment"] as const) {
      expect(tabs(tabsNeedingAttention(fromStore(), null, code)), code).toEqual([["trim", "fix"]]);
    }
    for (const code of ["cameraNotFound", "cameraUnavailable", "cameraFailed"] as const) {
      expect(tabs(tabsNeedingAttention(fromStore(), null, code)), code).toEqual([["webcam", "fix"]]);
    }
    for (const code of ["nameTooLong", "internal", "busy"] as const) {
      expect(tabs(tabsNeedingAttention(fromStore(), null, code)), code).toEqual([]);
    }
  });

  it("lists several tabs in the order of the settings", () => {
    const prepared = { ...samplePreparedChoreography(), danceSegments: [] };
    expect(tabs(tabsNeedingAttention(prepared, [], null)).map(([tab]) => tab)).toEqual(["follow", "webcam", "trim"]);
  });
});

describe("badgedTabs", () => {
  const attention = new Map<DanceSettingsTab, Attention>([
    ["follow", "check"],
    ["trim", "fix"],
  ]);

  it("badges every tab that needs the teacher's eye before any was opened", () => {
    expect([...badgedTabs(attention, new Set())]).toEqual(["follow", "trim"]);
  });

  it("drops the badge of a tab to check once the teacher opened it", () => {
    expect([...badgedTabs(attention, new Set<DanceSettingsTab>(["follow"]))]).toEqual(["trim"]);
  });

  it("keeps the badge of a tab to fix until it is fixed, even when opened", () => {
    expect([...badgedTabs(attention, new Set<DanceSettingsTab>(["trim", "follow"]))]).toEqual(["trim"]);
  });

  it("badges nothing when nothing needs attention", () => {
    expect(badgedTabs(new Map(), new Set<DanceSettingsTab>(["mirror"])).size).toBe(0);
  });
});
