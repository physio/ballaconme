/**
 * A still skeleton drawn as SVG from a pose the engine sends: the signature pose of a library
 * entry without a video thumbnail. Only lines between keypoints, never a picture of the video.
 * It scales with its box, and its colours come from the stylesheet.
 */

import type { CandidatePose } from "../ipc/contract";
import { headCircle, skeletonSegments, visiblePoints, type DisplayPoint } from "../overlay/skeleton";
import { thumbnailBounds, thumbnailMapping, type Bounds } from "../overlay/thumbnail";

/** The drawing's own units: a 16:9 box, like the video thumbnails. */
export const FIGURE_WIDTH = 160;
export const FIGURE_HEIGHT = 90;

/** What to draw of a pose, in the drawing's units. */
export interface FigureShapes {
  readonly bones: readonly (readonly [number, number, number, number])[];
  readonly head: { readonly cx: number; readonly cy: number; readonly r: number } | null;
  readonly lineWidth: number;
}

/**
 * The bones and the head of `pose`, fitted into a `width` × `height` drawing with a margin, or
 * `null` when nothing of it can be drawn (no keypoint reliable enough, or all on one point).
 * `bounds` frames it, the pose's own box by default; the frames of an animation share one, so
 * that the figure keeps its place and size while it moves.
 */
export function figureShapes(
  pose: CandidatePose,
  width: number = FIGURE_WIDTH,
  height: number = FIGURE_HEIGHT,
  bounds: Bounds | null = thumbnailBounds([pose]),
): FigureShapes | null {
  if (bounds === null) {
    return null;
  }
  const { scale, offsetX, offsetY } = thumbnailMapping(bounds, width, height);
  if (scale === 0) {
    return null;
  }
  const at = (point: DisplayPoint): [number, number] => [
    offsetX + point.x * scale,
    offsetY + point.y * scale,
  ];
  const points = visiblePoints(pose);
  const bones = skeletonSegments(points).map(([from, to]) => [...at(from), ...at(to)] as const);
  const circle = headCircle(points);
  const head =
    circle === null
      ? null
      : (() => {
          const [cx, cy] = at(circle.center);
          return { cx, cy, r: circle.radius * scale };
        })();
  if (bones.length === 0 && head === null) {
    return null;
  }
  return { bones, head, lineWidth: Math.max(2, Math.min(width, height) * 0.04) };
}

const SVG = "http://www.w3.org/2000/svg";

/** Rounds a coordinate to a tenth of a unit, which is plenty for a drawing this small. */
function unit(value: number): string {
  return String(Math.round(value * 10) / 10);
}

/**
 * The SVG drawing of `pose`, with the class `className`, hidden from screen readers (the title
 * next to it names the entry), or `null` when nothing of it can be drawn.
 */
export function skeletonFigure(pose: CandidatePose, className: string): SVGSVGElement | null {
  const shapes = figureShapes(pose);
  if (shapes === null) {
    return null;
  }
  const svg = figureSvg(className, FIGURE_WIDTH, FIGURE_HEIGHT);
  svg.append(figureGroup(shapes));
  return svg;
}

/** An empty SVG drawing of `width` × `height` units, hidden from screen readers. */
export function figureSvg(className: string, width: number, height: number): SVGSVGElement {
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("class", className);
  svg.setAttribute("viewBox", `0 0 ${width} ${height}`);
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("focusable", "false");
  return svg;
}

/** The bones and the head of `shapes` as an SVG group, its colours left to the stylesheet. */
export function figureGroup(shapes: FigureShapes): SVGGElement {
  const group = document.createElementNS(SVG, "g");
  group.setAttribute("stroke-width", unit(shapes.lineWidth));
  for (const [x1, y1, x2, y2] of shapes.bones) {
    const line = document.createElementNS(SVG, "line");
    line.setAttribute("x1", unit(x1));
    line.setAttribute("y1", unit(y1));
    line.setAttribute("x2", unit(x2));
    line.setAttribute("y2", unit(y2));
    group.append(line);
  }
  if (shapes.head !== null) {
    const head = document.createElementNS(SVG, "circle");
    head.setAttribute("cx", unit(shapes.head.cx));
    head.setAttribute("cy", unit(shapes.head.cy));
    head.setAttribute("r", unit(shapes.head.r));
    group.append(head);
  }
  return group;
}
