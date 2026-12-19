import { useEffect } from "react";
import {
  ArrowRight,
  CheckCircle2,
  ListTodo,
  Pin,
  Sun,
  Sunset,
  X,
} from "lucide-react";

import { useI18n } from "../lib/i18n";
import {
  formatLocalIsoDate,
  usePomodorumStore,
} from "../store/usePomodorumStore";

export type RitualMode = "startup" | "shutdown";

interface DailyRitualModalProps {
  mode: RitualMode;
  onClose: () => void;
}

function nextIsoDay(isoDate: string): string {
  const [y, m, d] = isoDate.split("-").map(Number);
  return formatLocalIsoDate(new Date(y, (m || 1) - 1, (d || 1) + 1).getTime());
}

export function DailyRitualModal({ mode, onClose }: DailyRitualModalProps) {
  const selectedAgendaDate = usePomodorumStore((s) => s.selectedAgendaDate);
  const tasks = usePomodorumStore((s) => s.tasks);
  const agendaItems = usePomodorumStore((s) => s.agendaItems);
  const timeBudget = usePomodorumStore((s) => s.timeBudget);
  const todaySummary = usePomodorumStore((s) => s.todaySummary);
  const preferences = usePomodorumStore((s) => s.preferences);

  const pinTaskForDate = usePomodorumStore((s) => s.pinTaskForDate);
  const promoteAgendaItemToTask = usePomodorumStore(
    (s) => s.promoteAgendaItemToTask,
  );
  const snoozeAgendaItem = usePomodorumStore((s) => s.snoozeAgendaItem);
  const dismissAgendaItem = usePomodorumStore((s) => s.dismissAgendaItem);

  const { t } = useI18n();

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose]);

  const activeTasks = tasks.filter(
    (tw) =>
      tw.task.deleted_at_ms === null &&
      (tw.task.status === "todo" || tw.task.status === "in_progress"),
  );
  const pinnedIds = new Set(
    activeTasks
      .filter((tw) => tw.task.pinned_for_date === selectedAgendaDate)
      .map((tw) => tw.task.id),
  );
  const pendingItems = agendaItems.filter((i) => i.triage_status === "pending");
  const tomorrowIso = nextIsoDay(selectedAgendaDate);

  const togglePin = async (taskId: string) => {
    if (pinnedIds.has(taskId)) {
      await pinTaskForDate(taskId, null);
    } else if (pinnedIds.size < 3) {
      await pinTaskForDate(taskId, selectedAgendaDate);
    }
  };

  const rolloverAllPending = async () => {
    for (const item of pendingItems) {
      await snoozeAgendaItem(item.id, tomorrowIso);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 px-4 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-label={
        mode === "startup" ? t("ritual.startupTitle") : t("ritual.shutdownTitle")
      }
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="w-full max-w-lg rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-5 shadow-2xl">
        <div className="flex items-start justify-between gap-3">
          <div className="flex items-center gap-2.5">
            {mode === "startup" ? (
              <Sun className="h-5 w-5 text-[var(--accent-warn)]" />
            ) : (
              <Sunset className="h-5 w-5 text-[var(--accent-focus)]" />
            )}
            <div>
              <h2 className="text-base font-semibold text-[var(--text-primary)]">
                {mode === "startup"
                  ? t("ritual.startupTitle")
                  : t("ritual.shutdownTitle")}
              </h2>
              <p className="text-xs text-[var(--text-secondary)]">
                {mode === "startup"
                  ? t("ritual.startupDesc")
                  : t("ritual.shutdownDesc")}
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label={t("common.close")}
            className="rounded-lg p-1 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {mode === "startup" ? (
          <div className="mt-4 space-y-4">
            {timeBudget && (
              <div className="tabular-nums rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)]/60 px-3.5 py-2.5 text-xs text-[var(--text-primary)]">
                {t("agenda.budgetFree", {
                  free: `${Math.floor(timeBudget.available_focus_mins / 60)}h ${timeBudget.available_focus_mins % 60}m`,
                  workday: `${Math.floor(timeBudget.workday_mins / 60)}h ${timeBudget.workday_mins % 60}m`,
                })}{" "}
                ·{" "}
                {t("agenda.budgetPlanned", {
                  mins: timeBudget.planned_tasks_mins,
                })}
              </div>
            )}

            <div className="space-y-2">
              <div className="text-xs font-semibold text-[var(--text-secondary)]">
                {t("ritual.selectTop3", { count: pinnedIds.size })}
              </div>
              {activeTasks.length === 0 ? (
                <p className="text-xs text-[var(--text-secondary)]">
                  {t("ritual.noTodoLeft")}
                </p>
              ) : (
                <div className="max-h-64 space-y-1.5 overflow-y-auto pr-1">
                  {activeTasks.map((tw) => {
                    const isPinned = pinnedIds.has(tw.task.id);
                    const disabled = !isPinned && pinnedIds.size >= 3;
                    return (
                      <button
                        key={tw.task.id}
                        type="button"
                        disabled={disabled}
                        onClick={() => void togglePin(tw.task.id)}
                        className={`flex w-full items-center justify-between gap-2 rounded-xl border px-3 py-2 text-left text-xs transition ${
                          isPinned
                            ? "border-[var(--accent-focus)] bg-[var(--accent-focus)]/10 text-[var(--text-primary)]"
                            : "border-[var(--border-subtle)] bg-[var(--bg-elevated)]/40 text-[var(--text-primary)] hover:bg-[var(--bg-elevated)] disabled:opacity-45"
                        }`}
                      >
                        <div className="flex min-w-0 items-center gap-2">
                          <Pin
                            className={`h-3.5 w-3.5 shrink-0 ${
                              isPinned
                                ? "text-[var(--accent-focus)]"
                                : "text-[var(--text-secondary)]"
                            }`}
                          />
                          <span className="truncate font-medium">
                            {tw.task.title}
                          </span>
                        </div>
                        {tw.task.estimated_mins && (
                          <span className="tabular-nums shrink-0 text-[11px] text-[var(--text-secondary)]">
                            {tw.task.estimated_mins}m
                          </span>
                        )}
                      </button>
                    );
                  })}
                </div>
              )}
            </div>
          </div>
        ) : (
          <div className="mt-4 space-y-4">
            <div className="tabular-nums flex items-center gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)]/60 px-3.5 py-2.5 text-xs text-[var(--text-primary)]">
              <CheckCircle2 className="h-4 w-4 shrink-0 text-[var(--accent-ok)]" />
              <span>
                {t("ritual.todaySummary", {
                  sessions: todaySummary.completed_focus_sessions,
                  mins: Math.round(todaySummary.total_focus_ms / 60_000),
                  goal: preferences?.daily_goal_sessions ?? 8,
                })}
              </span>
            </div>

            {pendingItems.length === 0 ? (
              <p className="text-xs text-[var(--text-secondary)]">
                {t("ritual.allClean")}
              </p>
            ) : (
              <div className="space-y-2">
                <div className="flex items-center justify-between">
                  <span className="text-xs font-semibold text-[var(--text-secondary)]">
                    {t("ritual.pendingCount", { count: pendingItems.length })}
                  </span>
                  <button
                    type="button"
                    onClick={() => void rolloverAllPending()}
                    className="inline-flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-primary)] hover:border-[var(--accent-focus)]"
                  >
                    <ArrowRight className="h-3 w-3" />
                    {t("ritual.rolloverBtn")}
                  </button>
                </div>
                <div className="max-h-56 space-y-1.5 overflow-y-auto pr-1">
                  {pendingItems.map((item) => (
                    <div
                      key={item.id}
                      className="flex items-center justify-between gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)]/40 px-3 py-2 text-xs"
                    >
                      <span className="truncate text-[var(--text-primary)]">
                        {item.raw_text}
                      </span>
                      <div className="flex shrink-0 items-center gap-1.5">
                        <button
                          type="button"
                          onClick={() =>
                            void promoteAgendaItemToTask({
                              item_id: item.id,
                              category_id: null,
                              priority: "medium",
                              estimated_mins: 25,
                              due_at_ms: null,
                              pinned_for_date: null,
                            })
                          }
                          className="inline-flex items-center gap-1 rounded px-2 py-0.5 text-[11px] font-medium text-[var(--accent-focus)] hover:bg-[var(--bg-elevated)]"
                        >
                          <ListTodo className="h-3 w-3" />
                          {t("agenda.toTodo")}
                        </button>
                        <button
                          type="button"
                          onClick={() =>
                            void snoozeAgendaItem(item.id, tomorrowIso)
                          }
                          className="rounded px-2 py-0.5 text-[11px] text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
                        >
                          {t("agenda.tomorrow")}
                        </button>
                        <button
                          type="button"
                          onClick={() => void dismissAgendaItem(item.id)}
                          className="rounded px-2 py-0.5 text-[11px] text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
                        >
                          {t("agenda.dismiss")}
                        </button>
                      </div>
                    </div>
                  ))}
                </div>
              </div>
            )}
          </div>
        )}

        <div className="mt-5 flex justify-end">
          <button
            type="button"
            onClick={onClose}
            className="h-9 rounded-xl bg-[var(--accent-focus)] px-4 text-xs font-semibold text-white hover:brightness-110"
          >
            {t("common.close")}
          </button>
        </div>
      </div>
    </div>
  );
}
