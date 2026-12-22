import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { Suspense, lazy, useEffect } from "react";

import { AppShell } from "./components/AppShell";
import { BreathingOverlay } from "./components/BreathingOverlay";
import { FocusSplitView } from "./components/FocusSplitView";
import { IdleDetectedBanner } from "./components/IdleDetectedBanner";
import { MiniTimerWindow } from "./components/MiniTimerWindow";
import { ReminderBanner } from "./components/ReminderBanner";
import { useI18n } from "./lib/i18n";
import { isTauriRuntime } from "./lib/ipc";
import { usePomodorumStore } from "./store/usePomodorumStore";

const AgendaView = lazy(() =>
  import("./components/AgendaView").then((m) => ({ default: m.AgendaView })),
);
const CommandPaletteModal = lazy(() =>
  import("./components/CommandPaletteModal").then((m) => ({
    default: m.CommandPaletteModal,
  })),
);
const AnalyticsView = lazy(() =>
  import("./components/AnalyticsView").then((m) => ({
    default: m.AnalyticsView,
  })),
);
const CategoriesModal = lazy(() =>
  import("./components/CategoriesModal").then((m) => ({
    default: m.CategoriesModal,
  })),
);
const ImportPlanModal = lazy(() =>
  import("./components/ImportPlanModal").then((m) => ({
    default: m.ImportPlanModal,
  })),
);
const NotesPane = lazy(() =>
  import("./components/NotesPane").then((m) => ({ default: m.NotesPane })),
);
const QuickCaptureModal = lazy(() =>
  import("./components/QuickCaptureModal").then((m) => ({
    default: m.QuickCaptureModal,
  })),
);
const ReflectionModal = lazy(() =>
  import("./components/ReflectionModal").then((m) => ({
    default: m.ReflectionModal,
  })),
);
const SettingsView = lazy(() =>
  import("./components/SettingsView").then((m) => ({
    default: m.SettingsView,
  })),
);
const TasksPane = lazy(() =>
  import("./components/TasksPane").then((m) => ({ default: m.TasksPane })),
);

function detectMiniWindow(): boolean {
  if (typeof window === "undefined") {
    return false;
  }
  if (
    new URLSearchParams(window.location.search).get("window") === "mini" ||
    window.location.hash === "#mini"
  ) {
    return true;
  }
  if (isTauriRuntime()) {
    try {
      return getCurrentWebviewWindow().label === "mini";
    } catch {
      return false;
    }
  }
  return false;
}

export function App() {
  const initialize = usePomodorumStore((s) => s.initialize);
  const checkDayRollover = usePomodorumStore((s) => s.checkDayRollover);
  const activeView = usePomodorumStore((s) => s.activeView);
  const snapshot = usePomodorumStore((s) => s.snapshot);
  const categories = usePomodorumStore((s) => s.categories);
  const tasks = usePomodorumStore((s) => s.tasks);
  const selectedCategoryId = usePomodorumStore((s) => s.selectedCategoryId);
  const dialMode = usePomodorumStore((s) => s.dialMode);
  const selectedBreakMins = usePomodorumStore((s) => s.selectedBreakMins);
  const miniTimerOpen = usePomodorumStore((s) => s.miniTimerOpen);

  const skipBreathing = usePomodorumStore((s) => s.skipBreathing);
  const skipBreak = usePomodorumStore((s) => s.skipBreak);
  const abandon = usePomodorumStore((s) => s.abandon);
  const startFocus = usePomodorumStore((s) => s.startFocus);
  const startBreak = usePomodorumStore((s) => s.startBreak);
  const pause = usePomodorumStore((s) => s.pause);
  const resume = usePomodorumStore((s) => s.resume);
  const saveReflection = usePomodorumStore((s) => s.saveReflection);
  const error = usePomodorumStore((s) => s.error);
  const clearError = usePomodorumStore((s) => s.clearError);
  const recoveryNotice = usePomodorumStore((s) => s.recoveryNotice);
  const clearRecoveryNotice = usePomodorumStore((s) => s.clearRecoveryNotice);
  const setQuickCaptureOpen = usePomodorumStore((s) => s.setQuickCaptureOpen);
  const setCommandPaletteOpen = usePomodorumStore(
    (s) => s.setCommandPaletteOpen,
  );
  const { lang, t } = useI18n();

  useEffect(() => {
    document.documentElement.lang = lang;
  }, [lang]);

  const isMiniWindow = detectMiniWindow();

  useEffect(() => {
    let disposed = false;
    let cleanup: (() => void) | undefined;
    void initialize(undefined, {
      enableAudio: !isMiniWindow,
      lightweight: isMiniWindow,
    })
      .then((unlisten) => {
        if (disposed) {
          unlisten();
        } else {
          cleanup = unlisten;
        }
      })
      .catch((err: unknown) => {
        console.error("Failed to initialize Pomodorum store", err);
      });
    return () => {
      disposed = true;
      cleanup?.();
    };
  }, [initialize, isMiniWindow]);

  useEffect(() => {
    if (isMiniWindow) return;
    const triggerCheck = () => {
      void checkDayRollover();
    };
    const onVisibility = () => {
      if (document.visibilityState === "visible") {
        triggerCheck();
      }
    };
    const intervalId = window.setInterval(triggerCheck, 60_000);
    window.addEventListener("focus", triggerCheck);
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      window.clearInterval(intervalId);
      window.removeEventListener("focus", triggerCheck);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, [checkDayRollover, isMiniWindow]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const isTyping =
        target?.tagName === "INPUT" ||
        target?.tagName === "TEXTAREA" ||
        target?.tagName === "SELECT" ||
        target?.isContentEditable;

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setCommandPaletteOpen(!usePomodorumStore.getState().commandPaletteOpen);
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "j") {
        e.preventDefault();
        setQuickCaptureOpen(true);
        return;
      }

      if (e.key === "Escape") {
        if (snapshot.phase === "breathing") {
          void skipBreathing();
        } else if (
          snapshot.phase === "on_break" ||
          snapshot.phase === "break_overflow"
        ) {
          void skipBreak();
        }
      } else if (e.code === "Space" && !isTyping && activeView === "focus") {
        e.preventDefault();
        if (snapshot.phase === "idle") {
          if (dialMode === "break") {
            void startBreak(selectedBreakMins);
          } else {
            void startFocus(false);
          }
        } else if (snapshot.phase === "focusing") {
          void pause();
        } else if (snapshot.phase === "paused") {
          void resume();
        }
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    activeView,
    dialMode,
    pause,
    resume,
    selectedBreakMins,
    setCommandPaletteOpen,
    setQuickCaptureOpen,
    skipBreak,
    skipBreathing,
    snapshot.phase,
    startBreak,
    startFocus,
  ]);

  useEffect(() => {
    const p = snapshot.phase;
    if (p === "focusing" || p === "paused") {
      document.title = `${snapshot.formatted_remaining} · ${
        snapshot.intention || t("focus.defaultTitle")
      } — Pomodorum`;
    } else if (p === "focus_overflow") {
      document.title = `+${snapshot.formatted_remaining} · ${
        snapshot.intention || t("focus.defaultTitle")
      } — Pomodorum`;
    } else if (p === "on_break" || p === "break_overflow") {
      const prefix = p === "break_overflow" ? "+" : "";
      document.title = `${prefix}${snapshot.formatted_remaining} · ${t(
        "focus.breakLabel",
      )} — Pomodorum`;
    } else {
      document.title = "Pomodorum";
    }
  }, [
    snapshot.formatted_remaining,
    snapshot.intention,
    snapshot.phase,
    t,
  ]);

  const activeCategory =
    categories.find(
      (c) => c.id === (snapshot.category_id ?? selectedCategoryId),
    ) ?? null;
  const linkedTask =
    tasks.find((item) => item.task.id === snapshot.task_id) ?? null;
  const accentColor = activeCategory?.color_hex ?? "#DF4848";

  if (isMiniWindow) {
    return <MiniTimerWindow />;
  }

  return (
    <AppShell>
      {error && (
        <div
          role="alert"
          className="fixed top-4 right-4 z-50 flex items-center gap-3 rounded-xl border border-[var(--accent-focus)] bg-[var(--bg-surface)] px-4 py-2 text-xs text-[var(--text-primary)] shadow-md"
        >
          <span>{error}</span>
          <button
            type="button"
            onClick={clearError}
            className="font-semibold text-[var(--accent-focus)]"
          >
            {t("common.close")}
          </button>
        </div>
      )}

      {recoveryNotice && (
        <div
          role="status"
          className="mx-4 mt-3 flex flex-wrap items-center justify-between gap-3 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-4 py-2 text-xs text-[var(--text-primary)] shadow-sm"
        >
          <span>
            {recoveryNotice.resumed_session_id
              ? t("recovery.resumed")
              : t("recovery.finalized", {
                  count: recoveryNotice.finalized_expired_count,
                })}
          </span>
          <button
            type="button"
            onClick={clearRecoveryNotice}
            className="font-semibold text-[var(--accent-focus)]"
          >
            {t("common.close")}
          </button>
        </div>
      )}

      <Suspense fallback={<div className="h-full w-full bg-[var(--bg-canvas)]" />}>
        {activeView === "focus" && <FocusSplitView />}
        {activeView === "agenda" && <AgendaView />}
        {activeView === "tasks" && (
          <div className="mx-auto h-full max-w-4xl">
            <TasksPane />
          </div>
        )}
        {activeView === "analytics" && <AnalyticsView />}
        {activeView === "notes" && (
          <div className="mx-auto h-full max-w-3xl">
            <NotesPane />
          </div>
        )}
        {activeView === "settings" && <SettingsView />}

        <CategoriesModal />
        <QuickCaptureModal />
        <ImportPlanModal />
        <CommandPaletteModal />
      </Suspense>
      <ReminderBanner />
      <IdleDetectedBanner />

      {snapshot.phase === "breathing" && (
        <BreathingOverlay
          formattedRemaining={snapshot.formatted_remaining}
          remainingMs={snapshot.remaining_ms}
          breathingTotalMs={
            snapshot.breathing_duration_ms ??
            Math.max(snapshot.remaining_ms, 12_000)
          }
          intention={snapshot.intention}
          accentColor={accentColor}
          onSkip={() => void skipBreathing()}
          onCancel={() => void abandon()}
        />
      )}

      <Suspense fallback={null}>
        {snapshot.phase === "reflecting" && (
          <ReflectionModal
            intention={snapshot.intention}
            initialNotes={snapshot.notes}
            suggestedBreak={snapshot.suggested_break}
            linkedTask={linkedTask}
            onSubmit={(score, mood, rating, notes, startBreakAfter, completeTask) =>
              void saveReflection(
                score,
                mood,
                rating,
                notes,
                startBreakAfter,
                completeTask,
              )
            }
          />
        )}

        {!isTauriRuntime() && miniTimerOpen && (
          <MiniTimerWindow inAppFloating />
        )}
      </Suspense>
    </AppShell>
  );
}
