import { describe, expect, it, vi } from "vitest";

import {
  buildSessionsCsv,
  buildSessionsJson,
  exportSessionsAsCsv,
  exportSessionsAsJson,
  saveTextFile,
} from "./export";
import type { SessionHistoryItem } from "./types";

const SAMPLE_ITEMS: SessionHistoryItem[] = [
  {
    session: {
      id: "ses-1",
      kind: "focus",
      status: "completed",
      category_id: "cat-1",
      task_id: "task-1",
      intention: 'Write "clean" code',
      notes: "All good",
      planned_duration_ms: 1_500_000,
      actual_duration_ms: 1_500_000,
      paused_duration_ms: 60_000,
      started_at_ms: 1_797_292_800_000,
      ended_at_ms: 1_797_294_360_000,
      focus_rating: "focused",
      updated_at_ms: 1_797_294_360_000,
      deleted_at_ms: null,
    },
    category_name: "Deep Work",
    category_color_hex: "#DF4848",
    task_title: "Fix export",
  },
];

describe("export helpers", () => {
  it("builds valid escaped CSV and JSON payloads", () => {
    const csv = buildSessionsCsv(SAMPLE_ITEMS);
    expect(csv).toContain('"Write ""clean"" code"');
    expect(csv).toContain('"fullFocus"');
    expect(csv).toContain('"Fix export"');

    const parsed = JSON.parse(buildSessionsJson(SAMPLE_ITEMS)) as Array<{
      title: string;
      type: string;
      durationSecond: number;
    }>;
    expect(parsed).toHaveLength(1);
    expect(parsed[0]?.type).toBe("fullFocus");
    expect(parsed[0]?.durationSecond).toBe(1500);
  });

  it("uses nativeSave when available and returns null when cancelled", async () => {
    const nativeSave = vi.fn().mockResolvedValue("/Users/demo/export.csv");
    const saved = await exportSessionsAsCsv(SAMPLE_ITEMS, nativeSave);
    expect(saved).toBe("/Users/demo/export.csv");
    expect(nativeSave).toHaveBeenCalledWith(
      expect.stringMatching(/^pomodorum-export-\d{4}-\d{2}-\d{2}\.csv$/),
      expect.stringContaining("Name,Category"),
      "csv",
    );

    const cancelledSave = vi.fn().mockResolvedValue(null);
    const res = await exportSessionsAsJson(SAMPLE_ITEMS, cancelledSave);
    expect(res).toBeNull();
  });

  it("falls back to Blob download in browser mode", async () => {
    const origCreate = URL.createObjectURL;
    const origRevoke = URL.revokeObjectURL;
    const createUrl = vi.fn().mockReturnValue("blob:mock");
    const revokeUrl = vi.fn();
    Object.defineProperty(URL, "createObjectURL", {
      value: createUrl,
      configurable: true,
      writable: true,
    });
    Object.defineProperty(URL, "revokeObjectURL", {
      value: revokeUrl,
      configurable: true,
      writable: true,
    });
    const clickSpy = vi
      .spyOn(HTMLAnchorElement.prototype, "click")
      .mockImplementation(() => {});

    try {
      const out = await saveTextFile(
        "demo.json",
        '{"ok":true}',
        "application/json",
        "json",
      );
      expect(out).toBe("demo.json");
      expect(createUrl).toHaveBeenCalledTimes(1);
      expect(clickSpy).toHaveBeenCalledTimes(1);
      expect(revokeUrl).toHaveBeenCalledWith("blob:mock");
    } finally {
      Object.defineProperty(URL, "createObjectURL", {
        value: origCreate,
        configurable: true,
        writable: true,
      });
      Object.defineProperty(URL, "revokeObjectURL", {
        value: origRevoke,
        configurable: true,
        writable: true,
      });
      clickSpy.mockRestore();
    }
  });
});
