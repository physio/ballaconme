import { describe, expect, it } from "vitest";

import type { Judgement } from "../ipc/contract";
import { FUN_TITLES, ON_FIRE_STREAK, funTitle } from "./fun-title";

function player(counts: Partial<Record<Judgement, number>>, bestStreak = 0) {
  return {
    counts: { perfect: 0, good: 0, ok: 0, miss: 0, ...counts },
    scorecard: { player: 0, score: 0, streak: 0, bestStreak, judgedMoves: 0, unseenMoves: 0 },
  };
}

describe("funTitle", () => {
  it("praises a player who missed nothing", () => {
    expect(funTitle(player({ perfect: 3, good: 10, ok: 5 }))).toBe("flawless");
    expect(funTitle(player({ ok: 1 }))).toBe("flawless");
  });

  it("praises a long best streak", () => {
    expect(funTitle(player({ good: 12, miss: 2 }, ON_FIRE_STREAK))).toBe("onFire");
    expect(ON_FIRE_STREAK).toBe(10);
  });

  it("needs the whole streak for it: one move short is not enough", () => {
    expect(funTitle(player({ good: 12, miss: 2 }, ON_FIRE_STREAK - 1))).not.toBe("onFire");
  });

  it("calls a player whose most frequent judgement is PERFECT a rhythm star", () => {
    expect(funTitle(player({ perfect: 5, good: 3, ok: 1, miss: 2 }, 3))).toBe("rhythmStar");
  });

  it("counts a tie for the most frequent judgement for PERFECT", () => {
    expect(funTitle(player({ perfect: 4, good: 4, miss: 1 }))).toBe("rhythmStar");
  });

  it("praises half the moves GOOD or better", () => {
    expect(funTitle(player({ perfect: 1, good: 4, ok: 3, miss: 2 }))).toBe("smoothMover");
  });

  it("praises steady OK moves when GOOD ones were fewer than half", () => {
    expect(funTitle(player({ good: 1, ok: 4, miss: 4 }))).toBe("stepByStep");
  });

  it("finds something to praise even when most moves were missed", () => {
    expect(funTitle(player({ ok: 1, miss: 9 }))).toBe("fullOfEnergy");
    expect(funTitle(player({ miss: 20 }))).toBe("fullOfEnergy");
  });

  it("praises a player whose moves were never judged for warming up", () => {
    expect(funTitle(player({}))).toBe("warmedUp");
  });

  it("depends on the player only", () => {
    const counts = { perfect: 2, good: 2, ok: 2, miss: 2 };
    expect(funTitle(player(counts))).toBe(funTitle(player({ ...counts })));
  });

  it("only gives known titles", () => {
    const samples = [
      player({}),
      player({ miss: 1 }),
      player({ perfect: 1, miss: 1 }),
      player({ good: 9, miss: 1 }, 9),
    ];
    for (const sample of samples) {
      expect(FUN_TITLES).toContain(funTitle(sample));
    }
  });
});
