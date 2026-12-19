import { useEffect, useRef, useState } from "react";
import { Check, CheckSquare, Copy, Search } from "lucide-react";

import { useI18n } from "../lib/i18n";
import type { SessionHistoryItem } from "../lib/types";
import { usePomodorumStore } from "../store/usePomodorumStore";

export function NotesPane() {
  const snapshot = usePomodorumStore((s) => s.snapshot);
  const notesDraft = usePomodorumStore((s) => s.notesDraft);
  const setNotesDraft = usePomodorumStore((s) => s.setNotesDraft);
  const updateActiveNotes = usePomodorumStore((s) => s.updateActiveNotes);
  const updateSession = usePomodorumStore((s) => s.updateSession);
  const recentNotesSessions = usePomodorumStore((s) => s.recentNotesSessions);
  const selectedCategoryId = usePomodorumStore((s) => s.selectedCategoryId);
  const { t } = useI18n();

  const isIdle = snapshot.phase === "idle";
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const debounceTimerRef = useRef<number | null>(null);
  const pendingNotesRef = useRef<string | null>(null);

  const [activeDraft, setActiveDraft] = useState(snapshot.notes);
  const [searchQuery, setSearchQuery] = useState("");
  const [includeBreaks, setIncludeBreaks] = useState(false);
  const [currentCategoryOnly, setCurrentCategoryOnly] = useState(false);
  const [copiedId, setCopiedId] = useState<string | null>(null);

  useEffect(() => {
    setActiveDraft(snapshot.notes);
  }, [snapshot.session_id]);

  useEffect(() => {
    const isFocused =
      typeof document !== "undefined" &&
      document.activeElement === textareaRef.current;
    if (!isFocused) {
      setActiveDraft(snapshot.notes);
    }
  }, [snapshot.notes]);

  useEffect(() => {
    return () => {
      if (debounceTimerRef.current !== null) {
        window.clearTimeout(debounceTimerRef.current);
        debounceTimerRef.current = null;
      }
      if (pendingNotesRef.current !== null) {
        const val = pendingNotesRef.current;
        pendingNotesRef.current = null;
        void updateActiveNotes(val);
      }
    };
  }, [updateActiveNotes]);

  const flushActiveNotes = () => {
    if (debounceTimerRef.current !== null) {
      window.clearTimeout(debounceTimerRef.current);
      debounceTimerRef.current = null;
    }
    if (pendingNotesRef.current !== null) {
      const val = pendingNotesRef.current;
      pendingNotesRef.current = null;
      void updateActiveNotes(val);
    }
  };

  const editorValue = isIdle ? notesDraft : activeDraft;

  const handleEditorChange = (val: string) => {
    if (isIdle) {
      setNotesDraft(val);
      return;
    }
    setActiveDraft(val);
    pendingNotesRef.current = val;
    if (debounceTimerRef.current !== null) {
      window.clearTimeout(debounceTimerRef.current);
    }
    debounceTimerRef.current = window.setTimeout(() => {
      debounceTimerRef.current = null;
      if (pendingNotesRef.current !== null) {
        const nextVal = pendingNotesRef.current;
        pendingNotesRef.current = null;
        void updateActiveNotes(nextVal);
      }
    }, 300);
  };

  const handleInsertTask = () => {
    const prefix =
      editorValue.length === 0 || editorValue.endsWith("\n") ? "" : "\n";
    handleEditorChange(`${editorValue}${prefix}- [ ] `);
    textareaRef.current?.focus();
  };

  const formatRelativeDate = (ms: number): string => {
    const diffDays = Math.floor((Date.now() - ms) / 86_400_000);
    if (diffDays <= 0) return t("notes.today");
    if (diffDays === 1) return t("notes.yesterday");
    return t("notes.daysAgo", { days: diffDays });
  };

  const activeCategoryFilter = snapshot.category_id ?? selectedCategoryId;

  const filteredNotes = recentNotesSessions.filter((item) => {
    const s = item.session;
    if (!s.notes.trim()) return false;
    if (!includeBreaks && s.kind !== "focus") return false;
    if (
      currentCategoryOnly &&
      activeCategoryFilter &&
      s.category_id !== activeCategoryFilter
    ) {
      return false;
    }
    if (searchQuery.trim()) {
      const q = searchQuery.toLowerCase();
      if (
        !s.notes.toLowerCase().includes(q) &&
        !s.intention.toLowerCase().includes(q)
      ) {
        return false;
      }
    }
    return true;
  });

  const handleCopy = async (id: string, text: string) => {
    await navigator.clipboard?.writeText(text).catch(() => {});
    setCopiedId(id);
    window.setTimeout(() => setCopiedId(null), 1500);
  };

  const toggleChecklistLine = (item: SessionHistoryItem, lineIdx: number) => {
    const lines = item.session.notes.split("\n");
    const line = lines[lineIdx];
    if (line === undefined) return;
    if (/^- \[ \] /.test(line)) {
      lines[lineIdx] = line.replace(/^- \[ \] /, "- [x] ");
    } else if (/^- \[[xX]\] /.test(line)) {
      lines[lineIdx] = line.replace(/^- \[[xX]\] /, "- [ ] ");
    } else {
      return;
    }
    void updateSession({
      session_id: item.session.id,
      category_id: item.session.category_id,
      intention: item.session.intention,
      notes: lines.join("\n"),
      rating: item.session.focus_rating,
    });
  };

  return (
    <div className="flex h-full flex-col bg-[var(--bg-pane-right)] p-4 pb-16">
      <div className="flex items-center justify-between gap-2">
        <h2 className="text-base font-semibold text-[var(--text-primary)]">
          {t("notes.title")}
        </h2>
        <button
          type="button"
          onClick={handleInsertTask}
          className="inline-flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)]/60 px-2.5 py-1 text-[11px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
        >
          <CheckSquare className="h-3 w-3" />
          {t("notes.addTask")}
        </button>
      </div>

      <textarea
        ref={textareaRef}
        value={editorValue}
        onChange={(e) => handleEditorChange(e.target.value)}
        onBlur={flushActiveNotes}
        placeholder={t("notes.placeholder")}
        rows={7}
        className="mt-3 w-full resize-none rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]/45 p-3.5 text-sm leading-relaxed text-[var(--text-primary)] placeholder:text-[var(--text-secondary)]/75 focus:border-[var(--accent-focus)] focus:outline-none"
      />
      {isIdle && (
        <p className="mt-1 text-[11px] text-[var(--text-secondary)]">
          {t("notes.preSessionHint")}
        </p>
      )}

      <div className="mt-3 flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2.5 text-xs">
        <span className="font-medium text-[var(--text-secondary)]">
          {t("notes.recent")}
        </span>
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => setIncludeBreaks((v) => !v)}
            className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[11px] ${
              includeBreaks
                ? "border-[var(--text-primary)] text-[var(--text-primary)]"
                : "border-[var(--border-subtle)] text-[var(--text-secondary)]"
            }`}
          >
            <span
              className={`h-2 w-2 rounded-full ${
                includeBreaks
                  ? "bg-[var(--accent-focus)]"
                  : "border border-current"
              }`}
            />
            {t("notes.filterBreak")}
          </button>
          <button
            type="button"
            onClick={() => setCurrentCategoryOnly((v) => !v)}
            className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[11px] ${
              currentCategoryOnly
                ? "border-[var(--text-primary)] text-[var(--text-primary)]"
                : "border-[var(--border-subtle)] text-[var(--text-secondary)]"
            }`}
          >
            <span
              className={`h-2 w-2 rounded-full ${
                currentCategoryOnly
                  ? "bg-[var(--accent-focus)]"
                  : "border border-current"
              }`}
            />
            {t("notes.filterCategory")}
          </button>
        </div>
      </div>

      <div className="relative mt-2.5">
        <Search className="absolute top-1/2 left-3 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-secondary)]" />
        <input
          type="text"
          value={searchQuery}
          onChange={(e) => setSearchQuery(e.target.value)}
          placeholder={t("notes.searchPlaceholder")}
          className="min-h-[34px] w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)]/40 pr-3 pl-8 text-xs text-[var(--text-primary)] placeholder:text-[var(--text-secondary)] focus:border-[var(--accent-focus)] focus:outline-none"
        />
      </div>

      <div className="mt-2.5 flex-1 space-y-3 overflow-y-auto pr-1">
        {filteredNotes.length === 0 ? (
          <p className="py-6 text-center text-xs text-[var(--text-secondary)]">
            {t("notes.empty")}
          </p>
        ) : (
          filteredNotes.map((item) => {
            const s = item.session;
            const mins = Math.max(1, Math.round(s.actual_duration_ms / 60_000));
            const lines = s.notes.split("\n");
            return (
              <div
                key={s.id}
                className="flex gap-3 rounded-xl border border-[var(--border-subtle)]/60 bg-[var(--bg-surface)]/30 p-3"
              >
                <div
                  className="w-1 shrink-0 rounded-full"
                  style={{
                    backgroundColor: item.category_color_hex ?? "#DF4848",
                  }}
                />
                <div className="min-w-0 flex-1">
                  <div className="flex items-start justify-between gap-2">
                    <div className="min-w-0">
                      <p className="truncate text-xs font-semibold text-[var(--text-primary)]">
                        {s.intention || t("focus.defaultTitle")}
                      </p>
                      <p className="text-[11px] text-[var(--text-secondary)]">
                        {formatRelativeDate(s.started_at_ms)}
                      </p>
                    </div>
                    <div className="flex flex-col items-end">
                      {item.category_name && (
                        <span className="inline-flex items-center gap-1 rounded-full bg-[var(--bg-elevated)] px-2 py-0.5 text-[10px] font-medium text-[var(--text-primary)]">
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
                      <span className="tabular-nums mt-0.5 text-[10px] text-[var(--text-secondary)]">
                        {mins}min
                      </span>
                    </div>
                  </div>
                  <div className="mt-2 flex items-start justify-between gap-2">
                    <div className="min-w-0 flex-1 space-y-1 text-xs leading-relaxed text-[var(--text-primary)]/90">
                      {lines.map((line, idx) => {
                        const uncheckedMatch = line.match(/^- \[ \] (.*)$/);
                        const checkedMatch = line.match(/^- \[[xX]\] (.*)$/);
                        if (uncheckedMatch || checkedMatch) {
                          const checked = Boolean(checkedMatch);
                          const label = (checkedMatch ?? uncheckedMatch)?.[1] ?? "";
                          return (
                            <label
                              key={idx}
                              className="flex cursor-pointer items-center gap-2"
                            >
                              <input
                                type="checkbox"
                                checked={checked}
                                onChange={() => toggleChecklistLine(item, idx)}
                                className="h-3.5 w-3.5 accent-[var(--accent-focus)]"
                              />
                              <span
                                className={
                                  checked
                                    ? "line-through opacity-60"
                                    : undefined
                                }
                              >
                                {label}
                              </span>
                            </label>
                          );
                        }
                        return (
                          <p key={idx} className="whitespace-pre-wrap">
                            {line}
                          </p>
                        );
                      })}
                    </div>
                    <button
                      type="button"
                      onClick={() => handleCopy(s.id, s.notes)}
                      aria-label={t("notes.copy")}
                      className="shrink-0 rounded p-1 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                    >
                      {copiedId === s.id ? (
                        <Check className="h-3.5 w-3.5 text-[var(--accent-break)]" />
                      ) : (
                        <Copy className="h-3.5 w-3.5" />
                      )}
                    </button>
                  </div>
                </div>
              </div>
            );
          })
        )}
      </div>
    </div>
  );
}
