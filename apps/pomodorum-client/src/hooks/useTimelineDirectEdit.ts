import { useCallback, useEffect, useRef, useState } from "react";
import type {
  KeyboardEvent as ReactKeyboardEvent,
  PointerEvent as ReactPointerEvent,
  RefObject,
} from "react";

import { useI18n } from "../lib/i18n";
import type { FocusRating } from "../lib/types";
import {
  computeDragCreateRange,
  computeMovedRange,
  computeResizedRange,
  DRAG_THRESHOLD_PX,
  formatDeltaLabel,
  formatDurationShort,
  formatHmFromMins,
  getDefaultSnapMins,
  localTimestampMsToMins,
  MAGNETIC_SNAP_THRESHOLD_MINS,
  minsFromMidnightToTopPx,
  minsToLocalTimestampMs,
  yPxToMinsFromMidnight,
} from "../lib/timelineInteraction";
import { usePomodorumStore } from "../store/usePomodorumStore";

export type DirectEditEntityKind = "session" | "agenda";

export interface DirectEditTarget {
  entityKind: DirectEditEntityKind;
  id: string;
  title: string;
  accentColor: string;
  startedAtMs: number;
  endedAtMs: number;
  laneLeft?: string;
  laneWidth?: string;
}

export interface GhostPreviewState {
  kind: "move" | "resize-top" | "resize-bottom" | "create";
  entityKind: DirectEditEntityKind | "create";
  targetId: string | null;
  title: string;
  accentColor: string;
  topPx: number;
  heightPx: number;
  left: string;
  width: string;
  startMins: number;
  endMins: number;
  timeRangeLabel: string;
  durationLabel: string;
  deltaLabel: string | null;
  hasOverlap?: boolean;
  targetDayLabel?: string | null;
}

export interface QuickCreateSelection {
  startMins: number;
  endMins: number;
  startHm: string;
  endHm: string;
  durationMins: number;
  topPx: number;
}

export type UndoEntry =
  | {
      kind: "reschedule_session";
      sessionId: string;
      prevStartedAtMs: number;
      prevEndedAtMs: number;
      nextStartedAtMs: number;
      nextEndedAtMs: number;
      label: string;
    }
  | {
      kind: "reschedule_agenda";
      eventId: string;
      prevStartsAtMs: number;
      prevEndsAtMs: number;
      nextStartsAtMs: number;
      nextEndsAtMs: number;
      label: string;
    }
  | {
      kind: "delete_session";
      sessionId: string;
      label: string;
    }
  | {
      kind: "delete_agenda";
      eventId: string;
      label: string;
    }
  | {
      kind: "duplicate_session";
      sessionId: string;
      label: string;
    }
  | {
      kind: "create_agenda";
      eventId: string;
      label: string;
    }
  | {
      kind: "split_session";
      firstId: string;
      secondId: string;
      origStartedAtMs: number;
      origEndedAtMs: number;
      origPausedDurationMs: number;
      splitAtMs: number;
      label: string;
    }
  | {
      kind: "merge_sessions";
      primaryId: string;
      secondaryId: string;
      prevPrimary: {
        category_id: string | null;
        task_id: string | null;
        intention: string;
        notes: string;
        rating: FocusRating | null;
        started_at_ms: number;
        ended_at_ms: number;
        paused_duration_ms: number;
      };
      label: string;
    };

export interface NeighborInterval {
  id: string;
  entityKind?: DirectEditEntityKind;
  startMins: number;
  endMins: number;
}

export interface TimelineToastState {
  id: number;
  message: string;
  canUndo: boolean;
}

interface ActiveGesture {
  kind: "move" | "resize-top" | "resize-bottom" | "create";
  pointerId: number;
  startClientY: number;
  currentClientY: number;
  startScrollTop: number;
  started: boolean;
  altKey: boolean;
  target: DirectEditTarget | null;
  origStartMins: number;
  origEndMins: number;
  anchorCreateMins: number;
  captureEl: HTMLElement | null;
}

interface UseTimelineDirectEditOptions {
  scrollRef: RefObject<HTMLDivElement | null>;
  trackRef: RefObject<HTMLDivElement | null>;
  dayStartMs: number;
  hourHeight: number;
  startHour?: number;
  maxHour?: number;
  neighborIntervals?: readonly NeighborInterval[];
  onDragCreateComplete?: (range: QuickCreateSelection) => void;
}

function findDayDropTarget(
  clientX: number,
  clientY: number,
): { dayMs: number; label: string } | null {
  if (typeof document === "undefined") return null;
  const pills = document.querySelectorAll<HTMLElement>("[data-day-drop-ms]");
  for (const el of pills) {
    const rect = el.getBoundingClientRect();
    if (
      rect.width > 0 &&
      rect.height > 0 &&
      clientX >= rect.left &&
      clientX <= rect.right &&
      clientY >= rect.top &&
      clientY <= rect.bottom
    ) {
      const raw = Number(el.dataset.dayDropMs);
      if (Number.isFinite(raw)) {
        return {
          dayMs: raw,
          label: el.dataset.dayDropLabel ?? "",
        };
      }
    }
  }
  return null;
}

export function useTimelineDirectEdit({
  scrollRef,
  trackRef,
  dayStartMs,
  hourHeight,
  startHour = 0,
  maxHour = 24,
  neighborIntervals = [],
  onDragCreateComplete,
}: UseTimelineDirectEditOptions) {
  const rescheduleSession = usePomodorumStore((s) => s.rescheduleSession);
  const updateSession = usePomodorumStore((s) => s.updateSession);
  const restoreSession = usePomodorumStore((s) => s.restoreSession);
  const splitSession = usePomodorumStore((s) => s.splitSession);
  const mergeSessions = usePomodorumStore((s) => s.mergeSessions);
  const deleteSession = usePomodorumStore((s) => s.deleteSession);
  const rescheduleAgendaEvent = usePomodorumStore(
    (s) => s.rescheduleAgendaEvent,
  );
  const deleteAgendaEvent = usePomodorumStore((s) => s.deleteAgendaEvent);
  const restoreAgendaEvent = usePomodorumStore((s) => s.restoreAgendaEvent);
  const { t } = useI18n();

  const [ghost, setGhost] = useState<GhostPreviewState | null>(null);
  const [draggingId, setDraggingId] = useState<string | null>(null);
  const [magnetGuideTopPx, setMagnetGuideTopPx] = useState<number | null>(null);
  const [dropTargetDayMs, setDropTargetDayMs] = useState<number | null>(null);
  const [toast, setToast] = useState<TimelineToastState | null>(null);

  const gestureRef = useRef<ActiveGesture | null>(null);
  const didDragRef = useRef(false);
  const undoStackRef = useRef<UndoEntry[]>([]);
  const redoStackRef = useRef<UndoEntry[]>([]);
  const toastTimerRef = useRef<number | null>(null);

  const minDayMins = startHour * 60;
  const maxDayMins = maxHour * 60;

  const showToast = useCallback((message: string, canUndo: boolean) => {
    if (toastTimerRef.current !== null) {
      window.clearTimeout(toastTimerRef.current);
    }
    const id = Date.now();
    setToast({ id, message, canUndo });
    toastTimerRef.current = window.setTimeout(() => {
      setToast((curr) => (curr?.id === id ? null : curr));
    }, 8000);
  }, []);

  const dismissToast = useCallback(() => {
    if (toastTimerRef.current !== null) {
      window.clearTimeout(toastTimerRef.current);
      toastTimerRef.current = null;
    }
    setToast(null);
  }, []);

  const pushUndoEntry = useCallback(
    (entry: UndoEntry) => {
      undoStackRef.current = [...undoStackRef.current.slice(-19), entry];
      redoStackRef.current = [];
      showToast(entry.label, true);
    },
    [showToast],
  );

  const undo = useCallback(async () => {
    const entry = undoStackRef.current.pop();
    if (!entry) return;
    if (entry.kind === "reschedule_session") {
      await rescheduleSession({
        session_id: entry.sessionId,
        started_at_ms: entry.prevStartedAtMs,
        ended_at_ms: entry.prevEndedAtMs,
      });
    } else if (entry.kind === "reschedule_agenda") {
      await rescheduleAgendaEvent({
        id: entry.eventId,
        starts_at_ms: entry.prevStartsAtMs,
        ends_at_ms: entry.prevEndsAtMs,
      });
    } else if (entry.kind === "delete_session") {
      await restoreSession(entry.sessionId);
    } else if (entry.kind === "delete_agenda") {
      await restoreAgendaEvent(entry.eventId);
    } else if (entry.kind === "duplicate_session") {
      await deleteSession(entry.sessionId);
    } else if (entry.kind === "create_agenda") {
      await deleteAgendaEvent(entry.eventId);
    } else if (entry.kind === "split_session") {
      await deleteSession(entry.secondId);
      await rescheduleSession({
        session_id: entry.firstId,
        started_at_ms: entry.origStartedAtMs,
        ended_at_ms: entry.origEndedAtMs,
        paused_duration_ms: entry.origPausedDurationMs,
      });
    } else if (entry.kind === "merge_sessions") {
      await restoreSession(entry.secondaryId);
      await updateSession({
        session_id: entry.primaryId,
        ...entry.prevPrimary,
      });
    }
    redoStackRef.current = [...redoStackRef.current.slice(-19), entry];
    showToast(t("calendar.undone"), false);
  }, [
    deleteAgendaEvent,
    deleteSession,
    rescheduleAgendaEvent,
    rescheduleSession,
    restoreAgendaEvent,
    restoreSession,
    showToast,
    t,
    updateSession,
  ]);

  const redo = useCallback(async () => {
    const entry = redoStackRef.current.pop();
    if (!entry) return;
    let nextEntry: UndoEntry = entry;
    if (entry.kind === "reschedule_session") {
      await rescheduleSession({
        session_id: entry.sessionId,
        started_at_ms: entry.nextStartedAtMs,
        ended_at_ms: entry.nextEndedAtMs,
      });
    } else if (entry.kind === "reschedule_agenda") {
      await rescheduleAgendaEvent({
        id: entry.eventId,
        starts_at_ms: entry.nextStartsAtMs,
        ends_at_ms: entry.nextEndsAtMs,
      });
    } else if (entry.kind === "delete_session") {
      await deleteSession(entry.sessionId);
    } else if (entry.kind === "delete_agenda") {
      await deleteAgendaEvent(entry.eventId);
    } else if (entry.kind === "duplicate_session") {
      await restoreSession(entry.sessionId);
    } else if (entry.kind === "create_agenda") {
      await restoreAgendaEvent(entry.eventId);
    } else if (entry.kind === "split_session") {
      const splitRes = await splitSession({
        session_id: entry.firstId,
        split_at_ms: entry.splitAtMs,
      });
      if (!splitRes) return;
      nextEntry = { ...entry, secondId: splitRes.second.id };
    } else if (entry.kind === "merge_sessions") {
      const merged = await mergeSessions({
        primary_session_id: entry.primaryId,
        secondary_session_id: entry.secondaryId,
      });
      if (!merged) return;
    }
    undoStackRef.current = [...undoStackRef.current.slice(-19), nextEntry];
    showToast(entry.label, true);
  }, [
    deleteAgendaEvent,
    deleteSession,
    mergeSessions,
    rescheduleAgendaEvent,
    rescheduleSession,
    restoreAgendaEvent,
    restoreSession,
    showToast,
    splitSession,
  ]);

  const recordSessionDeleted = useCallback(
    (sessionId: string) => {
      pushUndoEntry({
        kind: "delete_session",
        sessionId,
        label: t("calendar.deletedSession"),
      });
    },
    [pushUndoEntry, t],
  );

  const recordAgendaDeleted = useCallback(
    (eventId: string) => {
      pushUndoEntry({
        kind: "delete_agenda",
        eventId,
        label: t("calendar.deletedEvent"),
      });
    },
    [pushUndoEntry, t],
  );

  const recordSessionDuplicated = useCallback(
    (sessionId: string, label: string) => {
      pushUndoEntry({
        kind: "duplicate_session",
        sessionId,
        label,
      });
    },
    [pushUndoEntry],
  );

  const recordAgendaCreated = useCallback(
    (eventId: string, label: string) => {
      pushUndoEntry({
        kind: "create_agenda",
        eventId,
        label,
      });
    },
    [pushUndoEntry],
  );

  const recordSessionSplit = useCallback(
    (params: {
      firstId: string;
      secondId: string;
      origStartedAtMs: number;
      origEndedAtMs: number;
      origPausedDurationMs: number;
      splitAtMs: number;
      label: string;
    }) => {
      pushUndoEntry({
        kind: "split_session",
        ...params,
      });
    },
    [pushUndoEntry],
  );

  const recordSessionsMerged = useCallback(
    (params: {
      primaryId: string;
      secondaryId: string;
      prevPrimary: {
        category_id: string | null;
        task_id: string | null;
        intention: string;
        notes: string;
        rating: FocusRating | null;
        started_at_ms: number;
        ended_at_ms: number;
        paused_duration_ms: number;
      };
      label: string;
    }) => {
      pushUndoEntry({
        kind: "merge_sessions",
        ...params,
      });
    },
    [pushUndoEntry],
  );

  const recordAgendaRescheduled = useCallback(
    (change: {
      eventId: string;
      prevStartsAtMs: number;
      prevEndsAtMs: number;
      nextStartsAtMs: number;
      nextEndsAtMs: number;
    }) => {
      const startMins = localTimestampMsToMins(
        change.nextStartsAtMs,
        dayStartMs,
      );
      const durMins = Math.max(
        1,
        Math.round((change.nextEndsAtMs - change.nextStartsAtMs) / 60_000),
      );
      pushUndoEntry({
        kind: "reschedule_agenda",
        eventId: change.eventId,
        prevStartsAtMs: change.prevStartsAtMs,
        prevEndsAtMs: change.prevEndsAtMs,
        nextStartsAtMs: change.nextStartsAtMs,
        nextEndsAtMs: change.nextEndsAtMs,
        label: t("calendar.resizedEvent", {
          time: formatHmFromMins(startMins),
          dur: formatDurationShort(durMins),
        }),
      });
    },
    [dayStartMs, pushUndoEntry, t],
  );

  const recordSessionRescheduled = useCallback(
    (change: {
      sessionId: string;
      prevStartedAtMs: number;
      prevEndedAtMs: number;
      nextStartedAtMs: number;
      nextEndedAtMs: number;
    }) => {
      const startMins = localTimestampMsToMins(
        change.nextStartedAtMs,
        dayStartMs,
      );
      const durMins = Math.max(
        1,
        Math.round((change.nextEndedAtMs - change.nextStartedAtMs) / 60_000),
      );
      pushUndoEntry({
        kind: "reschedule_session",
        sessionId: change.sessionId,
        prevStartedAtMs: change.prevStartedAtMs,
        prevEndedAtMs: change.prevEndedAtMs,
        nextStartedAtMs: change.nextStartedAtMs,
        nextEndedAtMs: change.nextEndedAtMs,
        label: t("calendar.resizedSession", {
          time: formatHmFromMins(startMins),
          dur: formatDurationShort(durMins),
        }),
      });
    },
    [dayStartMs, pushUndoEntry, t],
  );

  const computeGhostForGesture = useCallback(
    (
      g: ActiveGesture,
    ): { preview: GhostPreviewState; snappedEdgeMins: number | null } => {
      const snapStep = g.altKey ? 1 : getDefaultSnapMins(hourHeight);
      const scrollDelta =
        (scrollRef.current?.scrollTop ?? g.startScrollTop) - g.startScrollTop;
      const deltaPx = g.currentClientY - g.startClientY + scrollDelta;

      if (g.kind === "create") {
        const trackRect = trackRef.current?.getBoundingClientRect();
        const relY =
          trackRect && trackRect.height > 0
            ? g.currentClientY - trackRect.top
            : ((g.anchorCreateMins - startHour * 60) / 60) * hourHeight +
              deltaPx;
        const currentMins = yPxToMinsFromMidnight(relY, hourHeight, startHour);
        const range = computeDragCreateRange({
          anchorMins: g.anchorCreateMins,
          currentMins,
          snapStepMins: snapStep,
          minDurationMins: 15,
          minDayMins,
          maxDayMins,
        });
        const topPx = minsFromMidnightToTopPx(
          range.startMins,
          hourHeight,
          startHour,
        );
        const heightPx = Math.max(
          18,
          ((range.endMins - range.startMins) / 60) * hourHeight,
        );
        return {
          snappedEdgeMins: null,
          preview: {
            kind: "create",
            entityKind: "create",
            targetId: null,
            title: t("calendar.createRangeTitle"),
            accentColor: "#DF4848",
            topPx,
            heightPx,
            left: "0%",
            width: "100%",
            startMins: range.startMins,
            endMins: range.endMins,
            timeRangeLabel: `${formatHmFromMins(range.startMins)} → ${formatHmFromMins(range.endMins)}`,
            durationLabel: formatDurationShort(range.endMins - range.startMins),
            deltaLabel: null,
          },
        };
      }

      const target = g.target!;
      const isAgenda = target.entityKind === "agenda";
      const minDur = isAgenda ? 5 : 1;
      const maxDur = isAgenda ? 1440 : 720;

      const neighborEdges: number[] = [];
      if (!g.altKey) {
        for (const nb of neighborIntervals) {
          if (nb.id === target.id) continue;
          neighborEdges.push(nb.startMins, nb.endMins);
        }
      }
      const magThreshold = g.altKey ? 0 : MAGNETIC_SNAP_THRESHOLD_MINS;

      const range =
        g.kind === "move"
          ? computeMovedRange({
              origStartMins: g.origStartMins,
              origEndMins: g.origEndMins,
              deltaPx,
              hourHeight,
              snapStepMins: snapStep,
              minDayMins,
              maxDayMins,
              neighborEdgesMins: neighborEdges,
              magneticThresholdMins: magThreshold,
            })
          : computeResizedRange({
              edge: g.kind === "resize-top" ? "top" : "bottom",
              origStartMins: g.origStartMins,
              origEndMins: g.origEndMins,
              deltaPx,
              hourHeight,
              snapStepMins: snapStep,
              minDurationMins: minDur,
              maxDurationMins: maxDur,
              minDayMins,
              maxDayMins,
              neighborEdgesMins: neighborEdges,
              magneticThresholdMins: magThreshold,
            });

      const deltaMins =
        g.kind === "move"
          ? range.startMins - g.origStartMins
          : g.kind === "resize-top"
            ? g.origStartMins - range.startMins
            : range.endMins - g.origEndMins;

      const topPx = minsFromMidnightToTopPx(
        range.startMins,
        hourHeight,
        startHour,
      );
      const heightPx = Math.max(
        20,
        ((range.endMins - range.startMins) / 60) * hourHeight,
      );
      const hasOverlap = neighborIntervals.some((nb) => {
        if (nb.id === target.id) return false;
        if (nb.entityKind && nb.entityKind !== target.entityKind) return false;
        return range.startMins < nb.endMins && nb.startMins < range.endMins;
      });
      return {
        snappedEdgeMins: range.snappedEdgeMins ?? null,
        preview: {
          kind: g.kind,
          entityKind: target.entityKind,
          targetId: target.id,
          title: target.title,
          accentColor: target.accentColor,
          topPx,
          heightPx,
          left: target.laneLeft ?? "0%",
          width: target.laneWidth ?? "100%",
          startMins: range.startMins,
          endMins: range.endMins,
          timeRangeLabel: `${formatHmFromMins(range.startMins)} → ${formatHmFromMins(range.endMins)}`,
          durationLabel: formatDurationShort(range.endMins - range.startMins),
          deltaLabel: formatDeltaLabel(deltaMins),
          hasOverlap,
          targetDayLabel: null,
        },
      };
    },
    [
      hourHeight,
      maxDayMins,
      minDayMins,
      neighborIntervals,
      scrollRef,
      startHour,
      t,
      trackRef,
    ],
  );

  const cleanupGesture = useCallback((g: ActiveGesture | null) => {
    if (g?.captureEl) {
      try {
        g.captureEl.releasePointerCapture?.(g.pointerId);
      } catch {
        // ignore in jsdom
      }
    }
    gestureRef.current = null;
    setGhost(null);
    setDraggingId(null);
    setMagnetGuideTopPx(null);
    setDropTargetDayMs(null);
  }, []);

  useEffect(() => {
    const onPointerMove = (e: PointerEvent) => {
      const g = gestureRef.current;
      if (!g) return;
      g.currentClientY = e.clientY;
      g.altKey = e.altKey;

      if (!g.started) {
        if (Math.abs(e.clientY - g.startClientY) < DRAG_THRESHOLD_PX) return;
        g.started = true;
        didDragRef.current = true;
        if (g.target) setDraggingId(g.target.id);
      }

      const dropTarget =
        g.kind === "move" ? findDayDropTarget(e.clientX, e.clientY) : null;
      if (g.kind === "move") {
        setDropTargetDayMs(dropTarget?.dayMs ?? null);
      }

      // Auto-scroll suave cerca de los bordes del viewport scrollable
      const scrollEl = scrollRef.current;
      if (scrollEl) {
        const rect = scrollEl.getBoundingClientRect();
        if (rect.height > 0) {
          if (e.clientY < rect.top + 36) {
            scrollEl.scrollTop = Math.max(0, scrollEl.scrollTop - 12);
          } else if (e.clientY > rect.bottom - 36) {
            scrollEl.scrollTop += 12;
          }
        }
      }

      const { preview, snappedEdgeMins } = computeGhostForGesture(g);
      if (
        dropTarget &&
        dropTarget.dayMs !== dayStartMs &&
        preview.kind === "move"
      ) {
        setGhost({
          ...preview,
          timeRangeLabel: `${formatHmFromMins(g.origStartMins)} → ${formatHmFromMins(g.origEndMins)}`,
          deltaLabel: null,
          hasOverlap: false,
          targetDayLabel: dropTarget.label || null,
        });
        setMagnetGuideTopPx(null);
      } else {
        setGhost(preview);
        setMagnetGuideTopPx(
          snappedEdgeMins !== null
            ? minsFromMidnightToTopPx(snappedEdgeMins, hourHeight, startHour)
            : null,
        );
      }
    };

    const onPointerUp = async (e: PointerEvent) => {
      const g = gestureRef.current;
      if (!g) return;
      const wasStarted = g.started;
      const targetDayOverrideMs =
        wasStarted && g.kind === "move"
          ? (findDayDropTarget(e.clientX, e.clientY)?.dayMs ?? null)
          : null;
      const finalGhost = wasStarted
        ? computeGhostForGesture(g).preview
        : null;
      cleanupGesture(g);

      if (!wasStarted || !finalGhost) return;

      if (finalGhost.kind === "create") {
        onDragCreateComplete?.({
          startMins: finalGhost.startMins,
          endMins: finalGhost.endMins,
          startHm: formatHmFromMins(finalGhost.startMins),
          endHm: formatHmFromMins(finalGhost.endMins),
          durationMins: Math.max(1, finalGhost.endMins - finalGhost.startMins),
          topPx: finalGhost.topPx,
        });
        return;
      }

      const target = g.target;
      if (!target) return;

      const effectiveDayMs =
        targetDayOverrideMs !== null && targetDayOverrideMs !== dayStartMs
          ? targetDayOverrideMs
          : dayStartMs;
      const startMinsForCommit =
        effectiveDayMs !== dayStartMs ? g.origStartMins : finalGhost.startMins;
      const endMinsForCommit =
        effectiveDayMs !== dayStartMs ? g.origEndMins : finalGhost.endMins;

      const nextStartMs = minsToLocalTimestampMs(
        effectiveDayMs,
        startMinsForCommit,
      );
      const nextEndMs = minsToLocalTimestampMs(effectiveDayMs, endMinsForCommit);
      if (
        nextStartMs === target.startedAtMs &&
        nextEndMs === target.endedAtMs
      ) {
        return;
      }

      const timeStr = formatHmFromMins(startMinsForCommit);
      const durLabel = formatDurationShort(endMinsForCommit - startMinsForCommit);
      if (target.entityKind === "session") {
        await rescheduleSession({
          session_id: target.id,
          started_at_ms: nextStartMs,
          ended_at_ms: nextEndMs,
        });
        const labelKey =
          g.kind === "move"
            ? "calendar.movedSession"
            : "calendar.resizedSession";
        pushUndoEntry({
          kind: "reschedule_session",
          sessionId: target.id,
          prevStartedAtMs: target.startedAtMs,
          prevEndedAtMs: target.endedAtMs,
          nextStartedAtMs: nextStartMs,
          nextEndedAtMs: nextEndMs,
          label: t(labelKey, {
            time: timeStr,
            dur: durLabel,
          }),
        });
      } else {
        await rescheduleAgendaEvent({
          id: target.id,
          starts_at_ms: nextStartMs,
          ends_at_ms: nextEndMs,
        });
        const labelKey =
          g.kind === "move" ? "calendar.movedEvent" : "calendar.resizedEvent";
        pushUndoEntry({
          kind: "reschedule_agenda",
          eventId: target.id,
          prevStartsAtMs: target.startedAtMs,
          prevEndsAtMs: target.endedAtMs,
          nextStartsAtMs: nextStartMs,
          nextEndsAtMs: nextEndMs,
          label: t(labelKey, {
            time: timeStr,
            dur: durLabel,
          }),
        });
      }
    };

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && gestureRef.current) {
        e.preventDefault();
        cleanupGesture(gestureRef.current);
        return;
      }
      const targetEl = e.target as HTMLElement | null;
      if (
        targetEl &&
        (targetEl.tagName === "INPUT" ||
          targetEl.tagName === "TEXTAREA" ||
          targetEl.isContentEditable)
      ) {
        return;
      }
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "z") {
        if (e.shiftKey) {
          if (redoStackRef.current.length > 0) {
            e.preventDefault();
            void redo();
          }
        } else if (undoStackRef.current.length > 0) {
          e.preventDefault();
          void undo();
        }
      }
    };

    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", onPointerUp);
    window.addEventListener("pointercancel", onPointerUp);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("pointerup", onPointerUp);
      window.removeEventListener("pointercancel", onPointerUp);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [
    cleanupGesture,
    computeGhostForGesture,
    dayStartMs,
    onDragCreateComplete,
    pushUndoEntry,
    redo,
    rescheduleAgendaEvent,
    rescheduleSession,
    scrollRef,
    t,
    undo,
  ]);

  const beginBlockDrag = useCallback(
    (
      e: ReactPointerEvent<HTMLElement>,
      kind: "move" | "resize-top" | "resize-bottom",
      target: DirectEditTarget,
    ) => {
      if (e.button !== 0) return;
      e.stopPropagation();
      didDragRef.current = false;
      const origStartMins = localTimestampMsToMins(
        target.startedAtMs,
        dayStartMs,
      );
      const origEndMins = Math.max(
        origStartMins + 1,
        localTimestampMsToMins(target.endedAtMs, dayStartMs),
      );
      try {
        e.currentTarget.setPointerCapture?.(e.pointerId);
      } catch {
        // ignore in jsdom
      }
      gestureRef.current = {
        kind,
        pointerId: e.pointerId,
        startClientY: e.clientY,
        currentClientY: e.clientY,
        startScrollTop: scrollRef.current?.scrollTop ?? 0,
        started: false,
        altKey: e.altKey,
        target,
        origStartMins,
        origEndMins,
        anchorCreateMins: origStartMins,
        captureEl: e.currentTarget,
      };
    },
    [dayStartMs, scrollRef],
  );

  const beginDragCreate = useCallback(
    (e: ReactPointerEvent<HTMLElement>, fallbackHour?: number) => {
      if (e.button !== 0) return;
      didDragRef.current = false;
      const trackRect = trackRef.current?.getBoundingClientRect();
      const anchorCreateMins =
        trackRect && trackRect.height > 0
          ? yPxToMinsFromMidnight(
              e.clientY - trackRect.top,
              hourHeight,
              startHour,
            )
          : (fallbackHour ?? startHour) * 60;
      try {
        e.currentTarget.setPointerCapture?.(e.pointerId);
      } catch {
        // ignore in jsdom
      }
      gestureRef.current = {
        kind: "create",
        pointerId: e.pointerId,
        startClientY: e.clientY,
        currentClientY: e.clientY,
        startScrollTop: scrollRef.current?.scrollTop ?? 0,
        started: false,
        altKey: e.altKey,
        target: null,
        origStartMins: anchorCreateMins,
        origEndMins: anchorCreateMins,
        anchorCreateMins,
        captureEl: e.currentTarget,
      };
    },
    [hourHeight, scrollRef, startHour, trackRef],
  );

  const consumeDidDrag = useCallback(() => {
    const was = didDragRef.current;
    didDragRef.current = false;
    return was;
  }, []);

  const handleBlockKeyDown = useCallback(
    async (
      e: ReactKeyboardEvent<HTMLElement>,
      target: DirectEditTarget,
      callbacks?: {
        onOpenContextMenu?: () => void;
      },
    ) => {
      if (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) {
        e.preventDefault();
        callbacks?.onOpenContextMenu?.();
        return;
      }
      if (e.key === "Delete" || e.key === "Backspace") {
        e.preventDefault();
        if (target.entityKind === "session") {
          await deleteSession(target.id);
          recordSessionDeleted(target.id);
        } else {
          await deleteAgendaEvent(target.id);
          recordAgendaDeleted(target.id);
        }
        return;
      }
      if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
      e.preventDefault();
      const stepMins = e.shiftKey ? 15 : 5;
      const delta = e.key === "ArrowUp" ? -stepMins : stepMins;
      const origStartMins = localTimestampMsToMins(
        target.startedAtMs,
        dayStartMs,
      );
      const origEndMins = Math.max(
        origStartMins + 1,
        localTimestampMsToMins(target.endedAtMs, dayStartMs),
      );
      const duration = origEndMins - origStartMins;

      let nextStartMins = origStartMins;
      let nextEndMins = origEndMins;
      if (e.altKey) {
        const minDur = target.entityKind === "agenda" ? 5 : 1;
        const maxDur = target.entityKind === "agenda" ? 1440 : 720;
        nextEndMins = Math.max(
          origStartMins + minDur,
          Math.min(maxDayMins, origStartMins + maxDur, origEndMins + delta),
        );
      } else {
        nextStartMins = Math.max(
          minDayMins,
          Math.min(maxDayMins - duration, origStartMins + delta),
        );
        nextEndMins = nextStartMins + duration;
      }
      if (nextStartMins === origStartMins && nextEndMins === origEndMins) return;

      const nextStartMs = minsToLocalTimestampMs(dayStartMs, nextStartMins);
      const nextEndMs = minsToLocalTimestampMs(dayStartMs, nextEndMins);
      const timeStr = formatHmFromMins(nextStartMins);
      const durLabel = formatDurationShort(nextEndMins - nextStartMins);

      if (target.entityKind === "session") {
        await rescheduleSession({
          session_id: target.id,
          started_at_ms: nextStartMs,
          ended_at_ms: nextEndMs,
        });
        pushUndoEntry({
          kind: "reschedule_session",
          sessionId: target.id,
          prevStartedAtMs: target.startedAtMs,
          prevEndedAtMs: target.endedAtMs,
          nextStartedAtMs: nextStartMs,
          nextEndedAtMs: nextEndMs,
          label: t(
            e.altKey ? "calendar.resizedSession" : "calendar.movedSession",
            { time: timeStr, dur: durLabel },
          ),
        });
      } else {
        await rescheduleAgendaEvent({
          id: target.id,
          starts_at_ms: nextStartMs,
          ends_at_ms: nextEndMs,
        });
        pushUndoEntry({
          kind: "reschedule_agenda",
          eventId: target.id,
          prevStartsAtMs: target.startedAtMs,
          prevEndsAtMs: target.endedAtMs,
          nextStartsAtMs: nextStartMs,
          nextEndsAtMs: nextEndMs,
          label: t(
            e.altKey ? "calendar.resizedEvent" : "calendar.movedEvent",
            { time: timeStr, dur: durLabel },
          ),
        });
      }
    },
    [
      dayStartMs,
      deleteAgendaEvent,
      deleteSession,
      maxDayMins,
      minDayMins,
      pushUndoEntry,
      recordAgendaDeleted,
      recordSessionDeleted,
      rescheduleAgendaEvent,
      rescheduleSession,
      t,
    ],
  );

  return {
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
    redo,
    dismissToast,
  };
}
