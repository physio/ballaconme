/**
 * The choice of the reference dancer on the ready screen: one card per candidate, with their
 * candidate snapshot (a small picture cut from the prepared video, framed when others are close
 * by) once it is loaded, and an animated skeleton drawn from keypoints until then, or when there
 * is none.
 */

import type { ShownSnapshot } from "../flow/candidate-snapshots";
import type { Candidate, PreparedChoreography } from "../ipc/contract";
import { formatClock } from "../i18n/format";
import type { Strings } from "../i18n/strings";
import type { SkeletonCanvas } from "../overlay/skeleton";
import {
  THUMBNAIL_STEP_MS,
  drawThumbnail,
  thumbnailBounds,
  thumbnailPose,
  type Bounds,
} from "../overlay/thumbnail";
import { button, el, setMessage } from "./dom";

/**
 * Calls `tick` every `ms` milliseconds until it returns `false`, like `setInterval`.
 * Replaceable in tests.
 */
export type Repeat = (ms: number, tick: () => boolean) => void;

/** The browser's `setInterval`. */
export const browserRepeat: Repeat = (ms, tick) => {
  const handle = globalThis.setInterval(() => {
    if (!tick()) {
      globalThis.clearInterval(handle);
    }
  }, ms);
};

/** The colour of the thumbnails' skeletons. */
export const THUMBNAIL_COLOR = "#2fd8ff";

/** A share in [0, 1] as a CSS percentage. */
function percent(share: number): string {
  return `${Math.min(Math.max(share, 0), 1) * 100}%`;
}

/**
 * The picture of a candidate snapshot, with a frame around the candidate when it has a highlight:
 * the rest of the picture is dimmed.
 */
export function snapshotPicture(snapshot: ShownSnapshot, onError: () => void): HTMLElement {
  const frame = el("div", "candidate-snapshot");
  const image = el("img", "candidate-snapshot-image");
  image.alt = "";
  image.decoding = "async";
  image.draggable = false;
  image.addEventListener("error", onError);
  image.src = snapshot.dataUrl;
  frame.append(image);
  if (snapshot.highlight !== null) {
    const { left, top, width, height } = snapshot.highlight;
    const mark = el("div", "candidate-highlight");
    mark.style.left = percent(left);
    mark.style.top = percent(top);
    mark.style.width = percent(width);
    mark.style.height = percent(height);
    frame.append(mark);
  }
  return frame;
}

/** One candidate: their picture, their name and how long they are on screen. */
class CandidateCard {
  readonly root: HTMLButtonElement;
  private readonly canvas = el("canvas", "candidate-skeleton");
  private readonly bounds: Bounds | null;
  /** The candidate snapshot on show, instead of the skeleton, or `undefined`. */
  private snapshot: ShownSnapshot | null | undefined;
  private picture: HTMLElement | undefined;
  /** A snapshot whose picture could not be shown: the skeleton shows instead. */
  private broken: ShownSnapshot | undefined;

  constructor(
    strings: Strings,
    readonly candidate: Candidate,
    number: number,
    select: (trackId: number) => void,
  ) {
    this.root = el("button", "candidate");
    this.root.type = "button";
    this.root.dataset.trackId = String(candidate.trackId);
    this.root.addEventListener("click", () => select(candidate.trackId));
    this.bounds = thumbnailBounds(candidate.poses);
    this.canvas.setAttribute("aria-hidden", "true");
    const name = el("span", "candidate-name", strings.candidate(number));
    this.root.append(this.canvas, name);
    if (candidate.proposed) {
      this.root.append(el("span", "candidate-badge", strings.proposedCandidate));
    }
    this.root.append(
      el("span", "candidate-time", strings.candidateScreenTime(formatClock(candidate.screenTimeSecs))),
    );
  }

  update(referenceDancer: number, selecting: number | null): void {
    const chosen = this.candidate.trackId === referenceDancer;
    this.root.classList.toggle("selected", chosen);
    this.root.classList.toggle("pending", this.candidate.trackId === selecting);
    this.root.setAttribute("aria-pressed", String(chosen));
    this.root.disabled = selecting !== null;
  }

  /**
   * Shows `snapshot` instead of the skeleton; the skeleton while it is `undefined` (loading) or
   * `null` (none), or when the picture cannot be shown.
   */
  showSnapshot(snapshot: ShownSnapshot | null | undefined): void {
    const showing = snapshot !== undefined && snapshot === this.broken ? null : snapshot;
    if (showing === this.snapshot && this.root.dataset.picture !== undefined) {
      return;
    }
    this.snapshot = showing;
    this.root.dataset.picture =
      showing === undefined ? "loading" : showing === null ? "skeleton" : "snapshot";
    const shown = this.picture ?? this.canvas;
    if (showing === undefined || showing === null) {
      this.picture = undefined;
      if (shown !== this.canvas) {
        shown.replaceWith(this.canvas);
      }
      return;
    }
    this.picture = snapshotPicture(showing, () => {
      this.broken = showing;
      this.showSnapshot(null);
    });
    shown.replaceWith(this.picture);
  }

  /** Draws the pose of animation step `step`, unless the snapshot shows instead. */
  draw(step: number): void {
    if (this.picture !== undefined) {
      return;
    }
    const context = this.canvas.getContext("2d") as SkeletonCanvas | null;
    if (!context) {
      return;
    }
    const ratio = window.devicePixelRatio || 1;
    const width = Math.round(this.canvas.clientWidth * ratio);
    const height = Math.round(this.canvas.clientHeight * ratio);
    if (this.canvas.width !== width || this.canvas.height !== height) {
      this.canvas.width = width;
      this.canvas.height = height;
    }
    drawThumbnail(
      context,
      thumbnailPose(this.candidate.poses, step),
      this.bounds,
      width,
      height,
      THUMBNAIL_COLOR,
    );
  }
}

/**
 * The order of the picker's cards, and of their numbers: the offered candidates first, then the
 * brief ones (`hidden`), each in the engine's order. The offered keep their numbers whether
 * everyone is shown or not, the same numbers as the choreography library's.
 */
export function pickerOrder(candidates: readonly Candidate[]): Candidate[] {
  return [
    ...candidates.filter((candidate) => !candidate.hidden),
    ...candidates.filter((candidate) => candidate.hidden),
  ];
}

/**
 * The candidates for the reference dancer, shown when there is more than one. Brief candidates
 * stay hidden, unless one is the reference dancer, until the teacher asks to show everyone.
 */
export class CandidatePicker {
  readonly root = el("fieldset", "candidates");
  private readonly row = el("div", "candidate-row");
  private readonly toggle: HTMLButtonElement;
  private readonly status = el("p", "candidate-status");
  private cards: CandidateCard[] = [];
  private shownCandidates: readonly Candidate[] | undefined;
  private referenceDancer: number | null = null;
  private showEveryone = false;
  private snapshots: ReadonlyMap<number, ShownSnapshot | null> = new Map();
  private step = 0;
  private attached = false;

  constructor(
    private readonly strings: Strings,
    private readonly select: (trackId: number) => void,
    repeat: Repeat = browserRepeat,
  ) {
    this.toggle = button("candidate-toggle", "", () => {
      this.showEveryone = !this.showEveryone;
      this.layout();
      this.draw();
    });
    this.toggle.title = strings.briefCandidatesHint;
    this.root.append(
      el("legend", "field-label", strings.candidatesLegend),
      el("p", "hint", strings.candidatesHint),
      this.row,
      this.toggle,
      this.status,
    );
    repeat(THUMBNAIL_STEP_MS, () => this.tick());
  }

  /** The track ids of the candidates on show, in order. */
  get trackIds(): number[] {
    return this.cards.filter((card) => !card.root.hidden).map((card) => card.candidate.trackId);
  }

  update(prepared: PreparedChoreography, selecting: number | null): void {
    const rebuilt = prepared.candidates !== this.shownCandidates;
    if (rebuilt) {
      this.shownCandidates = prepared.candidates;
      this.showEveryone = false;
      this.cards = pickerOrder(prepared.candidates).map(
        (candidate, index) => new CandidateCard(this.strings, candidate, index + 1, this.select),
      );
      this.row.replaceChildren(...this.cards.map((card) => card.root));
    }
    this.root.hidden = prepared.candidates.length < 2;
    this.referenceDancer = prepared.referenceDancer;
    for (const card of this.cards) {
      card.update(prepared.referenceDancer, selecting);
      card.showSnapshot(this.snapshots.get(card.candidate.trackId));
    }
    this.layout();
    if (rebuilt) {
      this.draw();
    }
    setMessage(this.status, selecting === null ? "" : this.strings.selectingCandidate);
  }

  /**
   * Hides the brief candidates, but for the reference dancer, unless the teacher asked to show
   * everyone, and offers the toggle when there is someone to show or hide.
   */
  private layout(): void {
    const brief = this.cards.filter(
      (card) => card.candidate.hidden && card.candidate.trackId !== this.referenceDancer,
    );
    for (const card of this.cards) {
      card.root.hidden = !this.showEveryone && brief.includes(card);
    }
    this.toggle.hidden = brief.length === 0;
    this.toggle.textContent = this.showEveryone
      ? this.strings.showFewerCandidates
      : this.strings.showEveryoneCandidates(brief.length);
    this.toggle.setAttribute("aria-expanded", String(this.showEveryone));
  }

  /**
   * Shows the candidate snapshots loaded so far, by `trackId`: `null` for a candidate without one,
   * missing while loading. The cards show skeletons meanwhile.
   */
  showSnapshots(snapshots: ReadonlyMap<number, ShownSnapshot | null>): void {
    this.snapshots = snapshots;
    for (const card of this.cards) {
      card.showSnapshot(snapshots.get(card.candidate.trackId));
    }
  }

  /** Moves the thumbnails on by one pose; `false` once the picker left the page for good. */
  private tick(): boolean {
    if (this.root.isConnected) {
      this.attached = true;
    } else if (this.attached) {
      return false;
    }
    this.step += 1;
    this.draw();
    return true;
  }

  private draw(): void {
    if (this.root.hidden) {
      return;
    }
    for (const card of this.cards) {
      card.draw(this.step);
    }
  }
}
