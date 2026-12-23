import { describe, expect, it } from "vitest";

import { LANDMARKS, type CandidatePose } from "../ipc/contract";
import { commandSamples } from "../ipc/contract.fixtures";
import type { SkeletonCanvas } from "./skeleton";
import {
  THUMBNAIL_MARGIN,
  drawThumbnail,
  thumbnailBounds,
  thumbnailMapping,
  thumbnailPose,
} from "./thumbnail";

/** A pose whose keypoints all sit at `(x, y)`, but the first two, at the given corners. */
function pose(corners: [[number, number], [number, number]], confidence = 0.9): CandidatePose {
  return {
    keypoints: LANDMARKS.map((_, index) => {
      const [x, y] = index === 0 ? corners[0] : index === 1 ? corners[1] : corners[0];
      return { x, y, confidence };
    }),
  };
}

/** Records the lines and heads drawn. */
class RecordingCanvas implements SkeletonCanvas {
  strokeStyle: string | CanvasGradient | CanvasPattern = "";
  fillStyle: string | CanvasGradient | CanvasPattern = "";
  lineWidth = 1;
  lineCap: CanvasLineCap = "butt";
  lineJoin: CanvasLineJoin = "miter";
  globalAlpha = 1;
  readonly points: [number, number][] = [];
  cleared = 0;
  heads = 0;

  clearRect(): void {
    this.cleared += 1;
  }
  beginPath(): void {}
  moveTo(x: number, y: number): void {
    this.points.push([x, y]);
  }
  lineTo(x: number, y: number): void {
    this.points.push([x, y]);
  }
  arc(): void {
    this.heads += 1;
  }
  stroke(): void {}
  fill(): void {}
}

const sampleCandidate = commandSamples.prepare_choreography.results[0]!.candidates[0]!;

describe("thumbnailBounds", () => {
  it("spans every drawn point of every pose", () => {
    const bounds = thumbnailBounds([
      pose([
        [0.2, 0.1],
        [0.4, 0.9],
      ]),
      pose([
        [0.1, 0.3],
        [0.5, 0.5],
      ]),
    ]);
    expect(bounds).toEqual({ left: 0.1, top: 0.1, right: 0.5, bottom: 0.9 });
  });

  it("ignores keypoints too faint to be drawn", () => {
    const faint = pose(
      [
        [5, 5],
        [6, 6],
      ],
      0.1,
    );
    const clear = pose([
      [0.2, 0.2],
      [0.3, 0.4],
    ]);
    expect(thumbnailBounds([faint, clear])).toEqual({ left: 0.2, top: 0.2, right: 0.3, bottom: 0.4 });
  });

  it("has no bounds without a drawn point", () => {
    expect(thumbnailBounds([])).toBeNull();
    expect(
      thumbnailBounds([
        pose(
          [
            [0.2, 0.2],
            [0.3, 0.3],
          ],
          0,
        ),
      ]),
    ).toBeNull();
  });
});

describe("thumbnailMapping", () => {
  it("fits a tall skeleton by its height, centred, with a margin", () => {
    const mapping = thumbnailMapping({ left: 1, top: 0, right: 1.5, bottom: 1 }, 100, 100);
    const room = 1 - 2 * THUMBNAIL_MARGIN;
    expect(mapping.scale).toBeCloseTo(100 * room);
    // The top lands at the margin, the box is centred horizontally.
    expect(mapping.offsetY).toBeCloseTo(100 * THUMBNAIL_MARGIN);
    expect(mapping.offsetX + 1.25 * mapping.scale).toBeCloseTo(50);
  });

  it("fits a wide skeleton by its width", () => {
    const mapping = thumbnailMapping({ left: 0, top: 0.5, right: 2, bottom: 1 }, 100, 100);
    expect(mapping.scale).toBeCloseTo((100 * (1 - 2 * THUMBNAIL_MARGIN)) / 2);
    expect(mapping.offsetY + 0.75 * mapping.scale).toBeCloseTo(50);
  });

  it("scales a flat box by its other side", () => {
    const mapping = thumbnailMapping({ left: 0, top: 0.5, right: 1, bottom: 0.5 }, 100, 50);
    expect(mapping.scale).toBeCloseTo(100 * (1 - 2 * THUMBNAIL_MARGIN));
  });

  it("gives no scale for a single point or a thumbnail without pixels", () => {
    expect(thumbnailMapping({ left: 1, top: 1, right: 1, bottom: 1 }, 100, 100).scale).toBe(0);
    expect(thumbnailMapping({ left: 0, top: 0, right: 1, bottom: 1 }, 0, 100).scale).toBe(0);
    expect(thumbnailMapping({ left: 0, top: 0, right: 1, bottom: 1 }, 100, Number.NaN).scale).toBe(0);
  });
});

describe("thumbnailPose", () => {
  const poses = [pose([[0, 0], [1, 1]]), pose([[0, 0], [2, 2]]), pose([[0, 0], [3, 3]])];

  it("plays the poses in a loop", () => {
    expect([0, 1, 2, 3, 4].map((step) => thumbnailPose(poses, step))).toEqual([
      poses[0],
      poses[1],
      poses[2],
      poses[0],
      poses[1],
    ]);
  });

  it("handles negative and fractional steps, and no poses", () => {
    expect(thumbnailPose(poses, -1)).toBe(poses[2]);
    expect(thumbnailPose(poses, 1.7)).toBe(poses[1]);
    expect(thumbnailPose([], 3)).toBeUndefined();
  });
});

describe("drawThumbnail", () => {
  it("draws the sample candidate's skeleton inside the thumbnail", () => {
    const canvas = new RecordingCanvas();
    const bounds = thumbnailBounds(sampleCandidate.poses);
    drawThumbnail(canvas, sampleCandidate.poses[0], bounds, 80, 120, "#2fd8ff");
    expect(canvas.cleared).toBe(1);
    expect(canvas.points.length).toBeGreaterThan(0);
    expect(canvas.heads).toBe(1);
    expect(canvas.strokeStyle).toBe("#2fd8ff");
    for (const [x, y] of canvas.points) {
      expect(x).toBeGreaterThanOrEqual(0);
      expect(x).toBeLessThanOrEqual(80);
      expect(y).toBeGreaterThanOrEqual(0);
      expect(y).toBeLessThanOrEqual(120);
    }
  });

  it("only clears the thumbnail without a pose or bounds", () => {
    const canvas = new RecordingCanvas();
    drawThumbnail(canvas, undefined, { left: 0, top: 0, right: 1, bottom: 1 }, 80, 120, "#fff");
    drawThumbnail(canvas, sampleCandidate.poses[0], null, 80, 120, "#fff");
    drawThumbnail(canvas, sampleCandidate.poses[0], { left: 0, top: 0, right: 0, bottom: 0 }, 80, 120, "#fff");
    expect(canvas.cleared).toBe(3);
    expect(canvas.points).toEqual([]);
  });
});
