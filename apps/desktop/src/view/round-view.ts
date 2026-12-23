/**
 * The round screen, drawn over the video on the projector: countdown, judgement emoji, score
 * and streak, and the players' skeletons in a corner, so that the dancer stays visible.
 *
 * It updates only what changed: live poses arrive many times a second.
 */

import type { RoundStarted } from "../ipc/contract";
import { STREAK_EMOJI } from "../feedback/emoji";
import type { Strings } from "../i18n/strings";
import type { Screen } from "../flow/app-flow";
import { drawSkeletons, frameAspectOf, personColor, type SkeletonCanvas } from "../overlay/skeleton";
import type { PlayerView, RoundState } from "../round/round-state";
import { button, el, setMessage } from "./dom";

type RoundScreen = Extract<Screen, { name: "round" }>;

/** What the round screen asks of the flow. */
export interface RoundActions {
  stop(): void;
  tapToPlay(): void;
}

/** Schedules `draw` before the next repaint, like `requestAnimationFrame`. */
export type FrameScheduler = (draw: () => void) => void;

/** One player's score and streak. */
class PlayerHud {
  readonly root = el("div", "player-hud");
  private readonly score = el("div", "score", "0");
  private readonly streak = el("div", "streak");
  private shown: PlayerView | undefined;

  constructor(index: number) {
    this.root.style.setProperty("--player-color", personColor(index));
    this.root.append(this.score, this.streak);
  }

  update(player: PlayerView): void {
    if (this.shown === player) {
      return;
    }
    const { score, streak } = player.scorecard;
    if (this.shown?.scorecard.score !== score) {
      this.score.textContent = String(score);
      if (this.shown !== undefined) {
        this.score.classList.remove("bump");
        // Reading the layout restarts the animation when the class comes back.
        void this.score.offsetWidth;
        this.score.classList.add("bump");
      }
    }
    setMessage(this.streak, streak > 1 ? `${STREAK_EMOJI} ${streak}` : "");
    this.shown = player;
  }
}

/** One player's judgement emoji. */
class FeedbackSlot {
  readonly root = el("div", "feedback-slot");
  private shownId = 0;

  constructor(index: number) {
    this.root.style.setProperty("--player-color", personColor(index));
  }

  update(player: PlayerView): void {
    const feedback = player.feedback;
    if (feedback === null || feedback.id === this.shownId) {
      return;
    }
    this.shownId = feedback.id;
    const emoji = el("span", `judgement judgement-${feedback.judgement}`, feedback.emoji);
    if (feedback.missRunCompleted) {
      emoji.classList.add("miss-run");
    }
    emoji.setAttribute("role", "img");
    emoji.setAttribute("aria-label", feedback.judgement);
    this.root.replaceChildren(emoji);
  }
}

/** The round screen. */
export class RoundView {
  readonly root = el("section", "screen round-screen");
  private readonly hud = el("div", "hud");
  private readonly feedbackZone = el("div", "feedback-zone");
  private readonly skeletonPanel = el("div", "skeleton-panel");
  private readonly canvas = el("canvas", "skeleton-canvas");
  private readonly countdown = el("div", "countdown");
  private readonly banner = el("div", "camera-banner");
  private readonly pausedBadge = el("div", "paused-badge");
  private readonly tapButton: HTMLButtonElement;
  private readonly stopButton: HTMLButtonElement;
  private readonly huds: PlayerHud[] = [];
  private readonly slots: FeedbackSlot[] = [];
  private shown: RoundState | undefined;
  private shownStarted: RoundStarted | null = null;
  private frameAspect = frameAspectOf(null);
  private drawPending = false;

  constructor(
    private readonly strings: Strings,
    actions: RoundActions,
    private readonly scheduleFrame: FrameScheduler,
  ) {
    this.tapButton = button("tap-to-play", strings.tapToPlay, () => actions.tapToPlay());
    this.stopButton = button("stop-button", strings.stop, () => actions.stop());
    const controls = el("div", "round-controls");
    controls.append(this.stopButton, el("span", "pause-hint", strings.pauseHint));
    this.pausedBadge.textContent = `⏸ ${strings.roundPaused}`;
    this.skeletonPanel.append(this.canvas);
    this.root.append(
      this.skeletonPanel,
      this.feedbackZone,
      this.hud,
      this.countdown,
      this.pausedBadge,
      this.banner,
      this.tapButton,
      controls,
    );
    this.countdown.hidden = true;
    this.pausedBadge.hidden = true;
    this.banner.hidden = true;
    this.tapButton.hidden = true;
  }

  update(screen: RoundScreen): void {
    const { round } = screen;
    const previous = this.shown;
    this.shown = round;
    if (screen.started !== this.shownStarted) {
      this.shownStarted = screen.started;
      this.frameAspect = frameAspectOf(screen.started?.camera ?? null);
      this.skeletonPanel.style.aspectRatio = String(this.frameAspect);
    }
    if (round.players !== previous?.players) {
      this.updatePlayers(round.players);
    }
    if (round.phase !== previous?.phase || round.secondsLeft !== previous.secondsLeft) {
      this.updateCountdown(round, previous);
    }
    if (round.goCount !== (previous?.goCount ?? 0)) {
      this.showGo();
    }
    if (round.camera !== previous?.camera) {
      this.updateBanner(round);
    }
    this.pausedBadge.hidden = round.phase !== "paused";
    this.tapButton.hidden = !screen.needsTap;
    this.stopButton.disabled = screen.stopping;
    if (round.people !== previous?.people) {
      this.requestDraw();
    }
  }

  private updatePlayers(players: readonly PlayerView[]): void {
    while (this.huds.length < players.length) {
      const index = this.huds.length;
      const hud = new PlayerHud(index);
      const slot = new FeedbackSlot(index);
      this.huds.push(hud);
      this.slots.push(slot);
      this.hud.append(hud.root);
      this.feedbackZone.append(slot.root);
    }
    players.forEach((player, index) => {
      this.huds[index]?.update(player);
      this.slots[index]?.update(player);
    });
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
    drawSkeletons(context, this.shown.people, width, height, this.frameAspect);
  }
}
