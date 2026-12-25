/**
 * How a replay pose is drawn: a skeleton fitted into its own canvas, in the player's colour with
 * an emoji as the face, or in the dancer's colour with a plain head. Only lines between
 * keypoints, never a picture.
 */

import type { Judgement } from "../ipc/contract";
import {
  drawSkeleton,
  headCircle,
  skeletonSegments,
  visiblePoints,
  type DisplayPoint,
  type SkeletonCanvas,
} from "../overlay/skeleton";
import { thumbnailBounds, thumbnailMapping, type Bounds } from "../overlay/thumbnail";
import type { ReplayPose } from "./replay-clips";

/** The face a player's skeleton wears in the replay, by the judgement of their best moment: always a happy one. */
export const REPLAY_FACE: Readonly<Record<Judgement, string>> = {
  perfect: "🤩",
  good: "😎",
  ok: "😄",
  miss: "🙂",
};

/** The colour of the dancer's skeleton, next to the player's. */
export const DANCER_COLOR = "#ffffff";

/** The fonts that draw emoji in colour, as the stylesheet's `--emoji`. */
export const EMOJI_FONTS = '"Segoe UI Emoji", "Apple Color Emoji", "Noto Color Emoji", sans-serif';

/** The emoji face, as wide as this many head radii, so that it reads from the back of a gym. */
export const FACE_SIZE_IN_RADII = 3;

/** What drawing a replay needs from a 2D canvas context: a skeleton's, and text for the face. */
export interface ReplayCanvas extends SkeletonCanvas {
  font: string;
  textAlign: CanvasTextAlign;
  textBaseline: CanvasTextBaseline;
  fillText(text: string, x: number, y: number): void;
}

/** The box that frames every pose of a skeleton, so that it keeps its place while it moves. */
export function replayBounds(poses: readonly ReplayPose[]): Bounds | null {
  return thumbnailBounds(poses);
}

/**
 * Clears the canvas and draws `pose` in `color`, framed by `bounds` (see `replayBounds`), with
 * `face` as its head when it has one, or a plain head otherwise. Draws nothing more without a
 * pose or bounds.
 */
export function drawReplayPose(
  context: ReplayCanvas,
  pose: ReplayPose | undefined,
  bounds: Bounds | null,
  width: number,
  height: number,
  color: string,
  face: string | null,
): void {
  context.clearRect(0, 0, width, height);
  if (pose === undefined || bounds === null) {
    return;
  }
  const { scale, offsetX, offsetY } = thumbnailMapping(bounds, width, height);
  if (scale === 0) {
    return;
  }
  const at = (point: DisplayPoint) => [offsetX + point.x * scale, offsetY + point.y * scale] as const;
  const points = visiblePoints(pose);
  const lineWidth = Math.max(3, Math.min(width, height) * 0.035);
  context.globalAlpha = 1;
  context.strokeStyle = color;
  context.fillStyle = color;
  if (face === null) {
    drawSkeleton(context, points, at, scale, lineWidth);
    return;
  }
  context.lineCap = "round";
  context.lineJoin = "round";
  context.lineWidth = lineWidth;
  context.beginPath();
  for (const [start, end] of skeletonSegments(points)) {
    context.moveTo(...at(start));
    context.lineTo(...at(end));
  }
  context.stroke();
  const head = headCircle(points);
  if (head !== null) {
    const size = Math.max(head.radius * scale * FACE_SIZE_IN_RADII, lineWidth * 3);
    context.font = `${Math.round(size)}px ${EMOJI_FONTS}`;
    context.textAlign = "center";
    context.textBaseline = "middle";
    context.fillText(face, ...at(head.center));
  }
}
