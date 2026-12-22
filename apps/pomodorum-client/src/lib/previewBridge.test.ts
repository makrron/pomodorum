import { beforeEach, describe, expect, it, vi } from "vitest";

import { BrowserPreviewBridge } from "./previewBridge";

describe("BrowserPreviewBridge localStorage persistence", () => {
  beforeEach(() => {
    window.localStorage.clear();
  });

  it("persists calendar accounts, preferences, and manual sessions across reloads without storing secrets", async () => {
    const bridge1 = new BrowserPreviewBridge();

    await bridge1.saveCalendarAccount({
      id: null,
      provider: "cal_dav",
      display_name: "Mi CalDAV",
      endpoint_url: "https://my-server.local:5232/demo/cal",
      calendar_href: null,
      username: "demo",
      secret: "super-secret-app-password",
      color_hex: "#3DA68A",
      read_enabled: true,
      write_target: true,
    });

    const prefs = await bridge1.getPreferences();
    await bridge1.updatePreferences({
      ...prefs,
      calendar_auto_export_focus: true,
      language: "en",
    });

    await bridge1.logManualSession({
      category_id: "cat-session",
      intention: "Sesión persistida",
      notes: "Sobrevive a F5",
      started_at_ms: Date.now() - 1_500_000,
      duration_mins: 25,
      rating: "focused",
    });

    const rawStorage = window.localStorage.getItem("pomodorum_preview_state_v1") ?? "";
    expect(rawStorage).not.toContain("super-secret-app-password");

    // Simular recarga (F5) con nueva instancia
    const bridge2 = new BrowserPreviewBridge();
    const accounts = await bridge2.listCalendarAccounts();
    expect(accounts.some((a) => a.display_name === "Mi CalDAV" && a.write_target)).toBe(true);

    const reloadedPrefs = await bridge2.getPreferences();
    expect(reloadedPrefs.calendar_auto_export_focus).toBe(true);
    expect(reloadedPrefs.language).toBe("en");

    const now = Date.now();
    const sessions = await bridge2.sessionsInRange(now - 86_400_000, now + 86_400_000);
    expect(sessions.some((s) => s.session.intention === "Sesión persistida")).toBe(true);
  });

  it("links tasks to focus sessions, completes on reflection, and feeds analytics breakdown", async () => {
    const bridge = new BrowserPreviewBridge();
    const task = await bridge.saveTask({
      id: null,
      title: "Preparar release Fase 3",
      description: "Validar flujo completo",
      category_id: "cat-session",
      status: "todo",
      priority: "high",
      estimated_mins: 50,
      due_at_ms: null,
    });

    const snap = await bridge.startFocus({
      category_id: null,
      task_id: task.id,
      intention: "",
      duration_mins_override: 25,
      skip_breathing: true,
    });
    expect(snap.task_id).toBe(task.id);
    expect(snap.intention).toBe("Preparar release Fase 3");

    const reflecting = await bridge.completeEarly();
    expect(reflecting.phase).toBe("reflecting");

    await bridge.saveReflection({
      session_id: reflecting.session_id!,
      focus_score: 5,
      mood: "focused",
      rating: "focused",
      notes: "Hecho",
      start_break: false,
      complete_task: true,
    });

    const tasks = await bridge.listTasks();
    const saved = tasks.find((t) => t.task.id === task.id);
    expect(saved?.task.status).toBe("done");
    expect(saved?.session_count).toBe(1);

    const now = Date.now();
    const report = await bridge.analyticsReport(now - 86_400_000, now + 86_400_000);
    expect(report.task_breakdown?.some((tb) => tb.task_id === task.id)).toBe(true);
    expect(
      report.sessions.some(
        (s) => s.session.task_id === task.id && s.task_title === "Preparar release Fase 3",
      ),
    ).toBe(true);
  });

  it("applies 1-click block packs by category scope and discovers apps", async () => {
    const bridge = new BrowserPreviewBridge();

    const packs = await bridge.listBlockPacks();
    expect(packs).toHaveLength(4);

    const apps = await bridge.discoverInstalledApps();
    expect(apps.some((a) => a.process_name === "slack")).toBe(true);

    const afterEnable = await bridge.applyBlockPack("news", true, "cat-learn");
    const newsRules = afterEnable.filter(
      (r) => r.category_id === "cat-learn" && r.rule_type === "website",
    );
    expect(newsRules.length).toBe(5);

    // Idempotente si se vuelve a aplicar
    const afterIdem = await bridge.applyBlockPack("news", true, "cat-learn");
    expect(afterIdem.length).toBe(afterEnable.length);

    // Desactivar en esa categoría no borra las reglas globales iniciales
    const afterDisable = await bridge.applyBlockPack("news", false, "cat-learn");
    expect(afterDisable.some((r) => r.category_id === "cat-learn")).toBe(false);
    expect(afterDisable.some((r) => r.pattern === "x.com" && r.category_id === null)).toBe(true);
  });

  it("handles test notifications and generates unpadded P2P pair codes", async () => {
    const bridge = new BrowserPreviewBridge();
    const closeSpy = vi.fn();
    const focusSpy = vi.spyOn(window, "focus").mockImplementation(() => {});
    const created: Array<{ onclick: (() => void) | null }> = [];

    class FakeNotification {
      static permission = "granted";
      onclick: (() => void) | null = null;
      close = closeSpy;
      constructor(_title: string, _opts?: NotificationOptions) {
        created.push(this);
      }
    }

    const originalNotification = window.Notification;
    Object.defineProperty(window, "Notification", {
      value: FakeNotification,
      configurable: true,
      writable: true,
    });

    try {
      await bridge.sendTestNotification();
      expect(created).toHaveLength(1);
      created[0]?.onclick?.();
      expect(focusSpy).toHaveBeenCalledTimes(1);
      expect(closeSpy).toHaveBeenCalledTimes(1);
    } finally {
      Object.defineProperty(window, "Notification", {
        value: originalNotification,
        configurable: true,
        writable: true,
      });
      focusSpy.mockRestore();
    }

    const pair = await bridge.generateP2pPairCode("192.168.10.50");
    expect(pair.uri.startsWith("pomodorum-pair://v1/")).toBe(true);
    expect(pair.uri.endsWith("=")).toBe(false);

    const ppf = JSON.stringify({
      schema: "pomodorum.plan/v1",
      meta: {
        title: "Multi-day plan",
        anchor_date: "2026-12-22",
      },
      events: [
        {
          title: "Later event",
          starts_at: "2026-12-24T10:00:00Z",
          ends_at: "2026-12-24T11:00:00Z",
        },
        {
          title: "Earlier event",
          starts_at: "2026-12-23T09:00:00Z",
          ends_at: "2026-12-23T10:00:00Z",
        },
      ],
    });
    const preview = await bridge.previewPlanImport({
      raw_json: ppf,
      anchor_date_override: "2026-12-22",
      conflict_policy: "skip",
      default_timezone: "UTC",
    });
    expect(preview.day_budgets.map((d) => d.agenda_date)).toEqual([
      "2026-12-23",
      "2026-12-24",
    ]);

    const logged = await bridge.logManualSession({
      category_id: "cat-session",
      intention: "Base session",
      notes: "",
      started_at_ms: Date.now() - 3_600_000,
      duration_mins: 40,
      rating: "focused",
    });
    const dup = await bridge.duplicateSession({
      session_id: logged.id,
      started_at_ms: logged.started_at_ms + 3_600_000,
    });
    expect(dup.id).not.toBe(logged.id);
    const split = await bridge.splitSession({
      session_id: logged.id,
      split_at_ms: logged.started_at_ms + 1_200_000,
    });
    expect(split.second.id).not.toBe(logged.id);
    const rotated = await bridge.rotateExtensionBridgeToken();
    expect(rotated.token?.startsWith("preview-ext-token-")).toBe(true);
  });
});
