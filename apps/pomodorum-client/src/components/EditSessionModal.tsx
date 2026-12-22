import { useState } from "react";
import { Trash2, X } from "lucide-react";

import { useI18n } from "../lib/i18n";
import type { FocusRating, SessionHistoryItem } from "../lib/types";
import { useDismiss } from "../lib/useDismiss";
import { formatLocalIsoDate, usePomodorumStore } from "../store/usePomodorumStore";
import { FocusRatingIcon } from "./FocusRatingIcon";
import { SessionSelect } from "./SessionSelect";

interface EditSessionModalProps {
  item: SessionHistoryItem;
  onClose: () => void;
  onDeleted?: (item: SessionHistoryItem) => void;
  onTimingUpdated?: (change: {
    sessionId: string;
    prevStartedAtMs: number;
    prevEndedAtMs: number;
    nextStartedAtMs: number;
    nextEndedAtMs: number;
  }) => void;
}

function formatHm(ms: number): string {
  const d = new Date(ms);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

function combineIsoAndTime(isoDate: string, hhmm: string): number {
  const [y, m, d] = isoDate.split("-").map(Number);
  const [hh, mm] = hhmm.split(":").map(Number);
  return new Date(y, (m || 1) - 1, d || 1, hh || 0, mm || 0, 0, 0).getTime();
}

export function EditSessionModal({
  item,
  onClose,
  onDeleted,
  onTimingUpdated,
}: EditSessionModalProps) {
  const categories = usePomodorumStore((s) => s.categories);
  const tasks = usePomodorumStore((s) => s.tasks);
  const updateSession = usePomodorumStore((s) => s.updateSession);
  const deleteSession = usePomodorumStore((s) => s.deleteSession);
  const { t } = useI18n();

  const [intention, setIntention] = useState(item.session.intention);
  const [categoryId, setCategoryId] = useState(item.session.category_id ?? "");
  const [taskId, setTaskId] = useState(item.session.task_id ?? "");
  const [rating, setRating] = useState<FocusRating | null>(
    item.session.focus_rating,
  );
  const [notes, setNotes] = useState(item.session.notes);
  const [confirmDelete, setConfirmDelete] = useState(false);

  const initialStartMs = item.session.started_at_ms;
  const initialSpanMs =
    item.session.ended_at_ms !== null
      ? Math.max(60_000, item.session.ended_at_ms - initialStartMs)
      : Math.max(
          60_000,
          item.session.actual_duration_ms + item.session.paused_duration_ms,
        );
  const initialEndMs = initialStartMs + initialSpanMs;

  const [dateIso, setDateIso] = useState(() =>
    formatLocalIsoDate(initialStartMs),
  );
  const [startHm, setStartHm] = useState(() => formatHm(initialStartMs));
  const [endHm, setEndHm] = useState(() => formatHm(initialEndMs));
  const [durationDraft, setDurationDraft] = useState(() =>
    String(Math.max(1, Math.min(720, Math.round(initialSpanMs / 60_000)))),
  );

  const parsedStartMs = combineIsoAndTime(dateIso, startHm);
  const parsedEndMs = combineIsoAndTime(dateIso, endHm);
  const spanMins = Math.round((parsedEndMs - parsedStartMs) / 60_000);
  const parsedDuration = Number.parseInt(durationDraft, 10);
  const isDurationDraftValid =
    durationDraft.trim() !== "" &&
    Number.isFinite(parsedDuration) &&
    parsedDuration >= 1 &&
    parsedDuration <= 720;
  const isTimeRangeValid =
    Number.isFinite(parsedStartMs) &&
    Number.isFinite(parsedEndMs) &&
    isDurationDraftValid &&
    spanMins >= 1 &&
    spanMins <= 720;

  const handleStartChange = (nextStart: string) => {
    setStartHm(nextStart);
    const sMs = combineIsoAndTime(dateIso, nextStart);
    if (Number.isFinite(sMs)) {
      const effectiveMins = isDurationDraftValid
        ? parsedDuration
        : Math.max(1, Math.min(720, spanMins || 1));
      const nextEndMs = sMs + effectiveMins * 60_000;
      setEndHm(formatHm(nextEndMs));
    }
  };

  const handleEndChange = (nextEnd: string) => {
    setEndHm(nextEnd);
    const sMs = combineIsoAndTime(dateIso, startHm);
    const eMs = combineIsoAndTime(dateIso, nextEnd);
    if (Number.isFinite(sMs) && Number.isFinite(eMs) && eMs > sMs) {
      setDurationDraft(String(Math.round((eMs - sMs) / 60_000)));
    }
  };

  const handleDurationChange = (rawValue: string) => {
    setDurationDraft(rawValue);
    const nextMins = Number.parseInt(rawValue, 10);
    if (
      rawValue.trim() !== "" &&
      Number.isFinite(nextMins) &&
      nextMins >= 1 &&
      nextMins <= 720
    ) {
      const sMs = combineIsoAndTime(dateIso, startHm);
      if (Number.isFinite(sMs)) {
        setEndHm(formatHm(sMs + nextMins * 60_000));
      }
    }
  };

  useDismiss(true, onClose);

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!isTimeRangeValid) return;
    await updateSession({
      session_id: item.session.id,
      category_id: categoryId || null,
      task_id: taskId || null,
      intention: intention.trim(),
      notes,
      rating,
      started_at_ms: parsedStartMs,
      ended_at_ms: parsedEndMs,
    });
    if (parsedStartMs !== initialStartMs || parsedEndMs !== initialEndMs) {
      onTimingUpdated?.({
        sessionId: item.session.id,
        prevStartedAtMs: initialStartMs,
        prevEndedAtMs: initialEndMs,
        nextStartedAtMs: parsedStartMs,
        nextEndedAtMs: parsedEndMs,
      });
    }
    onClose();
  };

  const handleDelete = async () => {
    if (!confirmDelete) {
      setConfirmDelete(true);
      return;
    }
    await deleteSession(item.session.id);
    onDeleted?.(item);
    onClose();
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 px-4 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-label={t("editSession.title")}
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <form
        onSubmit={handleSave}
        className="w-full max-w-md rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-6 shadow-2xl"
      >
        <div className="flex items-center justify-between">
          <h2 className="text-base font-semibold text-[var(--text-primary)]">
            {t("editSession.title")}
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
            <label className="block text-xs font-medium text-[var(--text-secondary)]">
              {t("manual.intention")}
            </label>
            <input
              type="text"
              value={intention}
              onChange={(e) => setIntention(e.target.value)}
              className="mt-1.5 min-h-[40px] w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-sm text-[var(--text-primary)] outline-none focus:border-[var(--accent-focus)]"
            />
          </div>

          <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-4">
            <div className="col-span-2 sm:col-span-1">
              <label
                htmlFor="edit-session-date"
                className="block text-xs font-medium text-[var(--text-secondary)]"
              >
                {t("editSession.date")}
              </label>
              <input
                id="edit-session-date"
                type="date"
                value={dateIso}
                onChange={(e) => setDateIso(e.target.value)}
                className="tabular-nums mt-1.5 min-h-[38px] w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 text-xs text-[var(--text-primary)] outline-none focus:border-[var(--accent-focus)]"
              />
            </div>
            <div>
              <label
                htmlFor="edit-session-start"
                className="block text-xs font-medium text-[var(--text-secondary)]"
              >
                {t("editSession.startTime")}
              </label>
              <input
                id="edit-session-start"
                type="time"
                value={startHm}
                onChange={(e) => handleStartChange(e.target.value)}
                className="tabular-nums mt-1.5 min-h-[38px] w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 text-xs text-[var(--text-primary)] outline-none focus:border-[var(--accent-focus)]"
              />
            </div>
            <div>
              <label
                htmlFor="edit-session-end"
                className="block text-xs font-medium text-[var(--text-secondary)]"
              >
                {t("editSession.endTime")}
              </label>
              <input
                id="edit-session-end"
                type="time"
                value={endHm}
                onChange={(e) => handleEndChange(e.target.value)}
                className="tabular-nums mt-1.5 min-h-[38px] w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 text-xs text-[var(--text-primary)] outline-none focus:border-[var(--accent-focus)]"
              />
            </div>
            <div>
              <label
                htmlFor="edit-session-duration"
                className="block text-xs font-medium text-[var(--text-secondary)]"
              >
                {t("editSession.durationMins")}
              </label>
              <input
                id="edit-session-duration"
                type="number"
                min={1}
                max={720}
                value={durationDraft}
                onChange={(e) => handleDurationChange(e.target.value)}
                className="tabular-nums mt-1.5 min-h-[38px] w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 text-xs text-[var(--text-primary)] outline-none focus:border-[var(--accent-focus)]"
              />
            </div>
          </div>

          {!isTimeRangeValid && (
            <p className="text-xs text-[var(--accent-focus)]">
              {t("editSession.invalidRange")}
            </p>
          )}

          {item.session.kind === "focus" && (
            <>
              <div>
                <label className="block text-xs font-medium text-[var(--text-secondary)]">
                  {t("manual.category")}
                </label>
                <SessionSelect
                  value={categoryId}
                  onChange={setCategoryId}
                  ariaLabel={t("manual.category")}
                  align="left"
                  className="mt-1.5 w-full"
                  buttonClassName="min-h-[40px] w-full bg-[var(--bg-elevated)] px-3 text-xs"
                  options={[
                    { value: "", label: "Session", dotColor: "#DF4848" },
                    ...categories.map((c) => ({
                      value: c.id,
                      label: c.name,
                      dotColor: c.color_hex,
                      meta: `${c.default_duration_mins}m`,
                    })),
                  ]}
                />
              </div>

              <div>
                <label className="block text-xs font-medium text-[var(--text-secondary)]">
                  {t("manual.task")}
                </label>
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

              <div>
                <label className="block text-xs font-medium text-[var(--text-secondary)]">
                  {t("manual.rating")}
                </label>
                <div className="mt-1.5 grid grid-cols-3 gap-2">
                  {(
                    [
                      { id: "focused", label: t("rating.focused") },
                      { id: "neutral", label: t("rating.neutral") },
                      { id: "distracted", label: t("rating.distracted") },
                    ] as const
                  ).map((opt) => (
                    <button
                      key={opt.id}
                      type="button"
                      onClick={() =>
                        setRating(rating === opt.id ? null : opt.id)
                      }
                      className={`flex min-h-[38px] items-center justify-center gap-1.5 rounded-xl border px-2 text-xs font-medium ${
                        rating === opt.id
                          ? "border-[var(--accent-focus)] bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                          : "border-[var(--border-subtle)] text-[var(--text-secondary)]"
                      }`}
                    >
                      <FocusRatingIcon
                        rating={opt.id}
                        className="h-4 w-4 shrink-0"
                      />
                      <span>{opt.label}</span>
                    </button>
                  ))}
                </div>
              </div>
            </>
          )}

          <div>
            <label className="block text-xs font-medium text-[var(--text-secondary)]">
              {t("manual.notes")}
            </label>
            <textarea
              rows={3}
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
              className="mt-1.5 w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-2 text-xs text-[var(--text-primary)] outline-none focus:border-[var(--accent-focus)]"
            />
          </div>
        </div>

        <div className="mt-5 flex items-center justify-between gap-2">
          <button
            type="button"
            onClick={() => void handleDelete()}
            className="inline-flex min-h-[40px] items-center gap-1.5 rounded-xl border border-[var(--accent-focus)]/40 px-3 text-xs font-medium text-[var(--accent-focus)] hover:bg-[var(--accent-focus)]/10"
          >
            <Trash2 className="h-3.5 w-3.5" />
            {confirmDelete
              ? t("editSession.confirmDelete")
              : t("editSession.delete")}
          </button>

          <div className="flex gap-2">
            <button
              type="button"
              onClick={onClose}
              className="min-h-[40px] rounded-xl border border-[var(--border-subtle)] px-4 text-xs font-medium text-[var(--text-secondary)]"
            >
              {t("manual.cancel")}
            </button>
            <button
              type="submit"
              disabled={!isTimeRangeValid}
              className="min-h-[40px] rounded-xl bg-[var(--accent-focus)] px-5 text-xs font-semibold text-white disabled:opacity-45"
            >
              {t("editSession.save")}
            </button>
          </div>
        </div>
      </form>
    </div>
  );
}
