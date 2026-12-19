import { describe, expect, it, vi } from "vitest";

import { sessionAudio } from "./audio";
import { BrowserPreviewBridge } from "./previewBridge";
import type { PomodorumApi } from "./ipc";
import type { TimerSnapshot } from "./types";
import { usePomodorumStore } from "../store/usePomodorumStore";

function createTestApi(
  bridge: BrowserPreviewBridge,
  emitRef: { cb?: (snap: TimerSnapshot) => void },
): PomodorumApi {
  return {
    subscribeTimer: async (cb) => {
      emitRef.cb = cb;
      return () => {};
    },
    getSnapshot: () => bridge.getSnapshot(),
    startFocus: (p) => bridge.startFocus(p),
    startBreak: (m) => bridge.startBreak(m),
    skipBreathing: () => bridge.skipBreathing(),
    pause: () => bridge.pause(),
    resume: () => bridge.resume(),
    extend: (m) => bridge.extend(m),
    adjustDuration: (d) => bridge.adjustDuration(d),
    updateActiveNotes: (n) => bridge.updateActiveNotes(n),
    updateActiveDetails: (c, i) => bridge.updateActiveDetails(c, i),
    completeEarly: () => bridge.completeEarly(),
    abandon: () => bridge.abandon(),
    takeBreakFromOverflow: () => bridge.takeBreakFromOverflow(),
    finishSession: (s) => bridge.finishSession(s),
    saveReflection: (p) => bridge.saveReflection(p),
    skipBreak: () => bridge.skipBreak(),
    logManualSession: (p) => bridge.logManualSession(p),
    updateSession: (p) => bridge.updateSession(p),
    deleteSession: (id) => bridge.deleteSession(id),
    listCategories: () => bridge.listCategories(),
    createCategory: (n, c, d) => bridge.createCategory(n, c, d),
    updateCategory: (id, n, c, d) => bridge.updateCategory(id, n, c, d),
    archiveCategory: (id) => bridge.archiveCategory(id),
    listBlockRules: () => bridge.listBlockRules(),
    upsertBlockRule: (id, t, p, e, c) => bridge.upsertBlockRule(id, t, p, e, c),
    deleteBlockRule: (id) => bridge.deleteBlockRule(id),
    getPreferences: () => bridge.getPreferences(),
    updatePreferences: (p) => bridge.updatePreferences(p),
    todaySummary: () => bridge.todaySummary(),
    sessionsInRange: (s, e) => bridge.sessionsInRange(s, e),
    recentIntentions: (l) => bridge.recentIntentions(l),
    analyticsReport: (s, e) => bridge.analyticsReport(s, e),
    platformCapabilities: () => bridge.platformCapabilities(),
    listCalendarAccounts: () => bridge.listCalendarAccounts(),
    discoverSystemCalendars: () => bridge.discoverSystemCalendars(),
    saveCalendarAccount: (p) => bridge.saveCalendarAccount(p),
    deleteCalendarAccount: (id) => bridge.deleteCalendarAccount(id),
    syncCalendars: () => bridge.syncCalendars(),
    listExternalEvents: (s, e) => bridge.listExternalEvents(s, e),
    toggleMiniTimer: () => bridge.toggleMiniTimer(),
    focusMainWindow: () => bridge.focusMainWindow(),
    sendTestNotification: () => bridge.sendTestNotification(),
  };
}

describe("SessionAudioEngine & store sync", () => {
  it("stops active/previewing background sound immediately when set to none", () => {
    const stopSpy = vi.spyOn(sessionAudio, "stopBackground");
    sessionAudio.previewBackground("ticking");
    sessionAudio.setBackgroundSound("none", true);
    expect(stopSpy).toHaveBeenCalled();
    stopSpy.mockRestore();
  });

  it("stops background sound immediately when updatePreferences disables it or mutes", async () => {
    const bridge = new BrowserPreviewBridge();
    const emitRef: { cb?: (snap: TimerSnapshot) => void } = {};
    const api = createTestApi(bridge, emitRef);

    await usePomodorumStore.getState().initialize(api, { enableAudio: true });
    const stopSpy = vi.spyOn(sessionAudio, "stopBackground");

    const prefs = usePomodorumStore.getState().preferences!;
    await usePomodorumStore.getState().updatePreferences({
      ...prefs,
      background_sound: "none",
    });
    expect(stopSpy).toHaveBeenCalled();

    stopSpy.mockClear();
    await usePomodorumStore.getState().updatePreferences({
      ...prefs,
      background_sound: "rain",
      sound_enabled: false,
    });
    expect(stopSpy).toHaveBeenCalled();
    stopSpy.mockRestore();
  });

  it("never triggers audio cues or background sound when initialized with enableAudio: false", async () => {
    const bridge = new BrowserPreviewBridge();
    const emitRef: { cb?: (snap: TimerSnapshot) => void } = {};
    const api = createTestApi(bridge, emitRef);

    const bgSpy = vi.spyOn(sessionAudio, "setBackgroundSound");
    const cueSpy = vi.spyOn(sessionAudio, "playCue");

    await usePomodorumStore.getState().initialize(api, { enableAudio: false });
    bgSpy.mockClear();
    cueSpy.mockClear();

    const snap = await bridge.startFocus({
      category_id: null,
      intention: "Mini test",
      duration_mins_override: 25,
      skip_breathing: true,
    });
    emitRef.cb?.(snap);

    expect(bgSpy).not.toHaveBeenCalled();
    expect(cueSpy).not.toHaveBeenCalled();

    bgSpy.mockRestore();
    cueSpy.mockRestore();
    await usePomodorumStore.getState().initialize(api, { enableAudio: true });
  });
});
