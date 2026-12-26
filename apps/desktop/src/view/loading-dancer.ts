/**
 * The **loading dancer** (ADR 0030): a stick figure that dances a short loop on the loading
 * screen, so that something moves while the video is prepared. Its poses are drawn by hand, not
 * taken from any video. The stylesheet shows one frame at a time (opacity only, cheap on an
 * integrated GPU) and holds the first one still when the system asks for less motion. Its
 * four frames are timed in `styles.css` (`.dancer-frame:nth-child`).
 */

import { LANDMARKS, type CandidatePose, type Keypoint } from "../ipc/contract";
import { thumbnailBounds } from "../overlay/thumbnail";
import { figureGroup, figureShapes, figureSvg } from "./skeleton-figure";

type Landmark = (typeof LANDMARKS)[number];

/** The drawing's own units: taller than wide, like a standing person. */
export const DANCER_WIDTH = 90;
export const DANCER_HEIGHT = 120;

/** Where the body stays while the arms and legs move, in normalized image coordinates. */
const STANDING: Readonly<Record<Landmark, readonly [number, number]>> = {
  nose: [0.5, 0.12],
  leftEye: [0.52, 0.1],
  rightEye: [0.48, 0.1],
  leftEar: [0.54, 0.11],
  rightEar: [0.46, 0.11],
  leftShoulder: [0.58, 0.25],
  rightShoulder: [0.42, 0.25],
  leftElbow: [0.62, 0.38],
  rightElbow: [0.38, 0.38],
  leftWrist: [0.63, 0.5],
  rightWrist: [0.37, 0.5],
  leftHip: [0.555, 0.52],
  rightHip: [0.445, 0.52],
  leftKnee: [0.57, 0.7],
  rightKnee: [0.43, 0.7],
  leftAnkle: [0.58, 0.88],
  rightAnkle: [0.42, 0.88],
};

/** The moves of the loop, each as what changes from standing. */
const MOVES: readonly Partial<Record<Landmark, readonly [number, number]>>[] = [
  // Both arms up in a V.
  { leftElbow: [0.66, 0.15], rightElbow: [0.34, 0.15], leftWrist: [0.72, 0.04], rightWrist: [0.28, 0.04] },
  // Arms out, a step to the side.
  {
    leftElbow: [0.7, 0.26],
    rightElbow: [0.3, 0.27],
    leftWrist: [0.82, 0.22],
    rightWrist: [0.18, 0.3],
    leftKnee: [0.61, 0.7],
    leftAnkle: [0.66, 0.88],
  },
  // One arm up, a hand on the hip, a knee raised.
  {
    leftElbow: [0.66, 0.16],
    leftWrist: [0.64, 0.03],
    rightElbow: [0.35, 0.4],
    rightWrist: [0.44, 0.5],
    rightKnee: [0.4, 0.63],
    rightAnkle: [0.45, 0.78],
  },
  // A clap in front of the chest.
  { leftElbow: [0.64, 0.38], rightElbow: [0.36, 0.38], leftWrist: [0.52, 0.3], rightWrist: [0.48, 0.3] },
];

/** The poses of the loop, in order. */
export function dancerPoses(): CandidatePose[] {
  return MOVES.map((move) => ({
    keypoints: LANDMARKS.map((landmark): Keypoint => {
      const [x, y] = move[landmark] ?? STANDING[landmark];
      return { x, y, confidence: 1 };
    }),
  }));
}

/**
 * The loading dancer as an SVG drawing with the class `className`: one group per frame, in order,
 * each with the class `dancer-frame`, all framed by the same box, so that the figure keeps its
 * place while it dances. Hidden from screen readers: the phase says it all.
 */
export function loadingDancer(className: string): SVGSVGElement {
  const poses = dancerPoses();
  const bounds = thumbnailBounds(poses);
  const svg = figureSvg(className, DANCER_WIDTH, DANCER_HEIGHT);
  for (const pose of poses) {
    const shapes = figureShapes(pose, DANCER_WIDTH, DANCER_HEIGHT, bounds);
    if (shapes !== null) {
      const group = figureGroup(shapes);
      group.setAttribute("class", "dancer-frame");
      svg.append(group);
    }
  }
  return svg;
}
