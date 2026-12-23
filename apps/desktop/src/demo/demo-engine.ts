/**
 * A pretend engine for trying the UI in a browser without the Rust side or a camera: open the
 * development server with `?demo`. It fakes a preparation and a round with random judgements and
 * a waving skeleton. It is only loaded in development builds.
 */

import type {
  CameraInfo,
  Judgement,
  Keypoint,
  Person,
  PlaybackReport,
  PreparationProgress,
  PrepareChoreographyRequest,
  PreparedChoreography,
  ReferenceDancerSelected,
  RoundEvent,
  RoundStarted,
  Scorecard,
  SelectReferenceDancerRequest,
  StartRoundRequest,
} from "../ipc/contract";
import { commandSamples, roundEventSamples } from "../ipc/contract.fixtures";
import { EngineError, type Engine } from "../ipc/engine";
import type { Random } from "../feedback/emoji";

/** The timers the demo runs on, replaceable in tests. */
export interface DemoTimers {
  setInterval(callback: () => void, ms: number): unknown;
  clearInterval(handle: unknown): void;
}

const browserTimers: DemoTimers = {
  setInterval: (callback, ms) => globalThis.setInterval(callback, ms),
  clearInterval: (handle) => globalThis.clearInterval(handle as ReturnType<typeof setInterval>),
};

/** The points each judgement adds, as in the domain. */
export const DEMO_POINTS: Readonly<Record<Judgement, number>> = {
  perfect: 100,
  good: 70,
  ok: 40,
  miss: 0,
};

/** How many moves a demo round has. */
export const DEMO_MOVES = 24;

/** The moves that are always missed, so that the miss run shows. */
const FORCED_MISSES = new Set([8, 9, 10]);

/** A judgement drawn at random: mostly good ones. */
export function demoJudgement(random: number): Judgement {
  if (random < 0.3) return "perfect";
  if (random < 0.6) return "good";
  if (random < 0.8) return "ok";
  return "miss";
}

/** The scorecard after `judgement`, following the domain's streak rule. */
export function nextScorecard(card: Scorecard, judgement: Judgement): Scorecard {
  const streak = judgement === "perfect" || judgement === "good" ? card.streak + 1 : 0;
  return {
    player: card.player,
    score: card.score + DEMO_POINTS[judgement],
    streak,
    bestStreak: Math.max(card.bestStreak, streak),
  };
}

const BASE_PEOPLE: readonly Person[] = roundEventSamples.livePoses[0]?.people ?? [];

/** The demo people at `secs`: the sample poses with waving arms. */
export function wavingPeople(secs: number): Person[] {
  const wave = Math.sin(secs * Math.PI * 2 * 0.8);
  const lift: Record<number, number> = { 7: 0.08, 8: 0.08, 9: 0.2, 10: 0.2 };
  return BASE_PEOPLE.map((person) => ({
    player: person.player,
    keypoints: person.keypoints.map(
      (keypoint, index): Keypoint => ({
        ...keypoint,
        y: keypoint.y - (lift[index] ?? 0) * (index % 2 === 0 ? -wave : wave),
      }),
    ),
  }));
}

/** A pretend engine for the demo. */
export class DemoEngine implements Engine {
  private preparation: { timer: unknown; reject: (error: EngineError) => void } | undefined;
  private round: { timer: unknown; onEvent: (event: RoundEvent) => void; card: Scorecard } | undefined;

  constructor(
    private readonly random: Random = Math.random,
    private readonly timers: DemoTimers = browserTimers,
  ) {}

  prepareChoreography(
    _request: PrepareChoreographyRequest,
    onProgress: (progress: PreparationProgress) => void,
  ): Promise<PreparedChoreography> {
    if (this.preparation || this.round) {
      return Promise.reject(new EngineError("busy", "the demo is busy"));
    }
    return new Promise((resolve, reject) => {
      let step = 0;
      const timer = this.timers.setInterval(() => {
        step += 1;
        if (step <= 10) {
          onProgress({ type: "downloading", downloadedBytes: step * 2097152, totalBytes: 20971520 });
        } else if (step <= 13) {
          onProgress({ type: "preparingPoseModels" });
        } else if (step <= 23) {
          onProgress({ type: "extracting", reachedSecs: (step - 13) * 18, durationSecs: 180 });
        } else {
          this.timers.clearInterval(timer);
          this.preparation = undefined;
          // The demo has no video file: the screen stays dark behind the overlays.
          resolve({ ...structuredClone(commandSamples.prepare_choreography.results[0]!), videoPath: "" });
        }
      }, 200);
      this.preparation = { timer, reject };
    });
  }

  cancelPreparation(): Promise<void> {
    const preparation = this.preparation;
    if (preparation) {
      this.timers.clearInterval(preparation.timer);
      this.preparation = undefined;
      preparation.reject(new EngineError("cancelled", "the demo preparation was cancelled"));
    }
    return Promise.resolve();
  }

  selectReferenceDancer(request: SelectReferenceDancerRequest): Promise<ReferenceDancerSelected> {
    const sample = structuredClone(commandSamples.select_reference_dancer.results[0]!);
    return Promise.resolve({ ...sample, referenceDancer: request.trackId });
  }

  discardChoreography(): Promise<void> {
    return Promise.resolve();
  }

  listCameras(): Promise<CameraInfo[]> {
    return Promise.resolve(structuredClone(commandSamples.list_cameras.results[0]!));
  }

  startRound(
    _request: StartRoundRequest,
    onEvent: (event: RoundEvent) => void,
  ): Promise<RoundStarted> {
    if (this.preparation || this.round) {
      return Promise.reject(new EngineError("busy", "the demo is busy"));
    }
    const tickMs = 100;
    let ticks = 0;
    const timer = this.timers.setInterval(() => this.tick((ticks += 1), tickMs), tickMs);
    this.round = { timer, onEvent, card: { player: 0, score: 0, streak: 0, bestStreak: 0 } };
    return Promise.resolve(structuredClone(commandSamples.start_round.results[0]!));
  }

  /** One step of the demo round: a pose every tick, the countdown and a move every second. */
  private tick(ticks: number, tickMs: number): void {
    const round = this.round;
    if (!round) {
      return;
    }
    const secs = (ticks * tickMs) / 1000;
    round.onEvent({ type: "livePoses", timestampSecs: null, people: wavingPeople(secs) });
    if (ticks % 10 !== 0) {
      return;
    }
    const second = ticks / 10;
    if (second <= 3) {
      round.onEvent(second < 3 ? { type: "countdownTick", secondsLeft: 3 - second } : { type: "countdownFinished" });
      return;
    }
    const index = second - 4;
    if (index >= DEMO_MOVES) {
      this.end({ type: "finished", scorecards: [round.card] });
      return;
    }
    const judgement = FORCED_MISSES.has(index) ? "miss" : demoJudgement(this.random());
    round.card = nextScorecard(round.card, judgement);
    round.onEvent({
      type: "moveJudged",
      move: { index, startSecs: index, endSecs: index + 1 },
      judgement,
      points: DEMO_POINTS[judgement],
      scorecard: round.card,
    });
  }

  private end(event: RoundEvent): void {
    const round = this.round;
    if (!round) {
      return;
    }
    this.timers.clearInterval(round.timer);
    this.round = undefined;
    round.onEvent(event);
  }

  reportPlayback(_report: PlaybackReport): Promise<void> {
    return Promise.resolve();
  }

  stopRound(): Promise<void> {
    if (this.round) {
      this.end({ type: "stopped", scorecards: [this.round.card] });
    }
    return Promise.resolve();
  }
}
