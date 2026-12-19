import { useEffect, useState, type FormEvent } from "react";
import { X } from "lucide-react";

import { useI18n } from "../lib/i18n";
import { CATEGORY_SWATCHES, type AgendaEvent } from "../lib/types";
import {
  formatLocalIsoDate,
  usePomodorumStore,
} from "../store/usePomodorumStore";
import { SessionSelect } from "./SessionSelect";

interface AgendaEventModalProps {
  dayStartMs: number;
  initialEvent: AgendaEvent | null;
  initialStartHm?: string;
  initialEndHm?: string;
  onClose: () => void;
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

export function AgendaEventModal({
  dayStartMs,
  initialEvent,
  initialStartHm = "10:00",
  initialEndHm = "11:00",
  onClose,
}: AgendaEventModalProps) {
  const categories = usePomodorumStore((s) => s.categories);
  const tasks = usePomodorumStore((s) => s.tasks);
  const saveAgendaEvent = usePomodorumStore((s) => s.saveAgendaEvent);
  const { t } = useI18n();

  const [title, setTitle] = useState(initialEvent?.title ?? "");
  const [date, setDate] = useState(
    initialEvent
      ? formatLocalIsoDate(initialEvent.starts_at_ms)
      : formatLocalIsoDate(dayStartMs),
  );
  const [startHm, setStartHm] = useState(
    initialEvent ? formatHm(initialEvent.starts_at_ms) : initialStartHm,
  );
  const [endHm, setEndHm] = useState(
    initialEvent ? formatHm(initialEvent.ends_at_ms) : initialEndHm,
  );
  const [allDay, setAllDay] = useState(initialEvent?.all_day ?? false);
  const [location, setLocation] = useState(initialEvent?.location ?? "");
  const [meetingUrl, setMeetingUrl] = useState(
    initialEvent?.meeting_url ?? "",
  );
  const [description, setDescription] = useState(
    initialEvent?.description ?? "",
  );
  const [categoryId, setCategoryId] = useState<string | null>(
    initialEvent?.category_id ?? categories[0]?.id ?? null,
  );
  const [linkedTaskId, setLinkedTaskId] = useState<string | null>(
    initialEvent?.linked_task_id ?? null,
  );
  const [colorHex, setColorHex] = useState<string>(
    initialEvent?.color_hex ??
      categories[0]?.color_hex ??
      CATEGORY_SWATCHES[3],
  );
  const [reminderPreset, setReminderPreset] = useState(() => {
    if (!initialEvent || initialEvent.reminder_offsets_mins === null) {
      return "default";
    }
    if (initialEvent.reminder_offsets_mins.length === 0) return "none";
    return initialEvent.reminder_offsets_mins.join(",");
  });

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose]);

  const activeTasks = tasks.filter(
    (tw) =>
      tw.task.deleted_at_ms === null &&
      (tw.task.status === "todo" || tw.task.status === "in_progress"),
  );

  const parseOffsets = (preset: string): number[] | null => {
    if (preset === "default") return null;
    if (preset === "none") return [];
    return preset
      .split(",")
      .map((s) => Number(s.trim()))
      .filter((n) => Number.isFinite(n) && n >= 0);
  };

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    if (!title.trim()) return;
    const startsAt = allDay
      ? combineIsoAndTime(date, "00:00")
      : combineIsoAndTime(date, startHm);
    const endsAt = allDay
      ? combineIsoAndTime(date, "23:59")
      : combineIsoAndTime(date, endHm);
    const safeEnd = endsAt > startsAt ? endsAt : startsAt + 30 * 60_000;

    await saveAgendaEvent({
      id: initialEvent?.id ?? null,
      title: title.trim(),
      description: description.trim(),
      location: location.trim(),
      meeting_url: meetingUrl.trim() || null,
      category_id: categoryId,
      linked_task_id: linkedTaskId,
      starts_at_ms: startsAt,
      ends_at_ms: safeEnd,
      all_day: allDay,
      color_hex: colorHex,
      reminder_offsets_mins: parseOffsets(reminderPreset),
    });
    onClose();
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 px-4 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-label={
        initialEvent ? t("agenda.editEvent") : t("agenda.newEvent")
      }
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <form
        onSubmit={(e) => void handleSubmit(e)}
        className="w-full max-w-md space-y-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-5 shadow-2xl"
      >
        <div className="flex items-center justify-between">
          <h2 className="text-base font-semibold text-[var(--text-primary)]">
            {initialEvent ? t("agenda.editEvent") : t("agenda.newEvent")}
          </h2>
          <button
            type="button"
            onClick={onClose}
            aria-label={t("common.close")}
            className="rounded-lg p-1 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <input
          type="text"
          value={title}
          onChange={(e) => setTitle(e.target.value)}
          placeholder={t("agenda.eventTitle")}
          aria-label={t("agenda.eventTitle")}
          className="h-9 w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-sm text-[var(--text-primary)] outline-none focus:border-[var(--accent-focus)]"
        />

        <div className="grid grid-cols-2 gap-2">
          <label className="flex flex-col gap-1 text-[11px] text-[var(--text-secondary)]">
            <span>{t("agenda.eventDate")}</span>
            <input
              type="date"
              value={date}
              onChange={(e) => setDate(e.target.value)}
              aria-label={t("agenda.eventDate")}
              className="tabular-nums h-9 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 text-xs text-[var(--text-primary)]"
            />
          </label>
          <label className="flex items-center gap-2 pt-5 text-xs text-[var(--text-primary)]">
            <input
              type="checkbox"
              checked={allDay}
              onChange={(e) => setAllDay(e.target.checked)}
              className="h-3.5 w-3.5 accent-[var(--accent-focus)]"
            />
            <span>{t("agenda.eventAllDay")}</span>
          </label>
        </div>

        <div className="grid grid-cols-2 gap-2">
          <label className="flex flex-col gap-1 text-[11px] text-[var(--text-secondary)]">
            <span>{t("agenda.eventStart")}</span>
            <input
              type="time"
              disabled={allDay}
              value={startHm}
              onChange={(e) => setStartHm(e.target.value)}
              className="tabular-nums h-9 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 text-xs text-[var(--text-primary)] disabled:opacity-40"
            />
          </label>
          <label className="flex flex-col gap-1 text-[11px] text-[var(--text-secondary)]">
            <span>{t("agenda.eventEnd")}</span>
            <input
              type="time"
              disabled={allDay}
              value={endHm}
              onChange={(e) => setEndHm(e.target.value)}
              className="tabular-nums h-9 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 text-xs text-[var(--text-primary)] disabled:opacity-40"
            />
          </label>
        </div>

        <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
          <input
            type="text"
            value={location}
            onChange={(e) => setLocation(e.target.value)}
            placeholder={t("agenda.eventLocation")}
            className="h-9 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-xs text-[var(--text-primary)] outline-none"
          />
          <input
            type="url"
            value={meetingUrl}
            onChange={(e) => setMeetingUrl(e.target.value)}
            placeholder={t("agenda.eventUrl")}
            className="h-9 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-xs text-[var(--text-primary)] outline-none"
          />
        </div>

        <textarea
          rows={2}
          value={description}
          onChange={(e) => setDescription(e.target.value)}
          placeholder={t("agenda.eventNotes")}
          aria-label={t("agenda.eventNotes")}
          className="w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-2 text-xs text-[var(--text-primary)] outline-none focus:border-[var(--accent-focus)]"
        />

        <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
          <SessionSelect
            ariaLabel={t("nav.categories")}
            value={categoryId ?? "__none__"}
            onChange={(val) => {
              const next = val === "__none__" ? null : val;
              setCategoryId(next);
              const cat = categories.find((c) => c.id === next);
              if (cat) setColorHex(cat.color_hex);
            }}
            buttonClassName="h-9 w-full bg-[var(--bg-elevated)] px-2.5 text-xs"
            options={[
              { value: "__none__", label: "—" },
              ...categories.map((c) => ({
                value: c.id,
                label: c.name,
                colorHex: c.color_hex,
              })),
            ]}
          />
          <SessionSelect
            ariaLabel={t("agenda.eventLinkedTask")}
            value={linkedTaskId ?? "__none__"}
            onChange={(val) => setLinkedTaskId(val === "__none__" ? null : val)}
            buttonClassName="h-9 w-full bg-[var(--bg-elevated)] px-2.5 text-xs"
            options={[
              { value: "__none__", label: t("agenda.eventLinkedTask") },
              ...activeTasks.map((tw) => ({
                value: tw.task.id,
                label: tw.task.title,
              })),
            ]}
          />
          <SessionSelect
            ariaLabel={t("agenda.eventReminder")}
            value={reminderPreset}
            onChange={setReminderPreset}
            buttonClassName="h-9 w-full bg-[var(--bg-elevated)] px-2.5 text-xs"
            options={[
              { value: "default", label: "Default (15, 5m)" },
              { value: "15,5", label: "15m & 5m" },
              { value: "10", label: "10m" },
              { value: "30,10", label: "30m & 10m" },
              { value: "none", label: "Off" },
            ]}
          />
        </div>

        <div className="flex justify-end gap-2 pt-1">
          <button
            type="button"
            onClick={onClose}
            className="h-9 rounded-xl px-3 text-xs font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
          >
            {t("agenda.cancel")}
          </button>
          <button
            type="submit"
            className="h-9 rounded-xl bg-[var(--accent-focus)] px-4 text-xs font-semibold text-white hover:brightness-110"
          >
            {t("agenda.save")}
          </button>
        </div>
      </form>
    </div>
  );
}
