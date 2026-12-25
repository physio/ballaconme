/**
 * The replay of each player's best moment on the results screen, as plain data: the poses to
 * draw and when. Only keypoints: the engine never sends a camera image, and nothing here keeps
 * more than the coordinates and confidences it draws.
 *
 * The replay is held in memory by the results screen only, and forgotten with it: when a new
 * round starts, when the teacher changes the players or the video, or when the app closes. It is
 * never stored, logged or sent anywhere.
 */

import { LANDMARKS, type BestMoment, type Judgement, type Keypoint, type TimedPose } from "../ipc/contract";

/** A pose of a replay: its time from the start of the clip, and its keypoints as drawn. */
export interface ReplayPose {
  /** Seconds from the start of the move, never negative. */
  readonly timeSecs: number;
  /** Always 17 keypoints, indexed like `LANDMARKS`. */
  readonly keypoints: Keypoint[];
}

/** The replay of one player's best moment: their poses next to their dancer's. */
export interface ReplayClip {
  /** The player's index, from 0. */
  readonly player: number;
  readonly judgement: Judgement;
  /** How long the clip lasts, from the start of the move to its last pose, in seconds. */
  readonly durationSecs: number;
  /** The dancer's poses in the move, as the video shows them, in time order. Never empty. */
  readonly dancerPoses: readonly ReplayPose[];
  /**
   * The player's poses in the move window, in time order, shown the way they were compared
   * with the dancer's: like a mirror (as the players see themselves) when the reference
   * mirroring is `mirrored`, as the camera saw them when it is `asIs`. A well danced move then
   * looks like the dancer's. Never empty.
   */
  readonly playerPoses: readonly ReplayPose[];
}

/** What the replay needs to know about each player of the results. */
export interface ReplayPlayer {
  /** How many moves the player was judged on: a player without any has no replay. */
  readonly judgedMoves: number;
}

/** A copy of `keypoint` with its numbers only, or `null` when it is not a usable keypoint. */
function copyKeypoint(keypoint: Keypoint | undefined, mirrored: boolean): Keypoint | null {
  if (
    keypoint === undefined ||
    !Number.isFinite(keypoint.x) ||
    !Number.isFinite(keypoint.y) ||
    !Number.isFinite(keypoint.confidence)
  ) {
    return null;
  }
  return {
    // Flipping about x = 0 is enough: each skeleton is fitted into its own box when drawn.
    x: mirrored ? -keypoint.x : keypoint.x,
    y: keypoint.y,
    confidence: Math.min(Math.max(keypoint.confidence, 0), 1),
  };
}

/**
 * The poses of `poses` from `startSecs` on, as replay poses, in time order, mirrored when
 * `mirrored`. A pose without 17 usable keypoints, or without a finite timestamp, is left out.
 */
export function replayPoses(
  poses: readonly TimedPose[],
  startSecs: number,
  mirrored: boolean,
): ReplayPose[] {
  const copied: ReplayPose[] = [];
  for (const pose of poses) {
    if (!Number.isFinite(pose.timestampSecs) || pose.keypoints.length !== LANDMARKS.length) {
      continue;
    }
    const keypoints = pose.keypoints.map((keypoint) => copyKeypoint(keypoint, mirrored));
    if (keypoints.some((keypoint) => keypoint === null)) {
      continue;
    }
    copied.push({
      timeSecs: Math.max(0, pose.timestampSecs - startSecs),
      keypoints: keypoints as Keypoint[],
    });
  }
  return copied.sort((a, b) => a.timeSecs - b.timeSecs);
}

/**
 * The replay clips of `bestMoments`, in player order: one for each player of `players` who was
 * judged on a move and whose best moment has poses to show. An absent player, a player without
 * a judged move, a player who is not in the results and a second best moment of one player get
 * none.
 */
export function replayClips(
  bestMoments: readonly BestMoment[],
  players: readonly ReplayPlayer[],
): ReplayClip[] {
  const clips: ReplayClip[] = [];
  const seen = new Set<number>();
  for (const moment of bestMoments) {
    const { player } = moment;
    if (!Number.isInteger(player) || seen.has(player) || !((players[player]?.judgedMoves ?? 0) > 0)) {
      continue;
    }
    const startSecs = moment.move.startSecs;
    if (!Number.isFinite(startSecs)) {
      continue;
    }
    const dancerPoses = replayPoses(moment.referencePoses, startSecs, false);
    const playerPoses = replayPoses(moment.playerPoses, startSecs, moment.mirroring === "mirrored");
    if (dancerPoses.length === 0 || playerPoses.length === 0) {
      continue;
    }
    seen.add(player);
    const last = (poses: readonly ReplayPose[]) => poses[poses.length - 1]?.timeSecs ?? 0;
    clips.push({
      player,
      judgement: moment.judgement,
      durationSecs: Math.max(last(dancerPoses), last(playerPoses)),
      dancerPoses,
      playerPoses,
    });
  }
  return clips.sort((a, b) => a.player - b.player);
}

/**
 * The pose of `poses` (in time order) on show at `timeSecs`: the last one at or before it, or the
 * first one before any. `undefined` without poses.
 */
export function poseAt(poses: readonly ReplayPose[], timeSecs: number): ReplayPose | undefined {
  let shown = poses[0];
  for (const pose of poses) {
    if (pose.timeSecs > timeSecs) {
      break;
    }
    shown = pose;
  }
  return shown;
}

/** The two poses a still replay shows: one of the dancer and the player's matching one. */
export interface StillPoses {
  readonly dancer: ReplayPose;
  readonly player: ReplayPose;
}

/**
 * The still frames of `clip`, for players who asked their system for less motion: the dancer's
 * pose in the middle of the move, and the player's first pose at or after it (imitation comes a
 * little late), or their last one when none comes after.
 */
export function stillPoses(clip: ReplayClip): StillPoses | undefined {
  const dancer = clip.dancerPoses[Math.floor((clip.dancerPoses.length - 1) / 2)];
  const player =
    dancer === undefined
      ? undefined
      : (clip.playerPoses.find((pose) => pose.timeSecs >= dancer.timeSecs) ?? clip.playerPoses.at(-1));
  return dancer && player ? { dancer, player } : undefined;
}
