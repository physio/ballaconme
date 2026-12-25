/**
 * The round screen, drawn over the video on the projector: countdown, judgement emoji, score
 * and streak, and the players' skeletons in a corner, so that the dancer stays visible.
 *
 * With several players the screen is split into as many lanes as players, from left to right
 * as the players see it: each player's score, streak and emoji stand in the lane above where
 * they dance. During the countdown the lanes are marked, so that players can take their places.
 * The emoji get smaller as the lanes get narrower, so that they never cover the dancer, and a
 * long streak makes the player's HUD glow and burst (see `feedback/streak.ts`).
 *
 * Emoji show only for notable moments (see `feedback/emoji-policy.ts`); every judged move
 * flashes the player's HUD in the colour of its judgement instead. A lane whose player the
 * camera does not see is dimmed and quietly waits for them ("👀 Ti aspetto!"), without emoji.
 *
 * Along the bottom edge, below the lanes, a progress bar shows how far the video has played and
 * where its dance segments are. It follows the `<video>` element itself, frame by frame.
 *
 * The only control is Pause (also Space or Escape): resuming, restarting and quitting are in the
 * pause menu it opens (see `pause-menu-view.ts`).
 *
 * When the round finishes, "Fine!" shows over the last frame, the HUDs staying, until the results
 * (ADR 0023); a click anywhere skips it, as Enter, Space and Escape do.
 *
 * It updates only what changed: live poses arrive many times a second.
 */

import type { BibColour, DanceSegment, RoundStarted } from "../ipc/contract";
import { STREAK_EMOJI, WAITING_EMOJI, judgementSize } from "../feedback/emoji";
import { reachedStreakMilestone, streakTier } from "../feedback/streak";
import type { Strings } from "../i18n/strings";
import type { Screen } from "../flow/app-flow";
import { drawSkeletons, frameAspectOf, personColor, type SkeletonCanvas } from "../overlay/skeleton";
import { followPlayback, type ProgressSource } from "../playback/follow-playback";
import { playbackProgress, progressSpans } from "../playback/playback-progress";
import { summarizeLatency } from "../round/latency";
import { playerLabel, type PlayerName } from "../round/player-name";
import { isRoundOver, type PlayerView, type RoundState } from "../round/round-state";
import { button, el, setMessage } from "./dom";
import { PauseMenuView, type PauseMenuActions } from "./pause-menu-view";
import { ProgressBar } from "./progress-bar";

type RoundScreen = Extract<Screen, { name: "round" }>;

/** What the round screen asks of the flow: pausing, the pause menu's choices, and a tap to play. */
export interface RoundActions extends PauseMenuActions {
  pause(): void;
  tapToPlay(): void;
  /** Skips "Fine!" to the results. */
  skipFinish(): void;
}

/** Schedules `draw` before the next repaint, like `requestAnimationFrame`. */
export type FrameScheduler = (draw: () => void) => void;

/**
 * One player's name, score and streak. The name shows with several players, or when the teacher
 * typed one. The streak's 🔥 grows with the streak tier, the HUD bursts at each streak
 * milestone, and it flashes in the colour of each judgement: the judgement cue.
 */
class PlayerHud {
  readonly root = el("div", "player-hud");
  private readonly cue = el("div", "hud-cue");
  private readonly score = el("div", "score", "0");
  private readonly streak = el("div", "streak");
  private readonly flame = el("span", "streak-flame", STREAK_EMOJI);
  private readonly streakCount = el("span", "streak-count");
  private burst: HTMLElement | undefined;
  private shown: PlayerView | undefined;

  constructor(label: string, named: boolean, color: string) {
    this.root.style.setProperty("--player-color", color);
    this.root.classList.toggle("named", named);
    this.root.dataset.streakTier = "0";
    const name = el("div", "hud-name", label);
    name.title = label;
    this.streak.append(this.flame, " ", this.streakCount);
    this.streak.hidden = true;
    this.cue.setAttribute("aria-hidden", "true");
    this.root.append(this.cue, name, this.score, this.streak);
  }

  update(player: PlayerView): void {
    if (this.shown === player) {
      return;
    }
    const previous = this.shown?.scorecard;
    const { score, streak } = player.scorecard;
    if (previous?.score !== score) {
      this.score.textContent = String(score);
      if (previous !== undefined) {
        restartAnimation(this.score, "bump");
      }
    }
    if (previous?.streak !== streak) {
      this.showStreak(streak, previous?.streak);
    }
    if (player.cue !== null && player.cue.id !== this.shown?.cue?.id) {
      this.cue.dataset.judgement = player.cue.judgement;
      restartAnimation(this.cue, "flash");
    }
    this.shown = player;
  }

  private showStreak(streak: number, previous: number | undefined): void {
    this.streak.hidden = streak <= 1;
    this.streakCount.textContent = String(streak);
    const tier = String(streakTier(streak));
    if (this.root.dataset.streakTier !== tier) {
      this.root.dataset.streakTier = tier;
      restartAnimation(this.flame, "grow");
    }
    const milestone = previous === undefined ? null : reachedStreakMilestone(previous, streak);
    if (milestone !== null) {
      this.celebrate(milestone);
    }
  }

  /** A glowing ring behind the HUD, gone once it has played. */
  private celebrate(milestone: number): void {
    this.burst?.remove();
    const burst = el("div", "streak-burst");
    burst.dataset.milestone = String(milestone);
    burst.setAttribute("aria-hidden", "true");
    burst.addEventListener("animationend", () => burst.remove());
    this.burst = burst;
    this.root.append(burst);
  }
}

/** Plays the CSS animation of `className` on `element` again, from the start. */
function restartAnimation(element: HTMLElement, className: string): void {
  element.classList.remove(className);
  // Reading the layout restarts the animation when the class comes back.
  void element.offsetWidth;
  element.classList.add(className);
}

/** One player's judgement emoji, or the quiet "waiting" sign while the camera does not see them. */
class FeedbackSlot {
  readonly root = el("div", "feedback-slot");
  private shownId = 0;
  private waiting = false;

  constructor(
    color: string,
    private readonly strings: Strings,
  ) {
    this.root.style.setProperty("--player-color", color);
  }

  update(player: PlayerView): void {
    if (!player.present) {
      if (!this.waiting) {
        this.waiting = true;
        this.root.replaceChildren(this.waitingSign());
      }
      return;
    }
    if (this.waiting) {
      this.waiting = false;
      this.root.replaceChildren();
    }
    const feedback = player.feedback;
    if (feedback === null || feedback.id === this.shownId) {
      return;
    }
    this.shownId = feedback.id;
    const emoji = el("span", `judgement judgement-${feedback.judgement}`, feedback.emoji);
    emoji.dataset.moment = feedback.moment;
    if (feedback.moment === "missRun") {
      emoji.classList.add("miss-run");
    }
    emoji.setAttribute("role", "img");
    emoji.setAttribute("aria-label", this.strings.levels[feedback.judgement]);
    this.root.replaceChildren(emoji);
  }

  private waitingSign(): HTMLElement {
    const sign = el("span", "waiting-sign");
    const eyes = el("span", "waiting-emoji", WAITING_EMOJI);
    eyes.setAttribute("aria-hidden", "true");
    sign.append(eyes, el("span", "waiting-text", this.strings.waitingForPlayer));
    return sign;
  }
}

/** One player's lane: their HUD at the top and their emoji below it. */
class PlayerLane {
  readonly root = el("div", "player-lane");
  private readonly hud: PlayerHud;
  private readonly feedback: FeedbackSlot;

  constructor(label: string, named: boolean, strings: Strings, color: string) {
    this.hud = new PlayerHud(label, named, color);
    this.feedback = new FeedbackSlot(color, strings);
    this.root.append(this.hud.root, this.feedback.root);
  }

  update(player: PlayerView): void {
    this.root.classList.toggle("waiting", !player.present);
    this.hud.update(player);
    this.feedback.update(player);
  }
}

/** The round screen. */
export class RoundView {
  readonly root = el("section", "screen round-screen");
  private readonly lanes = el("div", "lanes");
  private readonly zoneGuides = el("div", "zone-guides");
  private readonly skeletonPanel = el("div", "skeleton-panel");
  private readonly canvas = el("canvas", "skeleton-canvas");
  private readonly countdown = el("div", "countdown");
  private readonly banner = el("div", "camera-banner");
  /** "Fine!" over the last frame of a finished round: the whole screen skips it when clicked. */
  private readonly finish = el("div", "round-finish");
  private readonly pauseMenu: PauseMenuView;
  /** For developers, off by default: the capture-to-pose latency, over the skeletons. */
  private readonly developerOverlay = el("div", "developer-overlay");
  private readonly tapButton: HTMLButtonElement;
  private readonly pauseButton: HTMLButtonElement;
  private readonly controls = el("div", "round-controls");
  private readonly playerLanes: PlayerLane[] = [];
  private readonly progress: ProgressBar;
  private readonly stopFollowing: () => void;
  /** The length of the prepared video, until the `<video>` element knows its own. */
  private knownDurationSecs = 0;
  /** The round's dance segments, or `null` until `start_round` answers. */
  private danceSegments: readonly DanceSegment[] | null = null;
  /** The video length the marked segments were laid out for. */
  private spansDurationSecs = Number.NaN;
  private shown: RoundState | undefined;
  private shownStarted: RoundStarted | null = null;
  /** Each player's name, by player index, or `null` for a player without one. */
  private names: readonly (PlayerName | null)[] = [];
  private frameAspect = frameAspectOf(null);
  private drawPending = false;

  constructor(
    private readonly strings: Strings,
    actions: RoundActions,
    private readonly scheduleFrame: FrameScheduler,
    private readonly video: ProgressSource,
  ) {
    this.tapButton = button("tap-to-play", strings.tapToPlay, () => actions.tapToPlay());
    this.pauseButton = button("pause-button", "", () => actions.pause());
    const icon = el("span", "pause-icon", "⏸");
    icon.setAttribute("aria-hidden", "true");
    this.pauseButton.append(icon, el("span", "", strings.pauseButton));
    this.pauseButton.setAttribute("aria-keyshortcuts", "Space Escape");
    // Space and Escape press it: the arrow keys never select it over the dancing video.
    this.pauseButton.dataset.navSkip = "";
    this.controls.append(this.pauseButton, el("span", "pause-hint", strings.pauseHint));
    this.pauseMenu = new PauseMenuView(strings, actions);
    this.skeletonPanel.append(this.canvas, this.developerOverlay);
    this.progress = new ProgressBar(strings);
    this.finish.append(el("div", "round-finish-text", strings.roundFinished));
    this.finish.setAttribute("role", "status");
    this.finish.hidden = true;
    this.finish.addEventListener("click", () => actions.skipFinish());
    this.root.append(
      this.zoneGuides,
      this.skeletonPanel,
      this.lanes,
      this.progress.root,
      this.countdown,
      this.banner,
      this.tapButton,
      this.controls,
      this.pauseMenu.root,
      this.finish,
    );
    this.countdown.hidden = true;
    this.zoneGuides.hidden = true;
    this.banner.hidden = true;
    this.developerOverlay.hidden = true;
    this.tapButton.hidden = true;
    this.stopFollowing = followPlayback(video, () => this.updateProgress(), scheduleFrame);
  }

  /** Shows or hides the developer overlay. */
  setDeveloperOverlay(shown: boolean): void {
    this.developerOverlay.hidden = !shown;
    this.updateDeveloperOverlay();
  }

  /** Stops following the video. The view is not updated any more. */
  dispose(): void {
    this.stopFollowing();
  }

  update(screen: RoundScreen): void {
    const { round } = screen;
    const previous = this.shown;
    this.shown = round;
    if (screen.started !== this.shownStarted) {
      this.shownStarted = screen.started;
      this.frameAspect = frameAspectOf(screen.started?.camera ?? null);
      this.skeletonPanel.style.aspectRatio = String(this.frameAspect);
      this.danceSegments = screen.started?.danceSegments ?? null;
      this.spansDurationSecs = Number.NaN;
    }
    if (screen.setup.prepared.durationSecs !== this.knownDurationSecs) {
      this.knownDurationSecs = screen.setup.prepared.durationSecs;
      this.spansDurationSecs = Number.NaN;
    }
    if (Number.isNaN(this.spansDurationSecs)) {
      this.updateProgress();
    }
    this.names = screen.names;
    if (round.players !== previous?.players) {
      this.updatePlayers(round.players, round.bibs);
    }
    if (round.phase !== previous?.phase || round.secondsLeft !== previous.secondsLeft) {
      this.updateCountdown(round, previous);
    }
    this.zoneGuides.hidden =
      round.players.length < 2 || (round.phase !== "starting" && round.phase !== "countdown");
    if (round.goCount !== (previous?.goCount ?? 0)) {
      this.showGo();
    }
    if (round.camera !== previous?.camera) {
      this.updateBanner(round);
    }
    const tapShown = this.tapButton.hidden && screen.needsTap;
    this.tapButton.hidden = !screen.needsTap;
    if (tapShown) {
      // The video waits for a click: Enter gives it.
      this.tapButton.focus();
    }
    this.controls.hidden = screen.pause !== null || isRoundOver(round);
    this.finish.hidden = screen.finish === null;
    this.pauseButton.disabled = screen.stopping;
    this.pauseMenu.update(screen);
    if (round.people !== previous?.people) {
      this.requestDraw();
    }
    if (round.latency !== previous?.latency) {
      this.updateDeveloperOverlay();
    }
  }

  private updateDeveloperOverlay(): void {
    if (this.developerOverlay.hidden) {
      return;
    }
    const latency = this.shown ? summarizeLatency(this.shown.latency) : null;
    this.developerOverlay.textContent = latency
      ? this.strings.developerLatency(latency.latestMs, latency.meanMs, latency.worstMs)
      : this.strings.developerNoLatency;
  }

  private updateProgress(): void {
    const progress = playbackProgress(this.video, this.knownDurationSecs);
    if (progress.durationSecs !== this.spansDurationSecs) {
      this.spansDurationSecs = progress.durationSecs;
      this.progress.setSpans(progressSpans(progress.durationSecs, this.danceSegments));
    }
    this.progress.show(progress);
  }

  private updatePlayers(players: readonly PlayerView[], bibs: readonly BibColour[] | null): void {
    if (this.playerLanes.length < players.length) {
      while (this.playerLanes.length < players.length) {
        const index = this.playerLanes.length;
        const name = this.names[index] ?? null;
        const label = playerLabel(name, this.strings.player(index + 1));
        const lane = new PlayerLane(label, name !== null, this.strings, personColor(index, bibs));
        this.playerLanes.push(lane);
        this.lanes.append(lane.root);
      }
      const count = String(this.playerLanes.length);
      this.lanes.dataset.players = count;
      this.lanes.dataset.judgementSize = judgementSize(this.playerLanes.length);
      this.lanes.style.setProperty("--players", count);
      this.zoneGuides.style.setProperty("--players", count);
      this.zoneGuides.replaceChildren(
        ...this.playerLanes.map((_, index) => {
          const guide = el("div", "zone-guide");
          guide.style.setProperty("--player-color", personColor(index, bibs));
          return guide;
        }),
      );
      this.requestDraw();
    }
    players.forEach((player, index) => this.playerLanes[index]?.update(player));
  }

  private updateCountdown(round: RoundState, previous: RoundState | undefined): void {
    if (round.phase === "starting") {
      this.countdown.hidden = false;
      this.countdown.replaceChildren(el("div", "countdown-starting", this.strings.startingRound));
      return;
    }
    if (round.phase === "countdown" && round.secondsLeft !== null) {
      this.countdown.hidden = false;
      if (round.secondsLeft !== previous?.secondsLeft || previous.phase !== "countdown") {
        this.countdown.replaceChildren(el("div", "countdown-number", String(round.secondsLeft)));
      }
      return;
    }
    if (!this.countdown.querySelector(".go")) {
      this.countdown.hidden = true;
      this.countdown.replaceChildren();
    }
  }

  private showGo(): void {
    this.countdown.hidden = false;
    const go = el("div", "countdown-number go", this.strings.go);
    go.addEventListener("animationend", () => {
      go.remove();
      if (this.countdown.childElementCount === 0) {
        this.countdown.hidden = true;
      }
    });
    this.countdown.replaceChildren(go);
  }

  private updateBanner(round: RoundState): void {
    const { camera } = round;
    this.banner.classList.toggle("failed", camera.kind === "failed");
    switch (camera.kind) {
      case "ok":
        setMessage(this.banner, "");
        return;
      case "stalled":
        setMessage(this.banner, `📷 ${this.strings.cameraStalled}`);
        return;
      case "failed":
        setMessage(
          this.banner,
          `📷 ${this.strings.errors[camera.code]} ${this.strings.cameraFailedHint}`,
        );
        return;
    }
  }

  private requestDraw(): void {
    if (this.drawPending) {
      return;
    }
    this.drawPending = true;
    this.scheduleFrame(() => {
      this.drawPending = false;
      this.draw();
    });
  }

  private draw(): void {
    const context = this.canvas.getContext("2d") as SkeletonCanvas | null;
    if (!context || !this.shown) {
      return;
    }
    const ratio = window.devicePixelRatio || 1;
    const width = Math.round(this.canvas.clientWidth * ratio);
    const height = Math.round(this.canvas.clientHeight * ratio);
    if (this.canvas.width !== width || this.canvas.height !== height) {
      this.canvas.width = width;
      this.canvas.height = height;
    }
    drawSkeletons(
      context,
      this.shown.people,
      width,
      height,
      this.frameAspect,
      this.shown.players.length,
      this.shown.bibs,
    );
  }
}
