import type { SessionHistoryItem } from "./types";

export type PeriodMode = "today" | "week" | "month";

export const DAY_MS = 86_400_000;

export interface PeriodRibbonSlot {
  offset: number;
  topLabel: string;
  mainLabel: string;
  active: boolean;
}

export interface PeriodWindow {
  startMs: number;
  endMs: number;
  prevStartMs: number;
  prevEndMs: number;
  label: string;
  ribbonSlots: PeriodRibbonSlot[];
}

export interface PercentDelta {
  pct: number;
  direction: "up" | "down" | "flat";
}

export interface DistributionSegment {
  categoryName: string;
  colorHex: string;
  ms: number;
}

export interface DistributionBar {
  key: string;
  slotStartMs: number;
  xLabel: string;
  fullLabel: string;
  isToday: boolean;
  segments: DistributionSegment[];
  breakMs: number;
  totalFocusMs: number;
  totalMs: number;
  sessionCount: number;
}

export interface DistributionChartData {
  bars: DistributionBar[];
  maxAxisMs: number;
  yTicks: { ratio: number; label: string }[];
  avgFocusMs: number;
  avgRatioPct: number;
}

export interface SessionLogHourCell {
  hour: number;
  focusMs: number;
  ratio: number;
  colorHex: string;
}

export interface SessionLogDay {
  dayKey: string;
  dayStartMs: number;
  weekdayShort: string;
  dayNum: string;
  fullDateLabel: string;
  totalFocusMs: number;
  focusedCount: number;
  neutralCount: number;
  distractedCount: number;
  hourlyIntensity: SessionLogHourCell[];
  summaryPreview: string;
  sessions: SessionHistoryItem[];
}

export interface SessionLogMonth {
  monthKey: string;
  label: string;
  totalFocusMs: number;
  focusedCount: number;
  neutralCount: number;
  distractedCount: number;
  sessionCount: number;
  dailySparkline: number[];
  days: SessionLogDay[];
}

export interface SessionLogHierarchy {
  months: SessionLogMonth[];
  totalFocusMs: number;
  totalSessions: number;
}

export function formatHm(ms: number): string {
  const d = new Date(ms);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

export function formatHoursMinsLower(ms: number): string {
  const totalMins = Math.round(ms / 60_000);
  const h = Math.floor(totalMins / 60);
  const m = totalMins % 60;
  if (h === 0) return `${m}min`;
  return `${h}h${m}min`;
}

export function formatHoursMinsSpaced(ms: number): string {
  const totalMins = Math.round(ms / 60_000);
  const h = Math.floor(totalMins / 60);
  const m = totalMins % 60;
  if (h === 0) return `${m}min`;
  return `${h}h ${m}min`;
}

export function formatHoursMinsCompact(ms: number): string {
  const totalMins = Math.round(ms / 60_000);
  const h = Math.floor(totalMins / 60);
  const m = totalMins % 60;
  return `${h}H ${m}M`;
}

function slotLabelForHour(hour: number): string {
  if (hour >= 5 && hour <= 11) return "Morning";
  if (hour === 12 || hour === 13) return "Noon";
  if (hour >= 14 && hour <= 17) return "Afternoon";
  if (hour >= 18 && hour <= 21) return "Evening";
  return "Night";
}

function capitalize(raw: string): string {
  if (!raw) return raw;
  return raw.charAt(0).toUpperCase() + raw.slice(1);
}

export function computePeriodWindow(
  period: PeriodMode,
  offset: number,
  locale: string,
  labels: {
    todayLabel: string;
    weekLabel: string;
    weekOffsetLabel: (o: number) => string;
  },
  nowMs: number = Date.now(),
): PeriodWindow {
  const now = new Date(nowMs);
  const todayStart = new Date(
    now.getFullYear(),
    now.getMonth(),
    now.getDate(),
  ).getTime();

  const buildRibbonSlot = (slotOffset: number): PeriodRibbonSlot => {
    if (period === "today") {
      const s = todayStart + slotOffset * DAY_MS;
      const d = new Date(s);
      return {
        offset: slotOffset,
        topLabel: capitalize(
          d.toLocaleDateString(locale, { weekday: "short" }),
        ),
        mainLabel: d.toLocaleDateString(locale, {
          day: "numeric",
          month: "short",
        }),
        active: slotOffset === offset,
      };
    }
    if (period === "week") {
      const s = todayStart - 6 * DAY_MS + slotOffset * 7 * DAY_MS;
      const e = s + 6 * DAY_MS;
      const ds = new Date(s);
      const de = new Date(e);
      return {
        offset: slotOffset,
        topLabel: String(de.getFullYear()),
        mainLabel: `${ds.getDate()}–${de.toLocaleDateString(locale, {
          day: "numeric",
          month: "short",
        })}`,
        active: slotOffset === offset,
      };
    }
    const ref = new Date(now.getFullYear(), now.getMonth() + slotOffset, 1);
    return {
      offset: slotOffset,
      topLabel: String(ref.getFullYear()),
      mainLabel: capitalize(ref.toLocaleDateString(locale, { month: "long" })),
      active: slotOffset === offset,
    };
  };

  const ribbonSlots = [-2, -1, 0, 1, 2].map((delta) =>
    buildRibbonSlot(offset + delta),
  );

  if (period === "today") {
    const startMs = todayStart + offset * DAY_MS;
    const endMs = startMs + DAY_MS;
    return {
      startMs,
      endMs,
      prevStartMs: startMs - DAY_MS,
      prevEndMs: startMs,
      label:
        offset === 0
          ? labels.todayLabel
          : new Date(startMs).toLocaleDateString(locale, {
              day: "numeric",
              month: "short",
            }),
      ribbonSlots,
    };
  }

  if (period === "week") {
    const startMs = todayStart - 6 * DAY_MS + offset * 7 * DAY_MS;
    const endMs = startMs + 7 * DAY_MS;
    return {
      startMs,
      endMs,
      prevStartMs: startMs - 7 * DAY_MS,
      prevEndMs: startMs,
      label:
        offset === 0 ? labels.weekLabel : labels.weekOffsetLabel(offset),
      ribbonSlots,
    };
  }

  const ref = new Date(now.getFullYear(), now.getMonth() + offset, 1);
  const next = new Date(ref.getFullYear(), ref.getMonth() + 1, 1);
  const prev = new Date(ref.getFullYear(), ref.getMonth() - 1, 1);
  return {
    startMs: ref.getTime(),
    endMs: next.getTime(),
    prevStartMs: prev.getTime(),
    prevEndMs: ref.getTime(),
    label: capitalize(
      ref.toLocaleDateString(locale, {
        month: "long",
        year: "numeric",
      }),
    ),
    ribbonSlots,
  };
}

export function computePercentDelta(
  current: number,
  previous: number,
): PercentDelta | null {
  if (previous <= 0) return null;
  const pct = Math.round(((current - previous) / previous) * 100);
  if (pct === 0) return { pct: 0, direction: "flat" };
  return {
    pct: Math.abs(pct),
    direction: pct > 0 ? "up" : "down",
  };
}

export function computeMostDistractedSlot(
  sessions: readonly SessionHistoryItem[],
): string | null {
  const totals = new Map<string, { ms: number; count: number }>();
  for (const item of sessions) {
    const s = item.session;
    if (
      s.kind !== "focus" ||
      s.status !== "completed" ||
      s.focus_rating !== "distracted"
    ) {
      continue;
    }
    const hour = new Date(s.started_at_ms).getHours();
    const slot = slotLabelForHour(hour);
    const cur = totals.get(slot) ?? { ms: 0, count: 0 };
    cur.ms += s.actual_duration_ms;
    cur.count += 1;
    totals.set(slot, cur);
  }
  let bestSlot: string | null = null;
  let bestMs = -1;
  let bestCount = -1;
  for (const [slot, stats] of totals.entries()) {
    if (
      stats.ms > bestMs ||
      (stats.ms === bestMs && stats.count > bestCount)
    ) {
      bestSlot = slot;
      bestMs = stats.ms;
      bestCount = stats.count;
    }
  }
  return bestSlot;
}

function niceAxisMaxMs(rawMaxMs: number): number {
  const hourMs = 3_600_000;
  if (rawMaxMs <= hourMs) return hourMs;
  const hours = rawMaxMs / hourMs;
  if (hours <= 2) return 2 * hourMs;
  if (hours <= 4) return 4 * hourMs;
  if (hours <= 6) return 6 * hourMs;
  if (hours <= 9) return 9 * hourMs;
  if (hours <= 12) return 12 * hourMs;
  return Math.ceil(hours / 4) * 4 * hourMs;
}

export function buildDistributionBars(
  period: PeriodMode,
  startMs: number,
  endMs: number,
  sessions: readonly SessionHistoryItem[],
  locale: string,
  nowMs: number = Date.now(),
): DistributionChartData {
  const now = new Date(nowMs);
  const todayStart = new Date(
    now.getFullYear(),
    now.getMonth(),
    now.getDate(),
  ).getTime();

  interface SlotAcc {
    key: string;
    slotStartMs: number;
    slotEndMs: number;
    xLabel: string;
    fullLabel: string;
    isToday: boolean;
    catMap: Map<string, { categoryName: string; colorHex: string; ms: number }>;
    breakMs: number;
    totalFocusMs: number;
    sessionCount: number;
  }

  const slots: SlotAcc[] = [];

  if (period === "today") {
    for (let h = 0; h < 24; h += 1) {
      const sMs = startMs + h * 3_600_000;
      const eMs = sMs + 3_600_000;
      const hh = String(h).padStart(2, "0");
      slots.push({
        key: `${startMs}-${h}`,
        slotStartMs: sMs,
        slotEndMs: eMs,
        xLabel: h % 3 === 0 ? hh : "",
        fullLabel: `${hh}:00`,
        isToday: startMs === todayStart && now.getHours() === h,
        catMap: new Map(),
        breakMs: 0,
        totalFocusMs: 0,
        sessionCount: 0,
      });
    }
  } else {
    let cursor = startMs;
    let idx = 0;
    while (cursor < endMs && idx < 35) {
      const d = new Date(cursor);
      const next = new Date(
        d.getFullYear(),
        d.getMonth(),
        d.getDate() + 1,
      ).getTime();
      const dayNum = String(d.getDate()).padStart(2, "0");
      const showLabel =
        period === "week" ||
        idx === 0 ||
        d.getDate() % 3 === 1 ||
        next >= endMs;
      slots.push({
        key: `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`,
        slotStartMs: cursor,
        slotEndMs: next,
        xLabel:
          period === "week"
            ? `${capitalize(d.toLocaleDateString(locale, { weekday: "short" }))} ${dayNum}`
            : showLabel
              ? dayNum
              : "",
        fullLabel: d.toLocaleDateString(locale, {
          weekday: "short",
          day: "numeric",
          month: "short",
        }),
        isToday: cursor === todayStart,
        catMap: new Map(),
        breakMs: 0,
        totalFocusMs: 0,
        sessionCount: 0,
      });
      cursor = next;
      idx += 1;
    }
  }

  for (const item of sessions) {
    const s = item.session;
    const slot = slots.find(
      (sl) => s.started_at_ms >= sl.slotStartMs && s.started_at_ms < sl.slotEndMs,
    );
    if (!slot) continue;

    if (s.kind === "focus" && s.status === "completed") {
      const catName = item.category_name ?? "Session";
      const colorHex = item.category_color_hex ?? "#DF4848";
      const key = `${catName}::${colorHex}`;
      const existing = slot.catMap.get(key) ?? {
        categoryName: catName,
        colorHex,
        ms: 0,
      };
      existing.ms += s.actual_duration_ms;
      slot.catMap.set(key, existing);
      slot.totalFocusMs += s.actual_duration_ms;
      slot.sessionCount += 1;
    } else if (s.kind !== "focus" && s.status !== "abandoned") {
      slot.breakMs += s.actual_duration_ms;
    }
  }

  let rawMaxMs = 0;
  let totalFocusSum = 0;
  let activeSlots = 0;

  const bars: DistributionBar[] = slots.map((sl) => {
    const segments = [...sl.catMap.values()].sort((a, b) => b.ms - a.ms);
    const totalMs = sl.totalFocusMs + sl.breakMs;
    if (totalMs > rawMaxMs) rawMaxMs = totalMs;
    if (sl.totalFocusMs > 0) {
      totalFocusSum += sl.totalFocusMs;
      activeSlots += 1;
    }
    return {
      key: sl.key,
      slotStartMs: sl.slotStartMs,
      xLabel: sl.xLabel,
      fullLabel: sl.fullLabel,
      isToday: sl.isToday,
      segments,
      breakMs: sl.breakMs,
      totalFocusMs: sl.totalFocusMs,
      totalMs,
      sessionCount: sl.sessionCount,
    };
  });

  const maxAxisMs = niceAxisMaxMs(rawMaxMs);
  const avgFocusMs = activeSlots > 0 ? Math.round(totalFocusSum / activeSlots) : 0;
  const avgRatioPct =
    maxAxisMs > 0 ? Math.min(95, (avgFocusMs / maxAxisMs) * 100) : 0;

  const yTicks = [0, 0.25, 0.5, 0.75, 1].map((ratio) => ({
    ratio,
    label: ratio === 0 ? "0min" : formatHoursMinsSpaced(maxAxisMs * ratio),
  }));

  return {
    bars,
    maxAxisMs,
    yTicks,
    avgFocusMs,
    avgRatioPct,
  };
}

export function buildSessionLogHierarchy(
  allSessions: readonly SessionHistoryItem[],
  locale: string,
): SessionLogHierarchy {
  const dayBuckets = new Map<
    string,
    {
      dayStartMs: number;
      sessions: SessionHistoryItem[];
    }
  >();

  let totalFocusMsAll = 0;
  let totalSessionsAll = 0;

  for (const item of allSessions) {
    const s = item.session;
    if (s.deleted_at_ms !== null) continue;
    const d = new Date(s.started_at_ms);
    const dayStart = new Date(
      d.getFullYear(),
      d.getMonth(),
      d.getDate(),
    ).getTime();
    const dayKey = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
    const bucket = dayBuckets.get(dayKey) ?? {
      dayStartMs: dayStart,
      sessions: [],
    };
    bucket.sessions.push(item);
    dayBuckets.set(dayKey, bucket);

    if (s.kind === "focus" && s.status === "completed") {
      totalFocusMsAll += s.actual_duration_ms;
      totalSessionsAll += 1;
    }
  }

  const monthBuckets = new Map<
    string,
    {
      year: number;
      month: number;
      days: SessionLogDay[];
    }
  >();

  const sortedDays = [...dayBuckets.entries()].sort(
    (a, b) => b[1].dayStartMs - a[1].dayStartMs,
  );

  for (const [dayKey, bucket] of sortedDays) {
    const d = new Date(bucket.dayStartMs);
    const orderedSessions = [...bucket.sessions].sort(
      (a, b) => a.session.started_at_ms - b.session.started_at_ms,
    );

    let totalFocusMs = 0;
    let focusedCount = 0;
    let neutralCount = 0;
    let distractedCount = 0;
    const hourFocus = new Array<number>(24).fill(0);
    const hourTopColor = new Array<string>(24).fill("#DF4848");
    const hourBestMs = new Array<number>(24).fill(0);
    const previewSnippets: string[] = [];
    const seenSnippets = new Set<string>();

    for (const item of orderedSessions) {
      const s = item.session;
      if (s.kind === "focus" && s.status === "completed") {
        totalFocusMs += s.actual_duration_ms;
        const h = new Date(s.started_at_ms).getHours();
        hourFocus[h] += s.actual_duration_ms;
        if (s.actual_duration_ms >= hourBestMs[h]) {
          hourBestMs[h] = s.actual_duration_ms;
          hourTopColor[h] = item.category_color_hex ?? "#DF4848";
        }
        if (s.focus_rating === "focused") focusedCount += 1;
        else if (s.focus_rating === "neutral") neutralCount += 1;
        else if (s.focus_rating === "distracted") distractedCount += 1;

        const text = (s.intention || item.task_title || "").trim();
        if (text && !seenSnippets.has(text.toLowerCase())) {
          seenSnippets.add(text.toLowerCase());
          previewSnippets.push(text);
        }
      }
    }

    const hourlyIntensity: SessionLogHourCell[] = hourFocus.map((ms, hour) => ({
      hour,
      focusMs: ms,
      ratio: Math.min(1, ms / 3_600_000),
      colorHex: hourTopColor[hour],
    }));

    const dayEntry: SessionLogDay = {
      dayKey,
      dayStartMs: bucket.dayStartMs,
      weekdayShort: d
        .toLocaleDateString(locale, { weekday: "short" })
        .replace(".", "")
        .toUpperCase(),
      dayNum: String(d.getDate()).padStart(2, "0"),
      fullDateLabel: capitalize(
        d.toLocaleDateString(locale, {
          weekday: "long",
          month: "short",
          day: "numeric",
          year: "numeric",
        }),
      ),
      totalFocusMs,
      focusedCount,
      neutralCount,
      distractedCount,
      hourlyIntensity,
      summaryPreview: previewSnippets.join(", "),
      sessions: orderedSessions,
    };

    const monthKey = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}`;
    const mBucket = monthBuckets.get(monthKey) ?? {
      year: d.getFullYear(),
      month: d.getMonth(),
      days: [],
    };
    mBucket.days.push(dayEntry);
    monthBuckets.set(monthKey, mBucket);
  }

  const months: SessionLogMonth[] = [...monthBuckets.entries()]
    .sort((a, b) => b[0].localeCompare(a[0]))
    .map(([monthKey, mBucket]) => {
      const daysInMonth = new Date(
        mBucket.year,
        mBucket.month + 1,
        0,
      ).getDate();
      const dailySparkline = new Array<number>(daysInMonth).fill(0);

      let totalFocusMs = 0;
      let focusedCount = 0;
      let neutralCount = 0;
      let distractedCount = 0;
      let sessionCount = 0;

      for (const day of mBucket.days) {
        totalFocusMs += day.totalFocusMs;
        focusedCount += day.focusedCount;
        neutralCount += day.neutralCount;
        distractedCount += day.distractedCount;
        sessionCount += day.sessions.filter(
          (i) => i.session.kind === "focus" && i.session.status === "completed",
        ).length;
        const domIdx = new Date(day.dayStartMs).getDate() - 1;
        if (domIdx >= 0 && domIdx < daysInMonth) {
          dailySparkline[domIdx] = day.totalFocusMs;
        }
      }

      const refDate = new Date(mBucket.year, mBucket.month, 1);
      return {
        monthKey,
        label: capitalize(
          refDate.toLocaleDateString(locale, {
            month: "long",
            year: "numeric",
          }),
        ),
        totalFocusMs,
        focusedCount,
        neutralCount,
        distractedCount,
        sessionCount,
        dailySparkline,
        days: mBucket.days,
      };
    });

  return {
    months,
    totalFocusMs: totalFocusMsAll,
    totalSessions: totalSessionsAll,
  };
}

export type SlotI18nKey =
  | "analytics.slotMorning"
  | "analytics.slotNoon"
  | "analytics.slotAfternoon"
  | "analytics.slotEvening"
  | "analytics.slotNight";

export function slotI18nKey(slot: string | null): SlotI18nKey | null {
  switch (slot) {
    case "Morning":
      return "analytics.slotMorning";
    case "Noon":
      return "analytics.slotNoon";
    case "Afternoon":
      return "analytics.slotAfternoon";
    case "Evening":
      return "analytics.slotEvening";
    case "Night":
      return "analytics.slotNight";
    default:
      return null;
  }
}

export function computeMostFocusedSlot(
  sessions: readonly SessionHistoryItem[],
): string | null {
  const totals = new Map<string, { ms: number; count: number }>();
  for (const item of sessions) {
    const s = item.session;
    if (s.kind !== "focus" || s.status !== "completed") {
      continue;
    }
    const hour = new Date(s.started_at_ms).getHours();
    const slot = slotLabelForHour(hour);
    const cur = totals.get(slot) ?? { ms: 0, count: 0 };
    cur.ms += s.actual_duration_ms;
    cur.count += 1;
    totals.set(slot, cur);
  }
  let bestSlot: string | null = null;
  let bestMs = -1;
  let bestCount = -1;
  for (const [slot, stats] of totals.entries()) {
    if (
      stats.ms > bestMs ||
      (stats.ms === bestMs && stats.count > bestCount)
    ) {
      bestSlot = slot;
      bestMs = stats.ms;
      bestCount = stats.count;
    }
  }
  return bestSlot;
}

export interface FocusStreak {
  currentDays: number;
  bestDays: number;
}

function localDayStartMs(ms: number): number {
  const d = new Date(ms);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
}

function addLocalDays(dayStartMs: number, deltaDays: number): number {
  const d = new Date(dayStartMs);
  return new Date(
    d.getFullYear(),
    d.getMonth(),
    d.getDate() + deltaDays,
  ).getTime();
}

export function computeFocusStreak(
  sessions: readonly SessionHistoryItem[],
  nowMs: number = Date.now(),
): FocusStreak {
  const dayStarts = new Set<number>();
  for (const item of sessions) {
    const s = item.session;
    if (
      s.deleted_at_ms === null &&
      s.kind === "focus" &&
      s.status === "completed"
    ) {
      dayStarts.add(localDayStartMs(s.started_at_ms));
    }
  }

  if (dayStarts.size === 0) {
    return { currentDays: 0, bestDays: 0 };
  }

  const sorted = [...dayStarts].sort((a, b) => a - b);
  let bestDays = 1;
  let run = 1;
  for (let i = 1; i < sorted.length; i += 1) {
    const expectedNext = addLocalDays(sorted[i - 1], 1);
    if (sorted[i] === expectedNext) {
      run += 1;
      if (run > bestDays) bestDays = run;
    } else {
      run = 1;
    }
  }

  const todayStart = localDayStartMs(nowMs);
  const yesterdayStart = addLocalDays(todayStart, -1);
  let cursor = dayStarts.has(todayStart)
    ? todayStart
    : dayStarts.has(yesterdayStart)
      ? yesterdayStart
      : -1;

  let currentDays = 0;
  while (cursor !== -1 && dayStarts.has(cursor)) {
    currentDays += 1;
    cursor = addLocalDays(cursor, -1);
  }

  return { currentDays, bestDays };
}

export interface HeatmapCell {
  dayKey: string;
  dayNum: number;
  focusMs: number;
  ratio: number;
  isToday: boolean;
  hasSessions: boolean;
}

export function buildMonthHeatmapGrid(
  year: number,
  month: number,
  days: readonly SessionLogDay[],
  nowMs: number = Date.now(),
): (HeatmapCell | null)[] {
  const byDayKey = new Map<string, SessionLogDay>();
  let maxFocusMs = 0;
  for (const d of days) {
    byDayKey.set(d.dayKey, d);
    if (d.totalFocusMs > maxFocusMs) maxFocusMs = d.totalFocusMs;
  }

  const now = new Date(nowMs);
  const todayKey = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}-${String(now.getDate()).padStart(2, "0")}`;

  const firstDay = new Date(year, month, 1);
  const jsWeekday = firstDay.getDay(); // 0 = Sun .. 6 = Sat
  const leadingNulls = jsWeekday === 0 ? 6 : jsWeekday - 1; // Lunes = 0
  const daysInMonth = new Date(year, month + 1, 0).getDate();

  const cells: (HeatmapCell | null)[] = [];
  for (let i = 0; i < leadingNulls; i += 1) {
    cells.push(null);
  }
  for (let dayNum = 1; dayNum <= daysInMonth; dayNum += 1) {
    const dayKey = `${year}-${String(month + 1).padStart(2, "0")}-${String(dayNum).padStart(2, "0")}`;
    const found = byDayKey.get(dayKey);
    const focusMs = found?.totalFocusMs ?? 0;
    const hasSessions = Boolean(found && found.sessions.length > 0);
    cells.push({
      dayKey,
      dayNum,
      focusMs,
      ratio: maxFocusMs > 0 ? Math.min(1, focusMs / maxFocusMs) : 0,
      isToday: dayKey === todayKey,
      hasSessions,
    });
  }
  while (cells.length % 7 !== 0) {
    cells.push(null);
  }
  return cells;
}
