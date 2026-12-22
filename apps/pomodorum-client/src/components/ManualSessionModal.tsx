import { useState } from "react";
import { X } from "lucide-react";

import { useI18n } from "../lib/i18n";
import type { FocusRating } from "../lib/types";
import { useDismiss } from "../lib/useDismiss";
import {
  formatLocalIsoDate,
  usePomodorumStore,
} from "../store/usePomodorumStore";
import { FocusRatingIcon } from "./FocusRatingIcon";
import { SessionSelect } from "./SessionSelect";

interface ManualSessionModalProps {
  dayStartMs: number;
  initialStartTime?: string;
  initialDurationMins?: number;
  onClose: () => void;
}

function combineDateAndTime(isoDate: string, hhmm: string): number {
  const [y, m, d] = isoDate.split("-").map(Number);
  const [hh, mm] = hhmm.split(":").map(Number);
  return new Date(y, (m || 1) - 1, d || 1, hh || 0, mm || 0, 0, 0).getTime();
}

export function ManualSessionModal({
  dayStartMs,
  initialStartTime = "10:00",
  initialDurationMins = 25,
  onClose,
}: ManualSessionModalProps) {
  const categories = usePomodorumStore((s) => s.categories);
  const tasks = usePomodorumStore((s) => s.tasks);
  const logManualSession = usePomodorumStore((s) => s.logManualSession);
  const { t } = useI18n();

  useDismiss(true, onClose);

  const [intention, setIntention] = useState("");
  const [categoryId, setCategoryId] = useState<string>(
    categories[0]?.id ?? "",
  );
  const [taskId, setTaskId] = useState<string>("");
  const [dateIso, setDateIso] = useState(() => formatLocalIsoDate(dayStartMs));
  const [startTime, setStartTime] = useState(initialStartTime);
  const [durationDraft, setDurationDraft] = useState(() =>
    String(Math.max(1, Math.min(180, initialDurationMins))),
  );
  const [rating, setRating] = useState<FocusRating>("focused");
  const [notes, setNotes] = useState("");

  const parsedDuration = Number.parseInt(durationDraft, 10);
  const isDurationValid =
    durationDraft.trim() !== "" &&
    Number.isFinite(parsedDuration) &&
    parsedDuration >= 1 &&
    parsedDuration <= 180;
  const parsedStartMs = combineDateAndTime(dateIso, startTime);
  const canSubmit =
    Boolean(dateIso) && Number.isFinite(parsedStartMs) && isDurationValid;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!canSubmit) return;
    await logManualSession({
      category_id: categoryId || null,
      task_id: taskId || null,
      intention: intention.trim() || t("manual.defaultIntention"),
      notes,
      started_at_ms: parsedStartMs,
      duration_mins: Math.max(1, Math.min(180, parsedDuration)),
      rating,
    });
    onClose();
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 px-4 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-label={t("manual.title")}
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <form
        onSubmit={handleSubmit}
        className="w-full max-w-md rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-6 shadow-2xl"
      >
        <div className="flex items-center justify-between">
          <h2 className="text-base font-semibold text-[var(--text-primary)]">
            {t("manual.title")}
          </h2>
          <button
            type="button"
            onClick={onClose}
            aria-label={t("common.close")}
            className="rounded-lg p-1.5 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="mt-4 space-y-4">
          <div>
            <label
              htmlFor="manual-session-intention"
              className="block text-xs font-medium text-[var(--text-secondary)]"
            >
              {t("manual.intention")}
            </label>
            <input
              id="manual-session-intention"
              type="text"
              required
              value={intention}
              onChange={(e) => setIntention(e.target.value)}
              placeholder={t("manual.intentionPlaceholder")}
              className="mt-1.5 min-h-[40px] w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-sm text-[var(--text-primary)] outline-none focus:border-[var(--accent-focus)]"
            />
          </div>

          <div className="grid grid-cols-2 gap-3 sm:grid-cols-3">
            <div className="col-span-2 sm:col-span-1">
              <label
                htmlFor="manual-session-date"
                className="block text-xs font-medium text-[var(--text-secondary)]"
              >
                {t("manual.date")}
              </label>
              <input
                id="manual-session-date"
                type="date"
                required
                value={dateIso}
                onChange={(e) => setDateIso(e.target.value)}
                className="tabular-nums mt-1.5 min-h-[40px] w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 text-xs text-[var(--text-primary)] outline-none focus:border-[var(--accent-focus)]"
              />
            </div>
            <div>
              <label
                htmlFor="manual-session-start"
                className="block text-xs font-medium text-[var(--text-secondary)]"
              >
                {t("manual.startTime")}
              </label>
              <input
                id="manual-session-start"
                type="time"
                value={startTime}
                onChange={(e) => setStartTime(e.target.value)}
                className="tabular-nums mt-1.5 min-h-[40px] w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 text-xs text-[var(--text-primary)] outline-none focus:border-[var(--accent-focus)]"
              />
            </div>
            <div>
              <label
                htmlFor="manual-session-duration"
                className="block text-xs font-medium text-[var(--text-secondary)]"
              >
                {t("manual.minutes")}
              </label>
              <input
                id="manual-session-duration"
                type="number"
                min={1}
                max={180}
                value={durationDraft}
                onChange={(e) => setDurationDraft(e.target.value)}
                className="tabular-nums mt-1.5 min-h-[40px] w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 text-xs text-[var(--text-primary)] outline-none focus:border-[var(--accent-focus)]"
              />
            </div>
          </div>

          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div>
              <span className="block text-xs font-medium text-[var(--text-secondary)]">
                {t("manual.category")}
              </span>
              <SessionSelect
                value={categoryId}
                onChange={setCategoryId}
                ariaLabel={t("manual.category")}
                align="left"
                className="mt-1.5 w-full"
                buttonClassName="min-h-[40px] w-full bg-[var(--bg-elevated)] px-2.5 text-xs"
                menuClassName="w-48"
                options={categories.map((c) => ({
                  value: c.id,
                  label: c.name,
                  dotColor: c.color_hex,
                  meta: `${c.default_duration_mins}m`,
                }))}
              />
            </div>
            <div>
              <span className="block text-xs font-medium text-[var(--text-secondary)]">
                {t("manual.task")}
              </span>
              <SessionSelect
                value={taskId}
                onChange={setTaskId}
                ariaLabel={t("manual.task")}
                align="left"
                className="mt-1.5 w-full"
                buttonClassName="min-h-[40px] w-full bg-[var(--bg-elevated)] px-3 text-xs"
                options={[
                  { value: "", label: t("manual.noTask") },
                  ...tasks.map((tk) => ({
                    value: tk.task.id,
                    label: tk.task.title,
                    dotColor: tk.category_color_hex ?? "#DF4848",
                  })),
                ]}
              />
            </div>
          </div>

          <div>
            <span className="block text-xs font-medium text-[var(--text-secondary)]">
              {t("manual.rating")}
            </span>
            <div className="mt-1.5 grid grid-cols-3 gap-2">
              {(
                [
                  { id: "focused", label: t("rating.focused") },
                  { id: "neutral", label: t("rating.neutral") },
                  { id: "distracted", label: t("rating.distracted") },
                ] as const
              ).map((item) => (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => setRating(item.id)}
                  className={`flex min-h-[38px] items-center justify-center gap-1.5 rounded-xl border px-2 text-xs font-medium ${
                    rating === item.id
                      ? "border-[var(--accent-focus)] bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                      : "border-[var(--border-subtle)] text-[var(--text-secondary)]"
                  }`}
                >
                  <FocusRatingIcon
                    rating={item.id}
                    className="h-4 w-4 shrink-0"
                  />
                  <span>{item.label}</span>
                </button>
              ))}
            </div>
          </div>

          <div>
            <label
              htmlFor="manual-session-notes"
              className="block text-xs font-medium text-[var(--text-secondary)]"
            >
              {t("manual.notes")}
            </label>
            <textarea
              id="manual-session-notes"
              rows={2}
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
              className="mt-1.5 w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-2 text-xs text-[var(--text-primary)]"
            />
          </div>
        </div>

        <div className="mt-5 flex justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="min-h-[40px] rounded-xl border border-[var(--border-subtle)] px-4 text-xs font-medium text-[var(--text-secondary)]"
          >
            {t("manual.cancel")}
          </button>
          <button
            type="submit"
            disabled={!canSubmit}
            className="min-h-[40px] rounded-xl bg-[var(--accent-focus)] px-5 text-xs font-semibold text-white disabled:opacity-45"
          >
            {t("manual.save")}
          </button>
        </div>
      </form>
    </div>
  );
}
