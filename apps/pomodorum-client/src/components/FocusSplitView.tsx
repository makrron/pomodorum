import { useEffect, useMemo, useRef, useState } from "react";
import {
  Calendar,
  CheckSquare,
  ChevronDown,
  Coffee,
  LogOut,
  NotebookPen,
  Pause,
  Play,
  RefreshCw,
  Square,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";

import { useI18n } from "../lib/i18n";
import { TASK_DRAG_MIME } from "../lib/timelineInteraction";
import { useDismiss, useMinuteClock } from "../lib/useDismiss";
import { usePomodorumStore } from "../store/usePomodorumStore";
import { CalendarTimelinePane } from "./CalendarTimelinePane";
import { NotesPane } from "./NotesPane";
import { SessionDial } from "./SessionDial";
import { TasksPane } from "./TasksPane";

function formatClockTime(ms: number): string {
  const d = new Date(ms);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

export function FocusSplitView() {
  const snapshot = usePomodorumStore((s) => s.snapshot);
  const liveSyncConflict = usePomodorumStore((s) => s.liveSyncConflict);
  const resolveLiveSyncConflict = usePomodorumStore(
    (s) => s.resolveLiveSyncConflict,
  );
  const categories = usePomodorumStore((s) => s.categories);
  const tasks = usePomodorumStore((s) => s.tasks);
  const preferences = usePomodorumStore((s) => s.preferences);
  const todaySummary = usePomodorumStore((s) => s.todaySummary);
  const recentIntentions = usePomodorumStore((s) => s.recentIntentions);
  const dialMode = usePomodorumStore((s) => s.dialMode);
  const selectedCategoryId = usePomodorumStore((s) => s.selectedCategoryId);
  const selectedTaskId = usePomodorumStore((s) => s.selectedTaskId);
  const selectedDurationMins = usePomodorumStore((s) => s.selectedDurationMins);
  const selectedBreakMins = usePomodorumStore((s) => s.selectedBreakMins);
  const intentionDraft = usePomodorumStore((s) => s.intentionDraft);
  const rightPaneMode = usePomodorumStore((s) => s.rightPaneMode);

  const setSelectedCategoryId = usePomodorumStore((s) => s.setSelectedCategoryId);
  const setSelectedTaskId = usePomodorumStore((s) => s.setSelectedTaskId);
  const focusOnTask = usePomodorumStore((s) => s.focusOnTask);
  const setDialSelection = usePomodorumStore((s) => s.setDialSelection);
  const setIntentionDraft = usePomodorumStore((s) => s.setIntentionDraft);
  const setRightPaneMode = usePomodorumStore((s) => s.setRightPaneMode);
  const setCategoriesModalOpen = usePomodorumStore(
    (s) => s.setCategoriesModalOpen,
  );
  const startFocus = usePomodorumStore((s) => s.startFocus);
  const startBreak = usePomodorumStore((s) => s.startBreak);
  const pause = usePomodorumStore((s) => s.pause);
  const resume = usePomodorumStore((s) => s.resume);
  const adjustDuration = usePomodorumStore((s) => s.adjustDuration);
  const takeBreakFromOverflow = usePomodorumStore(
    (s) => s.takeBreakFromOverflow,
  );
  const finishSession = usePomodorumStore((s) => s.finishSession);
  const abandon = usePomodorumStore((s) => s.abandon);
  const updatePreferences = usePomodorumStore((s) => s.updatePreferences);
  const updateActiveDetails = usePomodorumStore((s) => s.updateActiveDetails);

  const [catMenuOpen, setCatMenuOpen] = useState(false);
  const [intentDropdownOpen, setIntentDropdownOpen] = useState(false);
  const [stopMenuOpen, setStopMenuOpen] = useState(false);
  const [editingActive, setEditingActive] = useState(false);
  const [editDraft, setEditDraft] = useState("");
  const catMenuRef = useRef<HTMLDivElement | null>(null);
  const stopMenuRef = useRef<HTMLDivElement | null>(null);
  const editInputRef = useRef<HTMLInputElement | null>(null);
  const { t } = useI18n();

  useEffect(() => {
    if (editingActive) {
      editInputRef.current?.focus();
    }
  }, [editingActive]);

  useDismiss(catMenuOpen, () => setCatMenuOpen(false), catMenuRef);
  useDismiss(stopMenuOpen, () => setStopMenuOpen(false), stopMenuRef);

  const activeCategory =
    categories.find(
      (c) => c.id === (snapshot.category_id ?? selectedCategoryId),
    ) ?? null;
  const linkedTask =
    tasks.find(
      (item) => item.task.id === (snapshot.task_id ?? selectedTaskId),
    ) ?? null;

  const isIdle = snapshot.phase === "idle";
  const isFocusing = snapshot.phase === "focusing";
  const isPaused = snapshot.phase === "paused";
  const isFocusOverflow = snapshot.phase === "focus_overflow";
  const isBreak = snapshot.phase === "on_break";
  const isBreakOverflow = snapshot.phase === "break_overflow";
  const isActive = !isIdle && snapshot.phase !== "reflecting";

  const accentColor = activeCategory?.color_hex ?? "var(--accent-focus)";

  // Color de fondo del panel izquierdo según la fase de Session
  const leftBgStyle = useMemo(() => {
    if (isFocusOverflow) {
      return { backgroundColor: accentColor };
    }
    if (isBreak) {
      return { backgroundColor: "#565656" };
    }
    if (isBreakOverflow) {
      return { backgroundColor: "#3B3B3B" };
    }
    return undefined;
  }, [accentColor, isBreak, isBreakOverflow, isFocusOverflow]);

  const onSurfaceColor = isFocusOverflow || isBreak || isBreakOverflow;

  const minutesValue = isIdle
    ? dialMode === "focus"
      ? selectedDurationMins
      : selectedBreakMins
    : Math.max(1, Math.round(snapshot.planned_duration_ms / 60_000));

  const displayedTime = isIdle
    ? `${String(minutesValue).padStart(2, "0")}:00`
    : snapshot.formatted_remaining;

  const progressFraction = isIdle
    ? 1
    : isFocusOverflow || isBreakOverflow
      ? 1
      : snapshot.planned_duration_ms > 0
        ? snapshot.remaining_ms / snapshot.planned_duration_ms
        : 0;

  const minuteNowMs = useMinuteClock(isIdle);
  const nowMs = isIdle ? minuteNowMs : Date.now();
  const timeRangeLabel = useMemo(() => {
    if (isIdle) {
      return `${formatClockTime(nowMs)} → ${formatClockTime(nowMs + minutesValue * 60_000)}`;
    }
    const start = snapshot.started_at_utc_ms ?? nowMs;
    if (isFocusOverflow || isBreakOverflow) {
      return `${formatClockTime(start)} → ${t("focus.now")}`;
    }
    return `${formatClockTime(start)} → ${formatClockTime(nowMs + snapshot.remaining_ms)}`;
  }, [
    isBreakOverflow,
    isFocusOverflow,
    isIdle,
    minutesValue,
    nowMs,
    snapshot.remaining_ms,
    snapshot.started_at_utc_ms,
    t,
  ]);

  const filteredSuggestions = recentIntentions.filter((item) =>
    !intentionDraft.trim()
      ? true
      : item.intention.toLowerCase().includes(intentionDraft.toLowerCase()),
  );
  const matchingTasks = tasks.filter(
    (item) =>
      item.task.status !== "done" &&
      item.task.status !== "archived" &&
      (!intentionDraft.trim() ||
        item.task.title.toLowerCase().includes(intentionDraft.toLowerCase())),
  );

  const dailyGoal = preferences?.daily_goal_sessions ?? 8;
  const completedDots = todaySummary.completed_focus_sessions;

  const toggleSound = () => {
    if (!preferences) return;
    void updatePreferences({
      ...preferences,
      sound_enabled: !preferences.sound_enabled,
    });
  };

  return (
    <div className="grid h-full w-full grid-cols-1 lg:grid-cols-[minmax(360px,1fr)_minmax(340px,1fr)]">
      {/* Panel Izquierdo: Temporizador y Ritual */}
      <section
        style={leftBgStyle}
        className="relative flex flex-col items-center justify-between bg-[var(--bg-canvas)] px-6 py-6 transition-colors duration-500"
      >
        {/* Cabecera superior: Dots de meta diaria + Categoría + Intención */}
        <div className="flex w-full max-w-md flex-col items-center">
          {/* Puntos de meta diaria */}
          <div
            role="img"
            className="mb-3 flex items-center gap-1.5"
            aria-label={t("focus.dailyGoalAria", {
              completed: completedDots,
              goal: dailyGoal,
            })}
          >
            {Array.from({ length: dailyGoal }).map((_, idx) => (
              <span
                key={idx}
                className="h-2 w-2 rounded-full transition-colors"
                style={{
                  backgroundColor:
                    idx < completedDots
                      ? onSurfaceColor
                        ? "#FFFFFF"
                        : accentColor
                      : onSurfaceColor
                        ? "rgba(255,255,255,0.28)"
                        : "rgba(163,157,157,0.32)",
                }}
              />
            ))}
          </div>

          {liveSyncConflict && (
            <div
              data-testid="live-sync-conflict-banner"
              className="mb-3 flex flex-wrap items-center justify-center gap-2 rounded-xl border border-amber-400/50 bg-amber-500/15 px-3 py-2 text-xs text-[var(--text-primary)]"
            >
              <span className="font-medium">
                {t("focus.liveConflictTitle", {
                  device: liveSyncConflict.owner_device_name,
                })}
              </span>
              <button
                type="button"
                onClick={() => void resolveLiveSyncConflict(true)}
                className="rounded-lg bg-[var(--accent-focus)] px-2.5 py-1 text-[11px] font-semibold text-white transition hover:brightness-110"
              >
                {t("focus.liveConflictFollowRemote")}
              </button>
              <button
                type="button"
                onClick={() => void resolveLiveSyncConflict(false)}
                className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-primary)] transition hover:brightness-110"
              >
                {t("focus.liveConflictKeepLocal")}
              </button>
            </div>
          )}

          <p
            className={`text-sm font-medium ${
              onSurfaceColor ? "text-white/90" : "text-[var(--text-primary)]"
            }`}
          >
            {isIdle
              ? dialMode === "break"
                ? t("focus.promptIdleBreak")
                : t("focus.promptIdleFocus")
              : isBreak || isBreakOverflow
                ? t("focus.promptBreak")
                : isPaused
                  ? t("focus.promptPaused")
                  : t("focus.promptActive")}
          </p>

          {/* Selector de categoría pill */}
          {!isBreak && !isBreakOverflow && (
            <div ref={catMenuRef} className="relative mt-2.5">
              <button
                type="button"
                onClick={() => setCatMenuOpen((v) => !v)}
                className={`inline-flex items-center gap-2 rounded-full border px-3.5 py-1 text-xs font-medium transition ${
                  onSurfaceColor
                    ? "border-white/30 bg-black/15 text-white"
                    : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-primary)]"
                }`}
              >
                <span
                  className="h-2 w-2 rounded-full"
                  style={{ backgroundColor: accentColor }}
                />
                {activeCategory?.name ?? "Session"}
                <ChevronDown className="h-3 w-3 opacity-70" />
              </button>

              {catMenuOpen && (
                <div className="absolute left-1/2 z-30 mt-1.5 w-48 -translate-x-1/2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-1.5 shadow-xl">
                  {categories.map((cat) => (
                    <button
                      key={cat.id}
                      type="button"
                      onClick={() => {
                        setSelectedCategoryId(cat.id);
                        setCatMenuOpen(false);
                      }}
                      className="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-1.5 text-left text-xs text-[var(--text-primary)] hover:bg-[var(--bg-elevated)]"
                    >
                      <span
                        className="h-2.5 w-2.5 rounded-full"
                        style={{ backgroundColor: cat.color_hex }}
                      />
                      <span className="flex-1 truncate">{cat.name}</span>
                      <span className="tabular-nums text-[10px] text-[var(--text-secondary)]">
                        {cat.default_duration_mins}m
                      </span>
                    </button>
                  ))}
                  <div className="my-1 border-t border-[var(--border-subtle)]" />
                  <button
                    type="button"
                    onClick={() => {
                      setCatMenuOpen(false);
                      setCategoriesModalOpen(true);
                    }}
                    className="w-full rounded-lg px-2.5 py-1.5 text-left text-xs font-medium text-[var(--accent-focus)] hover:bg-[var(--bg-elevated)]"
                  >
                    {t("focus.manageCategories")}
                  </button>
                </div>
              )}
            </div>
          )}

          {/* Campo de Intención con autocompletado */}
          <div className="relative mt-3 w-full">
            {isIdle ? (
              <>
                <div className="relative">
                  <input
                    type="text"
                    value={intentionDraft}
                    onFocus={() => setIntentDropdownOpen(true)}
                    onBlur={() =>
                      window.setTimeout(() => setIntentDropdownOpen(false), 160)
                    }
                    onChange={(e) => setIntentionDraft(e.target.value)}
                    placeholder={t("focus.intentionPlaceholder")}
                    aria-label={t("focus.intentionAria")}
                    className="min-h-[40px] w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]/65 px-4 pr-9 text-sm text-[var(--text-primary)] placeholder:text-[var(--text-secondary)] focus:border-[var(--accent-focus)] focus:outline-none"
                  />
                  {intentionDraft && (
                    <button
                      type="button"
                      onClick={() => setIntentionDraft("")}
                      aria-label={t("focus.clearIntention")}
                      className="absolute top-1/2 right-2.5 -translate-y-1/2 rounded-full p-1 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                    >
                      <X className="h-3.5 w-3.5" />
                    </button>
                  )}
                </div>

                {intentDropdownOpen &&
                  (matchingTasks.length > 0 || filteredSuggestions.length > 0) && (
                    <div className="absolute right-0 left-0 z-30 mt-1.5 overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-2xl">
                      {matchingTasks.slice(0, 4).map((item) => (
                        <button
                          key={`task-${item.task.id}`}
                          type="button"
                          onMouseDown={(e) => {
                            e.preventDefault();
                            focusOnTask(item);
                            setIntentDropdownOpen(false);
                          }}
                          className="flex w-full items-center justify-between gap-3 px-3.5 py-2 text-left text-xs hover:bg-[var(--bg-elevated)]"
                        >
                          <span className="flex min-w-0 items-center gap-2 truncate font-medium text-[var(--text-primary)]">
                            <CheckSquare className="h-3.5 w-3.5 shrink-0 text-[var(--accent-focus)]" />
                            <span className="truncate">{item.task.title}</span>
                          </span>
                          {item.category_name && (
                            <span className="inline-flex shrink-0 items-center gap-1.5 rounded-full border border-[var(--border-subtle)] px-2 py-0.5 text-[10px] text-[var(--text-primary)]">
                              <span
                                className="h-1.5 w-1.5 rounded-full"
                                style={{
                                  backgroundColor:
                                    item.category_color_hex ?? "#DF4848",
                                }}
                              />
                              {item.category_name}
                            </span>
                          )}
                        </button>
                      ))}
                      {filteredSuggestions.slice(0, 5).map((item, idx) => {
                        const cat = categories.find(
                          (c) => c.id === item.category_id,
                        );
                        return (
                          <button
                            key={`${item.intention}-${idx}`}
                            type="button"
                            onMouseDown={(e) => {
                              e.preventDefault();
                              setIntentionDraft(item.intention);
                              if (item.category_id) {
                                setSelectedCategoryId(item.category_id);
                              }
                              setIntentDropdownOpen(false);
                            }}
                            className="flex w-full items-center justify-between gap-3 px-3.5 py-2 text-left text-xs hover:bg-[var(--bg-elevated)]"
                          >
                            <span className="truncate font-medium text-[var(--text-primary)]">
                              {item.intention}
                            </span>
                            {cat && (
                              <span className="inline-flex shrink-0 items-center gap-1.5 rounded-full border border-[var(--border-subtle)] px-2 py-0.5 text-[10px] text-[var(--text-primary)]">
                                <span
                                  className="h-1.5 w-1.5 rounded-full"
                                  style={{ backgroundColor: cat.color_hex }}
                                />
                                {cat.name}
                              </span>
                            )}
                          </button>
                        );
                      })}
                    </div>
                  )}

                {linkedTask && (
                  <div className="mt-2 flex items-center justify-center">
                    <span className="inline-flex items-center gap-1.5 rounded-full border border-[var(--accent-focus)]/40 bg-[var(--bg-surface)]/80 px-2.5 py-0.5 text-[11px] text-[var(--text-primary)]">
                      <CheckSquare className="h-3 w-3 text-[var(--accent-focus)]" />
                      <span className="max-w-[220px] truncate">
                        {t("focus.linkedTask")}: {linkedTask.task.title}
                      </span>
                      <button
                        type="button"
                        onClick={() => setSelectedTaskId(null)}
                        aria-label={t("focus.unlinkTask")}
                        className="rounded-full p-0.5 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                      >
                        <X className="h-3 w-3" />
                      </button>
                    </span>
                  </div>
                )}
              </>
            ) : (
              <div className="flex flex-col items-center">
                {editingActive ? (
                  <form
                    onSubmit={(e) => {
                      e.preventDefault();
                      void updateActiveDetails(
                        snapshot.category_id,
                        editDraft,
                        snapshot.task_id ?? null,
                      );
                      setEditingActive(false);
                    }}
                    className="flex w-full max-w-xs gap-2"
                  >
                    <input
                      ref={editInputRef}
                      type="text"
                      value={editDraft}
                      onChange={(e) => setEditDraft(e.target.value)}
                      className="min-h-[34px] flex-1 rounded-lg border border-white/30 bg-black/25 px-3 text-center text-sm text-white focus:outline-none"
                    />
                    <button
                      type="submit"
                      className="rounded-lg bg-white/20 px-3 text-xs font-medium text-white"
                    >
                      OK
                    </button>
                  </form>
                ) : (
                  <>
                    <h1
                      className={`text-center text-xl font-medium ${
                        onSurfaceColor
                          ? "text-white"
                          : "text-[var(--text-primary)]"
                      }`}
                    >
                      {isBreak || isBreakOverflow
                        ? snapshot.active_break_kind === "long"
                          ? t("focus.longBreak")
                          : t("focus.shortBreak")
                        : snapshot.intention || t("focus.defaultTitle")}
                    </h1>
                    {!isBreak && !isBreakOverflow && linkedTask && (
                      <div className="mt-1.5 flex items-center justify-center">
                        <span
                          className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[11px] ${
                            onSurfaceColor
                              ? "border-white/30 bg-black/15 text-white/90"
                              : "border-[var(--border-subtle)] bg-[var(--bg-surface)]/80 text-[var(--text-secondary)]"
                          }`}
                        >
                          <CheckSquare className="h-3 w-3 shrink-0" />
                          <span className="max-w-[220px] truncate">
                            {linkedTask.task.title}
                          </span>
                        </span>
                      </div>
                    )}
                    {snapshot.live_source_device && (
                      <div className="mt-1.5 flex items-center justify-center">
                        <span
                          data-testid="live-sync-pill"
                          className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[11px] ${
                            onSurfaceColor
                              ? "border-white/30 bg-black/20 text-white/90"
                              : "border-[var(--accent-focus)]/40 bg-[var(--bg-surface)]/80 text-[var(--text-secondary)]"
                          }`}
                        >
                          <span className="h-1.5 w-1.5 rounded-full bg-emerald-400" />
                          <span>
                            {t("focus.liveFromDevice", {
                              device: snapshot.live_source_device,
                            })}
                          </span>
                        </span>
                      </div>
                    )}
                    {!isBreak && !isBreakOverflow && (
                      <button
                        type="button"
                        onClick={() => {
                          setEditDraft(snapshot.intention);
                          setEditingActive(true);
                        }}
                        className={`mt-0.5 text-[11px] underline underline-offset-2 ${
                          onSurfaceColor
                            ? "text-white/75 hover:text-white"
                            : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                        }`}
                      >
                        {t("focus.editSession")}
                      </button>
                    )}
                  </>
                )}
              </div>
            )}
          </div>
        </div>

        {/* Dial Analógico Central */}
        <div className="my-4">
          <SessionDial
            mode={isBreak || isBreakOverflow ? "break" : dialMode}
            isIdle={isIdle}
            isOverflow={isFocusOverflow || isBreakOverflow}
            isActive={isActive}
            minutesValue={minutesValue}
            formattedTime={displayedTime}
            progressFraction={progressFraction}
            accentColor={accentColor}
            onSurfaceColor={onSurfaceColor}
            timeRangeLabel={timeRangeLabel}
            snapIntervalMins={preferences?.snap_interval_mins ?? 5}
            onDialChange={(mode, mins) => setDialSelection(mode, mins)}
            onAdjustMinutes={(delta) => void adjustDuration(delta)}
          />
        </div>

        {/* Controles inferiores por fase */}
        <div
          ref={stopMenuRef}
          className="relative flex min-h-[56px] w-full max-w-md items-center justify-center gap-4"
        >
          {isIdle && (
            <button
              type="button"
              onClick={() =>
                dialMode === "break"
                  ? void startBreak(selectedBreakMins)
                  : void startFocus(false)
              }
              style={
                dialMode === "focus"
                  ? { backgroundColor: accentColor }
                  : { backgroundColor: "#636161" }
              }
              className="min-h-[44px] min-w-[196px] rounded-full px-8 py-2.5 text-xs font-semibold tracking-wider text-white uppercase shadow-md transition hover:brightness-105"
            >
              {dialMode === "break"
                ? t("focus.startBreak")
                : t("focus.startSession")}
            </button>
          )}

          {(isFocusing || isPaused) && (
            <>
              <button
                type="button"
                onClick={toggleSound}
                aria-label={t("focus.toggleSound")}
                className="flex h-12 w-12 items-center justify-center rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-primary)] transition hover:bg-[var(--bg-elevated)]"
              >
                {preferences?.sound_enabled ? (
                  <Volume2 className="h-5 w-5" />
                ) : (
                  <VolumeX className="h-5 w-5" />
                )}
              </button>

              <button
                type="button"
                onClick={() => (isPaused ? void resume() : void pause())}
                aria-label={isPaused ? t("focus.resume") : t("focus.pause")}
                style={{ backgroundColor: accentColor }}
                className="flex h-14 w-14 items-center justify-center rounded-full text-white shadow-lg transition hover:brightness-105"
              >
                {isPaused ? (
                  <Play className="h-6 w-6 fill-current" />
                ) : (
                  <Pause className="h-6 w-6" />
                )}
              </button>

              <button
                type="button"
                onClick={() => setStopMenuOpen((v) => !v)}
                aria-label={t("focus.stopOrAbandon")}
                className="flex h-12 w-12 items-center justify-center rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-primary)] transition hover:bg-[var(--bg-elevated)]"
              >
                <Square className="h-4 w-4" />
              </button>
            </>
          )}

          {isFocusOverflow && (
            <>
              <button
                type="button"
                onClick={() =>
                  void finishSession(true).then(() => startFocus(true))
                }
                aria-label={t("focus.repeatSession")}
                title={t("focus.repeatSession")}
                className="flex h-12 w-12 items-center justify-center rounded-full bg-white/20 text-white transition hover:bg-white/30"
              >
                <RefreshCw className="h-5 w-5" />
              </button>

              <button
                type="button"
                onClick={() => void takeBreakFromOverflow()}
                aria-label={t("focus.takeBreak")}
                title={t("focus.takeBreak")}
                className="flex h-14 w-14 items-center justify-center rounded-full bg-white/30 text-white shadow-lg transition hover:bg-white/40"
              >
                <Coffee className="h-6 w-6" />
              </button>

              <button
                type="button"
                onClick={() => setStopMenuOpen((v) => !v)}
                aria-label={t("focus.stopOrAbandon")}
                className="flex h-12 w-12 items-center justify-center rounded-full bg-white/20 text-white transition hover:bg-white/30"
              >
                <Square className="h-4 w-4" />
              </button>
            </>
          )}

          {(isBreak || isBreakOverflow) && (
            <>
              <button
                type="button"
                onClick={toggleSound}
                aria-label={t("focus.toggleSound")}
                className="flex h-12 w-12 items-center justify-center rounded-full bg-white/15 text-white transition hover:bg-white/25"
              >
                {preferences?.sound_enabled ? (
                  <Volume2 className="h-5 w-5" />
                ) : (
                  <VolumeX className="h-5 w-5" />
                )}
              </button>

              <button
                type="button"
                onClick={() => void finishSession(true).then(() => startFocus(false))}
                aria-label={t("focus.startFocusing")}
                title={t("focus.startFocusing")}
                className="flex h-14 w-14 items-center justify-center rounded-full bg-white/25 text-white shadow-lg transition hover:bg-white/35"
              >
                <Play className="h-6 w-6 fill-current" />
              </button>

              <button
                type="button"
                onClick={() => void finishSession(true)}
                aria-label={t("focus.finishBreak")}
                className="flex h-12 w-12 items-center justify-center rounded-full bg-white/15 text-white transition hover:bg-white/25"
              >
                <Square className="h-4 w-4" />
              </button>
            </>
          )}

          {/* Popover Finish / Abandon Session */}
          {stopMenuOpen && (
            <div className="absolute bottom-16 z-40 w-56 overflow-hidden rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-1.5 text-sm shadow-2xl">
              <button
                type="button"
                onClick={() => {
                  setStopMenuOpen(false);
                  void finishSession(false);
                }}
                className="flex w-full items-center justify-between rounded-xl px-3.5 py-2.5 text-left font-medium text-[var(--text-primary)] hover:bg-[var(--bg-elevated)]"
              >
                <span>{t("focus.finishSession")}</span>
                <LogOut className="h-4 w-4 opacity-70" />
              </button>
              <button
                type="button"
                onClick={() => {
                  setStopMenuOpen(false);
                  void abandon();
                }}
                className="flex w-full items-center justify-between rounded-xl px-3.5 py-2.5 text-left font-medium text-[#DF4848] hover:bg-[var(--bg-elevated)]"
              >
                <span>{t("focus.abandonSession")}</span>
                <X className="h-4 w-4" />
              </button>
            </div>
          )}
        </div>
      </section>

      {/* Panel Derecho Contextual: Notes | Calendar */}
      <aside className="relative flex min-h-[420px] flex-col border-t border-[var(--border-subtle)] bg-[var(--bg-pane-right)] lg:border-t-0 lg:border-l">
        <div className="flex-1 overflow-hidden">
          {rightPaneMode === "calendar" ? (
            <CalendarTimelinePane />
          ) : rightPaneMode === "tasks" ? (
            <TasksPane compact />
          ) : (
            <NotesPane />
          )}
        </div>

        {/* Píldora flotante [Tasks | Notes | Calendar] */}
        <div className="pointer-events-none absolute right-0 bottom-4 left-0 z-20 flex justify-center">
          <div className="pointer-events-auto flex items-center gap-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]/95 p-1 shadow-xl backdrop-blur-sm">
            <button
              type="button"
              onClick={() => setRightPaneMode("tasks")}
              aria-label={t("focus.viewTasks")}
              className={`flex h-8 w-9 items-center justify-center rounded-lg transition ${
                rightPaneMode === "tasks"
                  ? "bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                  : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              }`}
            >
              <CheckSquare className="h-4 w-4" />
            </button>
            <button
              type="button"
              onClick={() => setRightPaneMode("notes")}
              aria-label={t("focus.viewNotes")}
              className={`flex h-8 w-9 items-center justify-center rounded-lg transition ${
                rightPaneMode === "notes"
                  ? "bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                  : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              }`}
            >
              <NotebookPen className="h-4 w-4" />
            </button>
            <button
              type="button"
              onClick={() => setRightPaneMode("calendar")}
              onDragEnter={(e) => {
                if (e.dataTransfer?.types?.includes(TASK_DRAG_MIME)) {
                  e.preventDefault();
                  setRightPaneMode("calendar");
                }
              }}
              onDragOver={(e) => {
                if (e.dataTransfer?.types?.includes(TASK_DRAG_MIME)) {
                  e.preventDefault();
                }
              }}
              aria-label={t("focus.viewCalendar")}
              className={`flex h-8 w-9 items-center justify-center rounded-lg transition ${
                rightPaneMode === "calendar"
                  ? "bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                  : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              }`}
            >
              <Calendar className="h-4 w-4" />
            </button>
          </div>
        </div>
      </aside>
    </div>
  );
}
