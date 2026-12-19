import { useState } from "react";

import { useI18n } from "../lib/i18n";
import type { BreakKind, FocusRating, Mood, TaskWithStats } from "../lib/types";
import { FocusRatingIcon } from "./FocusRatingIcon";

interface ReflectionModalProps {
  intention: string;
  initialNotes: string;
  suggestedBreak: BreakKind | null;
  linkedTask?: TaskWithStats | null;
  onSubmit: (
    focusScore: number | null,
    mood: Mood | null,
    rating: FocusRating | null,
    notes: string,
    startBreak: boolean,
    completeTask: boolean,
  ) => void;
}

const RATINGS: {
  rating: FocusRating;
  mood: Mood;
  score: number;
  label: string;
  arrow: string;
}[] = [
  {
    rating: "focused",
    mood: "focused",
    score: 5,
    label: "Focused",
    arrow: "↑",
  },
  {
    rating: "neutral",
    mood: "neutral",
    score: 3,
    label: "Neutral",
    arrow: "→",
  },
  {
    rating: "distracted",
    mood: "distracted",
    score: 1,
    label: "Distracted",
    arrow: "↓",
  },
];

export function ReflectionModal({
  intention,
  initialNotes,
  suggestedBreak,
  linkedTask = null,
  onSubmit,
}: ReflectionModalProps) {
  const [selected, setSelected] = useState<FocusRating>("focused");
  const [notes, setNotes] = useState(initialNotes);
  const [completeTask, setCompleteTask] = useState(false);
  const { t } = useI18n();

  const chosen = RATINGS.find((r) => r.rating === selected) ?? RATINGS[0];
  const breakLabel =
    suggestedBreak === "long"
      ? t("reflection.longBreak")
      : t("reflection.shortBreak");

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 px-4 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-label={t("reflection.completed")}
    >
      <div className="w-full max-w-md rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-6 shadow-2xl">
        <p className="text-xs font-semibold tracking-widest text-[var(--accent-focus)] uppercase">
          {t("reflection.completed")}
        </p>
        <h2 className="mt-1 text-xl font-semibold text-[var(--text-primary)]">
          {intention || t("focus.defaultTitle")}
        </h2>

        <div className="mt-5">
          <label className="block text-xs font-medium text-[var(--text-secondary)]">
            {t("reflection.question")}
          </label>
          <div className="mt-2 grid grid-cols-3 gap-2.5">
            {RATINGS.map((item) => (
              <button
                key={item.rating}
                type="button"
                onClick={() => setSelected(item.rating)}
                className={`flex min-h-[68px] flex-col items-center justify-center rounded-xl border p-2 text-xs transition ${
                  selected === item.rating
                    ? "border-[var(--accent-focus)] bg-[var(--bg-elevated)] font-semibold text-[var(--text-primary)]"
                    : "border-[var(--border-subtle)] text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)]/50"
                }`}
              >
                <FocusRatingIcon rating={item.rating} className="h-6 w-6" />
                <span className="mt-1">{t(`rating.${item.rating}`)}</span>
              </button>
            ))}
          </div>
        </div>

        <div className="mt-5">
          <label
            htmlFor="reflection-notes"
            className="block text-xs font-medium text-[var(--text-secondary)]"
          >
            {t("reflection.notes")}
          </label>
          <textarea
            id="reflection-notes"
            rows={3}
            value={notes}
            onChange={(e) => setNotes(e.target.value)}
            placeholder={t("reflection.placeholder")}
            className="mt-2 w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-2 text-sm text-[var(--text-primary)] outline-none focus:border-[var(--accent-focus)]"
          />
        </div>

        {linkedTask && linkedTask.task.status !== "done" && (
          <label className="mt-4 flex cursor-pointer items-center gap-2.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)]/60 px-3 py-2 text-xs text-[var(--text-primary)]">
            <input
              type="checkbox"
              checked={completeTask}
              onChange={(e) => setCompleteTask(e.target.checked)}
              className="h-4 w-4 accent-[var(--accent-focus)]"
            />
            <span>
              {t("reflection.completeTask", { title: linkedTask.task.title })}
            </span>
          </label>
        )}

        <div className="mt-6 flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
          <button
            type="button"
            onClick={() =>
              onSubmit(
                chosen.score,
                chosen.mood,
                chosen.rating,
                notes,
                false,
                completeTask,
              )
            }
            className="min-h-[42px] rounded-xl border border-[var(--border-subtle)] px-4 text-xs font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
          >
            {t("reflection.saveFinish")}
          </button>
          <button
            type="button"
            onClick={() =>
              onSubmit(
                chosen.score,
                chosen.mood,
                chosen.rating,
                notes,
                true,
                completeTask,
              )
            }
            className="min-h-[42px] rounded-xl bg-[var(--accent-focus)] px-5 text-xs font-semibold text-white"
          >
            {t("reflection.saveBreak", { breakLabel })}
          </button>
        </div>
      </div>
    </div>
  );
}
