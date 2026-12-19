import { describe, expect, it } from "vitest";

import {
  applyMagneticSnap,
  computeDragCreateRange,
  computeDuplicatedStartMins,
  computeMovedRange,
  computeResizedRange,
  decodeTaskDragPayload,
  encodeTaskDragPayload,
  findMergeCandidates,
  formatDeltaLabel,
  formatDurationShort,
  formatHmFromMins,
  getDefaultSnapMins,
  minsToLocalTimestampMs,
} from "./timelineInteraction";

describe("timelineInteraction", () => {
  it("selects adaptive snap step from zoom height", () => {
    expect(getDefaultSnapMins(56)).toBe(15);
    expect(getDefaultSnapMins(84)).toBe(5);
    expect(getDefaultSnapMins(180)).toBe(5);
  });

  it("computes moved range with snap and day bounds", () => {
    // 84 px/h -> +42px = +30m
    const moved = computeMovedRange({
      origStartMins: 540, // 09:00
      origEndMins: 565, // 09:25
      deltaPx: 42,
      hourHeight: 84,
      snapStepMins: 5,
    });
    expect(moved).toMatchObject({ startMins: 570, endMins: 595 });

    // Clamp at top of day
    const clampedTop = computeMovedRange({
      origStartMins: 15,
      origEndMins: 40,
      deltaPx: -200,
      hourHeight: 84,
      snapStepMins: 5,
    });
    expect(clampedTop).toMatchObject({ startMins: 0, endMins: 25 });

    // Clamp at end of day (1440)
    const clampedBottom = computeMovedRange({
      origStartMins: 1400,
      origEndMins: 1430,
      deltaPx: 200,
      hourHeight: 84,
      snapStepMins: 5,
    });
    expect(clampedBottom).toMatchObject({ startMins: 1410, endMins: 1440 });
  });

  it("computes top and bottom edge resize respecting min/max bounds", () => {
    const extendedBottom = computeResizedRange({
      edge: "bottom",
      origStartMins: 600,
      origEndMins: 625,
      deltaPx: 42, // +30m
      hourHeight: 84,
      snapStepMins: 5,
      minDurationMins: 1,
      maxDurationMins: 720,
    });
    expect(extendedBottom).toMatchObject({ startMins: 600, endMins: 655 });

    const shrunkTop = computeResizedRange({
      edge: "top",
      origStartMins: 600,
      origEndMins: 625,
      deltaPx: 200, // attempt past end
      hourHeight: 84,
      snapStepMins: 5,
      minDurationMins: 5,
      maxDurationMins: 720,
    });
    expect(shrunkTop).toMatchObject({ startMins: 620, endMins: 625 });
  });

  it("computes drag-to-create ranges downward and upward", () => {
    expect(
      computeDragCreateRange({
        anchorMins: 542,
        currentMins: 598,
        snapStepMins: 5,
      }),
    ).toEqual({ startMins: 540, endMins: 600 });

    // Upward drag with minimum duration enforcement
    expect(
      computeDragCreateRange({
        anchorMins: 600,
        currentMins: 595,
        snapStepMins: 5,
        minDurationMins: 15,
      }),
    ).toEqual({ startMins: 585, endMins: 600 });
  });

  it("formats labels and local timestamps cleanly", () => {
    expect(formatHmFromMins(95)).toBe("01:35");
    expect(formatDurationShort(75)).toBe("1h 15m");
    expect(formatDeltaLabel(15)).toBe("+15m");
    expect(formatDeltaLabel(-10)).toBe("-10m");
    expect(formatDeltaLabel(0)).toBe("0m");

    const dayStart = new Date(2026, 11, 15, 0, 0, 0, 0).getTime();
    const nineThirty = minsToLocalTimestampMs(dayStart, 570);
    const d = new Date(nineThirty);
    expect(d.getHours()).toBe(9);
    expect(d.getMinutes()).toBe(30);
  });

  it("applies magnetic snap to neighbor edges and computes duplicate start", () => {
    expect(applyMagneticSnap(568, [570, 630], 3)).toEqual({
      snappedMins: 570,
      snappedToEdge: 570,
    });
    expect(applyMagneticSnap(560, [570, 630], 3)).toEqual({
      snappedMins: 560,
      snappedToEdge: null,
    });

    const movedWithMagnet = computeMovedRange({
      origStartMins: 540,
      origEndMins: 565,
      deltaPx: 39, // ~+28m -> 568 -> snapped to 570
      hourHeight: 84,
      snapStepMins: 5,
      neighborEdgesMins: [570],
      magneticThresholdMins: 3,
    });
    expect(movedWithMagnet).toEqual({
      startMins: 570,
      endMins: 595,
      snappedEdgeMins: 570,
    });

    expect(computeDuplicatedStartMins(540, 565)).toBe(565);
    expect(computeDuplicatedStartMins(1410, 1435)).toBe(1385);

    const encoded = encodeTaskDragPayload({
      taskId: "t-1",
      title: "Focus task",
      categoryId: "cat-1",
      colorHex: "#DF4848",
      estimatedMins: 45,
    });
    expect(decodeTaskDragPayload(encoded)).toEqual({
      taskId: "t-1",
      title: "Focus task",
      categoryId: "cat-1",
      colorHex: "#DF4848",
      estimatedMins: 45,
    });
    expect(decodeTaskDragPayload("invalid-json")).toBeNull();
  });

  it("finds compatible prev and next merge candidates within gap", () => {
    const base = new Date(2026, 11, 15, 9, 0, 0, 0).getTime();
    const makeItem = (
      id: string,
      startMins: number,
      durMins: number,
      kind: "focus" | "short_break" = "focus",
    ) => ({
      session: {
        id,
        kind,
        category_id: null,
        task_id: null,
        intention: id,
        notes: "",
        focus_rating: null,
        planned_duration_ms: durMins * 60_000,
        actual_duration_ms: durMins * 60_000,
        paused_duration_ms: 0,
        status: "completed" as const,
        started_at_ms: base + startMins * 60_000,
        ended_at_ms: base + (startMins + durMins) * 60_000,
        updated_at_ms: base,
        deleted_at_ms: null,
      },
      category_name: null,
      category_color_hex: null,
    });

    const target = makeItem("mid", 60, 25);
    const prevOk = makeItem("prev", 20, 25); // gap 15m
    const nextOk = makeItem("next", 95, 25); // gap 10m
    const breakSkip = makeItem("brk", 85, 5, "short_break");

    const res = findMergeCandidates(target, [prevOk, target, breakSkip, nextOk]);
    expect(res.prev?.session.id).toBe("prev");
    expect(res.next?.session.id).toBe("next");
  });

  it("never duplicates a candidate with identical started_at_ms in prev and next", () => {
    const base = new Date(2026, 11, 15, 9, 0, 0, 0).getTime();
    const makeItem = (id: string, durMins: number) => ({
      session: {
        id,
        kind: "focus" as const,
        category_id: null,
        task_id: null,
        intention: id,
        notes: "",
        focus_rating: null,
        planned_duration_ms: durMins * 60_000,
        actual_duration_ms: durMins * 60_000,
        paused_duration_ms: 0,
        status: "completed" as const,
        started_at_ms: base,
        ended_at_ms: base + durMins * 60_000,
        updated_at_ms: base,
        deleted_at_ms: null,
      },
      category_name: null,
      category_color_hex: null,
    });

    const a = makeItem("ses-a", 25);
    const b = makeItem("ses-b", 35);
    const res = findMergeCandidates(a, [a, b]);
    expect(res.prev).toBeNull();
    expect(res.next?.session.id).toBe("ses-b");
  });
});
