import { useRef } from "react";
import {
  CalendarPlus,
  Copy,
  GitMerge,
  Pencil,
  Play,
  Scissors,
  Trash2,
} from "lucide-react";

import { useI18n } from "../lib/i18n";
import { formatDurationShort } from "../lib/timelineInteraction";
import type {
  AgendaEvent,
  ExternalCalendarEvent,
  FocusRating,
  SessionHistoryItem,
} from "../lib/types";
import { useDismiss } from "../lib/useDismiss";
import { usePomodorumStore } from "../store/usePomodorumStore";
import { FocusRatingIcon } from "./FocusRatingIcon";
import { SessionSelect } from "./SessionSelect";

export type TimelineContextTarget =
  | { kind: "session"; item: SessionHistoryItem }
  | { kind: "agenda"; event: AgendaEvent }
  | { kind: "external"; event: ExternalCalendarEvent };

export interface TimelineContextMenuState {
  x: number;
  y: number;
  target: TimelineContextTarget;
}

interface TimelineContextMenuProps {
  menu: TimelineContextMenuState;
  onClose: () => void;
  onAdjustSessionDuration: (item: SessionHistoryItem, deltaMins: number) => void;
  onShiftSessionDay: (item: SessionHistoryItem, dayDelta: number) => void;
  onDuplicateSession: (item: SessionHistoryItem) => void;
  onStartSplitSession?: (item: SessionHistoryItem) => void;
  mergePrevCandidate?: SessionHistoryItem | null;
  mergeNextCandidate?: SessionHistoryItem | null;
  onMergeSession?: (
    primary: SessionHistoryItem,
    secondary: SessionHistoryItem,
  ) => void;
  onEditSession: (item: SessionHistoryItem) => void;
  onDeleteSession: (item: SessionHistoryItem) => void;
  onAdjustAgendaDuration?: (event: AgendaEvent, deltaMins: number) => void;
  onShiftAgendaDay?: (event: AgendaEvent, dayDelta: number) => void;
  onDuplicateAgenda?: (event: AgendaEvent) => void;
  onConvertAgendaToSession?: (event: AgendaEvent) => void;
  onFocusAgenda?: (event: AgendaEvent) => void;
  onEditAgenda?: (event: AgendaEvent) => void;
  onDeleteAgenda?: (event: AgendaEvent) => void;
  onDuplicateExternalAsSession?: (event: ExternalCalendarEvent) => void;
  onCopyExternalAsAgenda?: (event: ExternalCalendarEvent) => void;
  onFocusExternal?: (event: ExternalCalendarEvent) => void;
}

export function TimelineContextMenu({
  menu,
  onClose,
  onAdjustSessionDuration,
  onShiftSessionDay,
  onDuplicateSession,
  onStartSplitSession,
  mergePrevCandidate,
  mergeNextCandidate,
  onMergeSession,
  onEditSession,
  onDeleteSession,
  onAdjustAgendaDuration,
  onShiftAgendaDay,
  onDuplicateAgenda,
  onConvertAgendaToSession,
  onFocusAgenda,
  onEditAgenda,
  onDeleteAgenda,
  onDuplicateExternalAsSession,
  onCopyExternalAsAgenda,
  onFocusExternal,
}: TimelineContextMenuProps) {
  const categories = usePomodorumStore((s) => s.categories);
  const tasks = usePomodorumStore((s) => s.tasks);
  const updateSession = usePomodorumStore((s) => s.updateSession);
  const { t } = useI18n();
  const menuRef = useRef<HTMLDivElement | null>(null);

  useDismiss(true, onClose, menuRef);

  const vw = typeof window !== "undefined" ? window.innerWidth : 1200;
  const vh = typeof window !== "undefined" ? window.innerHeight : 800;
  const left = Math.max(8, Math.min(vw - 260, menu.x));
  const top = Math.max(8, Math.min(vh - 340, menu.y));

  return (
    <div
      ref={menuRef}
      role="menu"
      aria-label={t("calendar.contextMenu")}
      data-testid="timeline-context-menu"
      className="fixed z-50 w-62 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]/95 p-2 text-xs text-[var(--text-primary)] shadow-2xl backdrop-blur-md"
      style={{ left: `${left}px`, top: `${top}px` }}
    >
      {menu.target.kind === "session" && (() => {
        const { item } = menu.target;
        const s = item.session;
        const isFocus = s.kind === "focus";
        return (
          <div className="space-y-2">
            <div>
              <div className="px-1.5 text-[10px] font-semibold tracking-wider text-[var(--text-secondary)] uppercase">
                {t("calendar.quickDuration")}
              </div>
              <div className="mt-1 grid grid-cols-3 gap-1">
                {([-5, 5, 15] as const).map((delta) => (
                  <button
                    key={delta}
                    type="button"
                    role="menuitem"
                    onClick={() => {
                      onAdjustSessionDuration(item, delta);
                      onClose();
                    }}
                    className="tabular-nums rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] py-1 text-[11px] font-medium hover:border-[var(--accent-focus)]"
                  >
                    {delta > 0 ? `+${delta}m` : `${delta}m`}
                  </button>
                ))}
              </div>
            </div>

            {isFocus && (
              <>
                <div>
                  <div className="px-1.5 text-[10px] font-semibold tracking-wider text-[var(--text-secondary)] uppercase">
                    {t("calendar.quickRating")}
                  </div>
                  <div className="mt-1 grid grid-cols-3 gap-1">
                    {(["focused", "neutral", "distracted"] as const).map(
                      (r: FocusRating) => (
                        <button
                          key={r}
                          type="button"
                          role="menuitem"
                          aria-label={t(`rating.${r}`)}
                          onClick={() => {
                            void updateSession({
                              session_id: s.id,
                              category_id: s.category_id,
                              task_id: s.task_id ?? null,
                              intention: s.intention,
                              notes: s.notes,
                              rating: s.focus_rating === r ? null : r,
                            });
                            onClose();
                          }}
                          className={`flex items-center justify-center rounded-lg border py-1.5 transition ${
                            s.focus_rating === r
                              ? "border-[var(--accent-focus)] bg-[var(--bg-elevated)]"
                              : "border-[var(--border-subtle)] hover:bg-[var(--bg-elevated)]"
                          }`}
                        >
                          <FocusRatingIcon rating={r} className="h-4 w-4" />
                        </button>
                      ),
                    )}
                  </div>
                </div>

                {categories.length > 0 && (
                  <div>
                    <div className="px-1.5 text-[10px] font-semibold tracking-wider text-[var(--text-secondary)] uppercase">
                      {t("calendar.quickCategory")}
                    </div>
                    <div className="mt-1 flex flex-wrap gap-1.5 px-1">
                      {categories.map((cat) => (
                        <button
                          key={cat.id}
                          type="button"
                          role="menuitem"
                          title={cat.name}
                          aria-label={cat.name}
                          onClick={() => {
                            void updateSession({
                              session_id: s.id,
                              category_id: cat.id,
                              task_id: s.task_id ?? null,
                              intention: s.intention,
                              notes: s.notes,
                              rating: s.focus_rating,
                            });
                            onClose();
                          }}
                          className={`h-5 w-5 rounded-full border-2 transition ${
                            s.category_id === cat.id
                              ? "scale-110 border-white"
                              : "border-transparent opacity-80 hover:opacity-100"
                          }`}
                          style={{ backgroundColor: cat.color_hex }}
                        />
                      ))}
                    </div>
                  </div>
                )}

                {tasks.length > 0 && (
                  <div>
                    <div className="px-1.5 text-[10px] font-semibold tracking-wider text-[var(--text-secondary)] uppercase">
                      {t("calendar.quickTask")}
                    </div>
                    <SessionSelect
                      value={s.task_id ?? ""}
                      onChange={(nextTaskId) => {
                        void updateSession({
                          session_id: s.id,
                          category_id: s.category_id,
                          task_id: nextTaskId || null,
                          intention: s.intention,
                          notes: s.notes,
                          rating: s.focus_rating,
                        });
                        onClose();
                      }}
                      ariaLabel={t("calendar.quickTask")}
                      align="left"
                      className="mt-1 w-full"
                      buttonClassName="min-h-[30px] w-full bg-[var(--bg-elevated)] px-2 text-[11px]"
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
                )}
              </>
            )}

            <div className="grid grid-cols-2 gap-1 border-t border-[var(--border-subtle)] pt-1.5">
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  onShiftSessionDay(item, -1);
                  onClose();
                }}
                className="rounded-lg px-2 py-1 text-left text-[11px] hover:bg-[var(--bg-elevated)]"
              >
                ← {t("calendar.yesterday")}
              </button>
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  onShiftSessionDay(item, 1);
                  onClose();
                }}
                className="rounded-lg px-2 py-1 text-right text-[11px] hover:bg-[var(--bg-elevated)]"
              >
                {t("calendar.tomorrow")} →
              </button>
            </div>

            <div className="space-y-0.5 border-t border-[var(--border-subtle)] pt-1.5">
              {onStartSplitSession &&
                (s.ended_at_ms ??
                  s.started_at_ms +
                    (s.actual_duration_ms || s.planned_duration_ms)) -
                  s.started_at_ms >=
                  120_000 && (
                  <button
                    type="button"
                    role="menuitem"
                    onClick={() => {
                      onStartSplitSession(item);
                      onClose();
                    }}
                    className="flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left hover:bg-[var(--bg-elevated)]"
                  >
                    <Scissors className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
                    <span>{t("calendar.splitSession")}</span>
                  </button>
                )}
              {onMergeSession && mergePrevCandidate && (
                <button
                  type="button"
                  role="menuitem"
                  title={mergePrevCandidate.session.intention || undefined}
                  onClick={() => {
                    onMergeSession(mergePrevCandidate, item);
                    onClose();
                  }}
                  className="flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left hover:bg-[var(--bg-elevated)]"
                >
                  <GitMerge className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
                  <span className="truncate">
                    {t("calendar.mergeWithPrev", {
                      time: (() => {
                        const cs = mergePrevCandidate.session;
                        const d = new Date(cs.started_at_ms);
                        const durMins = Math.max(
                          1,
                          Math.round(
                            (cs.actual_duration_ms || cs.planned_duration_ms) /
                              60_000,
                          ),
                        );
                        return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")} · ${formatDurationShort(durMins)}`;
                      })(),
                    })}
                  </span>
                </button>
              )}
              {onMergeSession && mergeNextCandidate && (
                <button
                  type="button"
                  role="menuitem"
                  title={mergeNextCandidate.session.intention || undefined}
                  onClick={() => {
                    onMergeSession(item, mergeNextCandidate);
                    onClose();
                  }}
                  className="flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left hover:bg-[var(--bg-elevated)]"
                >
                  <GitMerge className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
                  <span className="truncate">
                    {t("calendar.mergeWithNext", {
                      time: (() => {
                        const cs = mergeNextCandidate.session;
                        const d = new Date(cs.started_at_ms);
                        const durMins = Math.max(
                          1,
                          Math.round(
                            (cs.actual_duration_ms || cs.planned_duration_ms) /
                              60_000,
                          ),
                        );
                        return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")} · ${formatDurationShort(durMins)}`;
                      })(),
                    })}
                  </span>
                </button>
              )}
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  onDuplicateSession(item);
                  onClose();
                }}
                className="flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left hover:bg-[var(--bg-elevated)]"
              >
                <Copy className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
                <span>{t("calendar.duplicate")}</span>
              </button>
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  onEditSession(item);
                  onClose();
                }}
                className="flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left hover:bg-[var(--bg-elevated)]"
              >
                <Pencil className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
                <span>{t("editSession.title")}</span>
              </button>
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  onDeleteSession(item);
                  onClose();
                }}
                className="flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left text-[var(--accent-focus)] hover:bg-[var(--accent-focus)]/10"
              >
                <Trash2 className="h-3.5 w-3.5" />
                <span>{t("editSession.delete")}</span>
              </button>
            </div>
          </div>
        );
      })()}

      {menu.target.kind === "agenda" && (() => {
        const { event } = menu.target;
        return (
          <div className="space-y-2">
            <div>
              <div className="px-1.5 text-[10px] font-semibold tracking-wider text-[var(--text-secondary)] uppercase">
                {t("calendar.quickDuration")}
              </div>
              <div className="mt-1 grid grid-cols-3 gap-1">
                {([-5, 5, 15] as const).map((delta) => (
                  <button
                    key={delta}
                    type="button"
                    role="menuitem"
                    onClick={() => {
                      onAdjustAgendaDuration?.(event, delta);
                      onClose();
                    }}
                    className="tabular-nums rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] py-1 text-[11px] font-medium hover:border-[var(--accent-focus)]"
                  >
                    {delta > 0 ? `+${delta}m` : `${delta}m`}
                  </button>
                ))}
              </div>
            </div>

            <div className="grid grid-cols-2 gap-1 border-t border-[var(--border-subtle)] pt-1.5">
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  onShiftAgendaDay?.(event, -1);
                  onClose();
                }}
                className="rounded-lg px-2 py-1 text-left text-[11px] hover:bg-[var(--bg-elevated)]"
              >
                ← {t("calendar.yesterday")}
              </button>
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  onShiftAgendaDay?.(event, 1);
                  onClose();
                }}
                className="rounded-lg px-2 py-1 text-right text-[11px] hover:bg-[var(--bg-elevated)]"
              >
                {t("calendar.tomorrow")} →
              </button>
            </div>

            <div className="space-y-0.5 border-t border-[var(--border-subtle)] pt-1.5">
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  onFocusAgenda?.(event);
                  onClose();
                }}
                className="flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left font-medium text-[var(--accent-focus)] hover:bg-[var(--bg-elevated)]"
              >
                <Play className="h-3.5 w-3.5 fill-current" />
                <span>{t("calendar.focusEvent")}</span>
              </button>
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  onConvertAgendaToSession?.(event);
                  onClose();
                }}
                className="flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left hover:bg-[var(--bg-elevated)]"
              >
                <CalendarPlus className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
                <span>{t("calendar.convertToSession")}</span>
              </button>
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  onDuplicateAgenda?.(event);
                  onClose();
                }}
                className="flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left hover:bg-[var(--bg-elevated)]"
              >
                <Copy className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
                <span>{t("calendar.duplicate")}</span>
              </button>
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  onEditAgenda?.(event);
                  onClose();
                }}
                className="flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left hover:bg-[var(--bg-elevated)]"
              >
                <Pencil className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
                <span>{t("agenda.editEvent")}</span>
              </button>
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  onDeleteAgenda?.(event);
                  onClose();
                }}
                className="flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left text-[var(--accent-focus)] hover:bg-[var(--accent-focus)]/10"
              >
                <Trash2 className="h-3.5 w-3.5" />
                <span>{t("agenda.delete")}</span>
              </button>
            </div>
          </div>
        );
      })()}

      {menu.target.kind === "external" && (() => {
        const { event } = menu.target;
        return (
          <div className="space-y-1">
            <div className="px-2 py-1 text-[10px] font-medium text-[var(--text-secondary)]">
              {t("calendar.readOnlyExternal")}
            </div>
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                onFocusExternal?.(event);
                onClose();
              }}
              className="flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left font-medium text-[var(--accent-focus)] hover:bg-[var(--bg-elevated)]"
            >
              <Play className="h-3.5 w-3.5 fill-current" />
              <span>{t("calendar.focusEvent")}</span>
            </button>
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                onDuplicateExternalAsSession?.(event);
                onClose();
              }}
              className="flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left hover:bg-[var(--bg-elevated)]"
            >
              <CalendarPlus className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
              <span>{t("calendar.convertToSession")}</span>
            </button>
            <button
              type="button"
              role="menuitem"
              onClick={() => {
                onCopyExternalAsAgenda?.(event);
                onClose();
              }}
              className="flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left hover:bg-[var(--bg-elevated)]"
            >
              <Copy className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
              <span>{t("calendar.copyAsLocalEvent")}</span>
            </button>
          </div>
        );
      })()}
    </div>
  );
}
