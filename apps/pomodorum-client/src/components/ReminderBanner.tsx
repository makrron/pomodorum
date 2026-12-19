import { Bell, Clock, ExternalLink, Play, X } from "lucide-react";

import { useI18n } from "../lib/i18n";
import { usePomodorumStore } from "../store/usePomodorumStore";

export function ReminderBanner() {
  const reminder = usePomodorumStore((s) => s.activeReminder);
  const focusOnReminder = usePomodorumStore((s) => s.focusOnReminder);
  const snoozeActiveReminder = usePomodorumStore((s) => s.snoozeActiveReminder);
  const dismissActiveReminder = usePomodorumStore(
    (s) => s.dismissActiveReminder,
  );
  const { t } = useI18n();

  if (!reminder) return null;

  const timingLabel =
    reminder.minutes_until_start <= 0
      ? t("reminder.now")
      : t("reminder.inMins", { mins: reminder.minutes_until_start });

  return (
    <div
      role="status"
      data-testid="event-reminder-banner"
      className="fixed right-4 bottom-16 z-40 w-[min(380px,calc(100vw-2rem))] rounded-2xl border border-[var(--border-subtle)] border-l-4 bg-[var(--bg-surface)] p-3.5 shadow-2xl md:bottom-5"
      style={{ borderLeftColor: reminder.color_hex }}
    >
      <div className="flex items-start justify-between gap-2">
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
            <Bell className="h-3.5 w-3.5 shrink-0 text-[var(--accent-focus)]" />
            <span className="tabular-nums font-semibold text-[var(--accent-focus)]">
              {timingLabel}
            </span>
            {reminder.silent_during_focus && (
              <span className="rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 text-[10px] text-[var(--text-secondary)]">
                {t("reminder.silentBadge")}
              </span>
            )}
          </div>
          <div className="mt-1 truncate text-sm font-semibold text-[var(--text-primary)]">
            {reminder.title}
          </div>
          {reminder.location && (
            <div className="truncate text-[11px] text-[var(--text-secondary)]">
              {reminder.location}
            </div>
          )}
        </div>
        <button
          type="button"
          onClick={() => void dismissActiveReminder()}
          aria-label={t("reminder.dismiss")}
          className="rounded-lg p-1 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>

      <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
        <button
          type="button"
          onClick={() => {
            focusOnReminder(reminder);
            void dismissActiveReminder();
          }}
          className="inline-flex h-7 items-center gap-1 rounded-lg bg-[var(--accent-focus)] px-2.5 text-[11px] font-semibold text-white hover:brightness-110"
        >
          <Play className="h-3 w-3 fill-current" />
          {t("reminder.focus")}
        </button>
        {reminder.meeting_url && (
          <a
            href={reminder.meeting_url}
            target="_blank"
            rel="noreferrer"
            className="inline-flex h-7 items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 text-[11px] font-medium text-[var(--text-primary)] hover:brightness-110"
          >
            <ExternalLink className="h-3 w-3" />
            {t("reminder.openLink")}
          </a>
        )}
        <button
          type="button"
          onClick={() => void snoozeActiveReminder(5)}
          className="inline-flex h-7 items-center gap-1 rounded-lg border border-[var(--border-subtle)] px-2.5 text-[11px] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
        >
          <Clock className="h-3 w-3" />
          {t("reminder.snooze5")}
        </button>
      </div>
    </div>
  );
}
