import { describe, expect, it } from "vitest";

import { preparationProgressSamples } from "../ipc/contract.fixtures";
import {
  formatClock,
  formatDate,
  formatMegabytes,
  formatRemainingClock,
  formatSegments,
  progressView,
} from "./format";
import { stringsFor } from "./strings";

const en = stringsFor("en");
const it_ = stringsFor("it");

describe("formatClock", () => {
  it("shows minutes and seconds", () => {
    expect(formatClock(92)).toBe("1:32");
    expect(formatClock(4.5)).toBe("0:04");
    expect(formatClock(600)).toBe("10:00");
  });

  it("shows hours from one hour", () => {
    expect(formatClock(3600 + 65)).toBe("1:01:05");
  });

  it("shows zero for negative or non-finite times", () => {
    expect(formatClock(0)).toBe("0:00");
    expect(formatClock(-3)).toBe("0:00");
    expect(formatClock(Number.NaN)).toBe("0:00");
    expect(formatClock(Number.POSITIVE_INFINITY)).toBe("0:00");
  });
});

describe("formatRemainingClock", () => {
  it("shows the time to go with a minus sign", () => {
    expect(formatRemainingClock(150)).toBe("−2:30");
    expect(formatRemainingClock(3600 + 65)).toBe("−1:01:05");
  });

  it("rounds up, so that it adds up with the time gone", () => {
    expect(formatRemainingClock(179.5)).toBe("−3:00");
    expect(formatClock(0.5)).toBe("0:00");
    expect(formatRemainingClock(0.2)).toBe("−0:01");
  });

  it("ignores rounding noise just above a whole second", () => {
    expect(formatRemainingClock(2.0000001)).toBe("−0:02");
  });

  it("reaches zero only at the end", () => {
    expect(formatRemainingClock(0)).toBe("−0:00");
  });

  it("shows zero for negative or non-finite times", () => {
    expect(formatRemainingClock(-3)).toBe("−0:00");
    expect(formatRemainingClock(Number.NaN)).toBe("−0:00");
    expect(formatRemainingClock(Number.POSITIVE_INFINITY)).toBe("−0:00");
  });
});

describe("formatSegments", () => {
  it("lists dance segments as time ranges", () => {
    expect(
      formatSegments([
        { startSecs: 4.5, endSecs: 92 },
        { startSecs: 96, endSecs: 171.5 },
      ]),
    ).toBe("0:04–1:32, 1:36–2:51");
  });

  it("is empty without dance segments", () => {
    expect(formatSegments([])).toBe("");
  });
});

describe("formatMegabytes", () => {
  it("shows megabytes with one decimal in the locale", () => {
    expect(formatMegabytes(1048576, en)).toBe("1.0 MB");
    expect(formatMegabytes(1.5 * 1048576, it_)).toBe("1,5 MB");
  });

  it("shows zero for negative or non-finite sizes", () => {
    expect(formatMegabytes(0, en)).toBe("0.0 MB");
    expect(formatMegabytes(-5, en)).toBe("0.0 MB");
    expect(formatMegabytes(Number.NaN, en)).toBe("0.0 MB");
  });
});

describe("formatDate", () => {
  // Midday UTC, so that the day is the same in every time zone of the school year.
  const NOON_23_DECEMBER_2026 = 1_798_027_200_000;

  it("writes the day with the month in full, in the locale", () => {
    expect(formatDate(NOON_23_DECEMBER_2026, stringsFor("it"))).toBe("23 dicembre 2026");
    expect(formatDate(NOON_23_DECEMBER_2026, stringsFor("en"))).toBe("23 December 2026");
  });

  it("writes the first day of the epoch", () => {
    expect(formatDate(43_200_000, stringsFor("en"))).toBe("1 January 1970");
  });

  it("is empty for a time that is not a date", () => {
    for (const time of [Number.NaN, Number.POSITIVE_INFINITY, 9e15]) {
      expect(formatDate(time, stringsFor("it"))).toBe("");
    }
  });
});

describe("progressView", () => {
  it("shows a starting label before the first progress", () => {
    expect(progressView(null, en)).toEqual({
      label: en.preparationStarting,
      detail: "",
      fraction: null,
    });
  });

  it("shows the download fraction when the total is known", () => {
    const [known] = preparationProgressSamples.downloading;
    const view = progressView(known!, en);
    expect(view.label).toBe(en.downloading);
    expect(view.fraction).toBeCloseTo(0.05);
    expect(view.detail).toBe("1.0 MB of 20.0 MB");
  });

  it("shows only the bytes downloaded when the total is unknown or zero", () => {
    const view = progressView({ type: "downloading", downloadedBytes: 2097152, totalBytes: null }, en);
    expect(view).toEqual({ label: en.downloading, detail: "2.0 MB", fraction: null });
    const zero = progressView({ type: "downloading", downloadedBytes: 0, totalBytes: 0 }, en);
    expect(zero.fraction).toBeNull();
  });

  it("caps a download that overshoots its total", () => {
    const view = progressView({ type: "downloading", downloadedBytes: 30, totalBytes: 20 }, en);
    expect(view.fraction).toBe(1);
  });

  it("shows pose model preparation as unknown progress", () => {
    const view = progressView({ type: "preparingPoseModels" }, it_);
    expect(view).toEqual({
      label: it_.preparingPoseModels,
      detail: it_.preparingPoseModelsDetail,
      fraction: null,
    });
  });

  it("shows extraction as the share of the video timeline reached", () => {
    const [sample] = preparationProgressSamples.extracting;
    const view = progressView(sample!, en);
    expect(view.label).toBe(en.extracting);
    expect(view.fraction).toBeCloseTo(42.5 / 180);
    expect(view.detail).toBe("0:42 of 3:00");
  });

  it("shows only the time reached when the duration is unknown", () => {
    const view = progressView({ type: "extracting", reachedSecs: 12, durationSecs: 0 }, en);
    expect(view).toEqual({ label: en.extracting, detail: "0:12", fraction: null });
  });
});
