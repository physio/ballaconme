/**
 * The replay of each player's best move on the results screen: the player's skeleton, in their
 * colour with their name and a happy emoji as the face, next to their dancer's skeleton for the
 * same move. One player at a time, looping, a little slower than life; or, when the system asks
 * for less motion, a still frame of every player's move at once. The teacher can skip it, and
 * it never stands in the way of the results' menu: it shows at the end of the results sequence
 * (ADR 0023), between the cards and the menu.
 *
 * Only skeletons drawn from keypoints: never a picture of the players. The view forgets the
 * poses when it is skipped or disposed, which happens when the results screen goes away.
 */

import type { BibColour, BestMoment } from "../ipc/contract";
import type { ReplayStrings, Strings } from "../i18n/strings";
import { personColor } from "../overlay/skeleton";
import type { Bounds } from "../overlay/thumbnail";
import { playerLabel, type PlayerName } from "../round/player-name";
import { button, el } from "../view/dom";
import { poseAt, replayClips, stillPoses, type ReplayClip, type ReplayPlayer, type ReplayPose } from "./replay-clips";
import {
  DANCER_COLOR,
  REPLAY_FACE,
  drawReplayPose,
  replayBounds,
  type ReplayCanvas,
} from "./replay-drawing";
import { replayInstant } from "./replay-schedule";

/** Asks for `draw` to run before the next repaint, like `requestAnimationFrame`. */
export type ReplayFrameScheduler = (draw: () => void) => void;

/** What the replay is made of. */
export interface ReplayViewOptions {
  readonly strings: ReplayStrings;
  readonly clips: readonly ReplayClip[];
  /** The caption of each player's clip, by player index. */
  readonly caption: (player: number) => string;
  /** The name under each player's skeleton, by player index. */
  readonly label: (player: number) => string;
  /** The skeleton colour of each player, by player index. */
  readonly color: (player: number) => string;
  /** Whether the system asks for less motion: still frames instead of the animation. */
  readonly reducedMotion: boolean;
  readonly scheduleFrame: ReplayFrameScheduler;
  /** Milliseconds on a monotonic clock, like `performance.now`. */
  readonly now: () => number;
  /** Called once the teacher skipped the replay, so that the focus goes somewhere useful. */
  readonly onSkip?: () => void;
}

/** The caption of the clip of player `index`: by name, by number, or "your" for a lone player. */
export function replayCaption(
  strings: ReplayStrings,
  names: readonly (PlayerName | null)[],
  index: number,
  players: number,
): string {
  const name = names[index];
  if (name) {
    return strings.named(name);
  }
  return players > 1 ? strings.numbered(index + 1) : strings.solo;
}

/** The name under the skeleton of player `index`: theirs, their number, or "you" for a lone player. */
export function replayLabel(
  strings: Pick<Strings, "player" | "replay">,
  names: readonly (PlayerName | null)[],
  index: number,
  players: number,
): string {
  return playerLabel(names[index], players > 1 ? strings.player(index + 1) : strings.replay.you);
}

/** Whether the system asks for less motion. */
export function prefersReducedMotion(): boolean {
  return (
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}

/** A skeleton on its own canvas, with a label under it. */
class ReplayFigure {
  readonly root: HTMLElement;
  private readonly canvas = el("canvas", "replay-canvas");
  private readonly label = el("figcaption", "replay-label");

  constructor(className: string) {
    this.root = el("figure", `replay-figure ${className}`);
    this.canvas.setAttribute("aria-hidden", "true");
    this.root.append(this.canvas, this.label);
  }

  setLabel(text: string): void {
    this.label.textContent = text;
  }

  /** Draws `pose` framed by `bounds`, in `color`, with `face` as its head or a plain one. */
  draw(pose: ReplayPose | undefined, bounds: Bounds | null, color: string, face: string | null): void {
    const context = this.canvas.getContext("2d") as ReplayCanvas | null;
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
    drawReplayPose(context, pose, bounds, width, height, color, face);
  }

  /** Wipes the canvas, so that no pose stays drawn once the replay is gone. */
  clear(): void {
    const context = this.canvas.getContext("2d") as ReplayCanvas | null;
    context?.clearRect(0, 0, this.canvas.width, this.canvas.height);
    this.canvas.width = 0;
    this.canvas.height = 0;
  }
}

/** One player's best move: the caption, then the dancer and the player side by side. */
class ReplayPair {
  readonly root = el("div", "replay-pair");
  private readonly caption = el("p", "replay-caption");
  private readonly dancer = new ReplayFigure("replay-dancer");
  private readonly player = new ReplayFigure("replay-player");
  private shown: { clip: ReplayClip; dancer: Bounds | null; player: Bounds | null } | undefined;

  constructor(strings: ReplayStrings) {
    const stage = el("div", "replay-stage");
    stage.append(this.dancer.root, this.player.root);
    this.dancer.setLabel(strings.dancer);
    this.root.append(this.caption, stage);
  }

  /** Shows `clip`, captioned `caption`, its player named `label` and drawn in `color`. */
  show(clip: ReplayClip, caption: string, label: string, color: string): void {
    if (this.shown?.clip === clip) {
      return;
    }
    this.shown = { clip, dancer: replayBounds(clip.dancerPoses), player: replayBounds(clip.playerPoses) };
    this.caption.textContent = caption;
    this.player.setLabel(label);
    this.player.root.style.setProperty("--player-color", color);
    this.root.dataset.player = String(clip.player);
    this.root.dataset.judgement = clip.judgement;
  }

  /** Draws the shown clip at `timeSecs` from the start of its move, the player in `color`. */
  drawAt(timeSecs: number, color: string): void {
    const shown = this.shown;
    if (shown === undefined) {
      return;
    }
    this.draw(poseAt(shown.clip.dancerPoses, timeSecs), poseAt(shown.clip.playerPoses, timeSecs), color);
  }

  /** Draws the still frames of the shown clip, the player in `color`. */
  drawStill(color: string): void {
    const shown = this.shown;
    const still = shown && stillPoses(shown.clip);
    if (still) {
      this.draw(still.dancer, still.player, color);
    }
  }

  clear(): void {
    this.shown = undefined;
    this.dancer.clear();
    this.player.clear();
  }

  private draw(dancer: ReplayPose | undefined, player: ReplayPose | undefined, color: string): void {
    const shown = this.shown;
    if (shown === undefined) {
      return;
    }
    this.dancer.draw(dancer, shown.dancer, DANCER_COLOR, null);
    this.player.draw(player, shown.player, color, REPLAY_FACE[shown.clip.judgement]);
  }
}

/** The replay section of the results screen. */
export class ReplayView {
  readonly root = el("section", "replay");
  private clips: readonly ReplayClip[];
  private readonly pairs: ReplayPair[] = [];
  private readonly options: ReplayViewOptions;
  private startedAt: number | undefined;
  private running = false;

  constructor(options: ReplayViewOptions) {
    this.options = options;
    this.clips = options.clips;
    this.root.setAttribute("aria-label", options.strings.title);
    this.root.classList.toggle("still", options.reducedMotion);
    const pairs = el("div", "replay-pairs");
    const count = options.reducedMotion ? this.clips.length : Math.min(this.clips.length, 1);
    for (let index = 0; index < count; index += 1) {
      const pair = new ReplayPair(options.strings);
      this.pairs.push(pair);
      pairs.append(pair.root);
    }
    pairs.dataset.pairs = String(count);
    this.root.append(pairs, button("secondary replay-skip", options.strings.skip, () => this.skip()));
    if (options.reducedMotion) {
      for (const [index, clip] of this.clips.entries()) {
        this.pairs[index]?.show(
          clip,
          options.caption(clip.player),
          options.label(clip.player),
          options.color(clip.player),
        );
      }
      // Drawn once the pairs are in the page and have a size.
      options.scheduleFrame(() => this.drawStills());
    } else if (this.clips.length > 0) {
      this.running = true;
      options.scheduleFrame(() => this.frame());
    }
  }

  /** Whether the replay is animating. */
  get animating(): boolean {
    return this.running;
  }

  /** How many clips the replay holds: none once skipped or disposed. */
  get clipCount(): number {
    return this.clips.length;
  }

  /** Hides the replay for good and forgets its poses: the teacher skipped it. */
  skip(): void {
    this.dispose();
    this.root.hidden = true;
    this.options.onSkip?.();
  }

  /** Stops the animation, wipes the skeletons and forgets the poses. */
  dispose(): void {
    this.running = false;
    this.clips = [];
    for (const pair of this.pairs) {
      pair.clear();
    }
  }

  private drawStills(): void {
    for (const [index, clip] of this.clips.entries()) {
      this.pairs[index]?.drawStill(this.options.color(clip.player));
    }
  }

  private frame(): void {
    if (!this.running) {
      return;
    }
    const now = this.options.now();
    this.startedAt ??= now;
    const instant = replayInstant(this.clips, now - this.startedAt);
    const clip = instant && this.clips[instant.clip];
    const pair = this.pairs[0];
    if (instant && clip && pair) {
      const color = this.options.color(clip.player);
      pair.show(clip, this.options.caption(clip.player), this.options.label(clip.player), color);
      pair.drawAt(instant.timeSecs, color);
    }
    this.options.scheduleFrame(() => this.frame());
  }
}

/** What the results screen knows that the replay needs. */
export interface ResultsForReplay {
  readonly bestMoments: readonly BestMoment[];
  readonly players: readonly { readonly scorecard: ReplayPlayer }[];
  readonly names: readonly (PlayerName | null)[];
  readonly bibs: readonly BibColour[] | null;
}

/**
 * Whether the results `results` have a replay to show: a player with a best moment to replay.
 * Absent players and players without a judged move never have one.
 */
export function hasReplay(results: Pick<ResultsForReplay, "bestMoments" | "players">): boolean {
  return (
    replayClips(
      results.bestMoments,
      results.players.map((player) => player.scorecard),
    ).length > 0
  );
}

/**
 * The replay of the results `results`, or `null` when no player has a best moment to show
 * (absent players and players without a judged move never have one).
 */
export function replayForResults(
  strings: Pick<Strings, "player" | "replay">,
  results: ResultsForReplay,
  options: Pick<ReplayViewOptions, "scheduleFrame" | "now" | "onSkip"> & {
    readonly reducedMotion?: boolean;
  },
): ReplayView | null {
  const clips = replayClips(
    results.bestMoments,
    results.players.map((player) => player.scorecard),
  );
  if (clips.length === 0) {
    return null;
  }
  const players = results.players.length;
  return new ReplayView({
    strings: strings.replay,
    clips,
    caption: (player) => replayCaption(strings.replay, results.names, player, players),
    label: (player) => replayLabel(strings, results.names, player, players),
    color: (player) => personColor(player, results.bibs),
    reducedMotion: options.reducedMotion ?? prefersReducedMotion(),
    scheduleFrame: options.scheduleFrame,
    now: options.now,
    onSkip: options.onSkip,
  });
}
