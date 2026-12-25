import { describe, expect, it } from "vitest";

import { LANDMARKS, type BestMoment, type Keypoint, type TimedPose } from "../ipc/contract";
import { poseAt, replayClips, replayPoses, stillPoses, type ReplayClip, type ReplayPose } from "./replay-clips";

/** A pose at `timestampSecs` whose every keypoint sits at (`x`, 0.5). */
function timed(timestampSecs: number, x = 0.5, confidence = 0.9): TimedPose {
  return {
    timestampSecs,
    keypoints: LANDMARKS.map(() => ({ x, y: 0.5, confidence })),
  };
}

/** The best moment of `player` on the move from 2 s to 3 s, with poses at the given times. */
function moment(
  player: number,
  overrides: Partial<BestMoment> = {},
  referenceSecs: readonly number[] = [2, 2.5],
  playerSecs: readonly number[] = [2.1, 2.6, 3.2],
): BestMoment {
  return {
    player,
    move: { index: 2, startSecs: 2, endSecs: 3 },
    judgement: "perfect",
    mirroring: "mirrored",
    referencePoses: referenceSecs.map((secs) => timed(secs, 0.25)),
    playerPoses: playerSecs.map((secs) => timed(secs, 0.75)),
    ...overrides,
  };
}

const played = { judgedMoves: 3 };
const absent = { judgedMoves: 0 };

function times(poses: readonly ReplayPose[]): number[] {
  return poses.map((pose) => Math.round(pose.timeSecs * 1000) / 1000);
}

/** Every value held by `value`, walking objects and arrays, with the keys it was found under. */
function leaves(value: unknown, key = ""): [string, unknown][] {
  if (Array.isArray(value)) {
    return value.flatMap((item) => leaves(item, key));
  }
  if (typeof value === "object" && value !== null) {
    return Object.entries(value).flatMap(([inner, item]) => leaves(item, inner));
  }
  return [[key, value]];
}

describe("replayClips", () => {
  it("makes a clip of each player's best moment, times from the start of the move", () => {
    const [clip] = replayClips([moment(0)], [played]);
    expect(clip?.player).toBe(0);
    expect(clip?.judgement).toBe("perfect");
    expect(times(clip!.dancerPoses)).toEqual([0, 0.5]);
    expect(times(clip!.playerPoses)).toEqual([0.1, 0.6, 1.2]);
    expect(clip?.durationSecs).toBeCloseTo(1.2);
  });

  it("shows the player like a mirror when they were compared like a mirror, the dancer as is", () => {
    const [clip] = replayClips([moment(0, { mirroring: "mirrored" })], [played]);
    expect(clip!.playerPoses[0]!.keypoints[0]!.x).toBe(-0.75);
    expect(clip!.dancerPoses[0]!.keypoints[0]!.x).toBe(0.25);
  });

  it("shows the player as the camera saw them when they were compared as is", () => {
    const [clip] = replayClips([moment(0, { mirroring: "asIs" })], [played]);
    expect(clip!.playerPoses[0]!.keypoints[0]!.x).toBe(0.75);
  });

  it("gives an absent player no replay, even with a best moment", () => {
    expect(replayClips([moment(0), moment(1)], [absent, played]).map((clip) => clip.player)).toEqual([1]);
  });

  it("gives a player who rested all round no replay: they were judged on no move", () => {
    const rested = { judgedMoves: 0 };
    expect(replayClips([moment(0), moment(1)], [played, rested]).map((clip) => clip.player)).toEqual([0]);
  });

  it("gives no replay to a player outside the results or with a bad index", () => {
    const strange = [moment(4), moment(-1), moment(0.5), moment(Number.NaN)];
    expect(replayClips(strange, [played, played])).toEqual([]);
  });

  it("keeps one clip per player, the first, in player order", () => {
    const clips = replayClips(
      [moment(1), moment(0, { judgement: "good" }), moment(0, { judgement: "ok" })],
      [played, played],
    );
    expect(clips.map((clip) => [clip.player, clip.judgement])).toEqual([
      [0, "good"],
      [1, "perfect"],
    ]);
  });

  it("gives no replay without poses of both the dancer and the player", () => {
    expect(replayClips([moment(0, {}, [], [2.1])], [played])).toEqual([]);
    expect(replayClips([moment(0, {}, [2], [])], [played])).toEqual([]);
    expect(replayClips([], [played])).toEqual([]);
  });

  it("makes a clip of a single pose of each, lasting no time", () => {
    const [clip] = replayClips([moment(0, {}, [2], [2])], [played]);
    expect(clip?.durationSecs).toBe(0);
  });

  it("gives no replay to a move without a finite start", () => {
    const broken = moment(0, { move: { index: 0, startSecs: Number.NaN, endSecs: 1 } });
    expect(replayClips([broken], [played])).toEqual([]);
  });

  it("keeps nothing but the numbers of the keypoints and the judgement", () => {
    const sneaky = {
      ...moment(0),
      picture: "data:image/jpeg;base64,AAAA",
      referencePoses: [{ ...timed(2), frame: "data:image/png;base64,BBBB" }],
      playerPoses: [{ ...timed(2.1), keypoints: timed(2.1).keypoints.map((k) => ({ ...k, pixels: [1, 2] })) }],
    } as unknown as BestMoment;
    const clips = replayClips([sneaky], [played]);
    expect(clips).toHaveLength(1);
    const found = leaves(clips);
    const keys = new Set(found.map(([key]) => key));
    expect([...keys].sort()).toEqual(
      ["confidence", "durationSecs", "judgement", "player", "timeSecs", "x", "y"].sort(),
    );
    const strings = found.filter(([, value]) => typeof value === "string").map(([, value]) => value);
    expect(strings).toEqual(["perfect"]);
  });
});

describe("replayPoses", () => {
  it("puts the poses in time order, never before the start", () => {
    expect(times(replayPoses([timed(3), timed(1.5), timed(2)], 2, false))).toEqual([0, 0, 1]);
  });

  it("leaves out poses without 17 finite keypoints or a finite time", () => {
    const short: TimedPose = { timestampSecs: 2, keypoints: timed(2).keypoints.slice(1) };
    const broken: TimedPose = {
      timestampSecs: 2,
      keypoints: timed(2).keypoints.map((keypoint, index): Keypoint =>
        index === 3 ? { ...keypoint, x: Number.POSITIVE_INFINITY } : keypoint,
      ),
    };
    const timeless = timed(Number.NaN);
    expect(replayPoses([short, broken, timeless, timed(2.5)], 2, false)).toHaveLength(1);
  });

  it("keeps the confidence within [0, 1]", () => {
    const [low] = replayPoses([timed(2, 0.5, -1)], 2, false);
    const [high] = replayPoses([timed(2, 0.5, 7)], 2, false);
    expect(low!.keypoints[0]!.confidence).toBe(0);
    expect(high!.keypoints[0]!.confidence).toBe(1);
  });

  it("makes nothing of no poses", () => {
    expect(replayPoses([], 0, true)).toEqual([]);
  });
});

describe("poseAt", () => {
  const poses = replayPoses([timed(0), timed(0.5), timed(1)], 0, false);

  it("shows the last pose at or before the time", () => {
    expect(poseAt(poses, 0.7)).toBe(poses[1]);
    expect(poseAt(poses, 0.5)).toBe(poses[1]);
  });

  it("shows the first pose before any and the last one after all", () => {
    expect(poseAt(poses, -1)).toBe(poses[0]);
    expect(poseAt(poses, 99)).toBe(poses[2]);
  });

  it("shows nothing without poses", () => {
    expect(poseAt([], 0)).toBeUndefined();
  });
});

describe("stillPoses", () => {
  function clipOf(dancer: readonly number[], player: readonly number[]): ReplayClip {
    return replayClips([moment(0, {}, dancer, player)], [played])[0]!;
  }

  it("shows the dancer in the middle of the move and the player's first pose from then on", () => {
    const still = stillPoses(clipOf([2, 2.4, 2.8], [2.1, 2.5, 2.9]));
    expect(still?.dancer.timeSecs).toBeCloseTo(0.4);
    expect(still?.player.timeSecs).toBeCloseTo(0.5);
  });

  it("shows the player's last pose when none comes after the dancer's", () => {
    const still = stillPoses(clipOf([2, 2.4, 2.8], [2.1, 2.2]));
    expect(still?.dancer.timeSecs).toBeCloseTo(0.4);
    expect(still?.player.timeSecs).toBeCloseTo(0.2);
  });

  it("shows nothing of a clip without poses", () => {
    const empty: ReplayClip = { player: 0, judgement: "ok", durationSecs: 0, dancerPoses: [], playerPoses: [] };
    expect(stillPoses(empty)).toBeUndefined();
  });
});
