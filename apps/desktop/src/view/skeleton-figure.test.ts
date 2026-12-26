// @vitest-environment happy-dom

import { describe, expect, it } from "vitest";

import { LANDMARKS, type CandidatePose, type Keypoint } from "../ipc/contract";
import { FIGURE_HEIGHT, FIGURE_WIDTH, figureShapes, skeletonFigure } from "./skeleton-figure";

/** Where each landmark of a person with open arms sits, in normalized image coordinates. */
const OPEN_ARMS: Record<(typeof LANDMARKS)[number], [number, number]> = {
  nose: [0.5, 0.1],
  leftEye: [0.51, 0.09],
  rightEye: [0.49, 0.09],
  leftEar: [0.52, 0.1],
  rightEar: [0.48, 0.1],
  leftShoulder: [0.56, 0.2],
  rightShoulder: [0.44, 0.2],
  leftElbow: [0.66, 0.2],
  rightElbow: [0.34, 0.2],
  leftWrist: [0.76, 0.15],
  rightWrist: [0.24, 0.15],
  leftHip: [0.54, 0.5],
  rightHip: [0.46, 0.5],
  leftKnee: [0.55, 0.7],
  rightKnee: [0.45, 0.7],
  leftAnkle: [0.56, 0.9],
  rightAnkle: [0.44, 0.9],
};

function pose(confidence: (landmark: (typeof LANDMARKS)[number]) => number = () => 0.9): CandidatePose {
  return {
    keypoints: LANDMARKS.map((landmark): Keypoint => {
      const [x, y] = OPEN_ARMS[landmark];
      return { x, y, confidence: confidence(landmark) };
    }),
  };
}

describe("figureShapes", () => {
  it("draws every bone and the head, fitted inside the drawing", () => {
    const shapes = figureShapes(pose());
    expect(shapes).not.toBeNull();
    expect(shapes!.bones).toHaveLength(12);
    expect(shapes!.head).not.toBeNull();
    for (const [x1, y1, x2, y2] of shapes!.bones) {
      for (const x of [x1, x2]) {
        expect(x).toBeGreaterThanOrEqual(0);
        expect(x).toBeLessThanOrEqual(FIGURE_WIDTH);
      }
      for (const y of [y1, y2]) {
        expect(y).toBeGreaterThanOrEqual(0);
        expect(y).toBeLessThanOrEqual(FIGURE_HEIGHT);
      }
    }
    expect(shapes!.lineWidth).toBeGreaterThanOrEqual(2);
  });

  it("leaves out the bones of keypoints not reliable enough", () => {
    const shapes = figureShapes(pose((landmark) => (landmark === "leftWrist" ? 0.1 : 0.9)));
    expect(shapes!.bones).toHaveLength(11);
  });

  it("draws nothing when no keypoint is reliable enough", () => {
    expect(figureShapes(pose(() => 0))).toBeNull();
    expect(figureShapes({ keypoints: [] })).toBeNull();
  });

  it("draws nothing for a pose squeezed into one point", () => {
    const point: CandidatePose = {
      keypoints: LANDMARKS.map(() => ({ x: 0.5, y: 0.5, confidence: 0.9 })),
    };
    expect(figureShapes(point)).toBeNull();
  });

  it("frames the pose by the box it is given, so that the frames of an animation keep their place", () => {
    const own = figureShapes(pose())!;
    // A box twice as tall as the pose's own: the figure is smaller, and sits in its upper half.
    const framed = figureShapes(pose(), FIGURE_WIDTH, FIGURE_HEIGHT, { left: 0.24, top: 0.09, right: 0.76, bottom: 1.71 })!;
    expect(framed.head!.r).toBeLessThan(own.head!.r);
    expect(framed.head!.cy).toBeLessThan(FIGURE_HEIGHT / 2);
  });

  it("draws nothing without a box to frame it", () => {
    expect(figureShapes(pose(), FIGURE_WIDTH, FIGURE_HEIGHT, null)).toBeNull();
  });

  it("draws a figure only from keypoints that span some room", () => {
    const face = figureShapes(pose((landmark) => (landmark === "nose" ? 0.9 : 0)));
    expect(face).toBeNull();
    const faceAndShoulders = figureShapes(
      pose((landmark) => (["nose", "leftShoulder", "rightShoulder"].includes(landmark) ? 0.9 : 0)),
    );
    expect(faceAndShoulders!.bones).toHaveLength(1);
    expect(faceAndShoulders!.head).not.toBeNull();
  });
});

describe("skeletonFigure", () => {
  it("builds an SVG of lines and a circle, hidden from screen readers, without styles", () => {
    const svg = skeletonFigure(pose(), "library-entry-skeleton")!;
    expect(svg.tagName.toLowerCase()).toBe("svg");
    expect(svg.getAttribute("class")).toBe("library-entry-skeleton");
    expect(svg.getAttribute("viewBox")).toBe(`0 0 ${FIGURE_WIDTH} ${FIGURE_HEIGHT}`);
    expect(svg.getAttribute("aria-hidden")).toBe("true");
    expect(svg.querySelectorAll("line")).toHaveLength(12);
    expect(svg.querySelectorAll("circle")).toHaveLength(1);
    expect(svg.querySelector("[style]")).toBeNull();
    expect(svg.querySelector("image, foreignObject")).toBeNull();
  });

  it("builds nothing for a pose it cannot draw", () => {
    expect(skeletonFigure(pose(() => 0), "x")).toBeNull();
  });
});
