import { Check, Clock, PauseCircle, Scissors, X } from "lucide-react";

import { useI18n } from "../lib/i18n";
import { usePomodorumStore } from "../store/usePomodorumStore";

export function IdleDetectedBanner() {
  const pendingIdle = usePomodorumStore((s) => s.pendingIdle);
  const resolveIdle = usePomodorumStore((s) => s.resolveIdle);
  const { t } = useI18n();

  if (!pendingIdle) return null;

  const mins = Math.max(1, Math.round(pendingIdle.idle_ms / 60_000));

  return (
    <div
      role="status"
      data-testid="idle-detected-banner"
      className="fixed bottom-16 left-4 z-40 w-[min(410px,calc(100vw-2rem))] rounded-2xl border border-[var(--border-subtle)] border-l-4 border-l-[var(--accent-warn)] bg-[var(--bg-surface)] p-3.5 shadow-2xl md:bottom-5"
    >
      <div className="flex items-start gap-2.5">
        <Clock className="mt-0.5 h-4 w-4 shrink-0 text-[var(--accent-warn)]" />
        <div className="min-w-0 flex-1">
          <p className="text-xs font-semibold text-[var(--text-primary)]">
            {t("idle.title", { mins })}
          </p>
          <p className="mt-0.5 text-[11px] text-[var(--text-secondary)]">
            {t("idle.desc")}
          </p>
        </div>
        <button
          type="button"
          onClick={() => void resolveIdle(pendingIdle.idle_ms, "keep_as_focus")}
          aria-label={t("common.close")}
          className="rounded-lg p-1 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>

      <div className="mt-3 flex flex-wrap items-center gap-1.5">
        <button
          type="button"
          onClick={() => void resolveIdle(pendingIdle.idle_ms, "keep_as_focus")}
          className="inline-flex h-7 items-center gap-1 rounded-lg bg-[var(--bg-elevated)] px-2.5 text-[11px] font-medium text-[var(--text-primary)] transition hover:brightness-110"
        >
          <Check className="h-3 w-3" />
          {t("idle.keepFocus")}
        </button>
        <button
          type="button"
          onClick={() =>
            void resolveIdle(pendingIdle.idle_ms, "deduct_as_pause")
          }
          className="inline-flex h-7 items-center gap-1 rounded-lg bg-[var(--accent-focus)] px-2.5 text-[11px] font-semibold text-white transition hover:brightness-110"
        >
          <PauseCircle className="h-3 w-3" />
          {t("idle.deductPause")}
        </button>
        <button
          type="button"
          onClick={() =>
            void resolveIdle(pendingIdle.idle_ms, "discard_idle_time")
          }
          className="inline-flex h-7 items-center gap-1 rounded-lg border border-[var(--border-subtle)] px-2.5 text-[11px] text-[var(--text-secondary)] transition hover:text-[var(--text-primary)]"
        >
          <Scissors className="h-3 w-3" />
          {t("idle.discardTime")}
        </button>
      </div>
    </div>
  );
}
