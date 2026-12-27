// @vitest-environment happy-dom

import { describe, expect, it } from "vitest";

import { LANDMARKS } from "../ipc/contract";
import { thumbnailBounds } from "../overlay/thumbnail";
import { DANCER_HEIGHT, DANCER_WIDTH, dancerPoses, loadingDancer } from "./loading-dancer";
import { figureShapes } from "./skeleton-figure";

describe("dancerPoses", () => {
  it("has four different poses of every landmark, all reliable and inside the picture", () => {
    const poses = dancerPoses();
    expect(poses).toHaveLength(4);
    for (const pose of poses) {
      expect(pose.keypoints).toHaveLength(LANDMARKS.length);
      for (const { x, y, confidence } of pose.keypoints) {
        expect(confidence).toBe(1);
        expect(x).toBeGreaterThanOrEqual(0);
        expect(x).toBeLessThanOrEqual(1);
        expect(y).toBeGreaterThanOrEqual(0);
        expect(y).toBeLessThanOrEqual(1);
      }
    }
    expect(new Set(poses.map((pose) => JSON.stringify(pose))).size).toBe(4);
  });

  it("keeps the body in place and moves the arms, so that the loop reads as dancing", () => {
    const poses = dancerPoses();
    const at = (index: number, landmark: (typeof LANDMARKS)[number]) =>
      poses[index]!.keypoints[LANDMARKS.indexOf(landmark)]!;
    for (const index of [1, 2, 3]) {
      expect(at(index, "nose")).toEqual(at(0, "nose"));
      expect(at(index, "leftHip")).toEqual(at(0, "leftHip"));
      expect(at(index, "leftWrist")).not.toEqual(at(0, "leftWrist"));
    }
  });
});

describe("loadingDancer", () => {
  it("draws one frame a pose, every bone and the head, hidden from screen readers, without styles", () => {
    const svg = loadingDancer("loading-dancer");
    expect(svg.getAttribute("class")).toBe("loading-dancer");
    expect(svg.getAttribute("viewBox")).toBe(`0 0 ${DANCER_WIDTH} ${DANCER_HEIGHT}`);
    expect(svg.getAttribute("aria-hidden")).toBe("true");
    const frames = svg.querySelectorAll(".dancer-frame");
    expect(frames).toHaveLength(4);
    for (const frame of frames) {
      expect(frame.querySelectorAll("line")).toHaveLength(12);
      expect(frame.querySelectorAll("circle")).toHaveLength(1);
    }
    expect(svg.querySelector("[style]")).toBeNull();
  });

  it("frames every pose by the same box, so that the head stays where it is", () => {
    const poses = dancerPoses();
    const bounds = thumbnailBounds(poses);
    const heads = poses.map((pose) => figureShapes(pose, DANCER_WIDTH, DANCER_HEIGHT, bounds)!.head!);
    for (const head of heads) {
      expect(head).toEqual(heads[0]);
    }
    const svg = loadingDancer("x");
    const circles = [...svg.querySelectorAll("circle")].map((circle) => circle.getAttribute("cy"));
    expect(new Set(circles).size).toBe(1);
  });
});
