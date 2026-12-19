import { describe, expect, it } from "vitest";

import {
  buildDistributionBars,
  buildMonthHeatmapGrid,
  buildSessionLogHierarchy,
  computeFocusStreak,
  computeMostDistractedSlot,
  computeMostFocusedSlot,
  computePercentDelta,
  computePeriodWindow,
} from "./analyticsHelpers";
import type { SessionHistoryItem } from "./types";

function makeSessionItem(
  id: string,
  startedAtMs: number,
  durationMins: number,
  opts?: {
    kind?: "focus" | "short_break";
    rating?: "focused" | "neutral" | "distracted" | null;
    intention?: string;
    categoryName?: string;
    colorHex?: string;
  },
): SessionHistoryItem {
  const durMs = durationMins * 60_000;
  return {
    session: {
      id,
      kind: opts?.kind ?? "focus",
      category_id: "cat-1",
      intention: opts?.intention ?? "Deep Work",
      notes: "",
      focus_rating: opts?.rating ?? "focused",
      planned_duration_ms: durMs,
      actual_duration_ms: durMs,
      paused_duration_ms: 0,
      status: "completed",
      started_at_ms: startedAtMs,
      ended_at_ms: startedAtMs + durMs,
      updated_at_ms: startedAtMs + durMs,
      deleted_at_ms: null,
    },
    category_name: opts?.categoryName ?? "Session",
    category_color_hex: opts?.colorHex ?? "#DF4848",
    task_title: null,
  };
}

describe("analyticsHelpers", () => {
  it("computes percent deltas and most distracted time slot", () => {
    expect(computePercentDelta(150, 100)).toEqual({ pct: 50, direction: "up" });
    expect(computePercentDelta(75, 100)).toEqual({
      pct: 25,
      direction: "down",
    });
    expect(computePercentDelta(100, 100)).toEqual({
      pct: 0,
      direction: "flat",
    });
    expect(computePercentDelta(100, 0)).toBeNull();

    const dayBase = new Date(2026, 11, 14, 0, 0, 0).getTime();
    const slot = computeMostDistractedSlot([
      makeSessionItem("s1", dayBase + 9 * 3_600_000, 20, {
        rating: "focused",
      }),
      makeSessionItem("s2", dayBase + 15 * 3_600_000, 45, {
        rating: "distracted",
      }),
      makeSessionItem("s3", dayBase + 19 * 3_600_000, 25, {
        rating: "distracted",
      }),
    ]);
    expect(slot).toBe("Afternoon");
  });

  it("builds full period slots with stacked category segments and average ratio", () => {
    const nowMs = new Date(2026, 11, 14, 12, 0, 0).getTime();
    const win = computePeriodWindow(
      "month",
      0,
      "es-ES",
      {
        todayLabel: "Hoy",
        weekLabel: "Esta semana",
        weekOffsetLabel: (o) => `Semana ${o}`,
      },
      nowMs,
    );

    expect(win.ribbonSlots).toHaveLength(5);
    expect(win.ribbonSlots[2].active).toBe(true);

    const day14 = new Date(2026, 11, 14, 10, 0, 0).getTime();
    const chart = buildDistributionBars(
      "month",
      win.startMs,
      win.endMs,
      [
        makeSessionItem("a", day14, 50, {
          categoryName: "Code",
          colorHex: "#3B82F6",
        }),
        makeSessionItem("b", day14 + 3_600_000, 25, {
          categoryName: "Design",
          colorHex: "#E5953C",
        }),
        makeSessionItem("c", day14 + 2 * 3_600_000, 10, {
          kind: "short_break",
        }),
      ],
      "es-ES",
      nowMs,
    );

    expect(chart.bars).toHaveLength(31);
    const bar14 = chart.bars[13];
    expect(bar14.isToday).toBe(true);
    expect(bar14.segments).toHaveLength(2);
    expect(bar14.breakMs).toBe(10 * 60_000);
    expect(chart.avgFocusMs).toBe(75 * 60_000);
  });

  it("groups multi-month history into Session Log hierarchy with hourly intensity", () => {
    const dec14 = new Date(2026, 11, 14, 15, 0, 0).getTime();
    const nov20 = new Date(2026, 10, 20, 9, 0, 0).getTime();

    const hierarchy = buildSessionLogHierarchy(
      [
        makeSessionItem("nov-1", nov20, 30, { intention: "Nov task" }),
        makeSessionItem("dec-1", dec14, 45, {
          intention: "Dec task",
          rating: "focused",
        }),
      ],
      "es-ES",
    );

    expect(hierarchy.months).toHaveLength(2);
    expect(hierarchy.months[0].monthKey).toBe("2026-12");
    expect(hierarchy.months[1].monthKey).toBe("2026-11");
    expect(hierarchy.months[0].days[0].hourlyIntensity[15].focusMs).toBe(
      45 * 60_000,
    );
    expect(hierarchy.months[0].days[0].summaryPreview).toContain("Dec task");
  });

  it("computes local most-focused slot, focus streaks, and calendar heatmap cells", () => {
    const day14 = new Date(2026, 11, 14, 10, 0, 0).getTime();
    const day13 = new Date(2026, 11, 13, 10, 0, 0).getTime();
    const day12 = new Date(2026, 11, 12, 10, 0, 0).getTime();
    const day09 = new Date(2026, 11, 9, 19, 0, 0).getTime();

    const items = [
      makeSessionItem("d14", day14, 50),
      makeSessionItem("d13", day13, 25),
      makeSessionItem("d12", day12, 25),
      makeSessionItem("d09", day09, 25),
    ];

    expect(computeMostFocusedSlot(items)).toBe("Morning");
    expect(computeFocusStreak(items, day14)).toEqual({
      currentDays: 3,
      bestDays: 3,
    });

    const hierarchy = buildSessionLogHierarchy(items, "es-ES");
    const grid = buildMonthHeatmapGrid(2026, 11, hierarchy.months[0].days, day14);
    const cell14 = grid.find((c) => c?.dayNum === 14);
    expect(cell14?.isToday).toBe(true);
    expect(cell14?.hasSessions).toBe(true);
    expect(cell14?.ratio).toBe(1);
  });
});
