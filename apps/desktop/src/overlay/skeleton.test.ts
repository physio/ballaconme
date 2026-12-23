import { describe, expect, it } from "vitest";

import { LANDMARKS, type Keypoint, type Person } from "../ipc/contract";
import { roundEventSamples } from "../ipc/contract.fixtures";
import {
  BIB_COLORS,
  BYSTANDER_COLOR,
  DEFAULT_FRAME_ASPECT,
  PLAYER_COLORS,
  SKELETON_BONES,
  canvasMapping,
  displayPoints,
  drawSkeletons,
  frameAspectOf,
  headCircle,
  personColor,
  skeletonSegments,
  zoneBoundaries,
  ZONE_BOUNDARY_ALPHA,
  type SkeletonCanvas,
} from "./skeleton";

const [poses] = roundEventSamples.livePoses;
const [player, bystander] = poses!.people as [Person, Person];

function person(keypoint: Partial<Keypoint> = {}, playerIndex: number | null = 0): Person {
  return {
    player: playerIndex,
    keypoints: LANDMARKS.map((_, index) => ({ x: 0.5 + index * 0.01, y: 0.5, confidence: 0.9, ...keypoint })),
  };
}

/** Records what is drawn. */
class RecordingCanvas implements SkeletonCanvas {
  strokeStyle: string | CanvasGradient | CanvasPattern = "";
  fillStyle: string | CanvasGradient | CanvasPattern = "";
  lineWidth = 1;
  lineCap: CanvasLineCap = "butt";
  lineJoin: CanvasLineJoin = "miter";
  globalAlpha = 1;
  readonly log: string[] = [];
  readonly lines: [number, number][] = [];

  clearRect(): void {
    this.log.push("clear");
  }
  beginPath(): void {}
  moveTo(x: number, y: number): void {
    this.lines.push([x, y]);
  }
  lineTo(x: number, y: number): void {
    this.lines.push([x, y]);
  }
  arc(): void {
    this.log.push(`head ${String(this.fillStyle)}`);
  }
  stroke(): void {
    this.log.push(`stroke ${String(this.strokeStyle)} ${this.globalAlpha}`);
  }
  fill(): void {}
}

describe("frameAspectOf", () => {
  it("is width over height of the camera format", () => {
    expect(frameAspectOf({ width: 1280, height: 720 })).toBeCloseTo(16 / 9);
    expect(frameAspectOf({ width: 640, height: 480 })).toBeCloseTo(4 / 3);
  });

  it("falls back to 16:9 without a sensible format", () => {
    expect(frameAspectOf(null)).toBe(DEFAULT_FRAME_ASPECT);
    expect(frameAspectOf({ width: 0, height: 720 })).toBe(DEFAULT_FRAME_ASPECT);
    expect(frameAspectOf({ width: 1280, height: 0 })).toBe(DEFAULT_FRAME_ASPECT);
    expect(frameAspectOf({ width: Number.NaN, height: 720 })).toBe(DEFAULT_FRAME_ASPECT);
  });
});

describe("personColor", () => {
  it("gives each player a colour and cycles past four", () => {
    expect(personColor(0)).toBe(PLAYER_COLORS[0]);
    expect(personColor(3)).toBe(PLAYER_COLORS[3]);
    expect(personColor(4)).toBe(PLAYER_COLORS[0]);
  });

  it("draws anyone else in the bystander colour", () => {
    expect(personColor(null)).toBe(BYSTANDER_COLOR);
    expect(personColor(-1)).toBe(BYSTANDER_COLOR);
    expect(personColor(null, ["red"])).toBe(BYSTANDER_COLOR);
  });

  it("draws a player wearing a bib in the colour of their bib", () => {
    expect(personColor(0, ["green", "red"])).toBe(BIB_COLORS.green);
    expect(personColor(1, ["green", "red"])).toBe(BIB_COLORS.red);
  });

  it("falls back to the player colour without a known bib", () => {
    expect(personColor(2, ["green", "red"])).toBe(PLAYER_COLORS[2]);
    expect(personColor(0, null)).toBe(PLAYER_COLORS[0]);
    expect(personColor(0, ["purple" as never])).toBe(PLAYER_COLORS[0]);
    expect(personColor(0, ["toString" as never])).toBe(PLAYER_COLORS[0]);
  });

  it("gives every bib colour its own colour", () => {
    expect(new Set(Object.values(BIB_COLORS)).size).toBe(5);
  });
});

describe("displayPoints", () => {
  it("mirrors keypoints about the frame's vertical centre line", () => {
    const points = displayPoints(player, 16 / 9);
    expect(points).toHaveLength(17);
    // The nose at x = 0.875 of a 16:9 frame lands at 16/9 - 0.875.
    expect(points[0]).toEqual({ x: 16 / 9 - 0.875, y: 0.1875 });
    // The person's left shoulder, on the image's right, is drawn on the left.
    expect(points[5]!.x).toBeLessThan(points[6]!.x);
  });

  it("hides low-confidence and zero-confidence keypoints", () => {
    const points = displayPoints(player, 16 / 9);
    expect(points[3]).toBeNull(); // confidence 0.25
    expect(points[4]).toBeNull(); // confidence 0
    expect(displayPoints(person({ confidence: 0 }), 1, 0).every((point) => point === null)).toBe(true);
  });

  it("hides keypoints that are missing or not finite", () => {
    expect(displayPoints({ keypoints: [] }, 1).every((point) => point === null)).toBe(true);
    expect(displayPoints(person({ x: Number.NaN }), 1).every((point) => point === null)).toBe(true);
    expect(displayPoints(person({ confidence: Number.NaN }), 1).every((point) => point === null)).toBe(true);
  });

  it("keeps keypoints slightly outside the frame", () => {
    expect(displayPoints(person({ x: -0.05, y: 1.02 }), 1)[0]).toEqual({ x: 1.05, y: 1.02 });
  });
});

describe("skeletonSegments and headCircle", () => {
  it("draws every bone of a fully visible person, and a head sized from the shoulders", () => {
    const points = displayPoints(player, 16 / 9);
    expect(skeletonSegments(points)).toHaveLength(SKELETON_BONES.length);
    const head = headCircle(points);
    expect(head?.center).toEqual(points[0]);
    expect(head?.radius).toBeCloseTo(0.125 * 0.35);
  });

  it("drops bones with a hidden end", () => {
    const points = displayPoints(player, 16 / 9);
    points[9] = null; // left wrist
    expect(skeletonSegments(points)).toHaveLength(SKELETON_BONES.length - 1);
  });

  it("draws nothing for a person with no visible keypoint", () => {
    const points = displayPoints(person({ confidence: 0.1 }), 1);
    expect(skeletonSegments(points)).toEqual([]);
    expect(headCircle(points)).toBeNull();
  });

  it("gives the head a default size without both shoulders", () => {
    const points = displayPoints(player, 16 / 9);
    points[5] = null;
    expect(headCircle(points)?.radius).toBe(0.04);
  });
});

describe("canvasMapping", () => {
  it("fills a canvas of the frame's aspect", () => {
    expect(canvasMapping(1600, 900, 16 / 9)).toEqual({ scale: 900, offsetX: 0, offsetY: 0 });
  });

  it("centres a frame in a canvas of another aspect", () => {
    const mapping = canvasMapping(1000, 1000, 2);
    expect(mapping).toEqual({ scale: 500, offsetX: 0, offsetY: 250 });
    expect(canvasMapping(1000, 400, 1)).toEqual({ scale: 400, offsetX: 300, offsetY: 0 });
  });

  it("maps nothing onto an empty canvas", () => {
    expect(canvasMapping(0, 400, 1).scale).toBe(0);
    expect(canvasMapping(400, 400, 0).scale).toBe(0);
  });
});

describe("drawSkeletons", () => {
  it("clears the canvas, draws bystanders faintly first and players on top", () => {
    const canvas = new RecordingCanvas();
    drawSkeletons(canvas, [player, bystander], 1600, 900, 16 / 9);
    expect(canvas.log).toEqual([
      "clear",
      `stroke ${BYSTANDER_COLOR} 0.3`,
      `head ${BYSTANDER_COLOR}`,
      `stroke ${PLAYER_COLORS[0]} 1`,
      `head ${PLAYER_COLORS[0]}`,
    ]);
    expect(canvas.globalAlpha).toBe(1);
  });

  it("draws in canvas pixels, mirrored", () => {
    const canvas = new RecordingCanvas();
    drawSkeletons(canvas, [player], 1600, 900, 16 / 9);
    // The first bone starts at the left shoulder: x = 0.9375 mirrored, y = 0.28125.
    expect(canvas.lines[0]![0]).toBeCloseTo((16 / 9 - 0.9375) * 900);
    expect(canvas.lines[0]![1]).toBeCloseTo(0.28125 * 900);
  });

  it("draws players in the colour of their bib", () => {
    const canvas = new RecordingCanvas();
    drawSkeletons(canvas, [player, bystander], 1600, 900, 16 / 9, 1, ["yellow"]);
    expect(canvas.log).toEqual([
      "clear",
      `stroke ${BYSTANDER_COLOR} 0.3`,
      `head ${BYSTANDER_COLOR}`,
      `stroke ${BIB_COLORS.yellow} 1`,
      `head ${BIB_COLORS.yellow}`,
    ]);
  });

  it("draws the zone boundaries of several players behind everyone", () => {
    const canvas = new RecordingCanvas();
    drawSkeletons(canvas, [player], 1600, 900, 16 / 9, 2);
    expect(canvas.log).toEqual([
      "clear",
      `stroke ${BYSTANDER_COLOR} ${ZONE_BOUNDARY_ALPHA}`,
      `stroke ${PLAYER_COLORS[0]} 1`,
      `head ${PLAYER_COLORS[0]}`,
    ]);
    // One vertical line down the middle of the frame.
    expect(canvas.lines.slice(0, 2)).toEqual([
      [800, 0],
      [800, 900],
    ]);
  });

  it("draws no zone boundary for a single player", () => {
    const canvas = new RecordingCanvas();
    drawSkeletons(canvas, [], 1600, 900, 16 / 9, 1);
    expect(canvas.log).toEqual(["clear"]);
  });

  it("only clears an empty or unsized canvas", () => {
    const empty = new RecordingCanvas();
    drawSkeletons(empty, [], 1600, 900, 16 / 9);
    expect(empty.log).toEqual(["clear"]);
    const unsized = new RecordingCanvas();
    drawSkeletons(unsized, [player], 0, 0, 16 / 9);
    expect(unsized.log).toEqual(["clear"]);
  });
});

describe("zoneBoundaries", () => {
  it("splits the frame into equal columns, one per player", () => {
    expect(zoneBoundaries(2, 2)).toEqual([1]);
    expect(zoneBoundaries(4, 2)).toEqual([0.5, 1, 1.5]);
    const thirds = zoneBoundaries(3, 16 / 9);
    expect(thirds).toHaveLength(2);
    expect(thirds[0]).toBeCloseTo(16 / 27);
    expect(thirds[1]).toBeCloseTo(32 / 27);
  });

  it("has no boundary for one player or a number of players that makes no sense", () => {
    expect(zoneBoundaries(1, 16 / 9)).toEqual([]);
    expect(zoneBoundaries(0, 16 / 9)).toEqual([]);
    expect(zoneBoundaries(2.5, 16 / 9)).toEqual([]);
    expect(zoneBoundaries(2, 0)).toEqual([]);
    expect(zoneBoundaries(2, Number.NaN)).toEqual([]);
  });
});
