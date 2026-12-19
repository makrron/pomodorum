import { lazy, Suspense, useEffect, useMemo, useRef, useState } from "react";
import {
  CalendarDays,
  CheckSquare,
  ChevronLeft,
  ChevronRight,
  Flame,
  ListTree,
  Minus,
  Plus,
  RotateCcw,
  Search,
  X,
  Zap,
} from "lucide-react";

import {
  useTimelineDirectEdit,
  type NeighborInterval,
} from "../hooks/useTimelineDirectEdit";

import {
  buildMonthHeatmapGrid,
  buildSessionLogHierarchy,
  computeFocusStreak,
  formatHm,
  formatHoursMinsCompact,
  type SessionLogDay,
} from "../lib/analyticsHelpers";
import { useI18n } from "../lib/i18n";
import {
  computeDuplicatedStartMins,
  findMergeCandidates,
  formatDurationShort,
  formatHmFromMins,
  getDefaultSnapMins,
  localTimestampMsToMins,
  minsFromMidnightToTopPx,
  minsToLocalTimestampMs,
  snapMins,
  yPxToMinsFromMidnight,
} from "../lib/timelineInteraction";
import { layoutTimelineTrack } from "../lib/timelineLayout";
import type { SessionHistoryItem } from "../lib/types";
import { usePomodorumStore } from "../store/usePomodorumStore";
import { EditSessionModal } from "./EditSessionModal";
import { FocusRatingIcon } from "./FocusRatingIcon";
import { ManualSessionModal } from "./ManualSessionModal";
import type { TimelineContextMenuState } from "./TimelineContextMenu";

const TimelineContextMenu = lazy(() =>
  import("./TimelineContextMenu").then((m) => ({
    default: m.TimelineContextMenu,
  })),
);

const LOG_ZOOM_LEVELS = [
  { label: "1×", hourHeight: 72 },
  { label: "1.5×", hourHeight: 108 },
  { label: "2×", hourHeight: 152 },
] as const;

function buildSparklinePath(
  values: readonly number[],
  width: number,
  height: number,
): string {
  if (values.length === 0) return "";
  const maxVal = Math.max(1, ...values);
  const stepX = values.length > 1 ? width / (values.length - 1) : width;
  return values
    .map((v, idx) => {
      const x = Number((idx * stepX).toFixed(1));
      const y = Number((height - (v / maxVal) * (height - 4) - 2).toFixed(1));
      return `${idx === 0 ? "M" : "L"}${x},${y}`;
    })
    .join(" ");
}

function minsFromMidnight(ms: number): number {
  const d = new Date(ms);
  return d.getHours() * 60 + d.getMinutes();
}

export function SessionLogView({
  searchQuery = "",
  onSearchQueryChange,
  initialMonthKey = null,
  initialDayKey = null,
}: {
  searchQuery?: string;
  onSearchQueryChange?: (q: string) => void;
  initialMonthKey?: string | null;
  initialDayKey?: string | null;
}) {
  const sessionLogSessions = usePomodorumStore((s) => s.sessionLogSessions);
  const sessionLogLoaded = usePomodorumStore((s) => s.sessionLogLoaded);
  const sessionLogLoading = usePomodorumStore((s) => s.sessionLogLoading);
  const loadAllSessionLog = usePomodorumStore((s) => s.loadAllSessionLog);
  const rescheduleSession = usePomodorumStore((s) => s.rescheduleSession);
  const duplicateSession = usePomodorumStore((s) => s.duplicateSession);
  const splitSession = usePomodorumStore((s) => s.splitSession);
  const mergeSessions = usePomodorumStore((s) => s.mergeSessions);
  const deleteSession = usePomodorumStore((s) => s.deleteSession);
  const { locale, t } = useI18n();

  const [panel1Mode, setPanel1Mode] = useState<"timeline" | "calendar">(
    "timeline",
  );
  const [selectedMonthKey, setSelectedMonthKey] = useState<string | null>(
    initialMonthKey,
  );
  const [selectedDayKey, setSelectedDayKey] = useState<string | null>(
    initialDayKey,
  );
  const [zoomIdx, setZoomIdx] = useState(0);
  const [fullDay24h, setFullDay24h] = useState(false);
  const [editingItem, setEditingItem] = useState<SessionHistoryItem | null>(
    null,
  );
  const [manualOpen, setManualOpen] = useState(false);
  const [manualStartTime, setManualStartTime] = useState("10:00");
  const [manualDurationMins, setManualDurationMins] = useState(25);
  const [hoveredId, setHoveredId] = useState<string | null>(null);
  const [contextMenu, setContextMenu] =
    useState<TimelineContextMenuState | null>(null);
  const [splittingSession, setSplittingSession] = useState<{
    item: SessionHistoryItem;
    splitMins: number;
  } | null>(null);
  const logScrollRef = useRef<HTMLDivElement | null>(null);
  const logTrackRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (initialMonthKey) setSelectedMonthKey(initialMonthKey);
  }, [initialMonthKey]);

  useEffect(() => {
    if (initialDayKey) setSelectedDayKey(initialDayKey);
  }, [initialDayKey]);

  useEffect(() => {
    if (!sessionLogLoaded && !sessionLogLoading) {
      void loadAllSessionLog();
    }
  }, [loadAllSessionLog, sessionLogLoaded, sessionLogLoading]);

  const filteredSessions = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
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
  }, [searchQuery, sessionLogSessions]);

  const hierarchy = useMemo(
    () => buildSessionLogHierarchy(filteredSessions, locale),
    [filteredSessions, locale],
  );

  const streak = useMemo(
    () => computeFocusStreak(sessionLogSessions),
    [sessionLogSessions],
  );

  const activeMonth = useMemo(() => {
    if (hierarchy.months.length === 0) return null;
    return (
      hierarchy.months.find((m) => m.monthKey === selectedMonthKey) ??
      hierarchy.months[0]
    );
  }, [hierarchy.months, selectedMonthKey]);

  const activeMonthIndex = useMemo(() => {
    if (!activeMonth) return 0;
    const idx = hierarchy.months.findIndex(
      (m) => m.monthKey === activeMonth.monthKey,
    );
    return idx >= 0 ? idx : 0;
  }, [activeMonth, hierarchy.months]);

  const heatmapCells = useMemo(() => {
    if (!activeMonth) return [];
    const [yStr, mStr] = activeMonth.monthKey.split("-");
    const year = Number(yStr) || new Date().getFullYear();
    const monthIdx = Math.max(0, (Number(mStr) || 1) - 1);
    return buildMonthHeatmapGrid(year, monthIdx, activeMonth.days);
  }, [activeMonth]);

  const activeDay: SessionLogDay | null = useMemo(() => {
    if (!activeMonth || activeMonth.days.length === 0) return null;
    return (
      activeMonth.days.find((d) => d.dayKey === selectedDayKey) ??
      activeMonth.days[0]
    );
  }, [activeMonth, selectedDayKey]);

  const zoomPreset = LOG_ZOOM_LEVELS[zoomIdx] ?? LOG_ZOOM_LEVELS[0];

  // Rango horario dinámico del día seleccionado para mostrar el día sin scroll muerto
  const dayTimeline = useMemo(() => {
    if (!activeDay || activeDay.sessions.length === 0) {
      return {
        startHour: 8,
        endHour: 20,
        blocks: [],
        gapConnectors: [] as { id: string; topPx: number; mins: number }[],
      };
    }

    let minHour = 23;
    let maxHour = 0;
    for (const item of activeDay.sessions) {
      const s = item.session;
      const startH = new Date(s.started_at_ms).getHours();
      const endMs =
        s.ended_at_ms ??
        s.started_at_ms + (s.actual_duration_ms || s.planned_duration_ms);
      const endD = new Date(endMs);
      const endH = endD.getHours() + (endD.getMinutes() > 0 ? 1 : 0);
      if (startH < minHour) minHour = startH;
      if (endH > maxHour) maxHour = endH;
    }
    const startHour = fullDay24h ? 0 : Math.max(0, minHour - 1);
    const endHour = fullDay24h ? 23 : Math.min(23, Math.max(startHour + 3, maxHour));

    const inputs = activeDay.sessions.map((item) => {
      const s = item.session;
      const durMs = s.actual_duration_ms || s.planned_duration_ms;
      const relStartMins = Math.max(
        0,
        minsFromMidnight(s.started_at_ms) - startHour * 60,
      );
      return {
        id: s.id,
        startMinsFromMidnight: relStartMins,
        durationMins: Math.max(1, durMs / 60_000),
        data: item,
      };
    });

    const blocks = layoutTimelineTrack(inputs, zoomPreset.hourHeight, {
      minHeightPx: 28,
      blockGapPx: 3,
    });

    // Conectores de descanso / brechas entre sesiones de foco consecutivas
    const gapConnectors: { id: string; topPx: number; mins: number }[] = [];
    for (let i = 0; i < blocks.length - 1; i += 1) {
      const cur = blocks[i];
      const next = blocks[i + 1];
      const curEnd =
        cur.data.session.ended_at_ms ??
        cur.data.session.started_at_ms +
          (cur.data.session.actual_duration_ms ||
            cur.data.session.planned_duration_ms);
      const gapMins = Math.round(
        (next.data.session.started_at_ms - curEnd) / 60_000,
      );
      if (gapMins >= 2) {
        gapConnectors.push({
          id: `gap-${cur.id}-${next.id}`,
          topPx: cur.topPx + cur.heightPx + (next.topPx - (cur.topPx + cur.heightPx)) / 2,
          mins: gapMins,
        });
      }
    }

    return { startHour, endHour, blocks, gapConnectors };
  }, [activeDay, fullDay24h, zoomPreset.hourHeight]);

  const hoveredBlock = useMemo(() => {
    if (!hoveredId) return null;
    return dayTimeline.blocks.find((b) => b.id === hoveredId) ?? null;
  }, [dayTimeline.blocks, hoveredId]);

  const neighborIntervals = useMemo<NeighborInterval[]>(() => {
    if (!activeDay) return [];
    return activeDay.sessions.map((item) => {
      const s = item.session;
      const durMs = s.actual_duration_ms || s.planned_duration_ms;
      const endMs = s.ended_at_ms ?? s.started_at_ms + durMs;
      return {
        id: s.id,
        entityKind: "session",
        startMins: localTimestampMsToMins(s.started_at_ms, activeDay.dayStartMs),
        endMins: localTimestampMsToMins(endMs, activeDay.dayStartMs),
      };
    });
  }, [activeDay]);

  const {
    ghost,
    draggingId,
    magnetGuideTopPx,
    toast,
    beginBlockDrag,
    beginDragCreate,
    consumeDidDrag,
    recordSessionDeleted,
    recordSessionRescheduled,
    recordSessionDuplicated,
    recordSessionSplit,
    recordSessionsMerged,
    handleBlockKeyDown,
    undo,
    dismissToast,
  } = useTimelineDirectEdit({
    scrollRef: logScrollRef,
    trackRef: logTrackRef,
    dayStartMs: activeDay?.dayStartMs ?? 0,
    hourHeight: zoomPreset.hourHeight,
    startHour: dayTimeline.startHour,
    maxHour: dayTimeline.endHour + 1,
    neighborIntervals,
    onDragCreateComplete: (range) => {
      setManualStartTime(range.startHm);
      setManualDurationMins(Math.max(1, Math.min(180, range.durationMins)));
      setManualOpen(true);
    },
  });

  useEffect(() => {
    setSplittingSession(null);
  }, [activeDay?.dayKey]);

  useEffect(() => {
    if (!splittingSession || !activeDay) return;
    const dayStartMs = activeDay.dayStartMs;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        setSplittingSession(null);
        return;
      }
      const s = splittingSession.item.session;
      const durMs = s.actual_duration_ms || s.planned_duration_ms;
      const endMs = s.ended_at_ms ?? s.started_at_ms + durMs;
      const origStartMins = localTimestampMsToMins(s.started_at_ms, dayStartMs);
      const origEndMins = localTimestampMsToMins(endMs, dayStartMs);

      if (e.key === "ArrowUp" || e.key === "ArrowDown") {
        e.preventDefault();
        e.stopPropagation();
        const step = e.altKey ? 1 : 5;
        const delta = e.key === "ArrowUp" ? -step : step;
        const nextMins = Math.max(
          origStartMins + 1,
          Math.min(origEndMins - 1, splittingSession.splitMins + delta),
        );
        setSplittingSession({ item: splittingSession.item, splitMins: nextMins });
        return;
      }

      if (e.key === "Enter") {
        e.preventDefault();
        e.stopPropagation();
        const targetMins = splittingSession.splitMins;
        const splitAtMs = minsToLocalTimestampMs(dayStartMs, targetMins);
        setSplittingSession(null);
        void splitSession({
          session_id: s.id,
          split_at_ms: splitAtMs,
        }).then((res) => {
          if (res) {
            recordSessionSplit({
              firstId: res.first.id,
              secondId: res.second.id,
              origStartedAtMs: s.started_at_ms,
              origEndedAtMs: endMs,
              origPausedDurationMs: s.paused_duration_ms,
              splitAtMs,
              label: t("calendar.splitDone", {
                time: formatHmFromMins(targetMins),
              }),
            });
          }
        });
      }
    };
    window.addEventListener("keydown", onKey, { capture: true });
    return () =>
      window.removeEventListener("keydown", onKey, { capture: true });
  }, [splittingSession, activeDay, splitSession, recordSessionSplit, t]);

  if (sessionLogLoading && !sessionLogLoaded) {
    return (
      <div className="flex flex-1 items-center justify-center p-8 text-xs text-[var(--text-secondary)]">
        {t("common.loading")}
      </div>
    );
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden bg-[var(--bg-canvas)]">
      {/* Sub-barra de búsqueda global en todo el historial */}
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--border-subtle)] bg-[var(--bg-pane-right)]/70 px-5 py-2.5">
        <div className="relative min-w-[220px] flex-1 max-w-md">
          <Search className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-secondary)]" />
          <input
            type="text"
            value={searchQuery}
            onChange={(e) => onSearchQueryChange?.(e.target.value)}
            placeholder={t("analytics.logSearchPlaceholder")}
            aria-label={t("analytics.logSearchPlaceholder")}
            className="h-8 w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] pr-7 pl-8 text-xs text-[var(--text-primary)] outline-none focus:border-[var(--accent-focus)]"
          />
          {searchQuery && (
            <button
              type="button"
              onClick={() => onSearchQueryChange?.("")}
              aria-label={t("common.close")}
              className="absolute top-1/2 right-2 -translate-y-1/2 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          )}
        </div>

        <div className="flex items-center gap-3">
          {streak.currentDays > 0 && (
            <span className="tabular-nums inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-0.5 text-[10px] font-semibold text-[var(--accent-focus)]">
              <Flame className="h-3 w-3" />
              {t("analytics.streakLabel", { days: streak.currentDays })}
            </span>
          )}
          <div className="tabular-nums text-[11px] font-medium text-[var(--text-secondary)]">
            {t("analytics.logAllTime", {
              count: hierarchy.totalSessions,
              time: formatHoursMinsCompact(hierarchy.totalFocusMs),
            })}
          </div>
        </div>
      </div>

      {hierarchy.months.length === 0 ? (
        <div className="flex flex-1 items-center justify-center p-8 text-xs text-[var(--text-secondary)]">
          {t("analytics.logEmpty")}
        </div>
      ) : (
        <div className="grid min-h-0 flex-1 grid-cols-1 overflow-y-auto lg:grid-cols-[265px_320px_1fr] lg:overflow-hidden">
          {/* Panel 1: Selector [Timeline | Calendario] + Meses / Heatmap */}
          <div
            data-testid="session-log-months"
            className="border-b border-[var(--border-subtle)] bg-[var(--bg-rail)]/55 lg:overflow-y-auto lg:border-r lg:border-b-0"
          >
            <div className="border-b border-[var(--border-subtle)]/70 p-2.5">
              <div
                role="tablist"
                aria-label={t("analytics.modeLog")}
                className="grid grid-cols-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)]/70 p-0.5"
              >
                <button
                  type="button"
                  role="tab"
                  aria-selected={panel1Mode === "calendar"}
                  onClick={() => setPanel1Mode("calendar")}
                  className={`inline-flex items-center justify-center gap-1 rounded-md py-1 text-[11px] font-medium transition ${
                    panel1Mode === "calendar"
                      ? "bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-xs"
                      : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                  }`}
                >
                  <CalendarDays className="h-3 w-3" />
                  {t("analytics.logTabCalendar")}
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={panel1Mode === "timeline"}
                  onClick={() => setPanel1Mode("timeline")}
                  className={`inline-flex items-center justify-center gap-1 rounded-md py-1 text-[11px] font-medium transition ${
                    panel1Mode === "timeline"
                      ? "bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-xs"
                      : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                  }`}
                >
                  <ListTree className="h-3 w-3" />
                  {t("analytics.logTabTimeline")}
                </button>
              </div>
            </div>

            {panel1Mode === "calendar" && activeMonth ? (
              <div data-testid="session-log-heatmap" className="space-y-3 p-3.5">
                <div className="flex items-center justify-between gap-2">
                  <button
                    type="button"
                    disabled={activeMonthIndex >= hierarchy.months.length - 1}
                    onClick={() => {
                      const prev = hierarchy.months[activeMonthIndex + 1];
                      if (prev) {
                        setSelectedMonthKey(prev.monthKey);
                        setSelectedDayKey(prev.days[0]?.dayKey ?? null);
                      }
                    }}
                    aria-label={t("analytics.prevPeriod")}
                    className="flex h-6 w-6 items-center justify-center rounded border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)] disabled:opacity-35"
                  >
                    <ChevronLeft className="h-3.5 w-3.5" />
                  </button>
                  <span className="text-xs font-semibold text-[var(--text-primary)]">
                    {activeMonth.label}
                  </span>
                  <button
                    type="button"
                    disabled={activeMonthIndex <= 0}
                    onClick={() => {
                      const next = hierarchy.months[activeMonthIndex - 1];
                      if (next) {
                        setSelectedMonthKey(next.monthKey);
                        setSelectedDayKey(next.days[0]?.dayKey ?? null);
                      }
                    }}
                    aria-label={t("analytics.nextPeriod")}
                    className="flex h-6 w-6 items-center justify-center rounded border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)] disabled:opacity-35"
                  >
                    <ChevronRight className="h-3.5 w-3.5" />
                  </button>
                </div>

                <div className="grid grid-cols-7 gap-1 text-center text-[9px] font-semibold text-[var(--text-secondary)]">
                  {t("calendar.weekdays")
                    .split(",")
                    .map((wd, idx) => (
                      <span key={`${wd}-${idx}`}>{wd.slice(0, 1)}</span>
                    ))}
                </div>

                <div className="grid grid-cols-7 gap-1">
                  {heatmapCells.map((cell, idx) => {
                    if (!cell) {
                      return <div key={`empty-${idx}`} className="h-7" />;
                    }
                    const selected = activeDay?.dayKey === cell.dayKey;
                    const bgOpacity =
                      cell.focusMs > 0
                        ? Math.max(0.25, Math.min(0.95, cell.ratio))
                        : 0;
                    return (
                      <button
                        key={cell.dayKey}
                        type="button"
                        disabled={!cell.hasSessions}
                        onClick={() => setSelectedDayKey(cell.dayKey)}
                        title={
                          cell.focusMs > 0
                            ? `${cell.dayKey}: ${formatHoursMinsCompact(cell.focusMs)}`
                            : cell.dayKey
                        }
                        className={`tabular-nums flex h-7 items-center justify-center rounded-md text-[10px] font-semibold transition ${
                          selected
                            ? "ring-2 ring-[var(--text-primary)]"
                            : cell.isToday
                              ? "ring-1 ring-[var(--accent-focus)]"
                              : ""
                        } ${
                          cell.hasSessions
                            ? "cursor-pointer hover:brightness-110"
                            : "cursor-default bg-[var(--bg-surface)]/30 text-[var(--text-secondary)]/45"
                        }`}
                        style={
                          cell.focusMs > 0
                            ? {
                                backgroundColor: `rgba(223, 72, 72, ${bgOpacity})`,
                                color: "#ffffff",
                              }
                            : undefined
                        }
                      >
                        {cell.dayNum}
                      </button>
                    );
                  })}
                </div>

                <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]/60 p-2.5 text-[10px] text-[var(--text-secondary)]">
                  <div className="tabular-nums font-medium text-[var(--text-primary)]">
                    {activeMonth.focusedCount} ↑ · {activeMonth.neutralCount}{" "}
                    → · {activeMonth.distractedCount} ↓
                  </div>
                  <div className="tabular-nums mt-0.5">
                    {formatHoursMinsCompact(activeMonth.totalFocusMs)}{" "}
                    {t("analytics.focusUpper")}
                  </div>
                </div>
              </div>
            ) : (
              <div className="divide-y divide-[var(--border-subtle)]/70">
                {hierarchy.months.map((month) => {
                  const isSelected = activeMonth?.monthKey === month.monthKey;
                  const path = buildSparklinePath(month.dailySparkline, 210, 26);
                  return (
                    <button
                      key={month.monthKey}
                      type="button"
                      onClick={() => {
                        setSelectedMonthKey(month.monthKey);
                        setSelectedDayKey(month.days[0]?.dayKey ?? null);
                      }}
                      className={`relative flex w-full items-center justify-between gap-2 px-4 py-3.5 text-left transition ${
                        isSelected
                          ? "bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                          : "hover:bg-[var(--bg-surface)]/45"
                      }`}
                    >
                      {isSelected && (
                        <span className="absolute top-2 bottom-2 left-0 w-1 rounded-r bg-[var(--accent-focus)]" />
                      )}
                      <div className="min-w-0 flex-1">
                        <p className="truncate text-sm font-semibold text-[var(--text-primary)]">
                          {month.label}
                        </p>
                        <svg
                          viewBox="0 0 210 26"
                          className="my-1.5 h-6 w-full overflow-visible"
                          aria-hidden="true"
                        >
                          <path
                            d={path}
                            fill="none"
                            stroke="var(--text-secondary)"
                            strokeOpacity="0.65"
                            strokeWidth="1.5"
                            strokeLinecap="round"
                            strokeLinejoin="round"
                          />
                        </svg>
                        <p className="tabular-nums truncate text-[10px] font-medium tracking-wide text-[var(--text-secondary)]">
                          {month.focusedCount} ↑ · {month.neutralCount} → ·{" "}
                          {month.distractedCount} ↓ ·{" "}
                          <span className="text-[var(--text-primary)]">
                            {formatHoursMinsCompact(month.totalFocusMs)}{" "}
                            {t("analytics.focusUpper")}
                          </span>
                        </p>
                      </div>
                      <ChevronRight className="h-4 w-4 shrink-0 text-[var(--text-secondary)]" />
                    </button>
                  );
                })}
              </div>
            )}
          </div>

          {/* Panel 2: Días del mes con código de barras 24h y resumen */}
          <div
            data-testid="session-log-days"
            className="border-b border-[var(--border-subtle)] bg-[var(--bg-canvas)] lg:overflow-y-auto lg:border-r lg:border-b-0"
          >
            {activeMonth && (
              <div className="divide-y divide-[var(--border-subtle)]/65">
                {activeMonth.days.map((day) => {
                  const isSelected = activeDay?.dayKey === day.dayKey;
                  return (
                    <button
                      key={day.dayKey}
                      type="button"
                      onClick={() => setSelectedDayKey(day.dayKey)}
                      className={`relative flex w-full items-start gap-3 px-3.5 py-3 text-left transition ${
                        isSelected
                          ? "bg-[var(--bg-elevated)]/85"
                          : "hover:bg-[var(--bg-surface)]/45"
                      }`}
                    >
                      {isSelected && (
                        <span className="absolute top-2 bottom-2 left-0 w-1 rounded-r bg-[var(--accent-focus)]" />
                      )}
                      <div className="w-9 shrink-0 pt-0.5 text-center">
                        <div className="text-[9px] font-semibold tracking-wider text-[var(--text-secondary)]">
                          {day.weekdayShort}
                        </div>
                        <div className="tabular-nums text-sm font-semibold text-[var(--text-primary)]">
                          {day.dayNum}
                        </div>
                      </div>

                      <div className="min-w-0 flex-1">
                        {/* Etiquetas horarias 00..21 */}
                        <div className="tabular-nums mb-0.5 grid grid-cols-8 text-[8px] text-[var(--text-secondary)]/75">
                          <span>00</span>
                          <span>03</span>
                          <span>06</span>
                          <span>09</span>
                          <span>12</span>
                          <span>15</span>
                          <span>18</span>
                          <span>21</span>
                        </div>
                        {/* 24 barras de intensidad */}
                        <div className="mb-1.5 grid h-4 grid-cols-24 items-end gap-[1.5px]">
                          {day.hourlyIntensity.map((cell) => (
                            <div
                              key={cell.hour}
                              className="h-full w-full rounded-[1px]"
                              style={{
                                backgroundColor:
                                  cell.focusMs > 0
                                    ? cell.colorHex
                                    : "var(--border-subtle)",
                                opacity:
                                  cell.focusMs > 0
                                    ? Math.max(0.35, cell.ratio)
                                    : 0.35,
                              }}
                            />
                          ))}
                        </div>

                        <p className="tabular-nums text-[10px] font-medium text-[var(--text-secondary)]">
                          {day.focusedCount} ↑ · {day.neutralCount} → ·{" "}
                          {day.distractedCount} ↓ ·{" "}
                          <span className="font-semibold text-[var(--text-primary)]">
                            {formatHoursMinsCompact(day.totalFocusMs)}{" "}
                            {t("analytics.focusUpper")}
                          </span>
                        </p>

                        {day.summaryPreview && (
                          <p className="mt-1 line-clamp-2 text-[11px] leading-snug text-[var(--text-secondary)]">
                            {day.summaryPreview}
                          </p>
                        )}
                      </div>

                      <ChevronRight className="mt-3 h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" />
                    </button>
                  );
                })}
              </div>
            )}
          </div>

          {/* Panel 3: Cronología vertical detallada del día */}
          <div
            data-testid="session-log-detail"
            className="relative flex min-h-[380px] flex-col bg-[var(--bg-pane-right)] lg:min-h-0 lg:overflow-hidden"
          >
            {activeDay ? (
              <>
                <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] px-5 py-3">
                  <div>
                    <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                      {activeDay.fullDateLabel}
                    </h3>
                    <p className="tabular-nums mt-0.5 text-[11px] font-medium text-[var(--text-secondary)]">
                      {activeDay.focusedCount} ↑ · {activeDay.neutralCount} → ·{" "}
                      {activeDay.distractedCount} ↓ ·{" "}
                      {formatHoursMinsCompact(activeDay.totalFocusMs)}{" "}
                      {t("analytics.focusUpper")}
                    </p>
                  </div>

                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      data-testid="session-log-toggle-24h"
                      aria-pressed={fullDay24h}
                      title={t("calendar.fullDay24hTitle")}
                      onClick={() => setFullDay24h((v) => !v)}
                      className={`h-7 rounded-lg border px-2 text-[10px] font-semibold transition ${
                        fullDay24h
                          ? "border-[var(--accent-focus)] bg-[var(--accent-focus)]/15 text-[var(--accent-focus)]"
                          : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                      }`}
                    >
                      {t("calendar.fullDay24h")}
                    </button>

                    <div className="inline-flex items-center gap-0.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-0.5">
                      <button
                        type="button"
                        onClick={() => setZoomIdx((z) => Math.max(0, z - 1))}
                        disabled={zoomIdx === 0}
                        aria-label={t("calendar.zoomOut")}
                        className="flex h-6 w-6 items-center justify-center rounded text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] disabled:opacity-35"
                      >
                        <Minus className="h-3 w-3" />
                      </button>
                      <span className="tabular-nums min-w-[2.2rem] text-center text-[10px] font-semibold text-[var(--text-primary)]">
                        {zoomPreset.label}
                      </span>
                      <button
                        type="button"
                        onClick={() =>
                          setZoomIdx((z) =>
                            Math.min(LOG_ZOOM_LEVELS.length - 1, z + 1),
                          )
                        }
                        disabled={zoomIdx === LOG_ZOOM_LEVELS.length - 1}
                        aria-label={t("calendar.zoomIn")}
                        className="flex h-6 w-6 items-center justify-center rounded text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] disabled:opacity-35"
                      >
                        <Plus className="h-3 w-3" />
                      </button>
                    </div>
                  </div>
                </div>

                <div
                  ref={logScrollRef}
                  className="relative flex-1 overflow-y-auto px-5 py-4 pb-20"
                >
                  <div
                    className="relative"
                    style={{
                      height: `${(dayTimeline.endHour - dayTimeline.startHour + 1) * zoomPreset.hourHeight}px`,
                    }}
                  >
                    {Array.from({
                      length: dayTimeline.endHour - dayTimeline.startHour + 1,
                    }).map((_, idx) => {
                      const hour = dayTimeline.startHour + idx;
                      const hh = String(hour).padStart(2, "0");
                      return (
                        <div
                          key={hour}
                          className="absolute right-0 left-0 flex items-start"
                          style={{ top: `${idx * zoomPreset.hourHeight}px` }}
                        >
                          <span className="tabular-nums w-12 -translate-y-2 text-[10px] text-[var(--text-secondary)]">
                            {hh}:00
                          </span>
                          <div className="flex-1 border-t border-[var(--border-subtle)]/55" />
                          <button
                            type="button"
                            aria-label={t("calendar.quickCreateAt", {
                              time: `${hh}:00`,
                            })}
                            onPointerDown={(e) => {
                              if (splittingSession) {
                                setSplittingSession(null);
                                return;
                              }
                              beginDragCreate(e, hour);
                            }}
                            onClick={() => {
                              if (splittingSession) {
                                setSplittingSession(null);
                                return;
                              }
                              if (consumeDidDrag()) return;
                              setManualStartTime(`${hh}:00`);
                              setManualDurationMins(25);
                              setManualOpen(true);
                            }}
                            className="absolute right-14 left-12 cursor-pointer border-0 bg-transparent transition hover:bg-[var(--bg-surface)]/30"
                            style={{ height: `${zoomPreset.hourHeight}px` }}
                          />
                        </div>
                      );
                    })}

                    <div
                      ref={logTrackRef}
                      className="pointer-events-none absolute top-0 right-14 bottom-0 left-12"
                    >
                      {dayTimeline.blocks.map((block) => {
                        const item = block.data;
                        const s = item.session;
                        const isBreak = s.kind !== "focus";
                        const durMs =
                          s.actual_duration_ms || s.planned_duration_ms;
                        const endMs = s.ended_at_ms ?? s.started_at_ms + durMs;
                        const bgColor = isBreak
                          ? "var(--accent-break)"
                          : (item.category_color_hex ?? "#DF4848");
                        const title = isBreak
                          ? t("analytics.restLabel")
                          : s.intention || t("focus.defaultTitle");
                        const slicePct = 100 / Math.max(1, block.colCount);
                        const leftPct = block.colIndex * slicePct;
                        const widthStyle =
                          block.colCount > 1
                            ? `calc(${slicePct}% - 2px)`
                            : "100%";
                        const sessionTarget = {
                          entityKind: "session" as const,
                          id: s.id,
                          title,
                          accentColor: bgColor,
                          startedAtMs: s.started_at_ms,
                          endedAtMs: endMs,
                          laneLeft: `${leftPct}%`,
                          laneWidth: widthStyle,
                        };

                        const isSplittingThis =
                          splittingSession?.item.session.id === s.id;
                        const origStartMins = localTimestampMsToMins(
                          s.started_at_ms,
                          activeDay.dayStartMs,
                        );
                        const origEndMins = localTimestampMsToMins(
                          endMs,
                          activeDay.dayStartMs,
                        );

                        const confirmSplitHere = (targetMins: number) => {
                          const splitAtMs = minsToLocalTimestampMs(
                            activeDay.dayStartMs,
                            targetMins,
                          );
                          setSplittingSession(null);
                          void splitSession({
                            session_id: s.id,
                            split_at_ms: splitAtMs,
                          }).then((res) => {
                            if (res) {
                              recordSessionSplit({
                                firstId: res.first.id,
                                secondId: res.second.id,
                                origStartedAtMs: s.started_at_ms,
                                origEndedAtMs: endMs,
                                origPausedDurationMs: s.paused_duration_ms,
                                splitAtMs,
                                label: t("calendar.splitDone", {
                                  time: formatHmFromMins(targetMins),
                                }),
                              });
                            }
                          });
                        };

                        return (
                          <button
                            key={block.id}
                            type="button"
                            data-testid="session-log-block"
                            onPointerDown={(e) => {
                              if (splittingSession) return;
                              beginBlockDrag(e, "move", sessionTarget);
                            }}
                            onPointerMove={(e) => {
                              if (!isSplittingThis) return;
                              const rect =
                                logTrackRef.current?.getBoundingClientRect();
                              const relY =
                                rect && rect.height > 0
                                  ? e.clientY - rect.top
                                  : block.topPx + block.heightPx / 2;
                              const rawMins = yPxToMinsFromMidnight(
                                relY,
                                zoomPreset.hourHeight,
                                dayTimeline.startHour,
                              );
                              const step = e.altKey
                                ? 1
                                : getDefaultSnapMins(zoomPreset.hourHeight);
                              const snapped = snapMins(rawMins, step);
                              const clamped = Math.max(
                                origStartMins + 1,
                                Math.min(origEndMins - 1, snapped),
                              );
                              setSplittingSession({ item, splitMins: clamped });
                            }}
                            onClick={() => {
                              if (isSplittingThis) {
                                confirmSplitHere(splittingSession.splitMins);
                                return;
                              }
                              if (splittingSession) {
                                setSplittingSession(null);
                                return;
                              }
                              if (consumeDidDrag()) return;
                              setEditingItem(item);
                            }}
                            onContextMenu={(e) => {
                              e.preventDefault();
                              setHoveredId(null);
                              setContextMenu({
                                x: e.clientX,
                                y: e.clientY,
                                target: { kind: "session", item },
                              });
                            }}
                            onKeyDown={(e) => {
                              void handleBlockKeyDown(e, sessionTarget, {
                                onOpenContextMenu: () =>
                                  setContextMenu({
                                    x: 320,
                                    y: 260,
                                    target: { kind: "session", item },
                                  }),
                              });
                            }}
                            onMouseEnter={() => setHoveredId(block.id)}
                            onMouseLeave={() => setHoveredId(null)}
                            className={`group pointer-events-auto absolute overflow-hidden rounded-lg text-left text-white shadow-xs ring-1 transition select-none hover:brightness-110 ${
                              isSplittingThis
                                ? "cursor-crosshair ring-2 ring-white"
                                : "cursor-grab ring-black/20 active:cursor-grabbing dark:ring-white/15"
                            } ${
                              block.density === "compact"
                                ? "px-2.5 py-0"
                                : "px-3 py-2"
                            }`}
                            style={{
                              top: `${block.topPx}px`,
                              height: `${block.heightPx}px`,
                              left: `${leftPct}%`,
                              width: widthStyle,
                              backgroundColor: bgColor,
                              opacity:
                                draggingId === s.id
                                  ? 0.35
                                  : isBreak
                                    ? 0.72
                                    : s.status === "abandoned"
                                      ? 0.58
                                      : 0.96,
                            }}
                          >
                            {!isSplittingThis && (
                              <div
                                data-resize-edge="top"
                                title={t("calendar.resizeTopHint")}
                                onPointerDown={(e) =>
                                  beginBlockDrag(e, "resize-top", sessionTarget)
                                }
                                className={`absolute top-0 right-0 left-0 z-10 flex cursor-ns-resize items-center justify-center opacity-0 transition group-hover:opacity-100 ${
                                  block.density === "compact" ? "h-1" : "h-1.5"
                                }`}
                              >
                                <span className="pointer-events-none block h-0.5 w-6 rounded-full bg-white/85" />
                              </div>
                            )}
                            {block.density === "compact" ? (
                              <div className="flex h-full items-center justify-between gap-2 text-[11px] leading-none">
                                <span className="tabular-nums shrink-0 text-[10px] opacity-85">
                                  {formatHm(s.started_at_ms)}
                                </span>
                                <span className="min-w-0 flex-1 truncate font-semibold">
                                  {title}
                                </span>
                                <span className="tabular-nums shrink-0 text-[10px] font-semibold opacity-90">
                                  {formatHoursMinsCompact(durMs)}
                                </span>
                              </div>
                            ) : (
                              <div className="flex h-full flex-col justify-between">
                                <div className="flex items-start justify-between gap-2">
                                  <span className="line-clamp-2 text-xs font-semibold">
                                    {title}
                                  </span>
                                  {s.focus_rating && !isBreak && (
                                    <FocusRatingIcon
                                      rating={s.focus_rating}
                                      className="h-4 w-4 shrink-0"
                                    />
                                  )}
                                </div>
                                <div className="flex items-center justify-between gap-2 text-[10px] opacity-90">
                                  <span className="inline-flex min-w-0 items-center gap-1 truncate">
                                    <span className="tabular-nums">
                                      {formatHm(s.started_at_ms)}
                                    </span>
                                    {item.task_title && (
                                      <span className="inline-flex items-center gap-0.5 truncate rounded bg-black/20 px-1">
                                        <CheckSquare className="h-2.5 w-2.5 shrink-0" />
                                        <span className="truncate">
                                          {item.task_title}
                                        </span>
                                      </span>
                                    )}
                                  </span>
                                  <span className="tabular-nums shrink-0 font-semibold">
                                    {formatHoursMinsCompact(durMs)}
                                  </span>
                                </div>
                              </div>
                            )}
                            {!isSplittingThis && (
                              <div
                                data-resize-edge="bottom"
                                title={t("calendar.resizeBottomHint")}
                                onPointerDown={(e) =>
                                  beginBlockDrag(
                                    e,
                                    "resize-bottom",
                                    sessionTarget,
                                  )
                                }
                                className={`absolute right-0 bottom-0 left-0 z-10 flex cursor-ns-resize items-center justify-center opacity-0 transition group-hover:opacity-100 ${
                                  block.density === "compact" ? "h-1" : "h-1.5"
                                }`}
                              >
                                <span className="pointer-events-none block h-0.5 w-6 rounded-full bg-white/85" />
                              </div>
                            )}
                          </button>
                        );
                      })}

                      {magnetGuideTopPx !== null && (
                        <div
                          data-testid="session-log-magnet-guide"
                          className="pointer-events-none absolute right-0 left-0 z-25 border-t border-dashed border-[var(--accent-focus)]"
                          style={{ top: `${magnetGuideTopPx}px` }}
                        />
                      )}

                      {splittingSession && (() => {
                        const ss = splittingSession.item.session;
                        const ssDur =
                          ss.actual_duration_ms || ss.planned_duration_ms;
                        const ssEnd = ss.ended_at_ms ?? ss.started_at_ms + ssDur;
                        const startM = localTimestampMsToMins(
                          ss.started_at_ms,
                          activeDay.dayStartMs,
                        );
                        const endM = localTimestampMsToMins(
                          ssEnd,
                          activeDay.dayStartMs,
                        );
                        const firstMins = Math.max(
                          1,
                          splittingSession.splitMins - startM,
                        );
                        const secondMins = Math.max(
                          1,
                          endM - splittingSession.splitMins,
                        );
                        return (
                          <div
                            data-testid="session-log-split-line"
                            className="pointer-events-none absolute right-0 left-0 z-35 border-t-2 border-dashed border-white shadow-sm"
                            style={{
                              top: `${minsFromMidnightToTopPx(splittingSession.splitMins, zoomPreset.hourHeight, dayTimeline.startHour)}px`,
                            }}
                          >
                            <span className="tabular-nums -mt-5 ml-2 inline-flex items-center gap-1 rounded bg-black/80 px-2 py-0.5 text-[10px] font-semibold text-white">
                              ✂ {formatHmFromMins(splittingSession.splitMins)} ·{" "}
                              {formatDurationShort(firstMins)} /{" "}
                              {formatDurationShort(secondMins)} ·{" "}
                              {t("calendar.splitHint")}
                            </span>
                          </div>
                        );
                      })()}

                      {ghost && (
                        <div
                          data-testid="session-log-ghost-preview"
                          className={`pointer-events-none absolute z-30 flex flex-col justify-between overflow-hidden rounded-lg border-2 border-dashed px-2.5 py-1 text-white shadow-xl ${
                            ghost.hasOverlap
                              ? "border-amber-300"
                              : "border-white/90"
                          }`}
                          style={{
                            top: `${ghost.topPx}px`,
                            height: `${ghost.heightPx}px`,
                            left: ghost.left,
                            width: ghost.width,
                            backgroundColor: ghost.accentColor,
                            opacity: 0.88,
                          }}
                        >
                          <div className="flex items-center justify-between gap-2 text-[10px] font-semibold">
                            <span className="tabular-nums truncate">
                              {ghost.timeRangeLabel}
                            </span>
                            <div className="flex shrink-0 items-center gap-1">
                              {ghost.hasOverlap && (
                                <span className="rounded bg-amber-400 px-1.5 py-0.5 text-[9px] font-bold text-black">
                                  {t("calendar.overlapWarning")}
                                </span>
                              )}
                              <span className="tabular-nums rounded bg-black/30 px-1.5 py-0.5 text-[9px]">
                                {ghost.durationLabel}
                                {ghost.deltaLabel && ghost.deltaLabel !== "0m"
                                  ? ` (${ghost.deltaLabel})`
                                  : ""}
                              </span>
                            </div>
                          </div>
                        </div>
                      )}

                      {hoveredBlock && !ghost && (
                        <div
                          role="tooltip"
                          className="pointer-events-none absolute right-0 left-0 z-30 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]/95 p-3 text-left shadow-xl backdrop-blur-md"
                          style={{
                            top: `${Math.max(4, hoveredBlock.topPx - 4)}px`,
                            transform:
                              hoveredBlock.topPx > 100
                                ? "translateY(-100%)"
                                : "translateY(34px)",
                          }}
                        >
                          <div className="flex items-center justify-between gap-2 text-[10px] text-[var(--text-secondary)]">
                            <span>
                              {hoveredBlock.data.category_name ??
                                t("analytics.restLabel")}
                            </span>
                            <span className="tabular-nums font-semibold text-[var(--text-primary)]">
                              {formatHm(hoveredBlock.data.session.started_at_ms)}{" "}
                              →{" "}
                              {hoveredBlock.data.session.ended_at_ms
                                ? formatHm(hoveredBlock.data.session.ended_at_ms)
                                : t("focus.now")}
                            </span>
                          </div>
                          <p className="mt-1 text-xs font-semibold text-[var(--text-primary)]">
                            {hoveredBlock.data.session.intention ||
                              t("focus.defaultTitle")}
                          </p>
                          {hoveredBlock.data.session.notes && (
                            <p className="mt-1 line-clamp-2 text-[11px] text-[var(--text-secondary)]">
                              {hoveredBlock.data.session.notes}
                            </p>
                          )}
                        </div>
                      )}
                    </div>

                    {/* Conectores de descanso / brechas en margen derecho */}
                    {dayTimeline.gapConnectors.map((gap) => (
                      <div
                        key={gap.id}
                        className="tabular-nums pointer-events-none absolute right-0 flex w-12 -translate-y-1/2 items-center justify-end gap-0.5 text-[9px] font-medium text-[var(--text-secondary)]"
                        style={{ top: `${gap.topPx}px` }}
                      >
                        <Zap className="h-2.5 w-2.5" />
                        <span>{gap.mins}M</span>
                      </div>
                    ))}
                  </div>
                </div>

                {/* Botón flotante + sesión manual */}
                <button
                  type="button"
                  onClick={() => setManualOpen(true)}
                  aria-label={t("calendar.addManual")}
                  className="absolute right-5 bottom-5 z-20 flex h-11 w-11 items-center justify-center rounded-full bg-[var(--accent-focus)] text-white shadow-lg transition hover:scale-105"
                >
                  <Plus className="h-5 w-5" />
                </button>
              </>
            ) : (
              <div className="flex flex-1 items-center justify-center p-6 text-xs text-[var(--text-secondary)]">
                {t("analytics.logSelectDay")}
              </div>
            )}
          </div>
        </div>
      )}

      {editingItem && (
        <EditSessionModal
          item={editingItem}
          onDeleted={(deleted) => recordSessionDeleted(deleted.session.id)}
          onTimingUpdated={recordSessionRescheduled}
          onClose={() => setEditingItem(null)}
        />
      )}

      {manualOpen && activeDay && (
        <ManualSessionModal
          dayStartMs={activeDay.dayStartMs}
          initialStartTime={manualStartTime}
          initialDurationMins={manualDurationMins}
          onClose={() => setManualOpen(false)}
        />
      )}

      {contextMenu && activeDay && (() => {
        const mergeCands =
          contextMenu.target.kind === "session"
            ? findMergeCandidates(contextMenu.target.item, activeDay.sessions)
            : { prev: null, next: null };
        return (
        <Suspense fallback={null}>
          <TimelineContextMenu
            menu={contextMenu}
            onClose={() => setContextMenu(null)}
            mergePrevCandidate={mergeCands.prev}
            mergeNextCandidate={mergeCands.next}
            onStartSplitSession={(item) => {
              const s = item.session;
              const durMs = s.actual_duration_ms || s.planned_duration_ms;
              const endMs = s.ended_at_ms ?? s.started_at_ms + durMs;
              const midMs = Math.round((s.started_at_ms + endMs) / 2);
              const midMins = localTimestampMsToMins(
                midMs,
                activeDay.dayStartMs,
              );
              const startMins = localTimestampMsToMins(
                s.started_at_ms,
                activeDay.dayStartMs,
              );
              const endMins = localTimestampMsToMins(endMs, activeDay.dayStartMs);
              setSplittingSession({
                item,
                splitMins: Math.max(
                  startMins + 1,
                  Math.min(endMins - 1, midMins),
                ),
              });
            }}
            onMergeSession={(primaryItem, secondaryItem) => {
              const p = primaryItem.session;
              const pDur = p.actual_duration_ms || p.planned_duration_ms;
              const pEnd = p.ended_at_ms ?? p.started_at_ms + pDur;
              void mergeSessions({
                primary_session_id: p.id,
                secondary_session_id: secondaryItem.session.id,
              }).then((merged) => {
                if (merged) {
                  recordSessionsMerged({
                    primaryId: p.id,
                    secondaryId: secondaryItem.session.id,
                    prevPrimary: {
                      category_id: p.category_id,
                      task_id: p.task_id ?? null,
                      intention: p.intention,
                      notes: p.notes,
                      rating: p.focus_rating,
                      started_at_ms: p.started_at_ms,
                      ended_at_ms: pEnd,
                      paused_duration_ms: p.paused_duration_ms,
                    },
                    label: t("calendar.mergedSessions", {
                      dur: formatHoursMinsCompact(merged.actual_duration_ms),
                    }),
                  });
                }
              });
            }}
          onAdjustSessionDuration={(item, deltaMins) => {
            const s = item.session;
            const durMs = s.actual_duration_ms || s.planned_duration_ms;
            const prevEnd = s.ended_at_ms ?? s.started_at_ms + durMs;
            const nextEnd = Math.max(
              s.started_at_ms + 60_000,
              Math.min(s.started_at_ms + 43_200_000, prevEnd + deltaMins * 60_000),
            );
            void rescheduleSession({
              session_id: s.id,
              started_at_ms: s.started_at_ms,
              ended_at_ms: nextEnd,
            }).then(() =>
              recordSessionRescheduled({
                sessionId: s.id,
                prevStartedAtMs: s.started_at_ms,
                prevEndedAtMs: prevEnd,
                nextStartedAtMs: s.started_at_ms,
                nextEndedAtMs: nextEnd,
              }),
            );
          }}
          onShiftSessionDay={(item, dayDelta) => {
            const s = item.session;
            const durMs = s.actual_duration_ms || s.planned_duration_ms;
            const prevEnd = s.ended_at_ms ?? s.started_at_ms + durMs;
            const nextStart = s.started_at_ms + dayDelta * 86_400_000;
            const nextEnd = prevEnd + dayDelta * 86_400_000;
            void rescheduleSession({
              session_id: s.id,
              started_at_ms: nextStart,
              ended_at_ms: nextEnd,
            }).then(() =>
              recordSessionRescheduled({
                sessionId: s.id,
                prevStartedAtMs: s.started_at_ms,
                prevEndedAtMs: prevEnd,
                nextStartedAtMs: nextStart,
                nextEndedAtMs: nextEnd,
              }),
            );
          }}
          onDuplicateSession={(item) => {
            const s = item.session;
            const durMs = s.actual_duration_ms || s.planned_duration_ms;
            const endMs = s.ended_at_ms ?? s.started_at_ms + durMs;
            const origStartMins = localTimestampMsToMins(
              s.started_at_ms,
              activeDay.dayStartMs,
            );
            const origEndMins = localTimestampMsToMins(
              endMs,
              activeDay.dayStartMs,
            );
            const dupStartMins = computeDuplicatedStartMins(
              origStartMins,
              origEndMins,
            );
            const dupStartMs = minsToLocalTimestampMs(
              activeDay.dayStartMs,
              dupStartMins,
            );
            void duplicateSession({
              session_id: s.id,
              started_at_ms: dupStartMs,
            }).then((dup) => {
              if (dup) {
                recordSessionDuplicated(
                  dup.id,
                  t("calendar.duplicatedSession", {
                    time: formatHmFromMins(dupStartMins),
                  }),
                );
              }
            });
          }}
          onEditSession={(item) => setEditingItem(item)}
          onDeleteSession={(item) => {
            void deleteSession(item.session.id).then(() =>
              recordSessionDeleted(item.session.id),
            );
          }}
        />
        </Suspense>
        );
      })()}

      {toast && (
        <div
          role="status"
          data-testid="session-log-undo-toast"
          className="fixed right-6 bottom-6 z-40 flex items-center gap-3 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]/95 px-3.5 py-2 text-xs text-[var(--text-primary)] shadow-2xl backdrop-blur-md"
        >
          <span>{toast.message}</span>
          {toast.canUndo && (
            <button
              type="button"
              onClick={() => void undo()}
              className="inline-flex items-center gap-1 rounded-lg bg-[var(--accent-focus)] px-2.5 py-1 text-[11px] font-semibold text-white hover:brightness-110"
            >
              <RotateCcw className="h-3 w-3" />
              {t("calendar.undo")}
            </button>
          )}
          <button
            type="button"
            onClick={dismissToast}
            aria-label={t("common.close")}
            className="rounded p-0.5 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}
    </div>
  );
}
