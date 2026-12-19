import { beforeEach, describe, expect, it } from "vitest";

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
});
