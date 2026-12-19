import { describe, expect, it } from "vitest";

import {
  assignDualLaneWidths,
  BLOCK_GAP_PX,
  layoutTimelineTrack,
  type TimelineTrackLayout,
} from "./timelineLayout";

function assertNoVisualOverlaps<T>(blocks: TimelineTrackLayout<T>[]) {
  for (let i = 0; i < blocks.length; i += 1) {
    for (let j = i + 1; j < blocks.length; j += 1) {
      const a = blocks[i];
      const b = blocks[j];
      const verticalOverlap =
        a.topPx < b.topPx + b.heightPx && b.topPx < a.topPx + a.heightPx;
      if (verticalOverlap) {
        expect(a.colIndex).not.toBe(b.colIndex);
        expect(a.colCount).toBeGreaterThan(1);
        expect(b.colCount).toBeGreaterThan(1);
      }
    }
  }
}

describe("timelineLayout", () => {
  it("resolves consecutive short sessions (21m + 1m) via gentle vertical nudge without overlap", () => {
    const blocks = layoutTimelineTrack(
      [
        {
          id: "s-21",
          startMinsFromMidnight: 21 * 60 + 30,
          durationMins: 21,
          data: "Fase 3 - Pomodorum",
        },
        {
          id: "s-1",
          startMinsFromMidnight: 21 * 60 + 52,
          durationMins: 1,
          data: "Descanso corto",
        },
      ],
      84,
    );

    expect(blocks).toHaveLength(2);
    expect(blocks[0].density).toBe("compact");
    expect(blocks[1].density).toBe("compact");
    expect(blocks[0].colCount).toBe(1);
    expect(blocks[1].colCount).toBe(1);
    expect(blocks[1].topPx).toBeGreaterThanOrEqual(
      blocks[0].topPx + blocks[0].heightPx + BLOCK_GAP_PX,
    );
    assertNoVisualOverlaps(blocks);
  });

  it("handles a dense cluster of micro-sessions without any visual rectangle overlap", () => {
    const blocks = layoutTimelineTrack(
      [
        {
          id: "m1",
          startMinsFromMidnight: 13 * 60 + 29,
          durationMins: 2,
          data: "Test de notificacion",
        },
        {
          id: "m2",
          startMinsFromMidnight: 13 * 60 + 30,
          durationMins: 3,
          data: "Descanso corto",
        },
        {
          id: "m3",
          startMinsFromMidnight: 13 * 60 + 32,
          durationMins: 2,
          data: "Micro 3",
        },
        {
          id: "m4",
          startMinsFromMidnight: 13 * 60 + 33,
          durationMins: 4,
          data: "Micro 4",
        },
        {
          id: "m5",
          startMinsFromMidnight: 14 * 60 + 16,
          durationMins: 20,
          data: "Fase 3 - Pomodorum",
        },
        {
          id: "m6",
          startMinsFromMidnight: 14 * 60 + 38,
          durationMins: 1,
          data: "Descanso corto",
        },
      ],
      84,
    );

    expect(blocks).toHaveLength(6);
    assertNoVisualOverlaps(blocks);
  });

  it("assigns fullWidth=true when opposite lane is empty and false only where they overlap", () => {
    const left = layoutTimelineTrack(
      [
        {
          id: "ev-morning",
          startMinsFromMidnight: 9 * 60,
          durationMins: 60,
          data: "Morning standup",
        },
        {
          id: "ev-evening",
          startMinsFromMidnight: 18 * 60,
          durationMins: 60,
          data: "Evening sync",
        },
      ],
      84,
    );

    const right = layoutTimelineTrack(
      [
        {
          id: "ses-morning",
          startMinsFromMidnight: 9 * 60 + 15,
          durationMins: 30,
          data: "Morning focus",
        },
        {
          id: "ses-night",
          startMinsFromMidnight: 21 * 60 + 30,
          durationMins: 21,
          data: "Night focus",
        },
      ],
      84,
    );

    const dual = assignDualLaneWidths(left, right);
    expect(dual.left.find((b) => b.id === "ev-morning")?.fullWidth).toBe(false);
    expect(dual.left.find((b) => b.id === "ev-evening")?.fullWidth).toBe(true);
    expect(dual.right.find((b) => b.id === "ses-morning")?.fullWidth).toBe(false);
    expect(dual.right.find((b) => b.id === "ses-night")?.fullWidth).toBe(true);
  });
});
