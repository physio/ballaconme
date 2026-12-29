import { describe, expect, it } from "vitest";

import { preparationProgressSamples } from "../ipc/contract.fixtures";
import {
  DANCED_DAYS_AGO_MAX,
  calendarDaysAgo,
  formatClock,
  formatDate,
  formatLastDanced,
  formatMegabytes,
  formatSize,
  formatRemainingClock,
  formatSegments,
  formatShareDate,
  loadingText,
  formatTimeLeft,
  ALMOST_READY_SECS,
} from "./format";
import { stringsFor, type Strings } from "./strings";
import type { PreparationProgress } from "../ipc/contract";
import { advanceLoading, startLoading, type Loading, type LoadingKind } from "../flow/loading";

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

describe("formatSize", () => {
  it("shows gigabytes with one decimal from one gigabyte, in the locale", () => {
    expect(formatSize(1_234_567_890, en)).toBe("1.2 GB");
    expect(formatSize(1_234_567_890, it_)).toBe("1,2 GB");
    expect(formatSize(5_000_000_000, en)).toBe("5.0 GB");
  });

  it("shows whole megabytes under a gigabyte, never rounding up to 1000 MB", () => {
    expect(formatSize(73_400_320, en)).toBe("73 MB");
    expect(formatSize(999_499_999, en)).toBe("999 MB");
    expect(formatSize(999_500_000, en)).toBe("1.0 GB");
  });

  it("shows at least one megabyte for any byte", () => {
    expect(formatSize(1, en)).toBe("1 MB");
    expect(formatSize(400_000, it_)).toBe("1 MB");
  });

  it("shows zero for an empty, negative or non-finite size", () => {
    expect(formatSize(0, en)).toBe("0 MB");
    expect(formatSize(-5, en)).toBe("0 MB");
    expect(formatSize(Number.NaN, en)).toBe("0 MB");
    expect(formatSize(Number.POSITIVE_INFINITY, en)).toBe("0 MB");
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

describe("formatShareDate", () => {
  const NOON_29_DECEMBER_2026 = Date.UTC(2026, 11, 29, 12);

  it("writes a day of this year without the year, as the facts band says it", () => {
    expect(formatShareDate("2026-12-12", stringsFor("it"), NOON_29_DECEMBER_2026)).toBe("12 dicembre");
    expect(formatShareDate("2026-12-12", stringsFor("en"), NOON_29_DECEMBER_2026)).toBe("12 December");
  });

  it("adds the year of a day of another year", () => {
    expect(formatShareDate("2025-01-01", stringsFor("it"), NOON_29_DECEMBER_2026)).toBe("1 gennaio 2025");
    expect(formatShareDate("2027-02-28", stringsFor("en"), NOON_29_DECEMBER_2026)).toBe("28 February 2027");
  });

  it("writes the day shared in UTC, whatever the time zone of the computer", () => {
    expect(formatShareDate("2026-01-01", stringsFor("en"), Date.UTC(2026, 0, 1, 0, 30))).toBe("1 January");
  });

  it("is empty for anything that is not a day", () => {
    for (const text of ["", "2026-12", "2026-13-01", "2026-02-30", "12/12/2026", " 2026-12-12", "2026-12-12T00:00"]) {
      expect(formatShareDate(text, stringsFor("it"), NOON_29_DECEMBER_2026), text).toBe("");
    }
  });
});

/** Milliseconds since the epoch of a local time, so that the tests hold in every time zone. */
function local(year: number, month: number, day: number, hours = 12, minutes = 0): number {
  return new Date(year, month - 1, day, hours, minutes).getTime();
}

describe("calendarDaysAgo", () => {
  it("counts the calendar days between two local times", () => {
    expect(calendarDaysAgo(local(2026, 12, 20), local(2026, 12, 25))).toBe(5);
    expect(calendarDaysAgo(local(2025, 12, 25), local(2026, 12, 25))).toBe(365);
  });

  it("counts the same day as 0 and just past midnight as the next one", () => {
    expect(calendarDaysAgo(local(2026, 12, 25, 0, 0), local(2026, 12, 25, 23, 59))).toBe(0);
    expect(calendarDaysAgo(local(2026, 12, 24, 23, 59), local(2026, 12, 25, 0, 1))).toBe(1);
  });

  it("counts whole days across a change of summer time", () => {
    expect(calendarDaysAgo(local(2026, 3, 28), local(2026, 3, 30))).toBe(2);
    expect(calendarDaysAgo(local(2026, 10, 24, 0, 30), local(2026, 10, 26, 0, 30))).toBe(2);
  });

  it("is negative for a later day, when the clock was set back", () => {
    expect(calendarDaysAgo(local(2026, 12, 26), local(2026, 12, 25))).toBe(-1);
  });

  it("is null for a time that is not a date", () => {
    expect(calendarDaysAgo(Number.NaN, local(2026, 12, 25))).toBeNull();
    expect(calendarDaysAgo(local(2026, 12, 25), Number.POSITIVE_INFINITY)).toBeNull();
    expect(calendarDaysAgo(9e15, local(2026, 12, 25))).toBeNull();
  });
});

describe("formatLastDanced", () => {
  const now = local(2026, 12, 25, 9, 30);

  it("says today and yesterday in words", () => {
    expect(formatLastDanced(local(2026, 12, 25, 8, 0), now, it_)).toBe("Ballato oggi");
    expect(formatLastDanced(local(2026, 12, 24, 23, 0), now, it_)).toBe("Ballato ieri");
    expect(formatLastDanced(local(2026, 12, 25, 8, 0), now, en)).toBe("Danced today");
    expect(formatLastDanced(local(2026, 12, 24, 8, 0), now, en)).toBe("Danced yesterday");
  });

  it("counts the days of the last week, then gives the date", () => {
    expect(formatLastDanced(local(2026, 12, 23), now, it_)).toBe("Ballato 2 giorni fa");
    expect(DANCED_DAYS_AGO_MAX).toBe(6);
    expect(formatLastDanced(local(2026, 12, 19), now, en)).toBe("Danced 6 days ago");
    expect(formatLastDanced(local(2026, 12, 18), now, it_)).toBe("Ballato il 18 dicembre 2026");
    expect(formatLastDanced(local(2026, 12, 18), now, en)).toBe("Danced on 18 December 2026");
  });

  it("gives the date of a dance after now, when the clock was set back", () => {
    expect(formatLastDanced(local(2027, 1, 2), now, it_)).toBe("Ballato il 2 gennaio 2027");
  });

  it("is empty for a time that is not a date", () => {
    for (const time of [Number.NaN, Number.POSITIVE_INFINITY, 9e15]) {
      expect(formatLastDanced(time, now, it_)).toBe("");
    }
  });
});

describe("loadingText", () => {
  /** The loading of a new video (or `kind`) after `events`. */
  function loaded(events: PreparationProgress[], kind: LoadingKind = "newVideo"): Loading {
    return events.reduce(advanceLoading, startLoading(kind));
  }

  /** What the loading screen says after `events`. */
  function textAfter(strings: Strings, events: PreparationProgress[], kind: LoadingKind = "newVideo") {
    return loadingText(loaded(events, kind), events.at(-1) ?? null, strings);
  }

  it("says it is starting before the first progress", () => {
    expect(textAfter(en, [])).toEqual({ label: en.preparationStarting, detail: "" });
  });

  it("shows the megabytes of the download out of its total when known", () => {
    const [known] = preparationProgressSamples.downloading;
    expect(textAfter(en, [known!])).toEqual({ label: en.downloading, detail: "1.0 MB of 20.0 MB" });
  });

  it("shows only the megabytes downloaded when the total is unknown or zero", () => {
    const unknown: PreparationProgress = { type: "downloading", downloadedBytes: 2097152, totalBytes: null };
    expect(textAfter(en, [unknown])).toEqual({ label: en.downloading, detail: "2.0 MB" });
    const zero: PreparationProgress = { type: "downloading", downloadedBytes: 0, totalBytes: 0 };
    expect(textAfter(en, [zero]).detail).toBe("0.0 MB");
  });

  it("says the video is ready once it is fetched, downloaded or from the playback cache", () => {
    const [known] = preparationProgressSamples.downloading;
    const [fetched] = preparationProgressSamples.videoFetched;
    expect(textAfter(it_, [known!, fetched!])).toEqual({ label: it_.videoFetched, detail: "" });
    expect(textAfter(en, [fetched!], "libraryDance")).toEqual({ label: en.videoFetched, detail: "" });
  });

  it("says it looks for the moves on the colleagues' server", () => {
    expect(textAfter(it_, [{ type: "lookingUpSharedAnalysis" }])).toEqual({
      label: it_.lookingUpSharedAnalysis,
      detail: "",
    });
  });

  it("shows the megabytes of a colleague's analysis while it downloads", () => {
    const lookingUp: PreparationProgress = { type: "lookingUpSharedAnalysis" };
    const known: PreparationProgress = { type: "downloadingSharedAnalysis", downloadedBytes: 1048576, totalBytes: 2097152 };
    expect(textAfter(en, [lookingUp, known])).toEqual({
      label: en.downloadingSharedAnalysis,
      detail: "1.0 MB of 2.0 MB",
    });
    const unknown: PreparationProgress = { type: "downloadingSharedAnalysis", downloadedBytes: 1048576, totalBytes: null };
    expect(textAfter(it_, [lookingUp, unknown])).toEqual({
      label: it_.downloadingSharedAnalysis,
      detail: formatMegabytes(1048576, it_),
    });
  });

  it("says the first time takes minutes while the pose models load for an analysis", () => {
    expect(textAfter(it_, [{ type: "preparingPoseModels" }])).toEqual({
      label: it_.preparingPoseModels,
      detail: it_.preparingPoseModelsDetail,
    });
  });

  it("says nothing more while the pose models load for a library dance, a short load", () => {
    expect(textAfter(it_, [{ type: "preparingPoseModels" }], "libraryDance")).toEqual({
      label: it_.preparingPoseModels,
      detail: "",
    });
  });

  it("shows the study as the time of the video reached out of its length", () => {
    const [sample] = preparationProgressSamples.extracting;
    expect(textAfter(en, [sample!])).toEqual({ label: en.extracting, detail: "0:42 of 3:00" });
  });

  it("shows only the time reached when the length is unknown", () => {
    const unknown: PreparationProgress = { type: "extracting", reachedSecs: 12, durationSecs: 0 };
    expect(textAfter(en, [unknown])).toEqual({ label: en.extracting, detail: "0:12" });
  });

  it("names the phase without a detail when the last event is another one's", () => {
    const studying = loaded([{ type: "extracting", reachedSecs: 12, durationSecs: 60 }]);
    expect(loadingText(studying, null, en)).toEqual({ label: en.extracting, detail: "" });
  });
});

describe("formatTimeLeft", () => {
  it("tells the minutes left, rounded up", () => {
    expect(formatTimeLeft(61, it_)).toBe("Mancano circa 2 minuti");
    expect(formatTimeLeft(180, en)).toBe("About 3 minutes left");
    expect(formatTimeLeft(60, it_)).toBe("Manca circa un minuto");
  });

  it("says almost ready at ten seconds or less, and less than a minute below a minute", () => {
    expect(formatTimeLeft(0, it_)).toBe(it_.timeLeftAlmost);
    expect(formatTimeLeft(ALMOST_READY_SECS, it_)).toBe(it_.timeLeftAlmost);
    expect(formatTimeLeft(10.5, it_)).toBe(it_.timeLeftUnderMinute);
    expect(formatTimeLeft(59.9, en)).toBe(en.timeLeftUnderMinute);
  });

  it("says more than an hour rather than counting a hundred minutes", () => {
    expect(formatTimeLeft(3600, en)).toBe("About 60 minutes left");
    expect(formatTimeLeft(3601, en)).toBe(en.timeLeftOverHour);
    expect(formatTimeLeft(Number.POSITIVE_INFINITY, it_)).toBe(it_.timeLeftOverHour);
  });

  it("says it is working the time out without an estimate", () => {
    expect(formatTimeLeft(null, it_)).toBe(it_.timeLeftEstimating);
    expect(formatTimeLeft(Number.NaN, en)).toBe(en.timeLeftEstimating);
  });
});
