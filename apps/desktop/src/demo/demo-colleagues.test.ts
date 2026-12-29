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
