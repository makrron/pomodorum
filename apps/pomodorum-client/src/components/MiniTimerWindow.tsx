import { Check, Maximize2, Pause, Play, X } from "lucide-react";

import { useI18n } from "../lib/i18n";
import { usePomodorumStore } from "../store/usePomodorumStore";

interface MiniTimerWindowProps {
  inAppFloating?: boolean;
}

export function MiniTimerWindow({
  inAppFloating = false,
}: MiniTimerWindowProps) {
  const darkMode = usePomodorumStore((s) => s.darkMode);
  const snapshot = usePomodorumStore((s) => s.snapshot);
  const categories = usePomodorumStore((s) => s.categories);
  const selectedCategoryId = usePomodorumStore((s) => s.selectedCategoryId);
  const selectedDurationMins = usePomodorumStore(
    (s) => s.selectedDurationMins,
  );
  const startFocus = usePomodorumStore((s) => s.startFocus);
  const pause = usePomodorumStore((s) => s.pause);
  const resume = usePomodorumStore((s) => s.resume);
  const completeEarly = usePomodorumStore((s) => s.completeEarly);
  const finishSession = usePomodorumStore((s) => s.finishSession);
  const skipBreak = usePomodorumStore((s) => s.skipBreak);
  const skipBreathing = usePomodorumStore((s) => s.skipBreathing);
  const toggleMiniTimer = usePomodorumStore((s) => s.toggleMiniTimer);
  const focusMainWindow = usePomodorumStore((s) => s.focusMainWindow);
  const { t } = useI18n();

  const phase = snapshot.phase;
  const isBreak = phase === "on_break" || phase === "break_overflow";
  const isOverflow = phase === "focus_overflow" || phase === "break_overflow";
  const isIdle = phase === "idle";
  const isPaused = phase === "paused";

  const activeCategory = categories.find(
    (c) => c.id === (snapshot.category_id ?? selectedCategoryId),
  );
  const dotColor = isBreak
    ? "#565656"
    : (activeCategory?.color_hex ?? "#DF4848");

  const timeLabel = isIdle
    ? `${String(selectedDurationMins).padStart(2, "0")}:00`
    : isOverflow
      ? `+${snapshot.formatted_remaining}`
      : snapshot.formatted_remaining;

  const titleLabel = isIdle
    ? t("focus.defaultTitle")
    : isBreak
      ? snapshot.active_break_kind === "long"
        ? t("focus.longBreak")
        : t("focus.shortBreak")
      : snapshot.intention || t("focus.defaultTitle");

  const handlePrimary = () => {
    if (isIdle) {
      void startFocus(false);
    } else if (phase === "focusing") {
      void pause();
    } else if (isPaused) {
      void resume();
    } else if (phase === "breathing") {
      void skipBreathing();
    } else if (phase === "focus_overflow") {
      void finishSession(false);
    } else if (isBreak) {
      void skipBreak();
    }
  };

  const handleFinish = () => {
    if (phase === "focusing" || isPaused) {
      void completeEarly();
    } else if (phase === "focus_overflow") {
      void finishSession(false);
    } else if (isBreak) {
      void skipBreak();
    }
  };

  const containerClass = inAppFloating
    ? "fixed right-4 bottom-4 z-40 w-[276px] rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-rail)]/95 px-3.5 py-2.5 text-[var(--text-primary)] shadow-2xl backdrop-blur-md"
    : "flex h-screen w-screen flex-col justify-center border border-[var(--border-subtle)] bg-[var(--bg-rail)] px-3.5 py-2 text-[var(--text-primary)] select-none";

  return (
    <div className={darkMode ? "dark" : ""}>
      <div
        data-tauri-drag-region={!inAppFloating ? "" : undefined}
        className={containerClass}
      >
        <div
          data-tauri-drag-region={!inAppFloating ? "" : undefined}
          className="flex items-center justify-between gap-2"
        >
          <div
            data-tauri-drag-region={!inAppFloating ? "" : undefined}
            className="flex min-w-0 items-center gap-2"
          >
            <span
              className="h-2.5 w-2.5 shrink-0 rounded-full"
              style={{ backgroundColor: dotColor }}
            />
            <span className="tabular-nums text-lg font-bold tracking-tight">
              {timeLabel}
            </span>
          </div>

          <div className="flex shrink-0 items-center gap-1">
            {phase !== "reflecting" && (
              <button
                type="button"
                onClick={handlePrimary}
                aria-label={
                  phase === "focusing"
                    ? t("focus.pause")
                    : isPaused
                      ? t("focus.resume")
                      : t("focus.startSession")
                }
                className="flex h-7 w-7 items-center justify-center rounded-lg bg-[var(--accent-focus)] text-white transition hover:brightness-110"
              >
                {phase === "focusing" ? (
                  <Pause className="h-3.5 w-3.5" />
                ) : (
                  <Play className="h-3.5 w-3.5" />
                )}
              </button>
            )}

            {!isIdle && phase !== "breathing" && phase !== "reflecting" && (
              <button
                type="button"
                onClick={handleFinish}
                aria-label={t("focus.finishSession")}
                className="flex h-7 w-7 items-center justify-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-primary)] hover:bg-[var(--bg-elevated)]"
              >
                <Check className="h-3.5 w-3.5" />
              </button>
            )}

            <button
              type="button"
              onClick={() => void focusMainWindow()}
              aria-label="Expandir ventana principal"
              className="flex h-7 w-7 items-center justify-center rounded-lg text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
            >
              <Maximize2 className="h-3.5 w-3.5" />
            </button>

            <button
              type="button"
              onClick={() => void toggleMiniTimer()}
              aria-label={t("common.close")}
              className="flex h-7 w-7 items-center justify-center rounded-lg text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        </div>

        <div
          data-tauri-drag-region={!inAppFloating ? "" : undefined}
          className="mt-1 truncate text-[11px] font-medium text-[var(--text-secondary)]"
        >
          {titleLabel}
        </div>
      </div>
    </div>
  );
}
