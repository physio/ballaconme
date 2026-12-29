// The type check (`npm run typecheck`) verifies the fixtures against the contract types at
// compile time. These tests check what types cannot: names, counts and values.

import { describe, expect, it } from "vitest";

import { COMMAND_NAMES, ERROR_CODES, LANDMARKS, type RoundEvent } from "./contract";
import {
  analysisOriginSamples,
  commandSamples,
  errorSamples,
  judgementSamples,
  mirroringSamples,
  playbackReportSamples,
  preparationProgressSamples,
  roundEventSamples,
  serverStatusSamples,
  updateProgressSamples,
} from "./contract.fixtures";

describe("the contract fixtures", () => {
  it("cover exactly the commands of the contract", () => {
    expect(Object.keys(commandSamples).sort()).toEqual([...COMMAND_NAMES].sort());
  });

  it("cover exactly the error codes of the contract", () => {
    expect(Object.keys(errorSamples).sort()).toEqual([...ERROR_CODES].sort());
  });

  it("file every tagged sample under its own type", () => {
    const groups = [
      preparationProgressSamples,
      roundEventSamples,
      playbackReportSamples,
      updateProgressSamples,
    ];
    for (const group of groups) {
      for (const [type, samples] of Object.entries(group)) {
        expect(samples.length).toBeGreaterThan(0);
        for (const sample of samples as { type: string }[]) {
          expect(sample.type).toBe(type);
        }
      }
    }
  });

  it("file every error sample under its own code", () => {
    for (const [code, sample] of Object.entries(errorSamples)) {
      expect(sample.code).toBe(code);
      expect(sample.message).not.toBe("");
    }
  });

  it("name every judgement and mirroring by itself", () => {
    expect(Object.entries(judgementSamples).every(([key, value]) => key === value)).toBe(true);
    expect(Object.entries(mirroringSamples).every(([key, value]) => key === value)).toBe(true);
    expect(Object.keys(judgementSamples).sort()).toEqual(["good", "miss", "ok", "perfect"]);
  });

  it("name every analysis origin and server status by itself", () => {
    expect(Object.entries(analysisOriginSamples).every(([key, value]) => key === value)).toBe(true);
    expect(Object.keys(analysisOriginSamples).sort()).toEqual(["colleagues", "extracted", "store"]);
    expect(Object.entries(serverStatusSamples).every(([key, value]) => key === value)).toBe(true);
    expect(Object.keys(serverStatusSamples).sort()).toEqual(["keyRefused", "ready", "unreachable"]);
  });

  it("never carry an access key in a colleagues' server answer", () => {
    const answers = [
      ...commandSamples.get_colleagues_server.results,
      ...commandSamples.connect_colleagues_server.results,
      ...commandSamples.set_analysis_sharing.results,
    ];
    expect(answers.length).toBeGreaterThan(0);
    for (const answer of answers) {
      expect(JSON.stringify(answer)).not.toMatch(/BCM|key"|invitation/i);
    }
  });

  it("send seventeen keypoints per person, one per landmark", () => {
    const people = roundEventSamples.livePoses.flatMap((event) => event.people);
    expect(people.length).toBeGreaterThan(0);
    for (const person of people) {
      expect(person.keypoints).toHaveLength(LANDMARKS.length);
    }
    expect(LANDMARKS).toHaveLength(17);
  });

  it("keep keypoint confidences in [0, 1], including a zero one", () => {
    const confidences = roundEventSamples.livePoses
      .flatMap((event) => event.people)
      .flatMap((person) => person.keypoints.map((keypoint) => keypoint.confidence));
    expect(confidences.every((value) => value >= 0 && value <= 1)).toBe(true);
    expect(confidences).toContain(0);
  });

  it("include a live poses event without a timestamp and without people", () => {
    const empty = roundEventSamples.livePoses.find((event) => event.people.length === 0);
    expect(empty?.timestampSecs).toBeNull();
  });

  it("survive a JSON round trip unchanged, as on the wire", () => {
    const all = {
      commandSamples,
      roundEventSamples,
      preparationProgressSamples,
      playbackReportSamples,
      updateProgressSamples,
      errorSamples,
    };
    expect(JSON.parse(JSON.stringify(all))).toEqual(all);
  });

  it("check for updates with an answer of each kind, versions and notes as the dialog reads them", () => {
    const answers = commandSamples.check_for_update.results;
    expect(answers.map((answer) => answer.type).sort()).toEqual(["available", "available", "upToDate"]);
    for (const answer of answers) {
      expect(answer.currentVersion).toMatch(/^\d+\.\d+\.\d+/);
    }
    expect(answers.some((answer) => answer.type === "available" && answer.notes === null)).toBe(true);
  });

  it("end the round with a finished or stopped event carrying scorecards", () => {
    const endings: RoundEvent[] = [...roundEventSamples.finished, ...roundEventSamples.stopped];
    for (const ending of endings) {
      expect(ending.type === "finished" || ending.type === "stopped").toBe(true);
      if (ending.type === "finished" || ending.type === "stopped") {
        expect(ending.scorecards.length).toBeGreaterThan(0);
      }
    }
  });
});
