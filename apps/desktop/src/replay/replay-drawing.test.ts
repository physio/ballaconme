import { describe, expect, it } from "vitest";

import { LANDMARKS } from "../ipc/contract";
import { JUDGEMENT_EMOJI } from "../feedback/emoji";
import type { ReplayPose } from "./replay-clips";
import { DANCER_COLOR, REPLAY_FACE, drawReplayPose, replayBounds, type ReplayCanvas } from "./replay-drawing";

/** A standing pose: the nose above the shoulders, the hips and the feet, at `shift` to the right. */
function standing(shift = 0, confidence = 0.9): ReplayPose {
  const at: Record<string, [number, number]> = {
    nose: [0.5, 0.1],
    leftShoulder: [0.6, 0.3],
    rightShoulder: [0.4, 0.3],
    leftHip: [0.58, 0.6],
    rightHip: [0.42, 0.6],
    leftAnkle: [0.58, 1],
    rightAnkle: [0.42, 1],
  };
  return {
    timeSecs: 0,
    keypoints: LANDMARKS.map((landmark) => {
      const [x, y] = at[landmark] ?? [0.5, 0.45];
      return { x: x + shift, y, confidence };
    }),
  };
}

/** Records what is drawn. */
class RecordingCanvas implements ReplayCanvas {
  strokeStyle: string | CanvasGradient | CanvasPattern = "";
  fillStyle: string | CanvasGradient | CanvasPattern = "";
  lineWidth = 1;
  lineCap: CanvasLineCap = "butt";
  lineJoin: CanvasLineJoin = "miter";
  globalAlpha = 1;
  font = "";
  textAlign: CanvasTextAlign = "start";
  textBaseline: CanvasTextBaseline = "alphabetic";
  readonly lines: [number, number][] = [];
  readonly texts: { text: string; x: number; y: number }[] = [];
  cleared = 0;
  heads = 0;

  clearRect(): void {
    this.cleared += 1;
  }
  beginPath(): void {}
  moveTo(x: number, y: number): void {
    this.lines.push([x, y]);
  }
  lineTo(x: number, y: number): void {
    this.lines.push([x, y]);
  }
  arc(): void {
    this.heads += 1;
  }
  stroke(): void {}
  fill(): void {}
  fillText(text: string, x: number, y: number): void {
    this.texts.push({ text, x, y });
  }
}

describe("REPLAY_FACE", () => {
  it("wears a happy face for every judgement, never the playful miss emoji", () => {
    for (const face of Object.values(REPLAY_FACE)) {
      expect(JUDGEMENT_EMOJI.miss).not.toContain(face);
    }
    expect(Object.keys(REPLAY_FACE).sort()).toEqual(["good", "miss", "ok", "perfect"]);
  });
});

describe("drawReplayPose", () => {
  const poses = [standing(0), standing(0.2)];
  const bounds = replayBounds(poses);

  it("draws the player's bones in their colour, with the emoji face on the head", () => {
    const canvas = new RecordingCanvas();
    drawReplayPose(canvas, poses[0], bounds, 200, 300, "#ff4fa3", REPLAY_FACE.perfect);
    expect(canvas.cleared).toBe(1);
    expect(canvas.strokeStyle).toBe("#ff4fa3");
    expect(canvas.lines.length).toBeGreaterThan(0);
    expect(canvas.heads).toBe(0);
    expect(canvas.texts).toHaveLength(1);
    expect(canvas.texts[0]!.text).toBe("🤩");
    expect(canvas.textAlign).toBe("center");
    expect(canvas.font).toMatch(/Emoji/);
  });

  it("draws the dancer with a plain head", () => {
    const canvas = new RecordingCanvas();
    drawReplayPose(canvas, poses[1], bounds, 200, 300, DANCER_COLOR, null);
    expect(canvas.heads).toBe(1);
    expect(canvas.texts).toHaveLength(0);
    expect(canvas.strokeStyle).toBe(DANCER_COLOR);
  });

  it("keeps every pose of the clip inside the canvas", () => {
    const canvas = new RecordingCanvas();
    for (const pose of poses) {
      drawReplayPose(canvas, pose, bounds, 200, 300, "#fff", REPLAY_FACE.good);
    }
    for (const [x, y] of canvas.lines) {
      expect(x).toBeGreaterThanOrEqual(0);
      expect(x).toBeLessThanOrEqual(200);
      expect(y).toBeGreaterThanOrEqual(0);
      expect(y).toBeLessThanOrEqual(300);
    }
  });

  it("draws no face without a nose", () => {
    const noNose: ReplayPose = {
      timeSecs: 0,
      keypoints: standing().keypoints.map((keypoint, index) => (index === 0 ? { ...keypoint, confidence: 0 } : keypoint)),
    };
    const canvas = new RecordingCanvas();
    drawReplayPose(canvas, noNose, bounds, 200, 300, "#fff", REPLAY_FACE.ok);
    expect(canvas.texts).toHaveLength(0);
    expect(canvas.lines.length).toBeGreaterThan(0);
  });

  it("only clears the canvas without a pose, bounds or size", () => {
    for (const [pose, box, width] of [
      [undefined, bounds, 200],
      [poses[0], null, 200],
      [poses[0], bounds, 0],
    ] as const) {
      const canvas = new RecordingCanvas();
      drawReplayPose(canvas, pose, box, width, 300, "#fff", REPLAY_FACE.miss);
      expect(canvas.cleared).toBe(1);
      expect(canvas.lines).toHaveLength(0);
      expect(canvas.texts).toHaveLength(0);
    }
  });

  it("draws nothing of keypoints too faint to trust", () => {
    const faint = standing(0, 0.1);
    const canvas = new RecordingCanvas();
    drawReplayPose(canvas, faint, bounds, 200, 300, "#fff", REPLAY_FACE.good);
    expect(canvas.lines).toHaveLength(0);
    expect(canvas.texts).toHaveLength(0);
  });
});

describe("replayBounds", () => {
  it("frames every pose of a skeleton, so that it keeps its place while it moves", () => {
    const bounds = replayBounds([standing(0), standing(-0.6)]);
    expect(bounds?.left).toBeCloseTo(-0.2);
    expect(bounds?.right).toBeCloseTo(0.6);
  });

  it("frames nothing without poses", () => {
    expect(replayBounds([])).toBeNull();
  });
});
