import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import {
  formatLocalIsoDate,
  startOfTodayLocalMs,
  usePomodorumStore,
} from "./usePomodorumStore";

describe("usePomodorumStore midnight rollover", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("advances calendar and agenda dates on midnight rollover when viewing today", async () => {
    vi.setSystemTime(new Date(2026, 11, 22, 23, 59, 0));
    const dec22Ms = startOfTodayLocalMs();
    const dec22Iso = formatLocalIsoDate(dec22Ms);
    const refreshMock = vi.fn().mockResolvedValue(undefined);

    usePomodorumStore.setState({
      initialized: true,
      selectedCalendarDayMs: dec22Ms,
      selectedAgendaDate: dec22Iso,
      lastKnownTodayMs: dec22Ms,
      lastKnownTodayIso: dec22Iso,
      refreshWorkspaceData: refreshMock,
    });

    // Same day -> no rollover
    const unchanged = await usePomodorumStore.getState().checkDayRollover();
    expect(unchanged).toBe(false);
    expect(refreshMock).not.toHaveBeenCalled();

    // Cross midnight to Dec 23
    vi.setSystemTime(new Date(2026, 11, 23, 0, 2, 0));
    const dec23Ms = startOfTodayLocalMs();
    const dec23Iso = formatLocalIsoDate(dec23Ms);

    const rolled = await usePomodorumStore.getState().checkDayRollover();
    expect(rolled).toBe(true);
    expect(usePomodorumStore.getState().selectedCalendarDayMs).toBe(dec23Ms);
    expect(usePomodorumStore.getState().selectedAgendaDate).toBe(dec23Iso);
    expect(usePomodorumStore.getState().lastKnownTodayMs).toBe(dec23Ms);
    expect(usePomodorumStore.getState().lastKnownTodayIso).toBe(dec23Iso);
    expect(refreshMock).toHaveBeenCalledTimes(1);
  });

  it("preserves manually selected past day when midnight rollover happens", async () => {
    vi.setSystemTime(new Date(2026, 11, 22, 23, 59, 0));
    const dec22Ms = startOfTodayLocalMs();
    const dec22Iso = formatLocalIsoDate(dec22Ms);
    const pastDayMs = new Date(2026, 11, 15, 0, 0, 0).getTime();
    const pastDayIso = "2026-12-15";
    const refreshMock = vi.fn().mockResolvedValue(undefined);

    usePomodorumStore.setState({
      initialized: true,
      selectedCalendarDayMs: pastDayMs,
      selectedAgendaDate: pastDayIso,
      lastKnownTodayMs: dec22Ms,
      lastKnownTodayIso: dec22Iso,
      refreshWorkspaceData: refreshMock,
    });

    vi.setSystemTime(new Date(2026, 11, 23, 0, 5, 0));
    const dec23Ms = startOfTodayLocalMs();
    const dec23Iso = formatLocalIsoDate(dec23Ms);

    const rolled = await usePomodorumStore.getState().checkDayRollover();
    expect(rolled).toBe(true);
    expect(usePomodorumStore.getState().selectedCalendarDayMs).toBe(pastDayMs);
    expect(usePomodorumStore.getState().selectedAgendaDate).toBe(pastDayIso);
    expect(usePomodorumStore.getState().lastKnownTodayMs).toBe(dec23Ms);
    expect(usePomodorumStore.getState().lastKnownTodayIso).toBe(dec23Iso);
    expect(refreshMock).toHaveBeenCalledTimes(1);
  });
});
