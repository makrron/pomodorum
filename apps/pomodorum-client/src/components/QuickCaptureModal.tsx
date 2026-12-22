import { useEffect, useRef, useState, type FormEvent } from "react";
import { Plus, X } from "lucide-react";

import { useI18n } from "../lib/i18n";
import {
  formatLocalIsoDate,
  usePomodorumStore,
} from "../store/usePomodorumStore";

export function QuickCaptureModal() {
  const open = usePomodorumStore((s) => s.quickCaptureOpen);
  const setOpen = usePomodorumStore((s) => s.setQuickCaptureOpen);
  const captureAgendaItem = usePomodorumStore((s) => s.captureAgendaItem);
  const { t } = useI18n();

  const [text, setText] = useState("");
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (!open) return;
    setText("");
    const timer = window.setTimeout(() => inputRef.current?.focus(), 20);
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [open, setOpen]);

  if (!open) return null;

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    if (!text.trim()) return;
    await captureAgendaItem({
      agenda_date: formatLocalIsoDate(Date.now()),
      raw_text: text.trim(),
      notes: "",
      kind: "task_draft",
    });
    setText("");
    setOpen(false);
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-start justify-center bg-black/50 px-4 pt-24 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-label={t("quickCapture.title")}
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) setOpen(false);
      }}
    >
      <form
        onSubmit={(e) => void handleSubmit(e)}
        className="w-full max-w-lg rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 shadow-2xl"
      >
        <div className="flex items-center justify-between gap-2">
          <div>
            <h2 className="text-sm font-semibold text-[var(--text-primary)]">
              {t("quickCapture.title")}
            </h2>
            <p className="text-[11px] text-[var(--text-secondary)]">
              {t("quickCapture.subtitle")}
            </p>
          </div>
          <button
            type="button"
            onClick={() => setOpen(false)}
            aria-label={t("common.close")}
            className="rounded-lg p-1 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="mt-3 flex items-center gap-2">
          <input
            ref={inputRef}
            type="text"
            value={text}
            onChange={(e) => setText(e.target.value)}
            placeholder={t("quickCapture.placeholder")}
            className="h-10 min-w-0 flex-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-sm text-[var(--text-primary)] outline-none focus:border-[var(--accent-focus)]"
          />
          <button
            type="submit"
            className="inline-flex h-10 items-center gap-1 rounded-xl bg-[var(--accent-focus)] px-3.5 text-xs font-semibold text-white hover:brightness-110"
          >
            <Plus className="h-3.5 w-3.5" />
            {t("agenda.captureBtn")}
          </button>
        </div>
      </form>
    </div>
  );
}
