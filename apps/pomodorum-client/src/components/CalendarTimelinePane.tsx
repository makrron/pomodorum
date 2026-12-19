import { lazy, Suspense, useEffect, useMemo, useRef, useState } from "react";
import {
  Calendar as CalendarIcon,
  CalendarPlus,
  CheckSquare,
  ChevronLeft,
  ChevronRight,
  ExternalLink,
  List,
  MapPin,
  Minus,
  Pencil,
  Play,
  Plus,
  RotateCcw,
  Rows3,
  Trash2,
  X,
} from "lucide-react";

import {
  useTimelineDirectEdit,
  type NeighborInterval,
  type QuickCreateSelection,
} from "../hooks/useTimelineDirectEdit";
import { useI18n } from "../lib/i18n";
import {
  computeDuplicatedStartMins,
  decodeTaskDragPayload,
  findMergeCandidates,
  formatDurationShort,
  formatHmFromMins,
  getDefaultSnapMins,
  localTimestampMsToMins,
  minsFromMidnightToTopPx,
  minsToLocalTimestampMs,
  snapMins,
  TASK_DRAG_MIME,
  yPxToMinsFromMidnight,
} from "../lib/timelineInteraction";
import {
  assignDualLaneWidths,
  layoutTimelineTrack,
  TIMELINE_ZOOM_PRESETS,
  type BlockDensity,
  type TimelineTrackInput,
  type TimelineZoomId,
} from "../lib/timelineLayout";
import type {
  AgendaEvent,
  ExternalCalendarEvent,
  SessionHistoryItem,
} from "../lib/types";
import { useDismiss, useMinuteClock } from "../lib/useDismiss";
import { usePomodorumStore } from "../store/usePomodorumStore";
import { EditSessionModal } from "./EditSessionModal";
import { ManualSessionModal } from "./ManualSessionModal";
import type { TimelineContextMenuState } from "./TimelineContextMenu";

const AgendaEventModal = lazy(() =>
  import("./AgendaEventModal").then((m) => ({
    default: m.AgendaEventModal,
  })),
);

const TimelineContextMenu = lazy(() =>
  import("./TimelineContextMenu").then((m) => ({
    default: m.TimelineContextMenu,
  })),
);

const DAY_MS = 86_400_000;
const START_HOUR = 0;
const END_HOUR = 23;
const VIEW_MODE_STORAGE_KEY = "pomodorum.timeline.viewMode";
const ZOOM_STORAGE_KEY = "pomodorum.timeline.zoom";

type TimelineViewMode = "timeline" | "list";

interface LiveBlockData {
  topPx: number;
  startMinsFromMidnight: number;
  durationMins: number;
  startedAtMs: number;
  bgColor: string;
  title: string;
  categoryName: string | null;
  taskTitle: string | null;
  startLabel: string;
  timerLabel: string;
}

type LeftTrackEntry =
  | { kind: "agenda"; event: AgendaEvent }
  | { kind: "external"; event: ExternalCalendarEvent };

type RightTrackEntry =
  | { kind: "session"; item: SessionHistoryItem }
  | { kind: "live"; live: LiveBlockData };

interface HoveredBlockInfo {
  title: string;
  timeRange: string;
  durationLabel: string;
  badge?: string | null;
  taskTitle?: string | null;
  notes?: string | null;
  hint: string;
  accentColor: string;
  topPx: number;
  heightPx: number;
}

function formatHm(ms: number): string {
  const d = new Date(ms);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

function minsFromMidnightLocal(ms: number): number {
  const d = new Date(ms);
  return (d.getHours() - START_HOUR) * 60 + d.getMinutes();
}

function readStoredViewMode(): TimelineViewMode {
  try {
    const raw = window.localStorage.getItem(VIEW_MODE_STORAGE_KEY);
    if (raw === "list" || raw === "timeline") return raw;
  } catch {
    // ignore storage errors
  }
  return "timeline";
}

function readStoredZoomId(): TimelineZoomId {
  try {
    const raw = window.localStorage.getItem(ZOOM_STORAGE_KEY);
    if (TIMELINE_ZOOM_PRESETS.some((p) => p.id === raw)) {
      return raw as TimelineZoomId;
    }
  } catch {
    // ignore storage errors
  }
  return "normal";
}

function blockHorizontalStyle(
  fullWidth: boolean,
  lane: "left" | "right",
  colIndex: number,
  colCount: number,
): { left: string; width: string } {
  const laneLeftPct = fullWidth ? 0 : lane === "left" ? 0 : 51;
  const laneWidthPct = fullWidth ? 100 : 49;
  const safeCount = Math.max(1, colCount);
  const slicePct = laneWidthPct / safeCount;
  const leftPct = laneLeftPct + colIndex * slicePct;
  const gapPx = safeCount > 1 ? 2 : 0;
  return {
    left: `${leftPct}%`,
    width: gapPx > 0 ? `calc(${slicePct}% - ${gapPx}px)` : `${slicePct}%`,
  };
}

export function CalendarTimelinePane() {
  const selectedCalendarDayMs = usePomodorumStore(
    (s) => s.selectedCalendarDayMs,
  );
  const setSelectedCalendarDayMs = usePomodorumStore(
    (s) => s.setSelectedCalendarDayMs,
  );
  const calendarSessions = usePomodorumStore((s) => s.calendarSessions);
  const externalEvents = usePomodorumStore((s) => s.externalEvents);
  const calendarAgendaEvents = usePomodorumStore(
    (s) => s.calendarAgendaEvents,
  );
  const focusOnExternalEvent = usePomodorumStore(
    (s) => s.focusOnExternalEvent,
  );
  const focusOnAgendaEvent = usePomodorumStore((s) => s.focusOnAgendaEvent);
  const deleteAgendaEvent = usePomodorumStore((s) => s.deleteAgendaEvent);
  const saveAgendaEvent = usePomodorumStore((s) => s.saveAgendaEvent);
  const rescheduleAgendaEvent = usePomodorumStore(
    (s) => s.rescheduleAgendaEvent,
  );
  const rescheduleSession = usePomodorumStore((s) => s.rescheduleSession);
  const duplicateSession = usePomodorumStore((s) => s.duplicateSession);
  const splitSession = usePomodorumStore((s) => s.splitSession);
  const mergeSessions = usePomodorumStore((s) => s.mergeSessions);
  const deleteSession = usePomodorumStore((s) => s.deleteSession);
  const logManualSession = usePomodorumStore((s) => s.logManualSession);
  const todaySummary = usePomodorumStore((s) => s.todaySummary);
  const snapshot = usePomodorumStore((s) => s.snapshot);
  const categories = usePomodorumStore((s) => s.categories);
  const tasks = usePomodorumStore((s) => s.tasks);
  const selectedDurationMins = usePomodorumStore(
    (s) => s.selectedDurationMins,
  );
  const selectedBreakMins = usePomodorumStore((s) => s.selectedBreakMins);
  const dialMode = usePomodorumStore((s) => s.dialMode);
  const preferences = usePomodorumStore((s) => s.preferences);
  const { locale, t } = useI18n();

  const [viewMode, setViewMode] = useState<TimelineViewMode>(readStoredViewMode);
  const [zoomId, setZoomId] = useState<TimelineZoomId>(readStoredZoomId);
  const [manualOpen, setManualOpen] = useState(false);
  const [manualStartTime, setManualStartTime] = useState("10:00");
  const [manualDurationMins, setManualDurationMins] = useState(25);
  const [agendaEventModalOpen, setAgendaEventModalOpen] = useState(false);
  const [agendaStartHm, setAgendaStartHm] = useState("10:00");
  const [agendaEndHm, setAgendaEndHm] = useState("11:00");
  const [quickCreateRange, setQuickCreateRange] =
    useState<QuickCreateSelection | null>(null);
  const quickCreateRef = useRef<HTMLDivElement | null>(null);
  useDismiss(
    quickCreateRange !== null,
    () => setQuickCreateRange(null),
    quickCreateRef,
  );
  const [editingAgendaEvent, setEditingAgendaEvent] =
    useState<AgendaEvent | null>(null);
  const [editingItem, setEditingItem] = useState<SessionHistoryItem | null>(
    null,
  );
  const [selectedExternal, setSelectedExternal] =
    useState<ExternalCalendarEvent | null>(null);
  const [selectedAgendaEvent, setSelectedAgendaEvent] =
    useState<AgendaEvent | null>(null);
  const [hoveredBlock, setHoveredBlock] = useState<HoveredBlockInfo | null>(
    null,
  );
  const [contextMenu, setContextMenu] =
    useState<TimelineContextMenuState | null>(null);
  const [splittingSession, setSplittingSession] = useState<{
    item: SessionHistoryItem;
    splitMins: number;
  } | null>(null);
  const [taskDropPreview, setTaskDropPreview] = useState<{
    startMins: number;
    endMins: number;
    title: string;
    colorHex: string;
  } | null>(null);
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const trackRef = useRef<HTMLDivElement | null>(null);

  const zoomIndex = Math.max(
    0,
    TIMELINE_ZOOM_PRESETS.findIndex((p) => p.id === zoomId),
  );
  const activeZoom = TIMELINE_ZOOM_PRESETS[zoomIndex] ?? TIMELINE_ZOOM_PRESETS[1];
  const hourHeight = activeZoom.hourHeight;

  const now = new Date();
  const todayStart = new Date(
    now.getFullYear(),
    now.getMonth(),
    now.getDate(),
  ).getTime();
  const isToday = selectedCalendarDayMs === todayStart;
  const liveNowMs = useMinuteClock(isToday);
  const liveNow = new Date(liveNowMs);

  const selectedDate = new Date(selectedCalendarDayMs);
  const jsDay = selectedDate.getDay();
  const mondayOffset = jsDay === 0 ? -6 : 1 - jsDay;
  const weekStartMs = selectedCalendarDayMs + mondayOffset * DAY_MS;

  const nowMinutesFromStart =
    (liveNow.getHours() - START_HOUR) * 60 + liveNow.getMinutes();
  const nowTopPx = Math.max(
    0,
    Math.min(
      (END_HOUR - START_HOUR + 1) * hourHeight,
      (nowMinutesFromStart / 60) * hourHeight,
    ),
  );
  const nowTopRef = useRef(nowTopPx);
  nowTopRef.current = nowTopPx;
  const prevHourHeightRef = useRef(hourHeight);

  // Auto-scroll inicial al cambiar de día o al volver a vista Cronología
  useEffect(() => {
    if (viewMode !== "timeline") return;
    const el = scrollRef.current;
    if (!el || typeof el.scrollTo !== "function") return;
    const targetTop = isToday
      ? Math.max(0, nowTopRef.current - 140)
      : 8 * hourHeight;
    el.scrollTop = targetTop;
  }, [isToday, selectedCalendarDayMs, viewMode, hourHeight]);

  // Preservar la hora visible en el centro al cambiar zoom
  const handleChangeZoom = (nextIdx: number) => {
    const clamped = Math.max(
      0,
      Math.min(TIMELINE_ZOOM_PRESETS.length - 1, nextIdx),
    );
    const nextPreset = TIMELINE_ZOOM_PRESETS[clamped];
    if (!nextPreset || nextPreset.id === zoomId) return;

    const el = scrollRef.current;
    const oldHeight = prevHourHeightRef.current;
    if (el && oldHeight > 0 && el.clientHeight > 0) {
      const centerRatio = (el.scrollTop + el.clientHeight / 2) / oldHeight;
      requestAnimationFrame(() => {
        if (!scrollRef.current) return;
        scrollRef.current.scrollTop = Math.max(
          0,
          centerRatio * nextPreset.hourHeight -
            scrollRef.current.clientHeight / 2,
        );
      });
    }
    prevHourHeightRef.current = nextPreset.hourHeight;
    setZoomId(nextPreset.id);
    try {
      window.localStorage.setItem(ZOOM_STORAGE_KEY, nextPreset.id);
    } catch {
      // ignore storage errors
    }
  };

  const handleChangeViewMode = (mode: TimelineViewMode) => {
    setViewMode(mode);
    setHoveredBlock(null);
    try {
      window.localStorage.setItem(VIEW_MODE_STORAGE_KEY, mode);
    } catch {
      // ignore storage errors
    }
  };

  const weekdays = t("calendar.weekdays").split(",");

  const isRunningBlock =
    snapshot.phase === "focusing" ||
    snapshot.phase === "paused" ||
    snapshot.phase === "focus_overflow" ||
    snapshot.phase === "on_break" ||
    snapshot.phase === "break_overflow";

  const visibleSessions = useMemo(() => {
    if (!isRunningBlock || !snapshot.session_id) return calendarSessions;
    return calendarSessions.filter(
      (item) =>
        !(
          item.session.id === snapshot.session_id &&
          item.session.status === "active"
        ),
    );
  }, [calendarSessions, isRunningBlock, snapshot.session_id]);

  const dayStats = useMemo(() => {
    if (
      isToday &&
      calendarSessions.length === 0 &&
      todaySummary.total_focus_ms > 0
    ) {
      return {
        completed: todaySummary.completed_focus_sessions,
        totalFocusMs: todaySummary.total_focus_ms,
        focused: todaySummary.focused_count,
        neutral: todaySummary.neutral_count,
        distracted: todaySummary.distracted_count,
      };
    }

    let completed = 0;
    let totalFocusMs = 0;
    let focused = 0;
    let neutral = 0;
    let distracted = 0;

    for (const item of calendarSessions) {
      const s = item.session;
      if (s.kind !== "focus" || s.status !== "completed") continue;
      completed += 1;
      totalFocusMs += s.actual_duration_ms;
      if (s.focus_rating === "focused") focused += 1;
      else if (s.focus_rating === "neutral") neutral += 1;
      else if (s.focus_rating === "distracted") distracted += 1;
    }
    return { completed, totalFocusMs, focused, neutral, distracted };
  }, [calendarSessions, isToday, todaySummary]);

  const totalFocusLabel = useMemo(() => {
    const mins = Math.round(dayStats.totalFocusMs / 60_000);
    return t("calendar.focusTotal", {
      h: Math.floor(mins / 60),
      m: mins % 60,
    });
  }, [dayStats.totalFocusMs, t]);

  const previewMins =
    dialMode === "focus" ? selectedDurationMins : selectedBreakMins;
  const previewHeightPx = Math.max(22, (previewMins / 60) * hourHeight);
  const goalSessions = preferences?.daily_goal_sessions ?? 8;
  const goalProgress = Math.min(
    100,
    Math.round((dayStats.completed / Math.max(1, goalSessions)) * 100),
  );

  const liveBlock: LiveBlockData | null = useMemo(() => {
    if (!isToday || !isRunningBlock || !snapshot.started_at_utc_ms) {
      return null;
    }
    const minsFromStart = minsFromMidnightLocal(snapshot.started_at_utc_ms);
    const topPx = Math.max(0, (minsFromStart / 60) * hourHeight);
    const isBreak =
      snapshot.phase === "on_break" || snapshot.phase === "break_overflow";
    const elapsedMs =
      snapshot.phase === "focus_overflow" || snapshot.phase === "break_overflow"
        ? snapshot.planned_duration_ms + snapshot.overtime_ms
        : Math.max(60_000, snapshot.planned_duration_ms - snapshot.remaining_ms);
    const durationMins = Math.max(1, elapsedMs / 60_000);
    const cat = categories.find((c) => c.id === snapshot.category_id);
    const liveTask = snapshot.task_id
      ? tasks.find((tk) => tk.task.id === snapshot.task_id)
      : undefined;
    return {
      topPx,
      startMinsFromMidnight: minsFromStart,
      durationMins,
      startedAtMs: snapshot.started_at_utc_ms,
      bgColor: isBreak ? "#565656" : (cat?.color_hex ?? "#DF4848"),
      title:
        snapshot.intention ||
        (isBreak ? t("focus.breakLabel") : t("focus.defaultTitle")),
      categoryName: cat?.name ?? null,
      taskTitle: isBreak ? null : (liveTask?.task.title ?? null),
      startLabel: formatHm(snapshot.started_at_utc_ms),
      timerLabel:
        snapshot.phase === "focus_overflow" || snapshot.phase === "break_overflow"
          ? `+${snapshot.formatted_remaining}`
          : snapshot.formatted_remaining,
    };
  }, [categories, hourHeight, isRunningBlock, isToday, snapshot, t, tasks]);

  const externalVisible = useMemo(
    () => externalEvents.filter((ev) => !ev.is_pomodorum_export),
    [externalEvents],
  );
  const allDayEvents = useMemo(
    () => externalVisible.filter((ev) => ev.all_day),
    [externalVisible],
  );
  const allDayAgendaEvents = useMemo(
    () => calendarAgendaEvents.filter((ev) => ev.all_day),
    [calendarAgendaEvents],
  );
  const timedExternalEvents = useMemo(
    () => externalVisible.filter((ev) => !ev.all_day),
    [externalVisible],
  );
  const timedAgendaEvents = useMemo(
    () => calendarAgendaEvents.filter((ev) => !ev.all_day),
    [calendarAgendaEvents],
  );

  const neighborIntervals = useMemo<NeighborInterval[]>(() => {
    const out: NeighborInterval[] = [];
    for (const item of visibleSessions) {
      const s = item.session;
      const durMs = s.actual_duration_ms || s.planned_duration_ms;
      const endMs = s.ended_at_ms ?? s.started_at_ms + durMs;
      out.push({
        id: s.id,
        entityKind: "session",
        startMins: localTimestampMsToMins(
          s.started_at_ms,
          selectedCalendarDayMs,
        ),
        endMins: localTimestampMsToMins(endMs, selectedCalendarDayMs),
      });
    }
    for (const ev of timedAgendaEvents) {
      out.push({
        id: ev.id,
        entityKind: "agenda",
        startMins: localTimestampMsToMins(
          ev.starts_at_ms,
          selectedCalendarDayMs,
        ),
        endMins: localTimestampMsToMins(ev.ends_at_ms, selectedCalendarDayMs),
      });
    }
    for (const ev of timedExternalEvents) {
      out.push({
        id: ev.id,
        startMins: localTimestampMsToMins(
          ev.starts_at_ms,
          selectedCalendarDayMs,
        ),
        endMins: localTimestampMsToMins(ev.ends_at_ms, selectedCalendarDayMs),
      });
    }
    return out;
  }, [
    selectedCalendarDayMs,
    timedAgendaEvents,
    timedExternalEvents,
    visibleSessions,
  ]);

  const {
    ghost,
    draggingId,
    magnetGuideTopPx,
    dropTargetDayMs,
    toast,
    beginBlockDrag,
    beginDragCreate,
    consumeDidDrag,
    recordSessionDeleted,
    recordSessionRescheduled,
    recordAgendaDeleted,
    recordAgendaRescheduled,
    recordSessionDuplicated,
    recordAgendaCreated,
    recordSessionSplit,
    recordSessionsMerged,
    handleBlockKeyDown,
    undo,
    dismissToast,
  } = useTimelineDirectEdit({
    scrollRef,
    trackRef,
    dayStartMs: selectedCalendarDayMs,
    hourHeight,
    startHour: START_HOUR,
    neighborIntervals,
    onDragCreateComplete: (range) => setQuickCreateRange(range),
  });

  useEffect(() => {
    setSplittingSession(null);
  }, [selectedCalendarDayMs, viewMode]);

  useEffect(() => {
    if (!splittingSession) return;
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
      const origStartMins = localTimestampMsToMins(
        s.started_at_ms,
        selectedCalendarDayMs,
      );
      const origEndMins = localTimestampMsToMins(endMs, selectedCalendarDayMs);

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
        const splitAtMs = minsToLocalTimestampMs(
          selectedCalendarDayMs,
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
      }
    };
    window.addEventListener("keydown", onKey, { capture: true });
    return () =>
      window.removeEventListener("keydown", onKey, { capture: true });
  }, [
    splittingSession,
    selectedCalendarDayMs,
    splitSession,
    recordSessionSplit,
    t,
  ]);

  const upcomingConflict = useMemo(() => {
    if (!isToday || snapshot.phase !== "idle" || dialMode !== "focus") {
      return null;
    }
    const horizonMs = liveNowMs + selectedDurationMins * 60_000;
    const candidates = [
      ...timedAgendaEvents.map((ev) => ({
        title: ev.title,
        starts_at_ms: ev.starts_at_ms,
      })),
      ...timedExternalEvents.map((ev) => ({
        title: ev.title,
        starts_at_ms: ev.starts_at_ms,
      })),
    ].sort((a, b) => a.starts_at_ms - b.starts_at_ms);
    const nextEv = candidates.find(
      (ev) => ev.starts_at_ms > liveNowMs && ev.starts_at_ms < horizonMs,
    );
    if (!nextEv) return null;
    const minsUntil = Math.max(
      1,
      Math.round((nextEv.starts_at_ms - liveNowMs) / 60_000),
    );
    return { title: nextEv.title, mins: minsUntil };
  }, [
    dialMode,
    isToday,
    liveNowMs,
    selectedDurationMins,
    snapshot.phase,
    timedAgendaEvents,
    timedExternalEvents,
  ]);

  // Layout sin solapamientos para carril de eventos (izquierda) y sesiones (derecha)
  const dualLaneLayout = useMemo(() => {
    const leftInputs: TimelineTrackInput<LeftTrackEntry>[] = [
      ...timedAgendaEvents.map((ev) => ({
        id: `ag-${ev.id}`,
        startMinsFromMidnight: minsFromMidnightLocal(ev.starts_at_ms),
        durationMins: Math.max(15, (ev.ends_at_ms - ev.starts_at_ms) / 60_000),
        data: { kind: "agenda" as const, event: ev },
      })),
      ...timedExternalEvents.map((ev) => ({
        id: `ext-${ev.id}`,
        startMinsFromMidnight: minsFromMidnightLocal(ev.starts_at_ms),
        durationMins: Math.max(15, (ev.ends_at_ms - ev.starts_at_ms) / 60_000),
        data: { kind: "external" as const, event: ev },
      })),
    ];

    const rightInputs: TimelineTrackInput<RightTrackEntry>[] =
      visibleSessions.map((item) => {
        const s = item.session;
        const durMs = s.actual_duration_ms || s.planned_duration_ms;
        return {
          id: `ses-${s.id}`,
          startMinsFromMidnight: minsFromMidnightLocal(s.started_at_ms),
          durationMins: Math.max(1, durMs / 60_000),
          data: { kind: "session" as const, item },
        };
      });

    if (liveBlock) {
      rightInputs.push({
        id: "live-active",
        startMinsFromMidnight: liveBlock.startMinsFromMidnight,
        durationMins: liveBlock.durationMins,
        minHeightPx: 28,
        data: { kind: "live" as const, live: liveBlock },
      });
    }

    const leftPlaced = layoutTimelineTrack(leftInputs, hourHeight);
    const rightPlaced = layoutTimelineTrack(rightInputs, hourHeight);
    return assignDualLaneWidths(leftPlaced, rightPlaced);
  }, [
    hourHeight,
    liveBlock,
    timedAgendaEvents,
    timedExternalEvents,
    visibleSessions,
  ]);

  // Elementos ordenados cronológicamente para la vista Lista
  const chronologicalList = useMemo(() => {
    type ListEntry =
      | { id: string; sortMs: number; kind: "agenda"; event: AgendaEvent }
      | {
          id: string;
          sortMs: number;
          kind: "external";
          event: ExternalCalendarEvent;
        }
      | {
          id: string;
          sortMs: number;
          kind: "session";
          item: SessionHistoryItem;
        }
      | { id: string; sortMs: number; kind: "live"; live: LiveBlockData };

    const entries: ListEntry[] = [
      ...timedAgendaEvents.map((ev) => ({
        id: `ag-${ev.id}`,
        sortMs: ev.starts_at_ms,
        kind: "agenda" as const,
        event: ev,
      })),
      ...timedExternalEvents.map((ev) => ({
        id: `ext-${ev.id}`,
        sortMs: ev.starts_at_ms,
        kind: "external" as const,
        event: ev,
      })),
      ...visibleSessions.map((item) => ({
        id: `ses-${item.session.id}`,
        sortMs: item.session.started_at_ms,
        kind: "session" as const,
        item,
      })),
    ];
    if (liveBlock) {
      entries.push({
        id: "live-active",
        sortMs: liveBlock.startedAtMs,
        kind: "live" as const,
        live: liveBlock,
      });
    }
    return entries.sort((a, b) => a.sortMs - b.sortMs);
  }, [liveBlock, timedAgendaEvents, timedExternalEvents, visibleSessions]);

  const timelineTotalHeightPx = (END_HOUR - START_HOUR + 1) * hourHeight;

  const renderEventBody = (
    density: BlockDensity,
    startMs: number,
    badge: string,
    title: string,
  ) => {
    if (density === "compact") {
      return (
        <div className="flex h-full items-center justify-between gap-1.5 text-[11px] leading-none">
          <span className="tabular-nums shrink-0 text-[10px] text-[var(--text-secondary)]">
            {formatHm(startMs)}
          </span>
          <span className="min-w-0 flex-1 truncate font-semibold">
            {title}
          </span>
          <span className="shrink-0 truncate text-[9px] text-[var(--text-secondary)]">
            {badge}
          </span>
        </div>
      );
    }
    return (
      <>
        <div className="flex items-center justify-between gap-1 text-[10px] text-[var(--text-secondary)]">
          <span className="tabular-nums">{formatHm(startMs)}</span>
          <span className="truncate">{badge}</span>
        </div>
        <div className="truncate text-[11px] font-semibold">{title}</div>
      </>
    );
  };

  return (
    <div className="relative flex h-full flex-col bg-[var(--bg-pane-right)]">
      {/* Cabecera semanal */}
      <div className="border-b border-[var(--border-subtle)] px-4 pt-4 pb-3">
        <div className="flex items-center justify-between gap-2">
          <button
            type="button"
            onClick={() =>
              setSelectedCalendarDayMs(selectedCalendarDayMs - 7 * DAY_MS)
            }
            aria-label={t("calendar.prevWeek")}
            className="flex h-7 w-7 items-center justify-center rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)]/40 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
          >
            <ChevronLeft className="h-4 w-4" />
          </button>
          <button
            type="button"
            onClick={() => setSelectedCalendarDayMs(todayStart)}
            className="h-7 flex-1 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)]/40 text-xs font-medium text-[var(--text-primary)] hover:bg-[var(--bg-elevated)]"
          >
            {isToday
              ? t("calendar.today")
              : selectedDate.toLocaleDateString(locale, {
                  day: "numeric",
                  month: "short",
                })}
          </button>
          <button
            type="button"
            onClick={() =>
              setSelectedCalendarDayMs(selectedCalendarDayMs + 7 * DAY_MS)
            }
            aria-label={t("calendar.nextWeek")}
            className="flex h-7 w-7 items-center justify-center rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)]/40 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
          >
            <ChevronRight className="h-4 w-4" />
          </button>
        </div>

        <div className="mt-3 grid grid-cols-7 gap-1">
          {weekdays.map((label, idx) => {
            const dayMs = weekStartMs + idx * DAY_MS;
            const d = new Date(dayMs);
            const active = dayMs === selectedCalendarDayMs;
            const isDayToday = dayMs === todayStart;
            return (
              <button
                key={`${label}-${idx}`}
                type="button"
                data-day-drop-ms={dayMs}
                data-day-drop-label={`${label} ${d.getDate()}`}
                onClick={() => setSelectedCalendarDayMs(dayMs)}
                className={`flex flex-col items-center rounded-md py-1 text-center transition ${
                  dropTargetDayMs === dayMs
                    ? "bg-[var(--accent-focus)]/20 text-[var(--text-primary)] ring-2 ring-[var(--accent-focus)]"
                    : active
                      ? "bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                      : "text-[var(--text-secondary)] hover:bg-[var(--bg-surface)]/40"
                }`}
              >
                <span className="text-[9px] font-medium tracking-wider">
                  {label}
                </span>
                <span className="tabular-nums text-xs font-semibold">
                  {d.getDate()}
                </span>
                {isDayToday && (
                  <span className="mt-0.5 h-1 w-1 rounded-full bg-[var(--accent-focus)]" />
                )}
              </button>
            );
          })}
        </div>

        <div className="tabular-nums mt-3 flex items-center justify-center gap-3 text-[11px] font-semibold tracking-wide text-[var(--text-primary)]">
          <span>
            {dayStats.focused} ↑ · {dayStats.neutral} → · {dayStats.distracted} ↓
          </span>
          <span className="text-[var(--text-secondary)]">{totalFocusLabel}</span>
        </div>

        <div className="mx-auto mt-2 h-1.5 w-36 overflow-hidden rounded-full bg-[var(--bg-elevated)]">
          <div
            className="h-full rounded-full bg-[var(--accent-focus)] transition-all"
            style={{ width: `${goalProgress}%` }}
          />
        </div>

        {/* Selector de vista (Cronología / Lista) y control de zoom */}
        <div className="mt-2.5 flex items-center justify-between gap-2">
          <div
            role="tablist"
            aria-label={t("calendar.viewTimeline")}
            className="inline-flex rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)]/50 p-0.5"
          >
            <button
              type="button"
              role="tab"
              aria-selected={viewMode === "timeline"}
              onClick={() => handleChangeViewMode("timeline")}
              className={`inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[11px] font-medium transition ${
                viewMode === "timeline"
                  ? "bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-xs"
                  : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              }`}
            >
              <Rows3 className="h-3 w-3" />
              {t("calendar.viewTimeline")}
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={viewMode === "list"}
              onClick={() => handleChangeViewMode("list")}
              className={`inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[11px] font-medium transition ${
                viewMode === "list"
                  ? "bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-xs"
                  : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              }`}
            >
              <List className="h-3 w-3" />
              {t("calendar.viewList")}
            </button>
          </div>

          {viewMode === "timeline" && (
            <div className="inline-flex items-center gap-0.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)]/50 p-0.5">
              <button
                type="button"
                onClick={() => handleChangeZoom(zoomIndex - 1)}
                disabled={zoomIndex === 0}
                aria-label={t("calendar.zoomOut")}
                title={t("calendar.zoomOut")}
                className="flex h-5 w-5 items-center justify-center rounded text-[var(--text-secondary)] transition hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] disabled:opacity-35"
              >
                <Minus className="h-3 w-3" />
              </button>
              <span
                data-testid="timeline-zoom-label"
                className="tabular-nums min-w-[2.2rem] text-center text-[10px] font-semibold text-[var(--text-primary)]"
              >
                {activeZoom.label}
              </span>
              <button
                type="button"
                onClick={() => handleChangeZoom(zoomIndex + 1)}
                disabled={zoomIndex === TIMELINE_ZOOM_PRESETS.length - 1}
                aria-label={t("calendar.zoomIn")}
                title={t("calendar.zoomIn")}
                className="flex h-5 w-5 items-center justify-center rounded text-[var(--text-secondary)] transition hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] disabled:opacity-35"
              >
                <Plus className="h-3 w-3" />
              </button>
            </div>
          )}
        </div>

        {upcomingConflict && (
          <div className="mt-2.5 flex items-center justify-center gap-1.5 rounded-lg border border-[var(--accent-warn)]/40 bg-[var(--accent-warn)]/10 px-2.5 py-1 text-[11px] font-medium text-[var(--text-primary)]">
            <CalendarIcon className="h-3 w-3 shrink-0 text-[var(--accent-warn)]" />
            <span className="truncate">
              {t("calendar.upcomingConflict", upcomingConflict)}
            </span>
          </div>
        )}

        {(allDayEvents.length > 0 || allDayAgendaEvents.length > 0) && (
          <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
            {allDayAgendaEvents.map((ev) => (
              <button
                key={ev.id}
                type="button"
                onClick={() => setSelectedAgendaEvent(ev)}
                className="inline-flex max-w-full items-center gap-1.5 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)]/70 px-2 py-0.5 text-[10px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-elevated)]"
              >
                <span
                  className="h-2 w-2 shrink-0 rounded-full"
                  style={{ backgroundColor: ev.color_hex }}
                />
                <span className="truncate">{ev.title}</span>
                <span className="shrink-0 text-[9px] text-[var(--text-secondary)]">
                  {t("calendar.allDay")}
                </span>
              </button>
            ))}
            {allDayEvents.map((ev) => (
              <button
                key={ev.id}
                type="button"
                onClick={() => setSelectedExternal(ev)}
                className="inline-flex max-w-full items-center gap-1.5 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)]/70 px-2 py-0.5 text-[10px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-elevated)]"
              >
                <span
                  className="h-2 w-2 shrink-0 rounded-full"
                  style={{ backgroundColor: ev.color_hex }}
                />
                <span className="truncate">{ev.title}</span>
                <span className="shrink-0 text-[9px] text-[var(--text-secondary)]">
                  {t("calendar.allDay")}
                </span>
              </button>
            ))}
          </div>
        )}
      </div>

      {viewMode === "timeline" ? (
        /* Timeline 24h scrollable */
        <div
          ref={scrollRef}
          onDragOver={(e) => {
            if (!e.dataTransfer?.types?.includes(TASK_DRAG_MIME)) return;
            e.preventDefault();
            e.dataTransfer.dropEffect = "copy";
            const rect = trackRef.current?.getBoundingClientRect();
            const relY = rect ? e.clientY - rect.top : 0;
            const step = getDefaultSnapMins(hourHeight);
            const rawMins = yPxToMinsFromMidnight(relY, hourHeight, START_HOUR);
            const startMins = Math.max(0, Math.min(1410, snapMins(rawMins, step)));
            const payload = decodeTaskDragPayload(
              e.dataTransfer.getData(TASK_DRAG_MIME),
            );
            const dur = Math.max(
              15,
              Math.min(240, payload?.estimatedMins ?? 30),
            );
            setTaskDropPreview({
              startMins,
              endMins: Math.min(1440, startMins + dur),
              title: payload?.title ?? t("calendar.createRangeTitle"),
              colorHex: payload?.colorHex ?? "#DF4848",
            });
          }}
          onDragLeave={() => setTaskDropPreview(null)}
          onDrop={(e) => {
            const raw = e.dataTransfer?.getData(TASK_DRAG_MIME) ?? "";
            const payload = decodeTaskDragPayload(raw);
            setTaskDropPreview(null);
            if (!payload) return;
            e.preventDefault();
            const rect = trackRef.current?.getBoundingClientRect();
            const relY = rect && rect.height > 0 ? e.clientY - rect.top : 9 * hourHeight;
            const step = getDefaultSnapMins(hourHeight);
            const rawMins = yPxToMinsFromMidnight(relY, hourHeight, START_HOUR);
            const startMins = Math.max(0, Math.min(1425, snapMins(rawMins, step)));
            const dur = Math.max(15, Math.min(240, payload.estimatedMins ?? 30));
            const endMins = Math.min(1440, startMins + dur);
            void saveAgendaEvent({
              id: null,
              title: payload.title,
              description: "",
              location: "",
              meeting_url: null,
              category_id: payload.categoryId,
              linked_task_id: payload.taskId,
              starts_at_ms: minsToLocalTimestampMs(
                selectedCalendarDayMs,
                startMins,
              ),
              ends_at_ms: minsToLocalTimestampMs(selectedCalendarDayMs, endMins),
              all_day: false,
              color_hex: payload.colorHex ?? "#DF4848",
              reminder_offsets_mins: null,
            }).then((ev) => {
              if (ev) {
                recordAgendaCreated(
                  ev.id,
                  t("calendar.timeBlockedTask", {
                    time: formatHmFromMins(startMins),
                  }),
                );
              }
            });
          }}
          className="relative flex-1 overflow-y-auto px-4 py-3 pb-20"
        >
          <div
            className="relative"
            style={{ height: `${timelineTotalHeightPx}px` }}
          >
            {Array.from({ length: END_HOUR - START_HOUR + 1 }).map((_, idx) => {
              const hour = START_HOUR + idx;
              const hh = String(hour).padStart(2, "0");
              return (
                <div
                  key={hour}
                  className="absolute right-0 left-0 flex items-start"
                  style={{ top: `${idx * hourHeight}px` }}
                >
                  <span className="tabular-nums w-11 -translate-y-2 text-[10px] text-[var(--text-secondary)]">
                    {hh}:00
                  </span>
                  <div className="flex-1 border-t border-[var(--border-subtle)]/60" />
                  <button
                    type="button"
                    data-testid={`timeline-hour-slot-${hour}`}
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
                      const endHourStr =
                        hour >= 23
                          ? "23:59"
                          : `${String(hour + 1).padStart(2, "0")}:00`;
                      const startMins = hour * 60;
                      const endMins = hour >= 23 ? 1439 : (hour + 1) * 60;
                      setQuickCreateRange({
                        startMins,
                        endMins,
                        startHm: `${hh}:00`,
                        endHm: endHourStr,
                        durationMins: endMins - startMins,
                        topPx: (hour - START_HOUR) * hourHeight + 4,
                      });
                    }}
                    className="group absolute right-1 left-12 cursor-pointer border-0 bg-transparent text-left transition hover:bg-[var(--bg-surface)]/35"
                    style={{ height: `${hourHeight}px` }}
                  >
                    <span className="tabular-nums pointer-events-none ml-1.5 inline-block pt-1 text-[9px] font-medium text-[var(--text-secondary)] opacity-0 transition group-hover:opacity-75">
                      + {hh}:00
                    </span>
                  </button>
                </div>
              );
            })}

            {quickCreateRange !== null && (
              <div
                ref={quickCreateRef}
                role="dialog"
                aria-label={t("calendar.quickCreateAt", {
                  time: quickCreateRange.startHm,
                })}
                className="absolute right-4 left-14 z-30 flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]/95 px-3 py-2 shadow-xl backdrop-blur-md"
                style={{
                  top: `${Math.min(
                    timelineTotalHeightPx - 64,
                    Math.max(4, quickCreateRange.topPx),
                  )}px`,
                }}
              >
                <span className="tabular-nums text-[11px] font-semibold text-[var(--text-primary)]">
                  {quickCreateRange.durationMins === 60 &&
                  quickCreateRange.startHm.endsWith(":00")
                    ? t("calendar.quickCreateAt", {
                        time: quickCreateRange.startHm,
                      })
                    : t("calendar.createRangeAt", {
                        range: `${quickCreateRange.startHm} → ${quickCreateRange.endHm}`,
                        dur: `${quickCreateRange.durationMins}m`,
                      })}
                </span>
                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    onClick={() => {
                      setManualStartTime(quickCreateRange.startHm);
                      setManualDurationMins(
                        Math.max(1, Math.min(180, quickCreateRange.durationMins)),
                      );
                      setQuickCreateRange(null);
                      setManualOpen(true);
                    }}
                    className="rounded-lg bg-[var(--accent-focus)] px-2.5 py-1 text-[11px] font-semibold text-white hover:brightness-110"
                  >
                    {t("calendar.newSessionAt")}
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setEditingAgendaEvent(null);
                      setAgendaStartHm(quickCreateRange.startHm);
                      setAgendaEndHm(quickCreateRange.endHm);
                      setQuickCreateRange(null);
                      setAgendaEventModalOpen(true);
                    }}
                    className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-primary)] hover:border-[var(--accent-focus)]"
                  >
                    {t("calendar.newEventAt")}
                  </button>
                </div>
              </div>
            )}

            {/* Pista unificada de bloques (desde x=3rem/left-12 hasta right-1) */}
            <div
              ref={trackRef}
              className="pointer-events-none absolute top-0 right-1 bottom-0 left-12"
            >
              {/* Carril izquierdo: Eventos de Agenda y Calendarios Externos */}
              {dualLaneLayout.left.map((block) => {
                const pos = blockHorizontalStyle(
                  block.fullWidth,
                  "left",
                  block.colIndex,
                  block.colCount,
                );
                const paddingCls =
                  block.density === "compact" ? "px-2 py-0" : "px-2 py-1";

                if (block.data.kind === "agenda") {
                  const ev = block.data.event;
                  const durMins = Math.max(
                    1,
                    Math.round((ev.ends_at_ms - ev.starts_at_ms) / 60_000),
                  );
                  const agendaTarget = {
                    entityKind: "agenda" as const,
                    id: ev.id,
                    title: ev.title,
                    accentColor: ev.color_hex,
                    startedAtMs: ev.starts_at_ms,
                    endedAtMs: ev.ends_at_ms,
                    laneLeft: pos.left,
                    laneWidth: pos.width,
                  };
                  return (
                    <button
                      key={block.id}
                      type="button"
                      onPointerDown={(e) =>
                        beginBlockDrag(e, "move", agendaTarget)
                      }
                      onClick={() => {
                        if (consumeDidDrag()) return;
                        setSelectedAgendaEvent(ev);
                      }}
                      onContextMenu={(e) => {
                        e.preventDefault();
                        setHoveredBlock(null);
                        setContextMenu({
                          x: e.clientX,
                          y: e.clientY,
                          target: { kind: "agenda", event: ev },
                        });
                      }}
                      onKeyDown={(e) =>
                        void handleBlockKeyDown(e, agendaTarget, {
                          onOpenContextMenu: () =>
                            setContextMenu({
                              x: 240,
                              y: 240,
                              target: { kind: "agenda", event: ev },
                            }),
                        })
                      }
                      onMouseEnter={() =>
                        setHoveredBlock({
                          title: ev.title,
                          timeRange: `${formatHm(ev.starts_at_ms)} → ${formatHm(ev.ends_at_ms)}`,
                          durationLabel: `${durMins}min`,
                          badge: t("agenda.localBadge"),
                          notes: ev.location || ev.description || null,
                          hint: t("calendar.dragHint"),
                          accentColor: ev.color_hex,
                          topPx: block.topPx,
                          heightPx: block.heightPx,
                        })
                      }
                      onMouseLeave={() => setHoveredBlock(null)}
                      onFocus={() =>
                        setHoveredBlock({
                          title: ev.title,
                          timeRange: `${formatHm(ev.starts_at_ms)} → ${formatHm(ev.ends_at_ms)}`,
                          durationLabel: `${durMins}min`,
                          badge: t("agenda.localBadge"),
                          notes: ev.location || ev.description || null,
                          hint: t("calendar.dragHint"),
                          accentColor: ev.color_hex,
                          topPx: block.topPx,
                          heightPx: block.heightPx,
                        })
                      }
                      onBlur={() => setHoveredBlock(null)}
                      data-testid="agenda-calendar-block"
                      className={`group pointer-events-auto absolute cursor-grab overflow-hidden rounded-md border border-[var(--border-subtle)] border-l-4 bg-[var(--bg-surface)]/85 text-left text-[var(--text-primary)] shadow-xs backdrop-blur-xs transition select-none hover:bg-[var(--bg-elevated)] active:cursor-grabbing ${paddingCls}`}
                      style={{
                        top: `${block.topPx}px`,
                        height: `${block.heightPx}px`,
                        left: pos.left,
                        width: pos.width,
                        borderLeftColor: ev.color_hex,
                        opacity: draggingId === ev.id ? 0.35 : 1,
                      }}
                    >
                      <div
                        data-resize-edge="top"
                        title={t("calendar.resizeTopHint")}
                        onPointerDown={(e) =>
                          beginBlockDrag(e, "resize-top", agendaTarget)
                        }
                        className={`absolute top-0 right-0 left-0 z-10 flex cursor-ns-resize items-center justify-center opacity-0 transition group-hover:opacity-100 ${
                          block.density === "compact" ? "h-1" : "h-1.5"
                        }`}
                      >
                        <span className="pointer-events-none block h-0.5 w-6 rounded-full bg-white/80" />
                      </div>
                      {renderEventBody(
                        block.density,
                        ev.starts_at_ms,
                        t("agenda.localBadge"),
                        ev.title,
                      )}
                      <div
                        data-resize-edge="bottom"
                        title={t("calendar.resizeBottomHint")}
                        onPointerDown={(e) =>
                          beginBlockDrag(e, "resize-bottom", agendaTarget)
                        }
                        className={`absolute right-0 bottom-0 left-0 z-10 flex cursor-ns-resize items-center justify-center opacity-0 transition group-hover:opacity-100 ${
                          block.density === "compact" ? "h-1" : "h-1.5"
                        }`}
                      >
                        <span className="pointer-events-none block h-0.5 w-6 rounded-full bg-white/80" />
                      </div>
                    </button>
                  );
                }

                const ev = block.data.event;
                const durMins = Math.max(
                  1,
                  Math.round((ev.ends_at_ms - ev.starts_at_ms) / 60_000),
                );
                return (
                  <button
                    key={block.id}
                    type="button"
                    onClick={() => setSelectedExternal(ev)}
                    onContextMenu={(e) => {
                      e.preventDefault();
                      setHoveredBlock(null);
                      setContextMenu({
                        x: e.clientX,
                        y: e.clientY,
                        target: { kind: "external", event: ev },
                      });
                    }}
                    onMouseEnter={() =>
                      setHoveredBlock({
                        title: ev.title,
                        timeRange: `${formatHm(ev.starts_at_ms)} → ${formatHm(ev.ends_at_ms)}`,
                        durationLabel: `${durMins}min`,
                        badge: ev.calendar_name,
                        notes: ev.location || ev.description || null,
                        hint: t("calendar.clickForDetails"),
                        accentColor: ev.color_hex,
                        topPx: block.topPx,
                        heightPx: block.heightPx,
                      })
                    }
                    onMouseLeave={() => setHoveredBlock(null)}
                    onFocus={() =>
                      setHoveredBlock({
                        title: ev.title,
                        timeRange: `${formatHm(ev.starts_at_ms)} → ${formatHm(ev.ends_at_ms)}`,
                        durationLabel: `${durMins}min`,
                        badge: ev.calendar_name,
                        notes: ev.location || ev.description || null,
                        hint: t("calendar.clickForDetails"),
                        accentColor: ev.color_hex,
                        topPx: block.topPx,
                        heightPx: block.heightPx,
                      })
                    }
                    onBlur={() => setHoveredBlock(null)}
                    data-testid="external-calendar-block"
                    className={`pointer-events-auto absolute overflow-hidden rounded-md border border-[var(--border-subtle)] border-l-4 bg-[var(--bg-surface)]/80 text-left text-[var(--text-primary)] shadow-xs backdrop-blur-xs transition hover:bg-[var(--bg-elevated)] ${paddingCls}`}
                    style={{
                      top: `${block.topPx}px`,
                      height: `${block.heightPx}px`,
                      left: pos.left,
                      width: pos.width,
                      borderLeftColor: ev.color_hex,
                    }}
                  >
                    {renderEventBody(
                      block.density,
                      ev.starts_at_ms,
                      ev.calendar_name,
                      ev.title,
                    )}
                  </button>
                );
              })}

              {/* Carril derecho: Sesiones del día y bloque en vivo */}
              {dualLaneLayout.right.map((block) => {
                const pos = blockHorizontalStyle(
                  block.fullWidth,
                  "right",
                  block.colIndex,
                  block.colCount,
                );

                if (block.data.kind === "live") {
                  const live = block.data.live;
                  const paddingCls =
                    block.density === "compact"
                      ? "px-2 py-0"
                      : block.density === "standard"
                        ? "px-2.5 py-1"
                        : "px-2.5 py-1.5";
                  return (
                    <div
                      key={block.id}
                      data-testid="live-calendar-block"
                      className={`pointer-events-none absolute overflow-hidden rounded-md border border-white/45 text-white shadow-md ${paddingCls}`}
                      style={{
                        top: `${block.topPx}px`,
                        height: `${block.heightPx}px`,
                        left: pos.left,
                        width: pos.width,
                        backgroundColor: live.bgColor,
                      }}
                    >
                      {block.density === "compact" ? (
                        <div className="flex h-full items-center justify-between gap-1.5 text-[11px] leading-none">
                          <span className="flex shrink-0 items-center gap-1 text-[10px] opacity-90">
                            <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-white" />
                            <span className="tabular-nums">
                              {live.startLabel}
                            </span>
                          </span>
                          <span className="min-w-0 flex-1 truncate font-semibold">
                            {live.title}
                          </span>
                          <span className="tabular-nums shrink-0 text-[10px] font-semibold">
                            {live.timerLabel}
                          </span>
                        </div>
                      ) : (
                        <div className="flex items-start justify-between gap-2 text-[11px] leading-tight">
                          <div className="min-w-0">
                            <div className="flex items-center gap-1.5 text-[10px] opacity-90">
                              <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-white" />
                              <span className="tabular-nums">
                                {live.startLabel}
                              </span>
                              <span className="font-semibold tracking-wider">
                                {t("calendar.liveBadge")}
                              </span>
                            </div>
                            <div className="truncate font-semibold">
                              {live.title}
                            </div>
                            {block.density === "detailed" && live.taskTitle && (
                              <div className="mt-0.5 inline-flex max-w-full items-center gap-1 truncate rounded bg-black/15 px-1 py-0.2 text-[10px] opacity-90">
                                <CheckSquare className="h-2.5 w-2.5 shrink-0" />
                                <span className="truncate">
                                  {live.taskTitle}
                                </span>
                              </div>
                            )}
                          </div>
                          <span className="tabular-nums shrink-0 text-[10px] font-semibold">
                            {live.timerLabel}
                          </span>
                        </div>
                      )}
                    </div>
                  );
                }

                const item = block.data.item;
                const s = item.session;
                const durMs = s.actual_duration_ms || s.planned_duration_ms;
                const durMins = Math.max(1, Math.round(durMs / 60_000));
                const isBreak = s.kind !== "focus";
                const bgColor = isBreak
                  ? "#565656"
                  : (item.category_color_hex ?? "#DF4848");
                const title =
                  s.intention ||
                  (isBreak ? t("focus.breakLabel") : t("focus.defaultTitle"));
                const categoryLabel =
                  item.category_name ??
                  (isBreak ? t("focus.breakLabel") : "Session");
                const endMs = s.ended_at_ms ?? s.started_at_ms + durMs;

                const sessionTarget = {
                  entityKind: "session" as const,
                  id: s.id,
                  title,
                  accentColor: bgColor,
                  startedAtMs: s.started_at_ms,
                  endedAtMs: endMs,
                  laneLeft: pos.left,
                  laneWidth: pos.width,
                };

                const showHoverInfo = () =>
                  setHoveredBlock({
                    title,
                    timeRange: `${formatHm(s.started_at_ms)} → ${formatHm(endMs)}`,
                    durationLabel: `${durMins}min`,
                    badge:
                      s.status === "abandoned"
                        ? `${categoryLabel} · ${t("calendar.abandonedBadge")}`
                        : categoryLabel,
                    taskTitle: item.task_title ?? null,
                    notes: s.notes || null,
                    hint: t("calendar.dragHint"),
                    accentColor: bgColor,
                    topPx: block.topPx,
                    heightPx: block.heightPx,
                  });

                const paddingCls =
                  block.density === "compact"
                    ? "px-2 py-0"
                    : block.density === "standard"
                      ? "px-2.5 py-1"
                      : "px-2.5 py-1.5";

                const isSplittingThis =
                  splittingSession?.item.session.id === s.id;
                const origStartMins = localTimestampMsToMins(
                  s.started_at_ms,
                  selectedCalendarDayMs,
                );
                const origEndMins = localTimestampMsToMins(
                  endMs,
                  selectedCalendarDayMs,
                );

                const confirmSplitHere = (targetMins: number) => {
                  const splitAtMs = minsToLocalTimestampMs(
                    selectedCalendarDayMs,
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
                    key={s.id}
                    type="button"
                    data-testid="session-calendar-block"
                    onPointerDown={(e) => {
                      if (splittingSession) return;
                      beginBlockDrag(e, "move", sessionTarget);
                    }}
                    onPointerMove={(e) => {
                      if (!isSplittingThis) return;
                      const rect = trackRef.current?.getBoundingClientRect();
                      const relY =
                        rect && rect.height > 0
                          ? e.clientY - rect.top
                          : block.topPx + block.heightPx / 2;
                      const rawMins = yPxToMinsFromMidnight(
                        relY,
                        hourHeight,
                        START_HOUR,
                      );
                      const step = e.altKey ? 1 : getDefaultSnapMins(hourHeight);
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
                      setHoveredBlock(null);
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
                            x: 240,
                            y: 240,
                            target: { kind: "session", item },
                          }),
                      });
                    }}
                    onMouseEnter={showHoverInfo}
                    onMouseLeave={() => setHoveredBlock(null)}
                    onFocus={showHoverInfo}
                    onBlur={() => setHoveredBlock(null)}
                    className={`group pointer-events-auto absolute overflow-hidden rounded-md text-left text-white shadow-xs ring-1 transition select-none hover:brightness-110 ${
                      isSplittingThis
                        ? "cursor-crosshair ring-2 ring-white"
                        : "cursor-grab ring-black/25 active:cursor-grabbing dark:ring-white/15"
                    } ${paddingCls}`}
                    style={{
                      top: `${block.topPx}px`,
                      height: `${block.heightPx}px`,
                      left: pos.left,
                      width: pos.width,
                      backgroundColor: bgColor,
                      opacity:
                        draggingId === s.id
                          ? 0.35
                          : s.status === "abandoned"
                            ? 0.58
                            : 0.95,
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
                      <div className="flex h-full items-center justify-between gap-1.5 text-[11px] leading-none">
                        <span className="tabular-nums shrink-0 text-[10px] opacity-85">
                          {formatHm(s.started_at_ms)}
                        </span>
                        <span className="min-w-0 flex-1 truncate font-semibold">
                          {title}
                        </span>
                        <span className="tabular-nums shrink-0 text-[10px] font-medium opacity-90">
                          {durMins}min
                        </span>
                      </div>
                    ) : block.density === "standard" ? (
                      <div className="flex h-full flex-col justify-center leading-tight">
                        <div className="flex items-center justify-between gap-2 text-[10px] opacity-85">
                          <span className="tabular-nums">
                            {formatHm(s.started_at_ms)}
                          </span>
                          <span className="tabular-nums shrink-0 font-medium">
                            {durMins}min
                          </span>
                        </div>
                        <div className="truncate text-[11px] font-semibold">
                          {title}
                        </div>
                      </div>
                    ) : (
                      <div className="flex items-start justify-between gap-2 text-[11px] leading-tight">
                        <div className="min-w-0">
                          <div className="tabular-nums text-[10px] opacity-85">
                            {formatHm(s.started_at_ms)}
                          </div>
                          <div className="line-clamp-2 font-semibold">
                            {title}
                          </div>
                          <div className="mt-0.5 flex items-center gap-1.5 truncate text-[10px] opacity-85">
                            <span className="truncate">{categoryLabel}</span>
                            {item.task_title && (
                              <span className="inline-flex min-w-0 items-center gap-0.5 truncate rounded bg-black/15 px-1 py-0.2">
                                <CheckSquare className="h-2.5 w-2.5 shrink-0" />
                                <span className="truncate">
                                  {item.task_title}
                                </span>
                              </span>
                            )}
                          </div>
                        </div>
                        <span className="tabular-nums shrink-0 text-[10px] font-medium opacity-90">
                          {durMins}min
                        </span>
                      </div>
                    )}
                    {!isSplittingThis && (
                      <div
                        data-resize-edge="bottom"
                        title={t("calendar.resizeBottomHint")}
                        onPointerDown={(e) =>
                          beginBlockDrag(e, "resize-bottom", sessionTarget)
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
                  data-testid="timeline-magnet-guide"
                  className="pointer-events-none absolute right-0 left-0 z-25 border-t border-dashed border-[var(--accent-focus)]"
                  style={{ top: `${magnetGuideTopPx}px` }}
                />
              )}

              {taskDropPreview && (
                <div
                  data-testid="timeline-task-drop-preview"
                  className="pointer-events-none absolute right-0 left-0 z-30 rounded-md border-2 border-dashed border-[var(--accent-focus)] bg-[var(--accent-focus)]/20 px-2.5 py-1 text-[11px] font-semibold text-[var(--text-primary)]"
                  style={{
                    top: `${minsFromMidnightToTopPx(taskDropPreview.startMins, hourHeight, START_HOUR)}px`,
                    height: `${Math.max(22, ((taskDropPreview.endMins - taskDropPreview.startMins) / 60) * hourHeight)}px`,
                  }}
                >
                  {t("calendar.dropTaskHint", {
                    time: formatHmFromMins(taskDropPreview.startMins),
                  })}{" "}
                  · {taskDropPreview.title}
                </div>
              )}

              {splittingSession && (() => {
                const ss = splittingSession.item.session;
                const ssDur = ss.actual_duration_ms || ss.planned_duration_ms;
                const ssEnd = ss.ended_at_ms ?? ss.started_at_ms + ssDur;
                const startM = localTimestampMsToMins(
                  ss.started_at_ms,
                  selectedCalendarDayMs,
                );
                const endM = localTimestampMsToMins(
                  ssEnd,
                  selectedCalendarDayMs,
                );
                const firstMins = Math.max(1, splittingSession.splitMins - startM);
                const secondMins = Math.max(1, endM - splittingSession.splitMins);
                return (
                  <div
                    data-testid="timeline-split-line"
                    className="pointer-events-none absolute right-0 left-0 z-35 border-t-2 border-dashed border-white shadow-sm"
                    style={{
                      top: `${minsFromMidnightToTopPx(splittingSession.splitMins, hourHeight, START_HOUR)}px`,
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
                  data-testid="timeline-ghost-preview"
                  className={`pointer-events-none absolute z-30 flex flex-col justify-between overflow-hidden rounded-md border-2 border-dashed px-2.5 py-1 text-white shadow-xl ${
                    ghost.hasOverlap ? "border-amber-300" : "border-white/90"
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
                      {ghost.targetDayLabel
                        ? `${t("calendar.moveToDayBadge", { day: ghost.targetDayLabel })} · ${ghost.timeRangeLabel}`
                        : ghost.timeRangeLabel}
                    </span>
                    <div className="flex shrink-0 items-center gap-1">
                      {ghost.hasOverlap && (
                        <span
                          data-testid="timeline-overlap-badge"
                          className="rounded bg-amber-400 px-1.5 py-0.5 text-[9px] font-bold text-black"
                        >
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
                  {ghost.heightPx >= 36 && (
                    <div className="truncate text-[11px] font-medium">
                      {ghost.title}
                    </div>
                  )}
                </div>
              )}

              {/* Tarjeta flotante de inspección al pasar el ratón / foco */}
              {hoveredBlock &&
                !ghost &&
                (() => {
                  const showAbove = hoveredBlock.topPx > 120;
                  const topStyle = showAbove
                    ? `${Math.max(4, hoveredBlock.topPx - 6)}px`
                    : `${Math.min(timelineTotalHeightPx - 120, hoveredBlock.topPx + hoveredBlock.heightPx + 6)}px`;
                  return (
                    <div
                      role="tooltip"
                      data-testid="timeline-hover-card"
                      className={`pointer-events-none absolute right-1 left-1 z-30 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]/95 p-3 text-left shadow-xl backdrop-blur-md ${
                        showAbove ? "-translate-y-full" : ""
                      }`}
                      style={{ top: topStyle }}
                    >
                      <div className="flex items-center justify-between gap-2">
                        <div className="flex min-w-0 items-center gap-1.5">
                          <span
                            className="h-2.5 w-2.5 shrink-0 rounded-full"
                            style={{ backgroundColor: hoveredBlock.accentColor }}
                          />
                          {hoveredBlock.badge && (
                            <span className="truncate text-[10px] font-medium text-[var(--text-secondary)]">
                              {hoveredBlock.badge}
                            </span>
                          )}
                        </div>
                        <span className="tabular-nums shrink-0 text-[10px] font-semibold text-[var(--text-primary)]">
                          {hoveredBlock.timeRange} ({hoveredBlock.durationLabel})
                        </span>
                      </div>
                      <p className="mt-1 text-xs font-semibold break-words text-[var(--text-primary)]">
                        {hoveredBlock.title}
                      </p>
                      {hoveredBlock.taskTitle && (
                        <p className="mt-1 inline-flex items-center gap-1 rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 text-[10px] text-[var(--text-primary)]">
                          <CheckSquare className="h-2.5 w-2.5 shrink-0" />
                          <span>{hoveredBlock.taskTitle}</span>
                        </p>
                      )}
                      {hoveredBlock.notes && (
                        <p className="mt-1 line-clamp-2 text-[11px] text-[var(--text-secondary)]">
                          {hoveredBlock.notes}
                        </p>
                      )}
                      <p className="mt-1.5 text-[10px] text-[var(--text-secondary)]">
                        {hoveredBlock.hint}
                      </p>
                    </div>
                  );
                })()}
            </div>

            {/* Línea horaria roja en tiempo real + preview rayado en Idle */}
            {isToday && (
              <>
                <div
                  className="pointer-events-none absolute right-0 left-0 z-10 flex items-center"
                  style={{ top: `${nowTopPx}px` }}
                >
                  <span className="tabular-nums mr-1 rounded bg-[var(--bg-pane-right)] px-0.5 text-[10px] font-semibold text-[var(--accent-focus)]">
                    {formatHm(liveNowMs)}
                  </span>
                  <span className="h-2 w-2 rounded-full bg-[var(--accent-focus)]" />
                  <div className="h-[1.5px] flex-1 bg-[var(--accent-focus)]" />
                </div>

                {snapshot.phase === "idle" && (
                  <div
                    className="session-preview-hatched pointer-events-none absolute right-1 left-12 rounded-md border border-[var(--accent-focus)]/40"
                    style={{
                      top: `${nowTopPx + 4}px`,
                      height: `${previewHeightPx}px`,
                    }}
                  />
                )}
              </>
            )}
          </div>
        </div>
      ) : (
        /* Vista de Lista cronológica sin truncamiento */
        <div className="flex-1 space-y-2 overflow-y-auto px-4 py-3 pb-20">
          {chronologicalList.length === 0 ? (
            <div className="flex h-40 items-center justify-center rounded-xl border border-dashed border-[var(--border-subtle)] px-4 text-center text-xs text-[var(--text-secondary)]">
              {t("calendar.emptyDay")}
            </div>
          ) : (
            chronologicalList.map((entry) => {
              if (entry.kind === "live") {
                const live = entry.live;
                return (
                  <div
                    key={entry.id}
                    data-testid="live-calendar-block"
                    className="rounded-xl border border-white/30 px-3 py-2.5 text-white shadow-sm"
                    style={{ backgroundColor: live.bgColor }}
                  >
                    <div className="flex items-center justify-between gap-2 text-[11px] opacity-90">
                      <span className="flex items-center gap-1.5">
                        <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-white" />
                        <span className="tabular-nums">{live.startLabel}</span>
                        <span className="font-semibold tracking-wider">
                          {t("calendar.liveBadge")}
                        </span>
                      </span>
                      <span className="tabular-nums font-semibold">
                        {live.timerLabel}
                      </span>
                    </div>
                    <p className="mt-1 text-xs font-semibold break-words">
                      {live.title}
                    </p>
                    {live.taskTitle && (
                      <span className="mt-1 inline-flex items-center gap-1 rounded bg-black/15 px-1.5 py-0.5 text-[10px]">
                        <CheckSquare className="h-3 w-3 shrink-0" />
                        <span>{live.taskTitle}</span>
                      </span>
                    )}
                  </div>
                );
              }

              if (entry.kind === "agenda") {
                const ev = entry.event;
                const durMins = Math.max(
                  1,
                  Math.round((ev.ends_at_ms - ev.starts_at_ms) / 60_000),
                );
                return (
                  <button
                    key={entry.id}
                    type="button"
                    data-testid="agenda-calendar-block"
                    onClick={() => setSelectedAgendaEvent(ev)}
                    className="w-full rounded-xl border border-[var(--border-subtle)] border-l-4 bg-[var(--bg-surface)]/80 px-3 py-2.5 text-left text-[var(--text-primary)] transition hover:bg-[var(--bg-elevated)]"
                    style={{ borderLeftColor: ev.color_hex }}
                  >
                    <div className="flex items-center justify-between gap-2 text-[11px] text-[var(--text-secondary)]">
                      <span className="tabular-nums">
                        {formatHm(ev.starts_at_ms)} → {formatHm(ev.ends_at_ms)}
                      </span>
                      <span>
                        {t("agenda.localBadge")} · {durMins}min
                      </span>
                    </div>
                    <p className="mt-0.5 text-xs font-semibold break-words">
                      {ev.title}
                    </p>
                  </button>
                );
              }

              if (entry.kind === "external") {
                const ev = entry.event;
                const durMins = Math.max(
                  1,
                  Math.round((ev.ends_at_ms - ev.starts_at_ms) / 60_000),
                );
                return (
                  <button
                    key={entry.id}
                    type="button"
                    data-testid="external-calendar-block"
                    onClick={() => setSelectedExternal(ev)}
                    onContextMenu={(e) => {
                      e.preventDefault();
                      setHoveredBlock(null);
                      setContextMenu({
                        x: e.clientX,
                        y: e.clientY,
                        target: { kind: "external", event: ev },
                      });
                    }}
                    className="w-full rounded-xl border border-[var(--border-subtle)] border-l-4 bg-[var(--bg-surface)]/80 px-3 py-2.5 text-left text-[var(--text-primary)] transition hover:bg-[var(--bg-elevated)]"
                    style={{ borderLeftColor: ev.color_hex }}
                  >
                    <div className="flex items-center justify-between gap-2 text-[11px] text-[var(--text-secondary)]">
                      <span className="tabular-nums">
                        {formatHm(ev.starts_at_ms)} → {formatHm(ev.ends_at_ms)}
                      </span>
                      <span>
                        {ev.calendar_name} · {durMins}min
                      </span>
                    </div>
                    <p className="mt-0.5 text-xs font-semibold break-words">
                      {ev.title}
                    </p>
                  </button>
                );
              }

              const item = entry.item;
              const s = item.session;
              const durMs = s.actual_duration_ms || s.planned_duration_ms;
              const durMins = Math.max(1, Math.round(durMs / 60_000));
              const endMs = s.ended_at_ms ?? s.started_at_ms + durMs;
              const isBreak = s.kind !== "focus";
              const bgColor = isBreak
                ? "#565656"
                : (item.category_color_hex ?? "#DF4848");
              const title =
                s.intention ||
                (isBreak ? t("focus.breakLabel") : t("focus.defaultTitle"));
              const categoryLabel =
                item.category_name ??
                (isBreak ? t("focus.breakLabel") : "Session");

              return (
                <button
                  key={entry.id}
                  type="button"
                  onClick={() => setEditingItem(item)}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    setHoveredBlock(null);
                    setContextMenu({
                      x: e.clientX,
                      y: e.clientY,
                      target: { kind: "session", item },
                    });
                  }}
                  className="w-full rounded-xl px-3 py-2.5 text-left text-white shadow-xs ring-1 ring-black/25 transition hover:brightness-110 dark:ring-white/15"
                  style={{
                    backgroundColor: bgColor,
                    opacity: s.status === "abandoned" ? 0.58 : 0.95,
                  }}
                >
                  <div className="flex items-center justify-between gap-2 text-[11px] opacity-90">
                    <span className="tabular-nums">
                      {formatHm(s.started_at_ms)} → {formatHm(endMs)}
                    </span>
                    <span className="tabular-nums font-medium">
                      {categoryLabel} · {durMins}min
                    </span>
                  </div>
                  <p className="mt-0.5 text-xs font-semibold break-words">
                    {title}
                  </p>
                  {item.task_title && (
                    <span className="mt-1 inline-flex items-center gap-1 rounded bg-black/15 px-1.5 py-0.5 text-[10px]">
                      <CheckSquare className="h-3 w-3 shrink-0" />
                      <span>{item.task_title}</span>
                    </span>
                  )}
                </button>
              );
            })
          )}
        </div>
      )}

      {/* Botones flotantes: + evento Agenda y + sesión manual */}
      <div className="absolute right-4 bottom-4 z-20 flex items-center gap-2">
        <button
          type="button"
          onClick={() => {
            setEditingAgendaEvent(null);
            setAgendaStartHm("10:00");
            setAgendaEndHm("11:00");
            setAgendaEventModalOpen(true);
          }}
          title={t("calendar.addAgendaEvent")}
          aria-label={t("calendar.addAgendaEvent")}
          className="flex h-10 w-10 items-center justify-center rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-lg transition hover:scale-105 hover:border-[var(--accent-focus)]"
        >
          <CalendarPlus className="h-4 w-4" />
        </button>
        <button
          type="button"
          onClick={() => {
            setManualStartTime("10:00");
            setManualOpen(true);
          }}
          aria-label={t("calendar.addManual")}
          className="flex h-11 w-11 items-center justify-center rounded-full bg-[var(--accent-focus)] text-white shadow-lg transition hover:scale-105"
        >
          <Plus className="h-5 w-5" />
        </button>
      </div>

      {agendaEventModalOpen && (
        <Suspense fallback={null}>
          <AgendaEventModal
            dayStartMs={selectedCalendarDayMs}
            initialEvent={editingAgendaEvent}
            initialStartHm={agendaStartHm}
            initialEndHm={agendaEndHm}
            onClose={() => {
              setAgendaEventModalOpen(false);
              setEditingAgendaEvent(null);
            }}
          />
        </Suspense>
      )}

      {manualOpen && (
        <ManualSessionModal
          dayStartMs={selectedCalendarDayMs}
          initialStartTime={manualStartTime}
          initialDurationMins={manualDurationMins}
          onClose={() => setManualOpen(false)}
        />
      )}

      {editingItem && (
        <EditSessionModal
          item={editingItem}
          onDeleted={(deleted) => recordSessionDeleted(deleted.session.id)}
          onTimingUpdated={recordSessionRescheduled}
          onClose={() => setEditingItem(null)}
        />
      )}

      {contextMenu && (() => {
        const mergeCands =
          contextMenu.target.kind === "session"
            ? findMergeCandidates(contextMenu.target.item, visibleSessions)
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
                selectedCalendarDayMs,
              );
              const startMins = localTimestampMsToMins(
                s.started_at_ms,
                selectedCalendarDayMs,
              );
              const endMins = localTimestampMsToMins(
                endMs,
                selectedCalendarDayMs,
              );
              const clamped = Math.max(
                startMins + 1,
                Math.min(endMins - 1, midMins),
              );
              if (viewMode !== "timeline") {
                setViewMode("timeline");
              }
              setSplittingSession({ item, splitMins: clamped });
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
                      dur: formatDurationShort(
                        Math.round(merged.actual_duration_ms / 60_000),
                      ),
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
            const nextStart = s.started_at_ms + dayDelta * DAY_MS;
            const nextEnd = prevEnd + dayDelta * DAY_MS;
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
              selectedCalendarDayMs,
            );
            const origEndMins = localTimestampMsToMins(
              endMs,
              selectedCalendarDayMs,
            );
            const dupStartMins = computeDuplicatedStartMins(
              origStartMins,
              origEndMins,
            );
            const dupStartMs = minsToLocalTimestampMs(
              selectedCalendarDayMs,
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
          onAdjustAgendaDuration={(ev, deltaMins) => {
            const nextEnd = Math.max(
              ev.starts_at_ms + 300_000,
              ev.ends_at_ms + deltaMins * 60_000,
            );
            void rescheduleAgendaEvent({
              id: ev.id,
              starts_at_ms: ev.starts_at_ms,
              ends_at_ms: nextEnd,
            }).then(() =>
              recordAgendaRescheduled({
                eventId: ev.id,
                prevStartsAtMs: ev.starts_at_ms,
                prevEndsAtMs: ev.ends_at_ms,
                nextStartsAtMs: ev.starts_at_ms,
                nextEndsAtMs: nextEnd,
              }),
            );
          }}
          onShiftAgendaDay={(ev, dayDelta) => {
            const nextStart = ev.starts_at_ms + dayDelta * DAY_MS;
            const nextEnd = ev.ends_at_ms + dayDelta * DAY_MS;
            void rescheduleAgendaEvent({
              id: ev.id,
              starts_at_ms: nextStart,
              ends_at_ms: nextEnd,
            }).then(() =>
              recordAgendaRescheduled({
                eventId: ev.id,
                prevStartsAtMs: ev.starts_at_ms,
                prevEndsAtMs: ev.ends_at_ms,
                nextStartsAtMs: nextStart,
                nextEndsAtMs: nextEnd,
              }),
            );
          }}
          onDuplicateAgenda={(ev) => {
            const durMs = Math.max(300_000, ev.ends_at_ms - ev.starts_at_ms);
            void saveAgendaEvent({
              id: null,
              title: ev.title,
              description: ev.description,
              location: ev.location,
              meeting_url: ev.meeting_url,
              category_id: ev.category_id,
              linked_task_id: ev.linked_task_id,
              starts_at_ms: ev.ends_at_ms,
              ends_at_ms: ev.ends_at_ms + durMs,
              all_day: false,
              color_hex: ev.color_hex,
              reminder_offsets_mins: ev.reminder_offsets_mins,
            }).then((dup) => {
              if (dup) {
                recordAgendaCreated(
                  dup.id,
                  t("calendar.duplicatedEvent", {
                    time: formatHm(dup.starts_at_ms),
                  }),
                );
              }
            });
          }}
          onConvertAgendaToSession={(ev) => {
            const durMins = Math.max(
              1,
              Math.min(180, Math.round((ev.ends_at_ms - ev.starts_at_ms) / 60_000)),
            );
            void logManualSession({
              category_id: ev.category_id,
              task_id: ev.linked_task_id,
              intention: ev.title,
              notes: ev.description,
              started_at_ms: ev.starts_at_ms,
              duration_mins: durMins,
              rating: "focused",
            }).then((created) => {
              if (created) {
                recordSessionDuplicated(
                  created.id,
                  t("calendar.convertedToSession"),
                );
              }
            });
          }}
          onFocusAgenda={(ev) => focusOnAgendaEvent(ev)}
          onEditAgenda={(ev) => {
            setEditingAgendaEvent(ev);
            setAgendaEventModalOpen(true);
          }}
          onDeleteAgenda={(ev) => {
            void deleteAgendaEvent(ev.id).then(() =>
              recordAgendaDeleted(ev.id),
            );
          }}
          onFocusExternal={(ev) => focusOnExternalEvent(ev)}
          onDuplicateExternalAsSession={(ev) => {
            const durMins = Math.max(
              1,
              Math.min(180, Math.round((ev.ends_at_ms - ev.starts_at_ms) / 60_000)),
            );
            void logManualSession({
              category_id: null,
              task_id: null,
              intention: ev.title,
              notes: ev.description,
              started_at_ms: ev.starts_at_ms,
              duration_mins: durMins,
              rating: "focused",
            }).then((created) => {
              if (created) {
                recordSessionDuplicated(
                  created.id,
                  t("calendar.convertedToSession"),
                );
              }
            });
          }}
          onCopyExternalAsAgenda={(ev) => {
            void saveAgendaEvent({
              id: null,
              title: ev.title,
              description: ev.description,
              location: ev.location,
              meeting_url: ev.meeting_url,
              category_id: null,
              linked_task_id: null,
              starts_at_ms: ev.starts_at_ms,
              ends_at_ms: ev.ends_at_ms,
              all_day: ev.all_day,
              color_hex: ev.color_hex,
              reminder_offsets_mins: null,
            }).then((dup) => {
              if (dup) {
                recordAgendaCreated(
                  dup.id,
                  t("calendar.duplicatedEvent", {
                    time: formatHm(dup.starts_at_ms),
                  }),
                );
              }
            });
          }}
        />
        </Suspense>
        );
      })()}

      {toast && (
        <div
          role="status"
          data-testid="timeline-undo-toast"
          className="fixed right-6 bottom-20 z-40 flex items-center gap-3 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]/95 px-3.5 py-2 text-xs text-[var(--text-primary)] shadow-2xl backdrop-blur-md"
        >
          <span>{toast.message}</span>
          {toast.canUndo && (
            <button
              type="button"
              data-testid="timeline-undo-btn"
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

      {selectedAgendaEvent && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 px-4 backdrop-blur-xs"
          role="dialog"
          aria-modal="true"
          aria-label={selectedAgendaEvent.title}
          onMouseDown={(e) => {
            if (e.target === e.currentTarget) setSelectedAgendaEvent(null);
          }}
        >
          <div className="w-full max-w-sm rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-5 shadow-2xl">
            <div className="flex items-start justify-between gap-2">
              <div className="flex items-center gap-2">
                <span
                  className="h-2.5 w-2.5 rounded-full"
                  style={{ backgroundColor: selectedAgendaEvent.color_hex }}
                />
                <span className="text-xs font-medium text-[var(--text-secondary)]">
                  {t("agenda.localBadge")}
                </span>
              </div>
              <button
                type="button"
                onClick={() => setSelectedAgendaEvent(null)}
                aria-label={t("common.close")}
                className="rounded-lg p-1 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <h3 className="mt-2 text-base font-semibold text-[var(--text-primary)]">
              {selectedAgendaEvent.title}
            </h3>
            <p className="tabular-nums mt-1 text-xs text-[var(--text-secondary)]">
              {selectedAgendaEvent.all_day
                ? t("calendar.allDay")
                : `${formatHm(selectedAgendaEvent.starts_at_ms)} → ${formatHm(selectedAgendaEvent.ends_at_ms)}`}
            </p>

            {selectedAgendaEvent.location && (
              <p className="mt-2 flex items-center gap-1.5 text-xs text-[var(--text-secondary)]">
                <MapPin className="h-3.5 w-3.5 shrink-0" />
                <span>{selectedAgendaEvent.location}</span>
              </p>
            )}

            {selectedAgendaEvent.description && (
              <p className="mt-2 max-h-24 overflow-y-auto text-xs whitespace-pre-line text-[var(--text-secondary)]">
                {selectedAgendaEvent.description}
              </p>
            )}

            <div className="mt-4 flex flex-wrap justify-end gap-2">
              <button
                type="button"
                onClick={() => {
                  setEditingAgendaEvent(selectedAgendaEvent);
                  setSelectedAgendaEvent(null);
                  setAgendaEventModalOpen(true);
                }}
                aria-label={t("agenda.editEvent")}
                className="inline-flex min-h-[38px] items-center gap-1 rounded-xl border border-[var(--border-subtle)] px-3 text-xs font-medium text-[var(--text-primary)] hover:bg-[var(--bg-elevated)]"
              >
                <Pencil className="h-3.5 w-3.5" />
                {t("agenda.editEvent")}
              </button>
              <button
                type="button"
                onClick={() => {
                  void deleteAgendaEvent(selectedAgendaEvent.id);
                  setSelectedAgendaEvent(null);
                }}
                aria-label={t("agenda.delete")}
                className="inline-flex min-h-[38px] items-center gap-1 rounded-xl border border-[var(--border-subtle)] px-3 text-xs font-medium text-[var(--text-secondary)] hover:text-[var(--accent-focus)]"
              >
                <Trash2 className="h-3.5 w-3.5" />
                {t("agenda.delete")}
              </button>
              {selectedAgendaEvent.meeting_url && (
                <a
                  href={selectedAgendaEvent.meeting_url}
                  target="_blank"
                  rel="noreferrer"
                  className="inline-flex min-h-[38px] items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] px-3 text-xs font-medium text-[var(--text-primary)] hover:bg-[var(--bg-elevated)]"
                >
                  <ExternalLink className="h-3.5 w-3.5" />
                  {t("calendar.joinMeeting")}
                </a>
              )}
              <button
                type="button"
                onClick={() => {
                  focusOnAgendaEvent(selectedAgendaEvent);
                  setSelectedAgendaEvent(null);
                }}
                className="inline-flex min-h-[38px] items-center gap-1.5 rounded-xl bg-[var(--accent-focus)] px-4 text-xs font-semibold text-white hover:brightness-110"
              >
                <Play className="h-3.5 w-3.5 fill-current" />
                {t("calendar.focusEvent")}
              </button>
            </div>
          </div>
        </div>
      )}

      {selectedExternal && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 px-4 backdrop-blur-xs"
          role="dialog"
          aria-modal="true"
          aria-label={selectedExternal.title}
          onMouseDown={(e) => {
            if (e.target === e.currentTarget) setSelectedExternal(null);
          }}
        >
          <div className="w-full max-w-sm rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-5 shadow-2xl">
            <div className="flex items-start justify-between gap-2">
              <div className="flex items-center gap-2">
                <span
                  className="h-2.5 w-2.5 rounded-full"
                  style={{ backgroundColor: selectedExternal.color_hex }}
                />
                <span className="text-xs font-medium text-[var(--text-secondary)]">
                  {selectedExternal.calendar_name}
                </span>
              </div>
              <button
                type="button"
                onClick={() => setSelectedExternal(null)}
                aria-label={t("common.close")}
                className="rounded-lg p-1 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <h3 className="mt-2 text-base font-semibold text-[var(--text-primary)]">
              {selectedExternal.title}
            </h3>
            <p className="tabular-nums mt-1 text-xs text-[var(--text-secondary)]">
              {selectedExternal.all_day
                ? t("calendar.allDay")
                : `${formatHm(selectedExternal.starts_at_ms)} → ${formatHm(selectedExternal.ends_at_ms)}`}
            </p>

            {selectedExternal.location && (
              <p className="mt-2 flex items-center gap-1.5 text-xs text-[var(--text-secondary)]">
                <MapPin className="h-3.5 w-3.5 shrink-0" />
                <span>{selectedExternal.location}</span>
              </p>
            )}

            {selectedExternal.description && (
              <p className="mt-2 max-h-24 overflow-y-auto text-xs whitespace-pre-line text-[var(--text-secondary)]">
                {selectedExternal.description}
              </p>
            )}

            <div className="mt-4 flex flex-wrap justify-end gap-2">
              {selectedExternal.meeting_url && (
                <a
                  href={selectedExternal.meeting_url}
                  target="_blank"
                  rel="noreferrer"
                  className="inline-flex min-h-[38px] items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] px-3 text-xs font-medium text-[var(--text-primary)] hover:bg-[var(--bg-elevated)]"
                >
                  <ExternalLink className="h-3.5 w-3.5" />
                  {t("calendar.joinMeeting")}
                </a>
              )}
              <button
                type="button"
                onClick={() => {
                  focusOnExternalEvent(selectedExternal);
                  setSelectedExternal(null);
                }}
                className="inline-flex min-h-[38px] items-center gap-1.5 rounded-xl bg-[var(--accent-focus)] px-4 text-xs font-semibold text-white hover:brightness-110"
              >
                <Play className="h-3.5 w-3.5 fill-current" />
                {t("calendar.focusEvent")}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
