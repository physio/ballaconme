/**
 * Skeleton thumbnails of the candidates for the reference dancer, drawn from the keypoints the
 * engine sends. They are never pictures from the video: only lines between keypoints.
 */

import type { CandidatePose } from "../ipc/contract";
import { drawSkeleton, visiblePoints, type DisplayPoint, type SkeletonCanvas } from "./skeleton";

/** How often an animated thumbnail moves on to the next pose, in milliseconds. */
export const THUMBNAIL_STEP_MS = 450;

/** The share of the thumbnail left empty around the skeleton, on each side. */
export const THUMBNAIL_MARGIN = 0.1;

/** A box in normalized image coordinates of the video. */
export interface Bounds {
  readonly left: number;
  readonly top: number;
  readonly right: number;
  readonly bottom: number;
}

/**
 * The box spanning every point drawn of `poses`, so that a candidate's thumbnail keeps the same
 * frame while it moves, or `null` when no point is drawn.
 */
export function thumbnailBounds(poses: readonly CandidatePose[]): Bounds | null {
  let bounds: Bounds | null = null;
  for (const pose of poses) {
    for (const point of visiblePoints(pose)) {
      if (point === null) {
        continue;
      }
      bounds =
        bounds === null
          ? { left: point.x, top: point.y, right: point.x, bottom: point.y }
          : {
              left: Math.min(bounds.left, point.x),
              top: Math.min(bounds.top, point.y),
              right: Math.max(bounds.right, point.x),
              bottom: Math.max(bounds.bottom, point.y),
            };
    }
  }
  return bounds;
}

/** Where video coordinates land in the thumbnail. */
export interface ThumbnailMapping {
  readonly scale: number;
  readonly offsetX: number;
  readonly offsetY: number;
}

/**
 * Fits `bounds` into a thumbnail of `width` × `height` pixels, centred, with a margin, keeping
 * its proportions. A box without width or height is scaled by its other side; a point, or a
 * thumbnail without pixels, gets a scale of 0.
 */
export function thumbnailMapping(bounds: Bounds, width: number, height: number): ThumbnailMapping {
  const boxWidth = bounds.right - bounds.left;
  const boxHeight = bounds.bottom - bounds.top;
  const room = 1 - 2 * THUMBNAIL_MARGIN;
  const scales = [
    boxWidth > 0 ? (width * room) / boxWidth : Infinity,
    boxHeight > 0 ? (height * room) / boxHeight : Infinity,
  ];
  const scale = Math.min(...scales);
  if (!(width > 0) || !(height > 0) || !Number.isFinite(scale)) {
    return { scale: 0, offsetX: 0, offsetY: 0 };
  }
  return {
    scale,
    offsetX: (width - boxWidth * scale) / 2 - bounds.left * scale,
    offsetY: (height - boxHeight * scale) / 2 - bounds.top * scale,
  };
}

/** The pose a thumbnail shows at animation step `step`: the poses play in a loop. */
export function thumbnailPose(
  poses: readonly CandidatePose[],
  step: number,
): CandidatePose | undefined {
  if (poses.length === 0) {
    return undefined;
  }
  const index = ((Math.trunc(step) % poses.length) + poses.length) % poses.length;
  return poses[index];
}

/**
 * Clears the thumbnail and draws `pose` in `color`, framed by `bounds` (from `thumbnailBounds`
 * of all the candidate's poses). Draws nothing more without bounds.
 */
export function drawThumbnail(
  context: SkeletonCanvas,
  pose: CandidatePose | undefined,
  bounds: Bounds | null,
  width: number,
  height: number,
  color: string,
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
  context.globalAlpha = 1;
  context.strokeStyle = color;
  context.fillStyle = color;
  drawSkeleton(context, visiblePoints(pose), at, scale, Math.max(2, Math.min(width, height) * 0.03));
}
