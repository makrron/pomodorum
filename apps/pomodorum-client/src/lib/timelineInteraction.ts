import type { SessionHistoryItem } from "./types";

export const DRAG_THRESHOLD_PX = 4;
export const DAY_MINUTES = 1440;
export const MAGNETIC_SNAP_THRESHOLD_MINS = 3;
export const TASK_DRAG_MIME = "application/x-pomodorum-task";

export interface TaskDragPayload {
  taskId: string;
  title: string;
  categoryId: string | null;
  colorHex: string | null;
  estimatedMins: number | null;
}

export function encodeTaskDragPayload(payload: TaskDragPayload): string {
  return JSON.stringify(payload);
}

export function decodeTaskDragPayload(raw: string): TaskDragPayload | null {
  if (!raw) return null;
  try {
    const parsed = JSON.parse(raw) as Partial<TaskDragPayload>;
    if (typeof parsed.taskId !== "string" || typeof parsed.title !== "string") {
      return null;
    }
    return {
      taskId: parsed.taskId,
      title: parsed.title,
      categoryId:
        typeof parsed.categoryId === "string" ? parsed.categoryId : null,
      colorHex: typeof parsed.colorHex === "string" ? parsed.colorHex : null,
      estimatedMins:
        typeof parsed.estimatedMins === "number" ? parsed.estimatedMins : null,
    };
  } catch {
    return null;
  }
}

export function applyMagneticSnap(
  candidateMins: number,
  neighborEdgesMins: readonly number[],
  thresholdMins = MAGNETIC_SNAP_THRESHOLD_MINS,
): { snappedMins: number; snappedToEdge: number | null } {
  if (thresholdMins <= 0 || neighborEdgesMins.length === 0) {
    return { snappedMins: candidateMins, snappedToEdge: null };
  }
  let bestEdge: number | null = null;
  let bestDist = thresholdMins + 0.001;
  for (const edge of neighborEdgesMins) {
    const dist = Math.abs(candidateMins - edge);
    if (dist < bestDist) {
      bestDist = dist;
      bestEdge = edge;
    }
  }
  if (bestEdge === null) {
    return { snappedMins: candidateMins, snappedToEdge: null };
  }
  return { snappedMins: bestEdge, snappedToEdge: bestEdge };
}

export function getDefaultSnapMins(hourHeight: number): number {
  return hourHeight <= 60 ? 15 : 5;
}

export function snapMins(mins: number, stepMins: number): number {
  const safeStep = Math.max(1, stepMins);
  return Math.round(mins / safeStep) * safeStep;
}

export function yPxToMinsFromMidnight(
  yPx: number,
  hourHeight: number,
  startHour = 0,
): number {
  if (hourHeight <= 0) return startHour * 60;
  return startHour * 60 + (yPx / hourHeight) * 60;
}

export function minsFromMidnightToTopPx(
  minsFromMidnight: number,
  hourHeight: number,
  startHour = 0,
): number {
  return ((minsFromMidnight - startHour * 60) / 60) * hourHeight;
}

export function minsToLocalTimestampMs(
  dayStartMs: number,
  minsFromMidnight: number,
): number {
  const d = new Date(dayStartMs);
  return new Date(
    d.getFullYear(),
    d.getMonth(),
    d.getDate(),
    0,
    Math.round(minsFromMidnight),
    0,
    0,
  ).getTime();
}

export function localTimestampMsToMins(
  ms: number,
  dayStartMs: number,
): number {
  const day = new Date(dayStartMs);
  const midnight = new Date(
    day.getFullYear(),
    day.getMonth(),
    day.getDate(),
    0,
    0,
    0,
    0,
  ).getTime();
  return Math.round((ms - midnight) / 60_000);
}

export interface MovedRangeParams {
  origStartMins: number;
  origEndMins: number;
  deltaPx: number;
  hourHeight: number;
  snapStepMins: number;
  minDayMins?: number;
  maxDayMins?: number;
  neighborEdgesMins?: readonly number[];
  magneticThresholdMins?: number;
}

export interface TimelineMinuteRange {
  startMins: number;
  endMins: number;
  snappedEdgeMins?: number | null;
}

export function computeMovedRange({
  origStartMins,
  origEndMins,
  deltaPx,
  hourHeight,
  snapStepMins,
  minDayMins = 0,
  maxDayMins = DAY_MINUTES,
  neighborEdgesMins = [],
  magneticThresholdMins = 0,
}: MovedRangeParams): TimelineMinuteRange {
  const duration = Math.max(1, origEndMins - origStartMins);
  const rawDeltaMins = hourHeight > 0 ? (deltaPx / hourHeight) * 60 : 0;
  let candidateStart = snapMins(origStartMins + rawDeltaMins, snapStepMins);
  let snappedEdgeMins: number | null = null;

  if (magneticThresholdMins > 0 && neighborEdgesMins.length > 0) {
    const startSnap = applyMagneticSnap(
      candidateStart,
      neighborEdgesMins,
      magneticThresholdMins,
    );
    const endSnap = applyMagneticSnap(
      candidateStart + duration,
      neighborEdgesMins,
      magneticThresholdMins,
    );
    if (
      startSnap.snappedToEdge !== null &&
      (endSnap.snappedToEdge === null ||
        Math.abs(candidateStart - startSnap.snappedToEdge) <=
          Math.abs(candidateStart + duration - endSnap.snappedToEdge))
    ) {
      candidateStart = startSnap.snappedMins;
      snappedEdgeMins = startSnap.snappedToEdge;
    } else if (endSnap.snappedToEdge !== null) {
      candidateStart = endSnap.snappedMins - duration;
      snappedEdgeMins = endSnap.snappedToEdge;
    }
  }

  const maxStart = Math.max(minDayMins, maxDayMins - duration);
  const startMins = Math.max(minDayMins, Math.min(maxStart, candidateStart));
  return {
    startMins,
    endMins: startMins + duration,
    snappedEdgeMins,
  };
}

export interface ResizedRangeParams {
  edge: "top" | "bottom";
  origStartMins: number;
  origEndMins: number;
  deltaPx: number;
  hourHeight: number;
  snapStepMins: number;
  minDurationMins: number;
  maxDurationMins: number;
  minDayMins?: number;
  maxDayMins?: number;
  neighborEdgesMins?: readonly number[];
  magneticThresholdMins?: number;
}

export function computeResizedRange({
  edge,
  origStartMins,
  origEndMins,
  deltaPx,
  hourHeight,
  snapStepMins,
  minDurationMins,
  maxDurationMins,
  minDayMins = 0,
  maxDayMins = DAY_MINUTES,
  neighborEdgesMins = [],
  magneticThresholdMins = 0,
}: ResizedRangeParams): TimelineMinuteRange {
  const rawDeltaMins = hourHeight > 0 ? (deltaPx / hourHeight) * 60 : 0;
  if (edge === "top") {
    let candidateStart = snapMins(origStartMins + rawDeltaMins, snapStepMins);
    let snappedEdgeMins: number | null = null;
    if (magneticThresholdMins > 0 && neighborEdgesMins.length > 0) {
      const mag = applyMagneticSnap(
        candidateStart,
        neighborEdgesMins,
        magneticThresholdMins,
      );
      if (mag.snappedToEdge !== null) {
        candidateStart = mag.snappedMins;
        snappedEdgeMins = mag.snappedToEdge;
      }
    }
    const minAllowedStart = Math.max(minDayMins, origEndMins - maxDurationMins);
    const maxAllowedStart = origEndMins - minDurationMins;
    const startMins = Math.max(
      minAllowedStart,
      Math.min(maxAllowedStart, candidateStart),
    );
    return { startMins, endMins: origEndMins, snappedEdgeMins };
  }

  let candidateEnd = snapMins(origEndMins + rawDeltaMins, snapStepMins);
  let snappedEdgeMins: number | null = null;
  if (magneticThresholdMins > 0 && neighborEdgesMins.length > 0) {
    const mag = applyMagneticSnap(
      candidateEnd,
      neighborEdgesMins,
      magneticThresholdMins,
    );
    if (mag.snappedToEdge !== null) {
      candidateEnd = mag.snappedMins;
      snappedEdgeMins = mag.snappedToEdge;
    }
  }
  const minAllowedEnd = origStartMins + minDurationMins;
  const maxAllowedEnd = Math.min(maxDayMins, origStartMins + maxDurationMins);
  const endMins = Math.max(
    minAllowedEnd,
    Math.min(maxAllowedEnd, candidateEnd),
  );
  return { startMins: origStartMins, endMins, snappedEdgeMins };
}

export function computeDuplicatedStartMins(
  origStartMins: number,
  origEndMins: number,
  maxDayMins = DAY_MINUTES,
): number {
  const dur = Math.max(1, origEndMins - origStartMins);
  if (origEndMins + dur <= maxDayMins) {
    return origEndMins;
  }
  return Math.max(0, origStartMins - dur);
}

export interface DragCreateRangeParams {
  anchorMins: number;
  currentMins: number;
  snapStepMins: number;
  minDurationMins?: number;
  minDayMins?: number;
  maxDayMins?: number;
}

export function computeDragCreateRange({
  anchorMins,
  currentMins,
  snapStepMins,
  minDurationMins = 15,
  minDayMins = 0,
  maxDayMins = DAY_MINUTES,
}: DragCreateRangeParams): TimelineMinuteRange {
  const a = Math.max(
    minDayMins,
    Math.min(maxDayMins, snapMins(anchorMins, snapStepMins)),
  );
  const b = Math.max(
    minDayMins,
    Math.min(maxDayMins, snapMins(currentMins, snapStepMins)),
  );
  let startMins = Math.min(a, b);
  let endMins = Math.max(a, b);
  if (endMins - startMins < minDurationMins) {
    if (b < a) {
      startMins = Math.max(minDayMins, endMins - minDurationMins);
      endMins = Math.min(maxDayMins, startMins + minDurationMins);
    } else {
      endMins = Math.min(maxDayMins, startMins + minDurationMins);
      startMins = Math.max(minDayMins, endMins - minDurationMins);
    }
  }
  return { startMins, endMins };
}

export function formatHmFromMins(mins: number): string {
  const clamped = Math.max(0, Math.min(DAY_MINUTES - 1, Math.round(mins)));
  const hh = Math.floor(clamped / 60);
  const mm = clamped % 60;
  return `${String(hh).padStart(2, "0")}:${String(mm).padStart(2, "0")}`;
}

export function formatDurationShort(mins: number): string {
  const safe = Math.max(1, Math.round(mins));
  if (safe < 60) return `${safe}m`;
  const h = Math.floor(safe / 60);
  const m = safe % 60;
  return m === 0 ? `${h}h` : `${h}h ${m}m`;
}

export function formatDeltaLabel(deltaMins: number): string {
  const rounded = Math.round(deltaMins);
  if (rounded === 0) return "0m";
  return `${rounded > 0 ? "+" : ""}${rounded}m`;
}

export function findMergeCandidates(
  target: SessionHistoryItem,
  sessions: readonly SessionHistoryItem[],
  maxGapMs = 3_600_000,
): { prev: SessionHistoryItem | null; next: SessionHistoryItem | null } {
  const s = target.session;
  if (s.status === "active" || s.deleted_at_ms !== null) {
    return { prev: null, next: null };
  }
  const tStart = s.started_at_ms;
  const tEnd =
    s.ended_at_ms ??
    s.started_at_ms + (s.actual_duration_ms || s.planned_duration_ms);

  let prev: SessionHistoryItem | null = null;
  let prevEnd = -Infinity;
  let next: SessionHistoryItem | null = null;
  let nextStart = Infinity;

  for (const cand of sessions) {
    const cs = cand.session;
    if (
      cs.id === s.id ||
      cs.status === "active" ||
      cs.deleted_at_ms !== null ||
      cs.kind !== s.kind
    ) {
      continue;
    }
    const cStart = cs.started_at_ms;
    const cEnd =
      cs.ended_at_ms ??
      cs.started_at_ms + (cs.actual_duration_ms || cs.planned_duration_ms);
    if (cEnd - tStart > 43_200_000 || tEnd - cStart > 43_200_000) continue;

    // Partición estricta para evitar que sesiones con mismo started_at_ms aparezcan duplicadas
    const isBefore =
      cStart < tStart ||
      (cStart === tStart && (cEnd < tEnd || (cEnd === tEnd && cs.id < s.id)));
    if (isBefore && tStart - cEnd <= maxGapMs && cEnd > prevEnd) {
      prev = cand;
      prevEnd = cEnd;
    } else if (!isBefore && cStart - tEnd <= maxGapMs && cStart < nextStart) {
      next = cand;
      nextStart = cStart;
    }
  }
  return { prev, next };
}
