import { describe, expect, it } from "vitest";

import { EngineError } from "../ipc/engine";
import { DemoColleagues, demoColleaguesScenario, looksLikeInvitation } from "./demo-colleagues";

const INVITATION = "https://ballaconme.example.org/#BCM0-12345-6789A-BCDEF-GHJKM-NPQRS-T";

/** The code an `EngineError` thrown by `action` has. */
function codeOf(action: () => unknown): string | null {
  try {
    action();
    return null;
  } catch (error) {
    return EngineError.from(error).code;
  }
}

describe("demoColleaguesScenario", () => {
  it("reads the scenario of the address", () => {
    expect(demoColleaguesScenario("?demo&colleagues=on")).toBe("on");
    expect(demoColleaguesScenario("?colleagues=offline&demo")).toBe("offline");
    expect(demoColleaguesScenario("?demo&colleagues=refused")).toBe("refused");
  });

  it("has no server without the parameter or for another value", () => {
    expect(demoColleaguesScenario("")).toBe("none");
    expect(demoColleaguesScenario("?demo")).toBe("none");
    expect(demoColleaguesScenario("?demo&colleagues=ON")).toBe("none");
    expect(demoColleaguesScenario("?demo&colleagues=")).toBe("none");
  });
});

describe("looksLikeInvitation", () => {
  it("takes an https address with a key in its fragment, spaces around it", () => {
    expect(looksLikeInvitation(INVITATION)).toBe(true);
    expect(looksLikeInvitation(`  ${INVITATION}\n`)).toBe(true);
    expect(looksLikeInvitation("https://host:8443/#bcm0 12345 6789a")).toBe(true);
  });

  it("refuses a video address, a plain http address, a key alone or nothing", () => {
    expect(looksLikeInvitation("https://www.youtube.com/watch?v=abcdefghijk")).toBe(false);
    expect(looksLikeInvitation("http://host/#BCM0-12345-6789A-BCDEF")).toBe(false);
    expect(looksLikeInvitation("BCM0-12345-6789A-BCDEF-GHJKM-NPQRS-T")).toBe(false);
    expect(looksLikeInvitation("https://host/#BCM")).toBe(false);
    expect(looksLikeInvitation("")).toBe(false);
  });
});

describe("DemoColleagues", () => {
  it("starts without a server, connects with any plausible invitation, sharing on", () => {
    const colleagues = new DemoColleagues();
    expect(colleagues.get()).toEqual({ type: "notConnected" });
    expect(colleagues.lookup()).toBe("skipped");
    const server = colleagues.connect(INVITATION);
    expect(server).toMatchObject({ type: "connected", sharing: true, status: "ready" });
    expect(colleagues.lookup()).toBe("shared");
  });

  it("refuses a text that is no invitation, staying as it was", () => {
    const colleagues = new DemoColleagues();
    expect(codeOf(() => colleagues.connect("hello"))).toBe("invalidInvitation");
    expect(colleagues.get()).toEqual({ type: "notConnected" });
  });

  it("starts connected and finds every video with the on scenario", () => {
    const colleagues = new DemoColleagues("on");
    expect(colleagues.get()).toMatchObject({ type: "connected", status: "ready", sharing: true });
    expect(colleagues.lookup()).toBe("shared");
    expect(colleagues.lookup()).toBe("shared");
  });

  it("fails a lookup once when offline, then leaves the server alone, and cannot connect", () => {
    const colleagues = new DemoColleagues("offline");
    expect(colleagues.lookup()).toBe("missing");
    expect(colleagues.get()).toMatchObject({ status: "unreachable" });
    expect(colleagues.lookup()).toBe("skipped");
    expect(codeOf(() => colleagues.connect(INVITATION))).toBe("network");
  });

  it("never asks a server that refuses the key, and refuses another invitation", () => {
    const colleagues = new DemoColleagues("refused");
    expect(colleagues.get()).toMatchObject({ status: "keyRefused" });
    expect(colleagues.lookup()).toBe("skipped");
    expect(codeOf(() => colleagues.connect(INVITATION))).toBe("accessKeyRefused");
  });

  it("switches sharing, kept across a new connection, and refuses it without a server", () => {
    const colleagues = new DemoColleagues("on");
    expect(colleagues.setSharing(false)).toMatchObject({ sharing: false });
    expect(colleagues.connect(INVITATION)).toMatchObject({ sharing: false });
    colleagues.disconnect();
    expect(colleagues.get()).toEqual({ type: "notConnected" });
    expect(codeOf(() => colleagues.setSharing(true))).toBe("invalidRequest");
  });

  it("gives copies, so that the UI cannot change the server", () => {
    const colleagues = new DemoColleagues("on");
    const server = colleagues.get();
    if (server.type === "connected") {
      server.sharing = false;
    }
    expect(colleagues.get()).toMatchObject({ sharing: true });
  });
});

describe("DemoColleagues community library", () => {
  const none = (): boolean => false;

  it("lists 19 made-up dances, 8 a page, the most recently shared first", () => {
    const first = new DemoColleagues("on").browse({}, none);
    expect(first).toMatchObject({ type: "page", page: 1, perPage: 8, total: 19, pageCount: 3 });
    const entries = first.type === "page" ? first.entries : [];
    expect(entries).toHaveLength(8);
    const dates = entries.map((dance) => dance.sharedOn);
    expect([...dates].sort().reverse()).toEqual(dates);
    const last = new DemoColleagues("on").browse({ page: 3 }, none);
    expect(last.type === "page" ? last.entries.length : -1).toBe(3);
  });

  it("marks the demo library's own video as the teacher's", () => {
    const page = new DemoColleagues("on").browse({}, (id) => id === "youtube:abcdefghijk");
    const mine = page.type === "page" ? page.entries.filter((dance) => dance.inLibrary) : [];
    expect(mine.map((dance) => dance.title)).toEqual(["Kids group dance — Level 2"]);
  });

  it("searches the titles from 2 characters, without case or accents", () => {
    const colleagues = new DemoColleagues("on");
    const found = colleagues.browse({ search: "DANZA" }, none);
    expect(found.type === "page" ? found.entries.map((dance) => dance.title) : []).toEqual([
      "Danza delle stagioni",
      "Danza popolare — Tarantella",
      "Danza moderna — Onde",
    ]);
    expect(colleagues.browse({ search: "d" }, none)).toMatchObject({ total: 19 });
    expect(colleagues.browse({ search: "tango" }, none)).toMatchObject({ total: 0, pageCount: 1, entries: [] });
  });

  it("gives an empty page past the last one", () => {
    expect(new DemoColleagues("on").browse({ page: 9 }, none)).toMatchObject({ total: 19, entries: [] });
  });

  it("has no community library without a server", () => {
    expect(new DemoColleagues().browse({}, none)).toEqual({ type: "notConnected" });
  });

  it("cannot reach an offline server, which is then left alone", () => {
    const colleagues = new DemoColleagues("offline");
    expect(colleagues.browse({ retry: true }, none)).toEqual({ type: "unreachable" });
    expect(colleagues.get()).toMatchObject({ status: "unreachable" });
    expect(colleagues.lookup()).toBe("skipped");
  });

  it("refuses a refused key, even when the teacher retries", () => {
    expect(new DemoColleagues("refused").browse({ retry: true }, none)).toEqual({ type: "keyRefused" });
  });
});
