import { useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowDown,
  ArrowRight,
  ArrowUp,
  BarChart2,
  CheckCircle2,
  CheckSquare,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Circle,
  Download,
  Flame,
  History,
  Pencil,
  Plus,
  SlidersHorizontal,
  X,
  Zap,
} from "lucide-react";

import {
  buildDistributionBars,
  computeFocusStreak,
  computeMostDistractedSlot,
  computeMostFocusedSlot,
  computePercentDelta,
  computePeriodWindow,
  formatHm,
  formatHoursMinsLower,
  formatHoursMinsSpaced,
  slotI18nKey,
  type DistributionBar,
  type PeriodMode,
} from "../lib/analyticsHelpers";
import { exportSessionsAsCsv, exportSessionsAsJson } from "../lib/export";
import { useI18n } from "../lib/i18n";
import type { FocusRating, SessionHistoryItem } from "../lib/types";
import { useDismiss } from "../lib/useDismiss";
import {
  startOfTodayLocalMs,
  usePomodorumStore,
} from "../store/usePomodorumStore";
import { EditSessionModal } from "./EditSessionModal";
import { FocusRatingIcon } from "./FocusRatingIcon";
import { ManualSessionModal } from "./ManualSessionModal";
import { SessionLogView } from "./SessionLogView";
import { SessionSelect } from "./SessionSelect";

type AnalyticsViewTab = "overview" | "log";

function DeltaBadge({
  current,
  previous,
}: {
  current: number;
  previous: number | undefined;
}) {
  if (previous === undefined) return null;
  const delta = computePercentDelta(current, previous);
  if (!delta) return null;
  if (delta.direction === "flat") {
    return (
      <span className="tabular-nums text-[10px] font-semibold text-[var(--text-secondary)]">
        0% →
      </span>
    );
  }
  const isUp = delta.direction === "up";
  return (
    <span
      className={`tabular-nums inline-flex items-center gap-0.5 text-[10px] font-semibold ${
        isUp ? "text-emerald-400" : "text-[#DF4848]"
      }`}
    >
      {delta.pct}% {isUp ? "↑" : "↓"}
    </span>
  );
}

function localDayKey(ms: number): string {
  const d = new Date(ms);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

export function AnalyticsView() {
  const analyticsReport = usePomodorumStore((s) => s.analyticsReport);
  const previousAnalyticsReport = usePomodorumStore(
    (s) => s.previousAnalyticsReport,
  );
  const sessionLogSessions = usePomodorumStore((s) => s.sessionLogSessions);
  const categories = usePomodorumStore((s) => s.categories);
  const tasks = usePomodorumStore((s) => s.tasks);
  const loadAnalyticsRange = usePomodorumStore((s) => s.loadAnalyticsRange);
  const { locale, t } = useI18n();

  const [viewTab, setViewTab] = useState<AnalyticsViewTab>("overview");
  const [logSearch, setLogSearch] = useState("");
  const [logJumpTarget, setLogJumpTarget] = useState<{
    monthKey: string;
    dayKey: string;
  } | null>(null);
  const [period, setPeriod] = useState<PeriodMode>("month");
  const [offset, setOffset] = useState(0);
  const [selectedDayBarKey, setSelectedDayBarKey] = useState<string | null>(
    null,
  );
  const [showNotesOnly, setShowNotesOnly] = useState(false);
  const [ratingFilter, setRatingFilter] = useState<FocusRating | null>(null);
  const [categoryFilter, setCategoryFilter] = useState<string>("all");
  const [taskFilter, setTaskFilter] = useState<string>("all");
  const [filterOpen, setFilterOpen] = useState(false);
  const [exportOpen, setExportOpen] = useState(false);
  const [exportNotice, setExportNotice] = useState<{
    kind: "ok" | "err";
    text: string;
  } | null>(null);
  const [editingItem, setEditingItem] = useState<SessionHistoryItem | null>(
    null,
  );
  const [manualOpen, setManualOpen] = useState(false);
  const [hoveredBar, setHoveredBar] = useState<DistributionBar | null>(null);

  const exportRef = useRef<HTMLDivElement | null>(null);
  const filterRef = useRef<HTMLDivElement | null>(null);

  const runExport = async (kind: "csv" | "json") => {
    setExportOpen(false);
    setExportNotice(null);
    try {
      const saved =
        kind === "csv"
          ? await exportSessionsAsCsv(exportTargetSessions)
          : await exportSessionsAsJson(exportTargetSessions);
      if (saved) {
        setExportNotice({
          kind: "ok",
          text: t("analytics.exportSaved", { path: saved }),
        });
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setExportNotice({
        kind: "err",
        text: t("analytics.exportError", { error: msg }),
      });
    }
  };

  useDismiss(exportOpen, () => setExportOpen(false), exportRef);
  useDismiss(filterOpen, () => setFilterOpen(false), filterRef);

  const periodWindow = useMemo(
    () =>
      computePeriodWindow(period, offset, locale, {
        todayLabel: t("analytics.today"),
        weekLabel: t("analytics.week"),
        weekOffsetLabel: (o) => t("analytics.weekOffset", { offset: o }),
      }),
    [locale, offset, period, t],
  );

  useEffect(() => {
    setSelectedDayBarKey(null);
  }, [period, offset]);

  useEffect(() => {
    void loadAnalyticsRange(
      periodWindow.startMs,
      periodWindow.endMs,
      periodWindow.prevStartMs,
      periodWindow.prevEndMs,
    );
  }, [
    loadAnalyticsRange,
    periodWindow.endMs,
    periodWindow.prevEndMs,
    periodWindow.prevStartMs,
    periodWindow.startMs,
  ]);

  const report = analyticsReport;
  const prevReport = previousAnalyticsReport;

  const chartData = useMemo(
    () =>
      buildDistributionBars(
        period,
        periodWindow.startMs,
        periodWindow.endMs,
        report?.sessions ?? [],
        locale,
      ),
    [locale, period, periodWindow.endMs, periodWindow.startMs, report?.sessions],
  );

  const mostFocusedSlot = useMemo(() => {
    const raw =
      computeMostFocusedSlot(report?.sessions ?? []) ??
      report?.most_focused_slot ??
      null;
    const key = slotI18nKey(raw);
    return key ? t(key) : raw;
  }, [report?.most_focused_slot, report?.sessions, t]);

  const mostDistractedSlot = useMemo(() => {
    const raw = computeMostDistractedSlot(report?.sessions ?? []);
    const key = slotI18nKey(raw);
    return key ? t(key) : raw;
  }, [report?.sessions, t]);

  const streak = useMemo(
    () =>
      computeFocusStreak(
        sessionLogSessions.length > 0
          ? sessionLogSessions
          : (report?.sessions ?? []),
      ),
    [report?.sessions, sessionLogSessions],
  );

  const prevCategoryMap = useMemo(() => {
    const map = new Map<string, number>();
    for (const c of prevReport?.category_breakdown ?? []) {
      map.set(c.category_name, c.focus_ms);
    }
    return map;
  }, [prevReport?.category_breakdown]);

  const filteredSessions = useMemo(() => {
    if (!report) return [];
    return report.sessions.filter((item) => {
      if (
        selectedDayBarKey &&
        localDayKey(item.session.started_at_ms) !== selectedDayBarKey
      ) {
        return false;
      }
      if (showNotesOnly && !item.session.notes.trim()) return false;
      if (ratingFilter && item.session.focus_rating !== ratingFilter) {
        return false;
      }
      if (
        categoryFilter !== "all" &&
        (item.category_name ?? "Sin categoría") !== categoryFilter
      ) {
        return false;
      }
      if (taskFilter === "unassigned" && item.session.task_id) return false;
      if (
        taskFilter !== "all" &&
        taskFilter !== "unassigned" &&
        item.session.task_id !== taskFilter
      ) {
        return false;
      }
      return true;
    });
  }, [
    categoryFilter,
    ratingFilter,
    report,
    selectedDayBarKey,
    showNotesOnly,
    taskFilter,
  ]);

  const groupedByDay = useMemo(() => {
    const groups = new Map<
      string,
      { title: string; focusMs: number; items: SessionHistoryItem[] }
    >();
    for (const item of filteredSessions) {
      const d = new Date(item.session.started_at_ms);
      const dayKey = `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`;
      const title = d.toLocaleDateString(locale, {
        weekday: "long",
        month: "long",
        day: "numeric",
        year: "numeric",
      });
      const cur = groups.get(dayKey) ?? { title, focusMs: 0, items: [] };
      cur.items.push(item);
      if (
        item.session.kind === "focus" &&
        item.session.status === "completed"
      ) {
        cur.focusMs += item.session.actual_duration_ms;
      }
      groups.set(dayKey, cur);
    }
    return [...groups.values()];
  }, [filteredSessions, locale]);

  const focusBreakRatio = useMemo(() => {
    if (!report || report.total_break_ms === 0) return "—";
    return `${(report.total_focus_ms / report.total_break_ms).toFixed(1)}/1`;
  }, [report]);

  const activeFilterCount =
    (categoryFilter !== "all" ? 1 : 0) +
    (taskFilter !== "all" ? 1 : 0) +
    (ratingFilter !== null ? 1 : 0) +
    (showNotesOnly ? 1 : 0);

  const exportTargetSessions = useMemo(() => {
    if (viewTab === "log") {
      const q = logSearch.trim().toLowerCase();
      if (!q) return sessionLogSessions;
      return sessionLogSessions.filter((item) => {
        const s = item.session;
        return (
          s.intention.toLowerCase().includes(q) ||
          s.notes.toLowerCase().includes(q) ||
          (item.category_name ?? "").toLowerCase().includes(q) ||
          (item.task_title ?? "").toLowerCase().includes(q)
        );
      });
    }
    return filteredSessions;
  }, [filteredSessions, logSearch, sessionLogSessions, viewTab]);

  return (
    <div className="relative flex h-full w-full flex-col overflow-hidden bg-[var(--bg-canvas)]">
      {/* Barra superior unificada */}
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--border-subtle)] bg-[var(--bg-pane-right)] px-5 py-3">
        {/* Conmutador [Analíticas | Session Log] */}
        <div
          role="tablist"
          aria-label={t("nav.analytics")}
          className="inline-flex rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]/70 p-0.5"
        >
          <button
            type="button"
            role="tab"
            aria-selected={viewTab === "overview"}
            onClick={() => setViewTab("overview")}
            className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1 text-xs font-medium transition ${
              viewTab === "overview"
                ? "bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-xs"
                : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            }`}
          >
            <BarChart2 className="h-3.5 w-3.5" />
            {t("analytics.modeOverview")}
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={viewTab === "log"}
            onClick={() => setViewTab("log")}
            className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1 text-xs font-medium transition ${
              viewTab === "log"
                ? "bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-xs"
                : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            }`}
          >
            <History className="h-3.5 w-3.5" />
            {t("analytics.modeLog")}
          </button>
        </div>

        {/* Selector de periodo centrado en modo overview */}
        {viewTab === "overview" && (
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => setOffset((o) => o - 1)}
              aria-label={t("analytics.prevPeriod")}
              className="flex h-8 w-8 items-center justify-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            >
              <ChevronLeft className="h-4 w-4" />
            </button>

            <SessionSelect<PeriodMode>
              value={period}
              onChange={(next) => {
                setPeriod(next);
                setOffset(0);
              }}
              ariaLabel={t("analytics.selectPeriod")}
              align="left"
              buttonClassName="h-8 min-w-[155px] rounded-lg px-3 text-xs font-medium"
              menuClassName="min-w-[180px]"
              options={[
                { value: "today", label: t("analytics.today") },
                { value: "week", label: t("analytics.week") },
                {
                  value: "month",
                  label: t("analytics.month", { label: periodWindow.label }),
                },
              ]}
            />

            <button
              type="button"
              onClick={() => setOffset((o) => o + 1)}
              aria-label={t("analytics.nextPeriod")}
              className="flex h-8 w-8 items-center justify-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            >
              <ChevronRight className="h-4 w-4" />
            </button>
          </div>
        )}

        {/* Acciones: Añadir sesión manual + Menú de exportación */}
        <div className="flex items-center gap-2">
          {viewTab === "overview" && (
            <button
              type="button"
              onClick={() => setManualOpen(true)}
              aria-label={t("calendar.addManual")}
              title={t("calendar.addManual")}
              className="inline-flex h-8 w-8 items-center justify-center rounded-lg bg-[var(--accent-focus)] text-white shadow-xs transition hover:brightness-110"
            >
              <Plus className="h-4 w-4" />
            </button>
          )}
          <div ref={exportRef} className="relative">
            <button
              type="button"
              onClick={() => setExportOpen((v) => !v)}
              className="inline-flex h-8 items-center gap-1.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 text-xs font-medium text-[var(--text-primary)] hover:bg-[var(--bg-elevated)]"
            >
              <Download className="h-3.5 w-3.5" />
              {t("analytics.export")}
          </button>
          {exportOpen && (
            <div className="absolute right-0 z-30 mt-1.5 w-48 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-1 shadow-xl">
              {viewTab === "overview" && activeFilterCount > 0 && (
                <div className="px-3 py-1 text-[10px] font-medium text-[var(--text-secondary)]">
                  {t("analytics.exportFiltered", {
                    count: exportTargetSessions.length,
                  })}
                </div>
              )}
              <button
                type="button"
                onClick={() => void runExport("csv")}
                className="w-full rounded-lg px-3 py-1.5 text-left text-xs text-[var(--text-primary)] hover:bg-[var(--bg-elevated)]"
              >
                {t("analytics.exportCsv")}
              </button>
              <button
                type="button"
                onClick={() => void runExport("json")}
                className="w-full rounded-lg px-3 py-1.5 text-left text-xs text-[var(--text-primary)] hover:bg-[var(--bg-elevated)]"
              >
                {t("analytics.exportJson")}
              </button>
            </div>
          )}
          </div>
        </div>
      </div>

      {exportNotice && (
        <div
          role="status"
          className={`mx-6 mt-2 flex items-center justify-between gap-2 rounded-xl border px-3 py-2 text-xs ${
            exportNotice.kind === "ok"
              ? "border-emerald-500/40 bg-emerald-500/10 text-emerald-300"
              : "border-red-500/40 bg-red-500/10 text-red-300"
          }`}
        >
          <span className="truncate">{exportNotice.text}</span>
          <button
            type="button"
            onClick={() => setExportNotice(null)}
            className="shrink-0 font-semibold underline"
          >
            {t("common.close")}
          </button>
        </div>
      )}

      {viewTab === "log" ? (
        <SessionLogView
          searchQuery={logSearch}
          onSearchQueryChange={setLogSearch}
          initialMonthKey={logJumpTarget?.monthKey ?? null}
          initialDayKey={logJumpTarget?.dayKey ?? null}
        />
      ) : (
        <>
          {/* Cinta de 5 periodos estilo Session */}
          <div
            data-testid="analytics-period-ribbon"
            className="border-b border-[var(--border-subtle)] bg-[var(--bg-pane-right)]/60 px-5 py-2.5"
          >
            <div className="mx-auto grid max-w-3xl grid-cols-5 gap-2">
              {periodWindow.ribbonSlots.map((slot) => (
                <button
                  key={slot.offset}
                  type="button"
                  onClick={() => setOffset(slot.offset)}
                  className={`rounded-xl border px-3 py-2 text-left transition ${
                    slot.active
                      ? "border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-xs"
                      : "border-transparent bg-[var(--bg-surface)]/35 text-[var(--text-secondary)] hover:bg-[var(--bg-surface)]/70 hover:text-[var(--text-primary)]"
                  }`}
                >
                  <div className="text-[10px] opacity-80">{slot.topLabel}</div>
                  <div className="truncate text-xs font-semibold">
                    {slot.mainLabel}
                  </div>
                </button>
              ))}
            </div>
          </div>

          {/* Cuerpo 2 Columnas con scroll independiente en desktop */}
          <div className="grid min-h-0 flex-1 grid-cols-1 overflow-y-auto lg:grid-cols-[minmax(380px,1.08fr)_minmax(340px,1fr)] lg:overflow-hidden">
            {/* Columna Izquierda: KPIs + Gráficos + Tablas */}
            <div className="space-y-4 p-5 lg:overflow-y-auto">
              {/* Tarjeta de 6 KPIs con % delta */}
              <div className="grid grid-cols-3 gap-x-4 gap-y-5 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-5 text-center">
                <div>
                  <div className="min-h-[14px]">
                    <DeltaBadge
                      current={report?.total_focus_ms ?? 0}
                      previous={prevReport?.total_focus_ms}
                    />
                  </div>
                  <div className="tabular-nums text-lg font-semibold text-[var(--text-primary)]">
                    {formatHoursMinsLower(report?.total_focus_ms ?? 0)}
                  </div>
                  <div className="mt-0.5 text-[10px] font-medium tracking-wider text-[var(--text-secondary)] uppercase">
                    {t("analytics.totalFocus")}
                  </div>
                </div>

                <div>
                  <div className="min-h-[14px]">
                    <DeltaBadge
                      current={report?.avg_focus_per_day_ms ?? 0}
                      previous={prevReport?.avg_focus_per_day_ms}
                    />
                  </div>
                  <div className="tabular-nums text-lg font-semibold text-[var(--text-primary)]">
                    {formatHoursMinsLower(report?.avg_focus_per_day_ms ?? 0)}
                  </div>
                  <div className="mt-0.5 text-[10px] font-medium tracking-wider text-[var(--text-secondary)] uppercase">
                    {t("analytics.avgFocus")}
                  </div>
                </div>

                <div>
                  <div className="min-h-[14px]" />
                  <div className="text-lg font-semibold text-[var(--text-primary)]">
                    {mostFocusedSlot ?? "—"}
                  </div>
                  <div className="mt-0.5 text-[10px] font-medium tracking-wider text-[var(--text-secondary)] uppercase">
                    {t("analytics.mostFocused")}
                  </div>
                </div>

                <div>
                  <div className="min-h-[14px]">
                    <DeltaBadge
                      current={report?.total_break_ms ?? 0}
                      previous={prevReport?.total_break_ms}
                    />
                  </div>
                  <div className="tabular-nums text-lg font-semibold text-[var(--text-primary)]">
                    {formatHoursMinsLower(report?.total_break_ms ?? 0)}
                  </div>
                  <div className="mt-0.5 text-[10px] font-medium tracking-wider text-[var(--text-secondary)] uppercase">
                    {t("analytics.totalBreak")}
                  </div>
                </div>

                <div>
                  <div className="min-h-[14px]" />
                  <div className="tabular-nums text-lg font-semibold text-[var(--text-primary)]">
                    {focusBreakRatio}
                  </div>
                  <div className="mt-0.5 text-[10px] font-medium tracking-wider text-[var(--text-secondary)] uppercase">
                    {t("analytics.focusBreak")}
                  </div>
                </div>

                <div>
                  <div className="min-h-[14px]" />
                  <div className="text-lg font-semibold text-[var(--text-primary)]">
                    {mostDistractedSlot ?? "—"}
                  </div>
                  <div className="mt-0.5 text-[10px] font-medium tracking-wider text-[var(--text-secondary)] uppercase">
                    {t("analytics.mostDistracted")}
                  </div>
                </div>
              </div>

              {/* Pills de estado de foco estilo Session */}
              <div className="grid grid-cols-3 gap-2 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5 text-center">
                {(
                  [
                    {
                      id: "focused" as FocusRating,
                      label: t("rating.focused"),
                      count: report?.focused_count ?? 0,
                    },
                    {
                      id: "neutral" as FocusRating,
                      label: t("rating.neutral"),
                      count: report?.neutral_count ?? 0,
                    },
                    {
                      id: "distracted" as FocusRating,
                      label: t("rating.distracted"),
                      count: report?.distracted_count ?? 0,
                    },
                  ] as const
                ).map((item) => {
                  const active = ratingFilter === item.id;
                  return (
                    <button
                      key={item.id}
                      type="button"
                      onClick={() => setRatingFilter(active ? null : item.id)}
                      className={`rounded-xl py-2 transition ${
                        active
                          ? "bg-[var(--bg-elevated)] ring-1 ring-[var(--accent-focus)]/50"
                          : "hover:bg-[var(--bg-elevated)]/50"
                      }`}
                    >
                      <div className="flex items-center justify-center gap-1.5 text-base font-semibold">
                        {active ? (
                          <CheckCircle2 className="h-3.5 w-3.5 text-[var(--accent-focus)]" />
                        ) : (
                          <Circle className="h-3.5 w-3.5 text-[var(--text-secondary)]/70" />
                        )}
                        <span className="tabular-nums">{item.count}</span>
                        <FocusRatingIcon
                          rating={item.id}
                          className="h-5 w-5"
                        />
                      </div>
                      <div className="mt-0.5 text-xs text-[var(--text-secondary)]">
                        {item.label}
                      </div>
                    </button>
                  );
                })}
              </div>

              {/* Gráfico Daily Distribution mejorado */}
              <div className="relative rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-5">
                <div className="mb-3 flex items-center justify-between gap-2">
                  <div className="flex items-center gap-2">
                    <span className="tabular-nums text-[11px] text-[var(--text-secondary)]">
                      {report?.completed_focus_sessions ?? 0}{" "}
                      {t("analytics.sessions").toLowerCase()}
                    </span>
                    {streak.currentDays > 0 && (
                      <span className="tabular-nums inline-flex items-center gap-1 rounded-full bg-[var(--bg-elevated)] px-2 py-0.5 text-[10px] font-semibold text-[var(--accent-focus)]">
                        <Flame className="h-3 w-3" />
                        {t("analytics.streakLabel", {
                          days: streak.currentDays,
                        })}
                      </span>
                    )}
                  </div>
                  <span className="rounded-lg bg-[var(--bg-elevated)] px-3 py-1 text-xs font-medium text-[var(--text-primary)]">
                    {t("analytics.dailyDist")}
                  </span>
                </div>

                {report && report.sessions.length > 0 ? (
                  <div className="relative flex gap-2 pt-4">
                    {/* Área de barras apiladas con carriles verticales */}
                    <div className="relative flex h-44 flex-1 items-end gap-[3px] border-b border-[var(--border-subtle)] pb-1">
                      {/* Línea de promedio discontinua */}
                      {chartData.avgFocusMs > 0 && (
                        <div
                          className="pointer-events-none absolute right-0 left-0 z-10 flex items-center border-t border-dashed border-[var(--text-secondary)]/60"
                          style={{ bottom: `${chartData.avgRatioPct}%` }}
                        >
                          <span className="tabular-nums ml-auto -translate-y-1/2 rounded bg-[var(--bg-surface)] px-1.5 text-[10px] font-medium text-[var(--text-primary)]">
                            {formatHoursMinsSpaced(chartData.avgFocusMs)}{" "}
                            {t("analytics.averageLabel")}
                          </span>
                        </div>
                      )}

                      {chartData.bars.map((bar) => {
                        const breakPct =
                          chartData.maxAxisMs > 0
                            ? (bar.breakMs / chartData.maxAxisMs) * 100
                            : 0;
                        const canSelectDay =
                          period !== "today" && bar.totalMs > 0;
                        const barDayKey = localDayKey(bar.slotStartMs);
                        const isBarSelected =
                          canSelectDay && selectedDayBarKey === barDayKey;
                        return (
                          // biome-ignore lint/a11y/useAriaPropsSupportedByRole: role is "button" whenever aria-label is set
                          <div
                            key={bar.key}
                            role={canSelectDay ? "button" : undefined}
                            tabIndex={canSelectDay ? 0 : undefined}
                            aria-label={
                              canSelectDay ? bar.fullLabel : undefined
                            }
                            onClick={
                              canSelectDay
                                ? () =>
                                    setSelectedDayBarKey(
                                      isBarSelected ? null : barDayKey,
                                    )
                                : undefined
                            }
                            onKeyDown={
                              canSelectDay
                                ? (e) => {
                                    if (e.key === "Enter" || e.key === " ") {
                                      e.preventDefault();
                                      setSelectedDayBarKey(
                                        isBarSelected ? null : barDayKey,
                                      );
                                    }
                                  }
                                : undefined
                            }
                            onMouseEnter={() => setHoveredBar(bar)}
                            onMouseLeave={() => setHoveredBar(null)}
                            className={`group relative flex h-full min-w-0 flex-1 flex-col items-center justify-end ${
                              canSelectDay ? "cursor-pointer" : ""
                            }`}
                          >
                            {/* Carril vertical de fondo */}
                            <div
                              className={`flex h-full w-full max-w-[14px] flex-col justify-end overflow-hidden rounded-t-sm transition ${
                                isBarSelected
                                  ? "bg-[var(--bg-elevated)] ring-1 ring-[var(--accent-focus)]"
                                  : "bg-[var(--bg-elevated)]/40 group-hover:bg-[var(--bg-elevated)]/80"
                              }`}
                            >
                              {bar.segments.map((seg) => {
                                const segPct =
                                  (seg.ms / chartData.maxAxisMs) * 100;
                                return (
                                  <div
                                    key={`${seg.categoryName}-${seg.colorHex}`}
                                    className="w-full transition-all"
                                    style={{
                                      height: `${Math.max(2, segPct)}%`,
                                      backgroundColor: seg.colorHex,
                                    }}
                                  />
                                );
                              })}
                              {bar.breakMs > 0 && (
                                <div
                                  className="w-full bg-[var(--text-secondary)]/55"
                                  style={{
                                    height: `${Math.max(1.5, breakPct)}%`,
                                  }}
                                />
                              )}
                            </div>

                            {/* Etiqueta eje X */}
                            <span className="tabular-nums mt-1.5 h-3.5 text-[9px] text-[var(--text-secondary)]">
                              {bar.xLabel}
                            </span>

                            {/* Punto rojo bajo el día actual */}
                            {bar.isToday && (
                              <span className="mt-0.5 h-1.5 w-1.5 rounded-full bg-[var(--accent-focus)]" />
                            )}
                          </div>
                        );
                      })}
                    </div>

                    {/* Eje Y a la derecha como en Session */}
                    <div className="tabular-nums flex h-44 w-14 shrink-0 flex-col-reverse justify-between pb-5 text-right text-[10px] text-[var(--text-secondary)]">
                      {chartData.yTicks.map((tick) => (
                        <span key={tick.label}>{tick.label}</span>
                      ))}
                    </div>

                    {/* Tooltip de barra */}
                    {hoveredBar && hoveredBar.totalMs > 0 && (
                      <div
                        role="tooltip"
                        className="pointer-events-none absolute top-1 left-2 z-20 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]/95 px-3 py-2 text-[11px] shadow-lg backdrop-blur-xs"
                      >
                        <p className="font-semibold text-[var(--text-primary)]">
                          {hoveredBar.fullLabel}
                        </p>
                        <p className="tabular-nums text-[var(--text-secondary)]">
                          {formatHoursMinsSpaced(hoveredBar.totalFocusMs)}{" "}
                          {t("analytics.focusUpper").toLowerCase()}
                          {hoveredBar.breakMs > 0 &&
                            ` · ${formatHoursMinsSpaced(hoveredBar.breakMs)} ${t("analytics.restLabel").toLowerCase()}`}
                        </p>
                      </div>
                    )}
                  </div>
                ) : (
                  <p className="py-10 text-center text-xs text-[var(--text-secondary)]">
                    {t("analytics.empty")}
                  </p>
                )}
              </div>

              {/* Category Distribution estilo tabla Session */}
              <div className="rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-5">
                <div className="mb-3 flex justify-end">
                  <span className="rounded-lg bg-[var(--bg-elevated)] px-3 py-1 text-xs font-medium text-[var(--text-primary)]">
                    {t("analytics.categoryDist")}
                  </span>
                </div>

                {report && report.category_breakdown.length > 0 ? (
                  <div className="space-y-1.5 text-xs">
                    <div className="grid grid-cols-[1fr_54px_62px_74px] gap-2 px-2 pb-1 text-[10px] font-semibold tracking-wider text-[var(--text-secondary)] uppercase">
                      <span>{t("analytics.colCategory")}</span>
                      <span className="text-right">
                        {t("analytics.colRatio")}
                      </span>
                      <span className="text-right">
                        {t("analytics.colChange")}
                      </span>
                      <span className="text-right">
                        {t("analytics.colTimeSpent")}
                      </span>
                    </div>

                    {report.category_breakdown.map((cat) => {
                      const ratio =
                        report.total_focus_ms > 0
                          ? Math.round(
                              (cat.focus_ms / report.total_focus_ms) * 100,
                            )
                          : 0;
                      const prevMs = prevCategoryMap.get(cat.category_name);
                      const active = categoryFilter === cat.category_name;
                      return (
                        <button
                          key={cat.category_name}
                          type="button"
                          onClick={() =>
                            setCategoryFilter(
                              active ? "all" : cat.category_name,
                            )
                          }
                          className={`grid w-full grid-cols-[1fr_54px_62px_74px] items-center gap-2 rounded-xl px-2 py-2 text-left transition ${
                            active
                              ? "bg-[var(--bg-elevated)] ring-1 ring-[var(--accent-focus)]/50"
                              : "hover:bg-[var(--bg-elevated)]/55"
                          }`}
                        >
                          <div className="min-w-0">
                            <div className="flex items-center gap-2">
                              <span
                                className="h-2.5 w-2.5 shrink-0 rounded-full"
                                style={{ backgroundColor: cat.color_hex }}
                              />
                              <span className="truncate font-medium text-[var(--text-primary)]">
                                {cat.category_name}
                              </span>
                            </div>
                            <div className="mt-1 h-1 w-full overflow-hidden rounded-full bg-[var(--bg-elevated)]">
                              <div
                                className="h-full rounded-full"
                                style={{
                                  width: `${Math.max(4, ratio)}%`,
                                  backgroundColor: cat.color_hex,
                                }}
                              />
                            </div>
                          </div>

                          <span className="tabular-nums text-right text-[var(--text-secondary)]">
                            {ratio}%
                          </span>

                          <span className="text-right">
                            <DeltaBadge
                              current={cat.focus_ms}
                              previous={prevMs}
                            />
                          </span>

                          <span className="tabular-nums text-right font-semibold text-[var(--text-primary)]">
                            {formatHoursMinsLower(cat.focus_ms)}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                ) : (
                  <p className="py-4 text-center text-xs text-[var(--text-secondary)]">
                    {t("analytics.empty")}
                  </p>
                )}
              </div>

              {/* Task Breakdown: Estimado vs Real */}
              <div className="rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-5">
                <div className="mb-3 flex justify-end">
                  <span className="rounded-lg bg-[var(--bg-elevated)] px-3 py-1 text-xs font-medium text-[var(--text-primary)]">
                    {t("analytics.taskDist")}
                  </span>
                </div>

                {report?.task_breakdown && report.task_breakdown.length > 0 ? (
                  <div className="space-y-2 text-xs">
                    {report.task_breakdown.map((tb) => {
                      const estMs = tb.estimated_mins
                        ? tb.estimated_mins * 60_000
                        : 0;
                      const pct =
                        estMs > 0
                          ? Math.min(
                              100,
                              Math.round((tb.actual_focus_ms / estMs) * 100),
                            )
                          : 100;
                      const overEstimate =
                        estMs > 0 && tb.actual_focus_ms > estMs;
                      const active = taskFilter === tb.task_id;
                      return (
                        <button
                          key={tb.task_id}
                          type="button"
                          onClick={() =>
                            setTaskFilter(active ? "all" : tb.task_id)
                          }
                          className={`w-full rounded-xl border p-2.5 text-left transition ${
                            active
                              ? "border-[var(--accent-focus)] bg-[var(--bg-elevated)]"
                              : "border-transparent hover:bg-[var(--bg-elevated)]/60"
                          }`}
                        >
                          <div className="flex items-center justify-between gap-2">
                            <div className="flex min-w-0 items-center gap-2">
                              <span
                                className="h-2.5 w-2.5 shrink-0 rounded-full"
                                style={{
                                  backgroundColor:
                                    tb.category_color_hex ?? "#DF4848",
                                }}
                              />
                              <span className="truncate font-medium text-[var(--text-primary)]">
                                {tb.status === "done" ? "✓ " : ""}
                                {tb.title}
                              </span>
                            </div>
                            <div className="tabular-nums flex shrink-0 items-center gap-2 text-[11px] text-[var(--text-secondary)]">
                              <span>{tb.session_count}×</span>
                              <span className="font-semibold text-[var(--text-primary)]">
                                {formatHoursMinsLower(tb.actual_focus_ms)}
                              </span>
                              {estMs > 0 && (
                                <span>
                                  / {formatHoursMinsLower(estMs)}{" "}
                                  {t("analytics.estimated")}
                                </span>
                              )}
                            </div>
                          </div>
                          {estMs > 0 && (
                            <div className="mt-1.5 h-1.5 w-full overflow-hidden rounded-full bg-[var(--bg-elevated)]">
                              <div
                                className="h-full rounded-full"
                                style={{
                                  width: `${pct}%`,
                                  backgroundColor: overEstimate
                                    ? "#E5953C"
                                    : (tb.category_color_hex ?? "#DF4848"),
                                }}
                              />
                            </div>
                          )}
                        </button>
                      );
                    })}
                  </div>
                ) : (
                  <p className="py-4 text-center text-xs text-[var(--text-secondary)]">
                    {t("analytics.noTasksInRange")}
                  </p>
                )}
              </div>
            </div>

            {/* Columna Derecha: Stream de Sesiones estilo Session */}
            <div className="relative flex flex-col border-t border-[var(--border-subtle)] bg-[var(--bg-pane-right)] p-5 pb-20 lg:overflow-y-auto lg:border-t-0 lg:border-l">
              <div className="mb-4 flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="text-xs font-medium text-[var(--text-secondary)]">
                    {t("analytics.sessionsCount", {
                      count: filteredSessions.length,
                    })}
                  </span>
                  {selectedDayBarKey && (
                    <span className="inline-flex items-center gap-1.5 rounded-full border border-[var(--accent-focus)]/50 bg-[var(--bg-surface)] px-2.5 py-0.5 text-[11px] text-[var(--text-primary)]">
                      <span className="tabular-nums font-medium">
                        {selectedDayBarKey}
                      </span>
                      <button
                        type="button"
                        onClick={() => {
                          setLogJumpTarget({
                            monthKey: selectedDayBarKey.slice(0, 7),
                            dayKey: selectedDayBarKey,
                          });
                          setViewTab("log");
                        }}
                        className="font-semibold text-[var(--accent-focus)] hover:underline"
                      >
                        {t("analytics.openInLog")}
                      </button>
                      <button
                        type="button"
                        onClick={() => setSelectedDayBarKey(null)}
                        aria-label={t("common.close")}
                        className="text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                      >
                        <X className="h-3 w-3" />
                      </button>
                    </span>
                  )}
                </div>

                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() => setShowNotesOnly((v) => !v)}
                    className={`inline-flex items-center gap-1.5 rounded-full border px-3 py-1 text-xs transition ${
                      showNotesOnly
                        ? "border-[var(--accent-focus)] bg-[var(--bg-surface)] text-[var(--text-primary)]"
                        : "border-[var(--border-subtle)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                    }`}
                  >
                    {showNotesOnly ? (
                      <CheckCircle2 className="h-3.5 w-3.5 text-[var(--accent-focus)]" />
                    ) : (
                      <Circle className="h-3.5 w-3.5" />
                    )}
                    {t("analytics.showNotesOnly")}
                  </button>

                  <div ref={filterRef} className="relative">
                    <button
                      type="button"
                      onClick={() => setFilterOpen((v) => !v)}
                      className={`inline-flex items-center gap-1.5 rounded-full border px-3 py-1 text-xs transition ${
                        categoryFilter !== "all" || taskFilter !== "all"
                          ? "border-[var(--accent-focus)] bg-[var(--bg-surface)] text-[var(--text-primary)]"
                          : "border-[var(--border-subtle)] bg-[var(--bg-surface)]/60 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                      }`}
                    >
                      <SlidersHorizontal className="h-3 w-3" />
                      <span>{t("analytics.filterBtn")}</span>
                      {(categoryFilter !== "all" || taskFilter !== "all") && (
                        <span className="tabular-nums flex h-4 min-w-4 items-center justify-center rounded-full bg-[var(--accent-focus)] px-1 text-[9px] font-bold text-white">
                          {(categoryFilter !== "all" ? 1 : 0) +
                            (taskFilter !== "all" ? 1 : 0)}
                        </span>
                      )}
                      <ChevronDown className="h-3 w-3" />
                    </button>

                    {filterOpen && (
                      <div className="absolute right-0 z-30 mt-1.5 w-64 space-y-3 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3 shadow-xl">
                        <div>
                          <label className="mb-1 block text-[10px] font-semibold tracking-wider text-[var(--text-secondary)] uppercase">
                            {t("analytics.colCategory")}
                          </label>
                          <SessionSelect
                            value={categoryFilter}
                            onChange={setCategoryFilter}
                            ariaLabel={t("analytics.allCategories")}
                            align="left"
                            buttonClassName="h-8 w-full rounded-lg bg-[var(--bg-elevated)] px-2.5 text-xs"
                            menuClassName="w-56"
                            options={[
                              {
                                value: "all",
                                label: t("analytics.allCategories"),
                              },
                              ...categories.map((cat) => ({
                                value: cat.name,
                                label: cat.name,
                                dotColor: cat.color_hex,
                              })),
                            ]}
                          />
                        </div>

                        <div>
                          <label className="mb-1 block text-[10px] font-semibold tracking-wider text-[var(--text-secondary)] uppercase">
                            {t("nav.tasks")}
                          </label>
                          <SessionSelect
                            value={taskFilter}
                            onChange={setTaskFilter}
                            ariaLabel={t("analytics.allTasks")}
                            align="left"
                            buttonClassName="h-8 w-full rounded-lg bg-[var(--bg-elevated)] px-2.5 text-xs"
                            menuClassName="w-56"
                            options={[
                              { value: "all", label: t("analytics.allTasks") },
                              {
                                value: "unassigned",
                                label: t("analytics.unassignedTask"),
                              },
                              ...tasks.map((tk) => ({
                                value: tk.task.id,
                                label: tk.task.title,
                                dotColor: tk.category_color_hex ?? "#DF4848",
                              })),
                            ]}
                          />
                        </div>

                        {activeFilterCount > 0 && (
                          <button
                            type="button"
                            onClick={() => {
                              setCategoryFilter("all");
                              setTaskFilter("all");
                              setRatingFilter(null);
                              setShowNotesOnly(false);
                              setFilterOpen(false);
                            }}
                            className="w-full rounded-lg border border-[var(--border-subtle)] py-1.5 text-xs font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
                          >
                            {t("analytics.clearFilters")}
                          </button>
                        )}
                      </div>
                    )}
                  </div>
                </div>
              </div>

              <div className="space-y-4">
                {groupedByDay.length === 0 ? (
                  <p className="rounded-2xl border border-dashed border-[var(--border-subtle)] py-10 text-center text-xs text-[var(--text-secondary)]">
                    {t("analytics.empty")}
                  </p>
                ) : (
                  groupedByDay.map((group) => (
                    <div
                      key={group.title}
                      className="overflow-hidden rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]/55"
                    >
                      <div className="flex items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)]/75 px-4 py-2">
                        <span className="text-xs font-medium capitalize text-[var(--text-primary)]">
                          {group.title}
                        </span>
                        <span className="tabular-nums text-[11px] font-medium text-[var(--text-secondary)]">
                          {formatHoursMinsLower(group.focusMs)}
                        </span>
                      </div>

                      <div className="divide-y divide-[var(--border-subtle)]/50">
                        {group.items.map((item) => {
                          const s = item.session;
                          const isBreak = s.kind !== "focus";
                          const mins = Math.max(
                            1,
                            Math.round(s.actual_duration_ms / 60_000),
                          );
                          const barHeightPx = Math.min(
                            38,
                            Math.max(14, Math.round(mins * 0.7)),
                          );
                          const barColor =
                            item.category_color_hex ?? "#DF4848";

                          return (
                            <div
                              key={s.id}
                              className="group flex items-start justify-between gap-3 px-4 py-3 transition hover:bg-[var(--bg-surface)]/80"
                            >
                              <div className="flex min-w-0 items-start gap-2.5">
                                <div className="mt-1 flex w-4 shrink-0 justify-center text-[var(--text-secondary)]">
                                  {isBreak ? (
                                    <Zap className="h-3.5 w-3.5" />
                                  ) : s.focus_rating === "focused" ? (
                                    <ArrowUp className="h-3.5 w-3.5" />
                                  ) : s.focus_rating === "distracted" ? (
                                    <ArrowDown className="h-3.5 w-3.5" />
                                  ) : (
                                    <ArrowRight className="h-3.5 w-3.5" />
                                  )}
                                </div>

                                {isBreak ? (
                                  <span className="mt-2 h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--text-secondary)]" />
                                ) : (
                                  <span
                                    className="mt-0.5 w-1 shrink-0 rounded-full"
                                    style={{
                                      height: `${barHeightPx}px`,
                                      backgroundColor: barColor,
                                    }}
                                  />
                                )}

                                <div className="min-w-0">
                                  <p className="truncate text-sm font-medium text-[var(--text-primary)]">
                                    {s.intention ||
                                      (isBreak
                                        ? t("focus.breakLabel")
                                        : t("focus.defaultTitle"))}
                                  </p>
                                  <p className="tabular-nums text-[11px] text-[var(--text-secondary)]">
                                    {formatHm(s.started_at_ms)} →{" "}
                                    {s.ended_at_ms
                                      ? formatHm(s.ended_at_ms)
                                      : t("focus.now")}
                                  </p>
                                  {s.notes && (
                                    <p className="mt-1 text-xs whitespace-pre-line text-[var(--text-secondary)]">
                                      {s.notes}
                                    </p>
                                  )}
                                  {item.task_title && (
                                    <p className="mt-1 inline-flex items-center gap-1 rounded-full bg-[var(--bg-elevated)] px-2 py-0.5 text-[10px] text-[var(--text-secondary)]">
                                      <CheckSquare className="h-2.5 w-2.5 text-[var(--accent-focus)]" />
                                      {item.task_title}
                                    </p>
                                  )}
                                </div>
                              </div>

                              <div className="flex shrink-0 flex-col items-end gap-1">
                                <div className="flex items-center gap-1.5">
                                  {item.category_name && (
                                    <span className="inline-flex items-center gap-1.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-0.5 text-[10px] font-medium text-[var(--text-primary)]">
                                      <span
                                        className="h-1.5 w-1.5 rounded-full"
                                        style={{ backgroundColor: barColor }}
                                      />
                                      {item.category_name}
                                    </span>
                                  )}
                                  <button
                                    type="button"
                                    onClick={() => setEditingItem(item)}
                                    aria-label={t("analytics.editHint")}
                                    className="rounded p-1 text-[var(--text-secondary)] opacity-70 hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] group-hover:opacity-100"
                                  >
                                    <Pencil className="h-3 w-3" />
                                  </button>
                                </div>
                                <span className="tabular-nums text-[11px] font-semibold text-[var(--text-primary)]">
                                  {formatHoursMinsLower(s.actual_duration_ms)}
                                </span>
                              </div>
                            </div>
                          );
                        })}
                      </div>
                    </div>
                  ))
                )}
              </div>
            </div>
          </div>
        </>
      )}

      {editingItem && (
        <EditSessionModal
          item={editingItem}
          onClose={() => setEditingItem(null)}
        />
      )}

      {manualOpen && (
        <ManualSessionModal
          dayStartMs={startOfTodayLocalMs()}
          onClose={() => setManualOpen(false)}
        />
      )}
    </div>
  );
}
