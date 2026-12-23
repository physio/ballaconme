/**
 * The players' skeletons, drawn from their keypoints on a canvas. The camera image is never
 * shown: only lines between keypoints.
 */

import { LANDMARKS, type CameraFormat, type Landmark, type Person } from "../ipc/contract";

/** The bones drawn between landmarks. The face is drawn as one head circle. */
export const SKELETON_BONES: readonly (readonly [Landmark, Landmark])[] = [
  ["leftShoulder", "rightShoulder"],
  ["leftShoulder", "leftElbow"],
  ["leftElbow", "leftWrist"],
  ["rightShoulder", "rightElbow"],
  ["rightElbow", "rightWrist"],
  ["leftShoulder", "leftHip"],
  ["rightShoulder", "rightHip"],
  ["leftHip", "rightHip"],
  ["leftHip", "leftKnee"],
  ["leftKnee", "leftAnkle"],
  ["rightHip", "rightKnee"],
  ["rightKnee", "rightAnkle"],
];

/** Keypoints below this confidence are not drawn. */
export const MIN_DRAWN_CONFIDENCE = 0.3;

/** The colours of players 1 to 4; the HUD uses the same ones. */
export const PLAYER_COLORS: readonly string[] = ["#ff4fa3", "#2fd8ff", "#ffd23f", "#6dff8a"];

/** The colour of people in view who are not players. */
export const BYSTANDER_COLOR = "#ffffff";

/** The aspect ratio of camera frames when the camera format is not known yet. */
export const DEFAULT_FRAME_ASPECT = 16 / 9;

/** A point to draw, in units of the frame height, mirrored, origin top-left. */
export interface DisplayPoint {
  readonly x: number;
  readonly y: number;
}

/** The aspect ratio (width / height) of camera frames, or the default when it makes no sense. */
export function frameAspectOf(camera: Pick<CameraFormat, "width" | "height"> | null): number {
  if (camera === null || !(camera.width > 0) || !(camera.height > 0)) {
    return DEFAULT_FRAME_ASPECT;
  }
  const aspect = camera.width / camera.height;
  return Number.isFinite(aspect) ? aspect : DEFAULT_FRAME_ASPECT;
}

/** The colour of a person: their player's, or the bystander colour. */
export function personColor(player: number | null): string {
  if (player === null || !Number.isInteger(player) || player < 0) {
    return BYSTANDER_COLOR;
  }
  return PLAYER_COLORS[player % PLAYER_COLORS.length] as string;
}

/**
 * The points of `person` to draw as they are in the frame, not mirrored, indexed like
 * `LANDMARKS`, or `null` for a keypoint that is missing, not finite or below `minConfidence`.
 */
export function visiblePoints(
  person: Pick<Person, "keypoints">,
  minConfidence: number = MIN_DRAWN_CONFIDENCE,
): (DisplayPoint | null)[] {
  return LANDMARKS.map((_, index) => {
    const keypoint = person.keypoints[index];
    if (
      keypoint === undefined ||
      !Number.isFinite(keypoint.x) ||
      !Number.isFinite(keypoint.y) ||
      !(keypoint.confidence >= minConfidence) ||
      keypoint.confidence <= 0
    ) {
      return null;
    }
    return { x: keypoint.x, y: keypoint.y };
  });
}

/**
 * The points of `person` to draw, indexed like `LANDMARKS`: mirrored like a mirror (x becomes
 * `frameAspect - x`), or `null` for a keypoint that is missing, not finite or below
 * `minConfidence`.
 */
export function displayPoints(
  person: Pick<Person, "keypoints">,
  frameAspect: number,
  minConfidence: number = MIN_DRAWN_CONFIDENCE,
): (DisplayPoint | null)[] {
  return visiblePoints(person, minConfidence).map((point) =>
    point === null ? null : { x: frameAspect - point.x, y: point.y },
  );
}

const LANDMARK_INDEX = new Map<Landmark, number>(LANDMARKS.map((landmark, index) => [landmark, index]));

function pointOf(points: readonly (DisplayPoint | null)[], landmark: Landmark): DisplayPoint | null {
  return points[LANDMARK_INDEX.get(landmark) ?? -1] ?? null;
}

/** The bones whose two ends are both drawn. */
export function skeletonSegments(
  points: readonly (DisplayPoint | null)[],
): [DisplayPoint, DisplayPoint][] {
  return SKELETON_BONES.flatMap(([from, to]) => {
    const start = pointOf(points, from);
    const end = pointOf(points, to);
    return start && end ? [[start, end] as [DisplayPoint, DisplayPoint]] : [];
  });
}

/** The head circle: around the nose, sized from the shoulders when they are drawn. */
export function headCircle(
  points: readonly (DisplayPoint | null)[],
): { center: DisplayPoint; radius: number } | null {
  const nose = pointOf(points, "nose");
  if (!nose) {
    return null;
  }
  const left = pointOf(points, "leftShoulder");
  const right = pointOf(points, "rightShoulder");
  const shoulders = left && right ? Math.hypot(left.x - right.x, left.y - right.y) : 0;
  const radius = shoulders > 0 ? shoulders * 0.35 : 0.04;
  return { center: nose, radius };
}

/** What drawing needs from a 2D canvas context. */
export interface SkeletonCanvas {
  strokeStyle: string | CanvasGradient | CanvasPattern;
  fillStyle: string | CanvasGradient | CanvasPattern;
  lineWidth: number;
  lineCap: CanvasLineCap;
  lineJoin: CanvasLineJoin;
  globalAlpha: number;
  clearRect(x: number, y: number, width: number, height: number): void;
  beginPath(): void;
  moveTo(x: number, y: number): void;
  lineTo(x: number, y: number): void;
  arc(x: number, y: number, radius: number, startAngle: number, endAngle: number): void;
  stroke(): void;
  fill(): void;
}

/** Where frame coordinates land on the canvas: scaled to fit, centred. */
export interface CanvasMapping {
  readonly scale: number;
  readonly offsetX: number;
  readonly offsetY: number;
}

/** Fits a frame of `frameAspect` into a canvas of `width` × `height` pixels. */
export function canvasMapping(width: number, height: number, frameAspect: number): CanvasMapping {
  if (!(width > 0) || !(height > 0) || !(frameAspect > 0)) {
    return { scale: 0, offsetX: 0, offsetY: 0 };
  }
  const scale = Math.min(height, width / frameAspect);
  return {
    scale,
    offsetX: (width - frameAspect * scale) / 2,
    offsetY: (height - scale) / 2,
  };
}

/**
 * Draws the bones and the head of `points`, placed on the canvas by `at`, in the current colour:
 * lines `lineWidth` wide, the head sized for frame units of `scale` pixels.
 */
export function drawSkeleton(
  context: SkeletonCanvas,
  points: readonly (DisplayPoint | null)[],
  at: (point: DisplayPoint) => readonly [number, number],
  scale: number,
  lineWidth: number,
): void {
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
  if (head) {
    context.beginPath();
    context.arc(...at(head.center), head.radius * scale, 0, Math.PI * 2);
    context.fill();
  }
}

/**
 * Clears the canvas and draws `people`: players in their colour, anyone else faintly behind
 * them.
 */
export function drawSkeletons(
  context: SkeletonCanvas,
  people: readonly Person[],
  width: number,
  height: number,
  frameAspect: number,
): void {
  context.clearRect(0, 0, width, height);
  const { scale, offsetX, offsetY } = canvasMapping(width, height, frameAspect);
  if (scale === 0) {
    return;
  }
  const at = (point: DisplayPoint) => [offsetX + point.x * scale, offsetY + point.y * scale] as const;
  const ordered = [...people].sort((a, b) => Number(a.player !== null) - Number(b.player !== null));
  for (const person of ordered) {
    const color = personColor(person.player);
    context.globalAlpha = person.player === null ? 0.3 : 1;
    context.strokeStyle = color;
    context.fillStyle = color;
    drawSkeleton(context, displayPoints(person, frameAspect), at, scale, Math.max(2, scale * 0.025));
  }
  context.globalAlpha = 1;
}
