import { useEffect, useState, type FormEvent } from "react";
import {
  AlertTriangle,
  Bell,
  Calendar as CalendarIcon,
  CalendarPlus,
  CheckCircle2,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Clock,
  ExternalLink,
  FileUp,
  ListTodo,
  MapPin,
  Pencil,
  PinOff,
  Play,
  Plus,
  RotateCcw,
  Sparkles,
  Sun,
  Sunset,
  Trash2,
  X,
} from "lucide-react";

import { useI18n } from "../lib/i18n";
import {
  CATEGORY_SWATCHES,
  type AgendaEvent,
  type AgendaItem,
  type AgendaItemKind,
  type TaskPriority,
} from "../lib/types";
import {
  formatLocalIsoDate,
  usePomodorumStore,
} from "../store/usePomodorumStore";
import { DailyRitualModal, type RitualMode } from "./DailyRitualModal";
import { SessionSelect } from "./SessionSelect";

function shiftIsoDate(isoDate: string, deltaDays: number): string {
  const [y, m, d] = isoDate.split("-").map(Number);
  const dt = new Date(y, (m || 1) - 1, (d || 1) + deltaDays);
  return formatLocalIsoDate(dt.getTime());
}

function combineIsoAndTime(isoDate: string, hhmm: string): number {
  const [y, m, d] = isoDate.split("-").map(Number);
  const [hh, mm] = hhmm.split(":").map(Number);
  return new Date(y, (m || 1) - 1, d || 1, hh || 0, mm || 0, 0, 0).getTime();
}

function formatHm(ms: number): string {
  const d = new Date(ms);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

function formatDurationHm(totalMins: number): string {
  const h = Math.floor(totalMins / 60);
  const m = totalMins % 60;
  if (h === 0) return `${m}m`;
  if (m === 0) return `${h}h`;
  return `${h}h ${m}m`;
}

export function AgendaView() {
  const selectedAgendaDate = usePomodorumStore((s) => s.selectedAgendaDate);
  const setSelectedAgendaDate = usePomodorumStore(
    (s) => s.setSelectedAgendaDate,
  );
  const agendaItems = usePomodorumStore((s) => s.agendaItems);
  const agendaEvents = usePomodorumStore((s) => s.agendaEvents);
  const agendaExternalEvents = usePomodorumStore(
    (s) => s.agendaExternalEvents,
  );
  const timeBudget = usePomodorumStore((s) => s.timeBudget);
  const categories = usePomodorumStore((s) => s.categories);
  const tasks = usePomodorumStore((s) => s.tasks);

  const captureAgendaItem = usePomodorumStore((s) => s.captureAgendaItem);
  const updateAgendaItem = usePomodorumStore((s) => s.updateAgendaItem);
  const snoozeAgendaItem = usePomodorumStore((s) => s.snoozeAgendaItem);
  const dismissAgendaItem = usePomodorumStore((s) => s.dismissAgendaItem);
  const deleteAgendaItem = usePomodorumStore((s) => s.deleteAgendaItem);
  const promoteAgendaItemToTask = usePomodorumStore(
    (s) => s.promoteAgendaItemToTask,
  );
  const promoteAgendaItemToEvent = usePomodorumStore(
    (s) => s.promoteAgendaItemToEvent,
  );
  const saveAgendaEvent = usePomodorumStore((s) => s.saveAgendaEvent);
  const deleteAgendaEvent = usePomodorumStore((s) => s.deleteAgendaEvent);
  const pinTaskForDate = usePomodorumStore((s) => s.pinTaskForDate);
  const setImportPlanModalOpen = usePomodorumStore(
    (s) => s.setImportPlanModalOpen,
  );
  const requestedRitualMode = usePomodorumStore((s) => s.requestedRitualMode);
  const requestRitual = usePomodorumStore((s) => s.requestRitual);
  const focusOnTask = usePomodorumStore((s) => s.focusOnTask);
  const focusOnAgendaEvent = usePomodorumStore((s) => s.focusOnAgendaEvent);
  const focusOnExternalEvent = usePomodorumStore(
    (s) => s.focusOnExternalEvent,
  );

  const { locale, t } = useI18n();
  const todayIso = formatLocalIsoDate(Date.now());
  const tomorrowIso = shiftIsoDate(selectedAgendaDate, 1);

  const [rawText, setRawText] = useState("");
  const [captureKind, setCaptureKind] = useState<AgendaItemKind>("task_draft");
  const [showProcessed, setShowProcessed] = useState(false);
  const [ritualMode, setRitualMode] = useState<RitualMode | null>(null);

  useEffect(() => {
    if (requestedRitualMode) {
      setRitualMode(requestedRitualMode);
      requestRitual(null);
    }
  }, [requestRitual, requestedRitualMode]);

  // Estado para edición inline de captura en caliente
  const [editingItemId, setEditingItemId] = useState<string | null>(null);
  const [editItemText, setEditItemText] = useState("");
  const [editItemNotes, setEditItemNotes] = useState("");
  const [editItemKind, setEditItemKind] = useState<AgendaItemKind>("task_draft");
  const [editItemDate, setEditItemDate] = useState(selectedAgendaDate);

  // Estado para triaje inline -> To-Do
  const [todoDraftItemId, setTodoDraftItemId] = useState<string | null>(null);
  const [todoCategoryId, setTodoCategoryId] = useState<string | null>(null);
  const [todoPriority, setTodoPriority] = useState<TaskPriority>("medium");
  const [todoEstMins, setTodoEstMins] = useState("25");
  const [todoDueDate, setTodoDueDate] = useState("");
  const [todoPinToday, setTodoPinToday] = useState(true);
  const [todoRecurrence, setTodoRecurrence] = useState<"none" | "daily" | "weekdays">("none");

  // Estado para triaje inline -> Evento o creación/edición de evento propio
  const [eventPromoteItemId, setEventPromoteItemId] = useState<string | null>(
    null,
  );
  const [eventFormOpen, setEventFormOpen] = useState(false);
  const [editingEventId, setEditingEventId] = useState<string | null>(null);
  const [evTitle, setEvTitle] = useState("");
  const [evDate, setEvDate] = useState(selectedAgendaDate);
  const [evDescription, setEvDescription] = useState("");
  const [evStart, setEvStart] = useState("10:00");
  const [evEnd, setEvEnd] = useState("11:00");
  const [evLocation, setEvLocation] = useState("");
  const [evUrl, setEvUrl] = useState("");
  const [evCategoryId, setEvCategoryId] = useState<string | null>(null);
  const [evLinkedTaskId, setEvLinkedTaskId] = useState<string | null>(null);
  const [evColor, setEvColor] = useState<string>(CATEGORY_SWATCHES[3]);
  const [evAllDay, setEvAllDay] = useState(false);
  const [evReminderPreset, setEvReminderPreset] = useState("default");

  const carryoverItems = agendaItems.filter(
    (i) => i.triage_status === "pending" && i.agenda_date < selectedAgendaDate,
  );
  const todayPendingItems = agendaItems.filter(
    (i) =>
      i.triage_status === "pending" && i.agenda_date === selectedAgendaDate,
  );
  const processedItems = agendaItems.filter(
    (i) => i.triage_status !== "pending",
  );

  const pinnedTasks = tasks.filter(
    (tw) =>
      tw.task.deleted_at_ms === null &&
      (tw.task.status === "todo" || tw.task.status === "in_progress") &&
      tw.task.pinned_for_date === selectedAgendaDate,
  );

  const activeTasksForSelect = tasks.filter(
    (tw) =>
      tw.task.deleted_at_ms === null &&
      (tw.task.status === "todo" || tw.task.status === "in_progress"),
  );

  const externalVisible = agendaExternalEvents.filter(
    (e) => !e.is_pomodorum_export,
  );

  const dateLabel =
    selectedAgendaDate === todayIso
      ? t("agenda.today")
      : new Date(
          combineIsoAndTime(selectedAgendaDate, "12:00"),
        ).toLocaleDateString(locale, {
          weekday: "short",
          day: "numeric",
          month: "short",
        });

  const handleCapture = async (e: FormEvent) => {
    e.preventDefault();
    if (!rawText.trim()) return;
    await captureAgendaItem({
      agenda_date: selectedAgendaDate,
      raw_text: rawText.trim(),
      notes: "",
      kind: captureKind,
    });
    setRawText("");
  };

  const openTodoTriage = (item: AgendaItem) => {
    setEditingItemId(null);
    setEventPromoteItemId(null);
    setTodoDraftItemId(item.id);
    setTodoCategoryId(categories[0]?.id ?? null);
    setTodoPriority("medium");
    setTodoEstMins("25");
    setTodoDueDate("");
    setTodoPinToday(true);
    setTodoRecurrence("none");
  };

  const openEditItem = (item: AgendaItem) => {
    setTodoDraftItemId(null);
    setEventPromoteItemId(null);
    setEditingItemId(item.id);
    setEditItemText(item.raw_text);
    setEditItemNotes(item.notes);
    setEditItemKind(item.kind);
    setEditItemDate(item.agenda_date);
  };

  const submitEditItem = async (e: FormEvent, itemId: string) => {
    e.preventDefault();
    if (!editItemText.trim()) return;
    await updateAgendaItem({
      id: itemId,
      agenda_date: editItemDate,
      raw_text: editItemText.trim(),
      notes: editItemNotes.trim(),
      kind: editItemKind,
    });
    setEditingItemId(null);
  };

  const submitTodoTriage = async (e: FormEvent, itemId: string) => {
    e.preventDefault();
    const est = Number(todoEstMins);
    const dueMs = todoDueDate
      ? combineIsoAndTime(todoDueDate, "12:00")
      : null;
    await promoteAgendaItemToTask({
      item_id: itemId,
      category_id: todoCategoryId,
      priority: todoPriority,
      estimated_mins: Number.isFinite(est) && est > 0 ? est : null,
      due_at_ms: dueMs,
      pinned_for_date: todoPinToday ? selectedAgendaDate : null,
      recurrence_rule:
        todoRecurrence === "none" ? null : { kind: todoRecurrence },
    });
    setTodoDraftItemId(null);
  };

  const resetEventDraft = (
    prefillTitle = "",
    targetItemId: string | null = null,
    prefillNotes = "",
  ) => {
    setEditingItemId(null);
    setTodoDraftItemId(null);
    setEventPromoteItemId(targetItemId);
    setEditingEventId(null);
    setEvTitle(prefillTitle);
    setEvDate(selectedAgendaDate);
    setEvDescription(prefillNotes);
    setEvStart("10:00");
    setEvEnd("11:00");
    setEvLocation("");
    setEvUrl("");
    setEvCategoryId(categories[0]?.id ?? null);
    setEvLinkedTaskId(null);
    setEvColor(categories[0]?.color_hex ?? CATEGORY_SWATCHES[3]);
    setEvAllDay(false);
    setEvReminderPreset("default");
  };

  const openEditEvent = (ev: AgendaEvent) => {
    setEventPromoteItemId(null);
    setEventFormOpen(true);
    setEditingEventId(ev.id);
    setEvTitle(ev.title);
    setEvDate(formatLocalIsoDate(ev.starts_at_ms));
    setEvDescription(ev.description);
    setEvStart(formatHm(ev.starts_at_ms));
    setEvEnd(formatHm(ev.ends_at_ms));
    setEvLocation(ev.location);
    setEvUrl(ev.meeting_url ?? "");
    setEvCategoryId(ev.category_id);
    setEvLinkedTaskId(ev.linked_task_id);
    setEvColor(ev.color_hex);
    setEvAllDay(ev.all_day);
    if (ev.reminder_offsets_mins === null) {
      setEvReminderPreset("default");
    } else if (ev.reminder_offsets_mins.length === 0) {
      setEvReminderPreset("none");
    } else {
      setEvReminderPreset(ev.reminder_offsets_mins.join(","));
    }
  };

  const parseOffsets = (preset: string): number[] | null => {
    if (preset === "default") return null;
    if (preset === "none") return [];
    return preset
      .split(",")
      .map((s) => Number(s.trim()))
      .filter((n) => Number.isFinite(n) && n >= 0);
  };

  const submitEventForm = async (e: FormEvent) => {
    e.preventDefault();
    const targetDate = evDate || selectedAgendaDate;
    const startsAt = evAllDay
      ? combineIsoAndTime(targetDate, "00:00")
      : combineIsoAndTime(targetDate, evStart);
    const endsAt = evAllDay
      ? combineIsoAndTime(targetDate, "23:59")
      : combineIsoAndTime(targetDate, evEnd);
    const safeEnd = endsAt > startsAt ? endsAt : startsAt + 30 * 60_000;

    if (eventPromoteItemId) {
      await promoteAgendaItemToEvent({
        item_id: eventPromoteItemId,
        title: evTitle.trim() || null,
        description: evDescription.trim(),
        location: evLocation.trim(),
        meeting_url: evUrl.trim() || null,
        category_id: evCategoryId,
        linked_task_id: evLinkedTaskId,
        starts_at_ms: startsAt,
        ends_at_ms: safeEnd,
        all_day: evAllDay,
        color_hex: evColor,
        reminder_offsets_mins: parseOffsets(evReminderPreset),
      });
      setEventPromoteItemId(null);
      return;
    }

    if (!evTitle.trim()) return;
    await saveAgendaEvent({
      id: editingEventId,
      title: evTitle.trim(),
      description: evDescription.trim(),
      location: evLocation.trim(),
      meeting_url: evUrl.trim() || null,
      category_id: evCategoryId,
      linked_task_id: evLinkedTaskId,
      starts_at_ms: startsAt,
      ends_at_ms: safeEnd,
      all_day: evAllDay,
      color_hex: evColor,
      reminder_offsets_mins: parseOffsets(evReminderPreset),
    });
    setEventFormOpen(false);
    setEditingEventId(null);
  };

  const renderEventForm = (isInlinePromotion: boolean) => (
    <form
      onSubmit={(e) => void submitEventForm(e)}
      className="mt-2 space-y-2.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)]/70 p-3"
    >
      <div className="flex items-center justify-between">
        <span className="text-xs font-semibold text-[var(--text-primary)]">
          {isInlinePromotion
            ? t("agenda.toEvent")
            : editingEventId
              ? t("agenda.editEvent")
              : t("agenda.newEvent")}
        </span>
        <button
          type="button"
          onClick={() => {
            setEventPromoteItemId(null);
            setEventFormOpen(false);
            setEditingEventId(null);
          }}
          aria-label={t("agenda.cancel")}
          className="text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>

      <input
        type="text"
        value={evTitle}
        onChange={(e) => setEvTitle(e.target.value)}
        placeholder={t("agenda.eventTitle")}
        aria-label={t("agenda.eventTitle")}
        className="h-9 w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 text-xs text-[var(--text-primary)] outline-none focus:border-[var(--accent-focus)]"
      />

      <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
        <label className="flex flex-col gap-1 text-[11px] text-[var(--text-secondary)]">
          <span>{t("agenda.eventDate")}</span>
          <input
            type="date"
            value={evDate}
            onChange={(e) => setEvDate(e.target.value)}
            aria-label={t("agenda.eventDate")}
            className="tabular-nums h-8 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-xs text-[var(--text-primary)]"
          />
        </label>
        <label className="flex flex-col gap-1 text-[11px] text-[var(--text-secondary)]">
          <span>{t("agenda.eventStart")}</span>
          <input
            type="time"
            disabled={evAllDay}
            value={evStart}
            onChange={(e) => setEvStart(e.target.value)}
            className="tabular-nums h-8 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-xs text-[var(--text-primary)] disabled:opacity-40"
          />
        </label>
        <label className="flex flex-col gap-1 text-[11px] text-[var(--text-secondary)]">
          <span>{t("agenda.eventEnd")}</span>
          <input
            type="time"
            disabled={evAllDay}
            value={evEnd}
            onChange={(e) => setEvEnd(e.target.value)}
            className="tabular-nums h-8 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-xs text-[var(--text-primary)] disabled:opacity-40"
          />
        </label>
        <label className="flex items-center gap-2 pt-4 text-xs text-[var(--text-primary)]">
          <input
            type="checkbox"
            checked={evAllDay}
            onChange={(e) => setEvAllDay(e.target.checked)}
            className="h-3.5 w-3.5 accent-[var(--accent-focus)]"
          />
          <span>{t("agenda.eventAllDay")}</span>
        </label>
      </div>

      <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
        <input
          type="text"
          value={evLocation}
          onChange={(e) => setEvLocation(e.target.value)}
          placeholder={t("agenda.eventLocation")}
          className="h-8 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-xs text-[var(--text-primary)] outline-none"
        />
        <input
          type="url"
          value={evUrl}
          onChange={(e) => setEvUrl(e.target.value)}
          placeholder={t("agenda.eventUrl")}
          className="h-8 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-xs text-[var(--text-primary)] outline-none"
        />
      </div>

      <textarea
        rows={2}
        value={evDescription}
        onChange={(e) => setEvDescription(e.target.value)}
        placeholder={t("agenda.eventNotes")}
        aria-label={t("agenda.eventNotes")}
        className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-xs text-[var(--text-primary)] outline-none focus:border-[var(--accent-focus)]"
      />

      <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
        <SessionSelect
          ariaLabel={t("nav.categories")}
          value={evCategoryId ?? "__none__"}
          onChange={(val) => {
            const next = val === "__none__" ? null : val;
            setEvCategoryId(next);
            const cat = categories.find((c) => c.id === next);
            if (cat) setEvColor(cat.color_hex);
          }}
          buttonClassName="h-8 w-full bg-[var(--bg-surface)] px-2.5 text-xs"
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
          value={evLinkedTaskId ?? "__none__"}
          onChange={(val) => setEvLinkedTaskId(val === "__none__" ? null : val)}
          buttonClassName="h-8 w-full bg-[var(--bg-surface)] px-2.5 text-xs"
          options={[
            { value: "__none__", label: t("agenda.eventLinkedTask") },
            ...activeTasksForSelect.map((tw) => ({
              value: tw.task.id,
              label: tw.task.title,
            })),
          ]}
        />
        <SessionSelect
          ariaLabel={t("agenda.eventReminder")}
          value={evReminderPreset}
          onChange={setEvReminderPreset}
          buttonClassName="h-8 w-full bg-[var(--bg-surface)] px-2.5 text-xs"
          options={[
            { value: "default", label: "Default (15, 5m)" },
            { value: "15,5", label: "15m & 5m" },
            { value: "10", label: "10m" },
            { value: "30,10", label: "30m & 10m" },
            { value: "none", label: "Off" },
          ]}
        />
      </div>

      <div className="flex justify-end gap-2">
        <button
          type="submit"
          className="h-8 rounded-lg bg-[var(--accent-focus)] px-3 text-xs font-semibold text-white hover:brightness-110"
        >
          {t("agenda.save")}
        </button>
      </div>
    </form>
  );

  const renderAgendaItem = (item: AgendaItem, isCarryover: boolean) => {
    const isTodoOpen = todoDraftItemId === item.id;
    const isEventOpen = eventPromoteItemId === item.id;
    const isEditing = editingItemId === item.id;
    return (
      <div
        key={item.id}
        data-testid={isCarryover ? "agenda-carryover-item" : "agenda-pending-item"}
        className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3 transition hover:border-[var(--text-secondary)]/40"
      >
        <div className="flex items-start justify-between gap-2">
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-1.5">
              <span className="rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--text-secondary)]">
                {item.kind === "event_draft"
                  ? t("agenda.kindEvent")
                  : item.kind === "note"
                    ? t("agenda.kindNote")
                    : t("agenda.kindTask")}
              </span>
              {isCarryover && (
                <span className="tabular-nums rounded bg-[var(--accent-warn)]/15 px-1.5 py-0.5 text-[10px] font-medium text-[var(--accent-warn)]">
                  {item.agenda_date}
                </span>
              )}
            </div>
            <p className="mt-1 text-sm font-medium text-[var(--text-primary)]">
              {item.raw_text}
            </p>
            {item.notes && (
              <p className="mt-0.5 text-xs whitespace-pre-line text-[var(--text-secondary)]">
                {item.notes}
              </p>
            )}
          </div>
          <div className="flex items-center gap-0.5">
            <button
              type="button"
              onClick={() => openEditItem(item)}
              title={t("agenda.editItem")}
              aria-label={`${t("agenda.editItem")}: ${item.raw_text}`}
              className="rounded-lg p-1 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            >
              <Pencil className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={() => void deleteAgendaItem(item.id)}
              title={t("agenda.delete")}
              aria-label={t("agenda.delete")}
              className="rounded-lg p-1 text-[var(--text-secondary)] hover:text-[var(--accent-focus)]"
            >
              <Trash2 className="h-3.5 w-3.5" />
            </button>
          </div>
        </div>

        <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            onClick={() => openTodoTriage(item)}
            className="inline-flex h-7 items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 text-[11px] font-medium text-[var(--text-primary)] hover:border-[var(--accent-focus)]"
          >
            <ListTodo className="h-3 w-3 text-[var(--accent-focus)]" />
            {t("agenda.toTodo")}
          </button>
          <button
            type="button"
            onClick={() => {
              setEventFormOpen(false);
              resetEventDraft(item.raw_text, item.id, item.notes);
            }}
            className="inline-flex h-7 items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 text-[11px] font-medium text-[var(--text-primary)] hover:border-[var(--accent-focus)]"
          >
            <CalendarPlus className="h-3 w-3 text-[var(--accent-ok)]" />
            {t("agenda.toEvent")}
          </button>
          <button
            type="button"
            onClick={() => void snoozeAgendaItem(item.id, tomorrowIso)}
            className="inline-flex h-7 items-center gap-1 rounded-lg border border-[var(--border-subtle)] px-2 text-[11px] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
          >
            {t("agenda.tomorrow")}
          </button>
          <button
            type="button"
            onClick={() => void dismissAgendaItem(item.id)}
            className="inline-flex h-7 items-center gap-1 rounded-lg border border-[var(--border-subtle)] px-2 text-[11px] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
          >
            {t("agenda.dismiss")}
          </button>
        </div>

        {isEditing && (
          <form
            onSubmit={(e) => void submitEditItem(e, item.id)}
            className="mt-2.5 space-y-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)]/70 p-3"
          >
            <input
              type="text"
              value={editItemText}
              onChange={(e) => setEditItemText(e.target.value)}
              aria-label={t("agenda.editItem")}
              className="h-8 w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-xs text-[var(--text-primary)] outline-none focus:border-[var(--accent-focus)]"
            />
            <textarea
              rows={2}
              value={editItemNotes}
              onChange={(e) => setEditItemNotes(e.target.value)}
              placeholder={t("agenda.notesPlaceholder")}
              aria-label={t("agenda.notesPlaceholder")}
              className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-xs text-[var(--text-primary)] outline-none"
            />
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <SessionSelect<AgendaItemKind>
                  ariaLabel={t("agenda.kindTask")}
                  value={editItemKind}
                  onChange={setEditItemKind}
                  buttonClassName="h-8 min-w-[110px] bg-[var(--bg-surface)] px-2.5 text-xs"
                  options={[
                    { value: "task_draft", label: t("agenda.kindTask") },
                    { value: "event_draft", label: t("agenda.kindEvent") },
                    { value: "note", label: t("agenda.kindNote") },
                  ]}
                />
                <input
                  type="date"
                  value={editItemDate}
                  onChange={(e) => setEditItemDate(e.target.value)}
                  aria-label={t("agenda.eventDate")}
                  className="tabular-nums h-8 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-xs text-[var(--text-primary)]"
                />
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => setEditingItemId(null)}
                  className="h-7 rounded-lg px-2 text-xs text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                >
                  {t("agenda.cancel")}
                </button>
                <button
                  type="submit"
                  className="h-7 rounded-lg bg-[var(--accent-focus)] px-3 text-xs font-semibold text-white hover:brightness-110"
                >
                  {t("agenda.save")}
                </button>
              </div>
            </div>
          </form>
        )}

        {isTodoOpen && (
          <form
            onSubmit={(e) => void submitTodoTriage(e, item.id)}
            className="mt-2.5 space-y-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)]/70 p-3"
          >
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-4">
              <SessionSelect
                ariaLabel={t("nav.categories")}
                value={todoCategoryId ?? "__none__"}
                onChange={(val) =>
                  setTodoCategoryId(val === "__none__" ? null : val)
                }
                buttonClassName="h-8 w-full bg-[var(--bg-surface)] px-2.5 text-xs"
                options={[
                  { value: "__none__", label: "—" },
                  ...categories.map((c) => ({
                    value: c.id,
                    label: c.name,
                    colorHex: c.color_hex,
                  })),
                ]}
              />
              <SessionSelect<TaskPriority>
                ariaLabel="Priority"
                value={todoPriority}
                onChange={setTodoPriority}
                buttonClassName="h-8 w-full bg-[var(--bg-surface)] px-2.5 text-xs"
                options={[
                  { value: "high", label: "High" },
                  { value: "medium", label: "Medium" },
                  { value: "low", label: "Low" },
                ]}
              />
              <input
                type="number"
                min={5}
                max={480}
                value={todoEstMins}
                onChange={(e) => setTodoEstMins(e.target.value)}
                aria-label="Estimated minutes"
                className="tabular-nums h-8 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-xs text-[var(--text-primary)]"
              />
              <input
                type="date"
                value={todoDueDate}
                onChange={(e) => setTodoDueDate(e.target.value)}
                aria-label={t("agenda.dueDate")}
                title={t("agenda.dueDate")}
                className="tabular-nums h-8 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 text-xs text-[var(--text-primary)]"
              />
            </div>
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex flex-wrap items-center gap-3">
                <label className="flex items-center gap-1.5 text-xs text-[var(--text-primary)]">
                  <input
                    type="checkbox"
                    checked={todoPinToday}
                    onChange={(e) => setTodoPinToday(e.target.checked)}
                    className="h-3.5 w-3.5 accent-[var(--accent-focus)]"
                  />
                  <span>{t("agenda.pinToday")}</span>
                </label>
                <SessionSelect<"none" | "daily" | "weekdays">
                  ariaLabel={t("tasks.recurrenceLabel")}
                  value={todoRecurrence}
                  onChange={setTodoRecurrence}
                  buttonClassName="h-7 bg-[var(--bg-surface)] px-2 text-[11px]"
                  menuClassName="w-36"
                  options={[
                    { value: "none", label: t("tasks.recurrenceNone") },
                    { value: "daily", label: t("tasks.recurrenceDaily") },
                    { value: "weekdays", label: t("tasks.recurrenceWeekdays") },
                  ]}
                />
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => setTodoDraftItemId(null)}
                  className="h-7 rounded-lg px-2 text-xs text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                >
                  {t("agenda.cancel")}
                </button>
                <button
                  type="submit"
                  className="h-7 rounded-lg bg-[var(--accent-focus)] px-3 text-xs font-semibold text-white hover:brightness-110"
                >
                  {t("agenda.save")}
                </button>
              </div>
            </div>
          </form>
        )}

        {isEventOpen && renderEventForm(true)}
      </div>
    );
  };

  return (
    <div className="mx-auto flex min-h-full max-w-6xl flex-col gap-5 p-4 pb-8 md:p-6 lg:h-full lg:pb-6">
      {/* Cabecera: Navegador de fecha + Rituales */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <h1 className="text-lg font-semibold text-[var(--text-primary)]">
            {t("agenda.title")}
          </h1>
          <div className="ml-2 flex items-center gap-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-1">
            <button
              type="button"
              onClick={() =>
                void setSelectedAgendaDate(shiftIsoDate(selectedAgendaDate, -1))
              }
              aria-label={t("agenda.prevDay")}
              className="flex h-7 w-7 items-center justify-center rounded-lg text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
            >
              <ChevronLeft className="h-4 w-4" />
            </button>
            <button
              type="button"
              onClick={() => void setSelectedAgendaDate(todayIso)}
              className="tabular-nums h-7 rounded-lg px-2.5 text-xs font-semibold text-[var(--text-primary)] hover:bg-[var(--bg-elevated)]"
            >
              {dateLabel}
            </button>
            <button
              type="button"
              onClick={() =>
                void setSelectedAgendaDate(shiftIsoDate(selectedAgendaDate, 1))
              }
              aria-label={t("agenda.nextDay")}
              className="flex h-7 w-7 items-center justify-center rounded-lg text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
            >
              <ChevronRight className="h-4 w-4" />
            </button>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => setImportPlanModalOpen(true, "import")}
            title={t("plan.modalSubtitle")}
            className="inline-flex h-9 items-center gap-1.5 rounded-xl border border-[var(--accent-focus)]/40 bg-[var(--accent-focus)]/10 px-3 text-xs font-semibold text-[var(--accent-focus)] transition hover:bg-[var(--accent-focus)]/15"
          >
            <FileUp className="h-3.5 w-3.5" />
            {t("plan.openBtn")}
          </button>
          <button
            type="button"
            onClick={() => setRitualMode("startup")}
            className="inline-flex h-9 items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 text-xs font-medium text-[var(--text-primary)] hover:bg-[var(--bg-elevated)]"
          >
            <Sun className="h-3.5 w-3.5 text-[var(--accent-warn)]" />
            {t("agenda.startupBtn")}
          </button>
          <button
            type="button"
            onClick={() => setRitualMode("shutdown")}
            className="inline-flex h-9 items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 text-xs font-medium text-[var(--text-primary)] hover:bg-[var(--bg-elevated)]"
          >
            <Sunset className="h-3.5 w-3.5 text-[var(--accent-focus)]" />
            {t("agenda.shutdownBtn")}
          </button>
        </div>
      </div>

      {/* Time Budget Card */}
      {timeBudget && (
        <div
          data-testid="agenda-time-budget"
          className={`flex flex-wrap items-center justify-between gap-3 rounded-2xl border p-3.5 ${
            timeBudget.overload_mins > 0
              ? "border-[var(--accent-warn)]/50 bg-[var(--accent-warn)]/10"
              : "border-[var(--border-subtle)] bg-[var(--bg-surface)]"
          }`}
        >
          <div className="flex items-center gap-2.5">
            {timeBudget.overload_mins > 0 ? (
              <AlertTriangle className="h-4 w-4 shrink-0 text-[var(--accent-warn)]" />
            ) : (
              <Clock className="h-4 w-4 shrink-0 text-[var(--accent-ok)]" />
            )}
            <div>
              <div className="text-xs font-semibold text-[var(--text-primary)]">
                {t("agenda.budgetLabel")}
              </div>
              <div className="tabular-nums text-xs text-[var(--text-secondary)]">
                {t("agenda.budgetFree", {
                  free: formatDurationHm(timeBudget.available_focus_mins),
                  workday: formatDurationHm(timeBudget.workday_mins),
                })}
              </div>
            </div>
          </div>

          <div className="tabular-nums flex flex-wrap items-center gap-3 text-xs">
            <span className="rounded-lg bg-[var(--bg-elevated)] px-2.5 py-1 text-[var(--text-secondary)]">
              {t("agenda.budgetEvents", {
                mins: timeBudget.scheduled_events_mins,
              })}
            </span>
            <span className="rounded-lg bg-[var(--bg-elevated)] px-2.5 py-1 text-[var(--text-primary)]">
              {t("agenda.budgetPlanned", {
                mins: timeBudget.planned_tasks_mins,
              })}
            </span>
            {timeBudget.overload_mins > 0 ? (
              <span className="rounded-lg bg-[var(--accent-warn)]/20 px-2.5 py-1 font-semibold text-[var(--accent-warn)]">
                {t("agenda.budgetOverload", {
                  mins: timeBudget.overload_mins,
                })}
              </span>
            ) : (
              <span className="rounded-lg bg-[var(--accent-ok)]/15 px-2.5 py-1 font-medium text-[var(--accent-ok)]">
                {t("agenda.budgetOk")}
              </span>
            )}
          </div>
        </div>
      )}

      {/* Barra de captura rápida en caliente */}
      <form
        onSubmit={(e) => void handleCapture(e)}
        className="flex flex-col gap-2 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3 sm:flex-row sm:items-center"
      >
        <div className="flex items-center gap-1 rounded-xl bg-[var(--bg-elevated)] p-1">
          {(
            [
              { id: "task_draft", label: t("agenda.kindTask") },
              { id: "event_draft", label: t("agenda.kindEvent") },
              { id: "note", label: t("agenda.kindNote") },
            ] as { id: AgendaItemKind; label: string }[]
          ).map((k) => (
            <button
              key={k.id}
              type="button"
              onClick={() => setCaptureKind(k.id)}
              className={`rounded-lg px-2.5 py-1 text-[11px] font-medium transition ${
                captureKind === k.id
                  ? "bg-[var(--accent-focus)] text-white"
                  : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              }`}
            >
              {k.label}
            </button>
          ))}
        </div>
        <input
          type="text"
          value={rawText}
          onChange={(e) => setRawText(e.target.value)}
          placeholder={t("agenda.capturePlaceholder")}
          aria-label={t("agenda.capturePlaceholder")}
          className="h-9 flex-1 bg-transparent px-2 text-sm text-[var(--text-primary)] placeholder:text-[var(--text-secondary)] outline-none"
        />
        <button
          type="submit"
          className="inline-flex h-9 items-center justify-center gap-1.5 rounded-xl bg-[var(--accent-focus)] px-4 text-xs font-semibold text-white hover:brightness-110"
        >
          <Plus className="h-3.5 w-3.5" />
          {t("agenda.captureBtn")}
        </button>
      </form>

      {/* Columnas principales */}
      <div className="grid grid-cols-1 gap-5 lg:min-h-0 lg:flex-1 lg:grid-cols-2">
        {/* Columna izquierda: Carryover + Capturas pendientes + Procesados */}
        <section className="flex flex-col gap-4 lg:overflow-y-auto lg:pr-1">
          {carryoverItems.length > 0 && (
            <div className="space-y-2">
              <h2 className="flex items-center gap-1.5 text-xs font-semibold tracking-wide text-[var(--accent-warn)] uppercase">
                <Sparkles className="h-3.5 w-3.5" />
                {t("agenda.carryoverTitle")}
              </h2>
              <div className="space-y-2">
                {carryoverItems.map((item) => renderAgendaItem(item, true))}
              </div>
            </div>
          )}

          <div className="space-y-2">
            <h2 className="text-xs font-semibold tracking-wide text-[var(--text-secondary)] uppercase">
              {t("agenda.pendingTitle")}
            </h2>
            {todayPendingItems.length === 0 ? (
              <div className="rounded-xl border border-dashed border-[var(--border-subtle)] p-4 text-center text-xs text-[var(--text-secondary)]">
                {t("agenda.emptyPending")}
              </div>
            ) : (
              <div className="space-y-2">
                {todayPendingItems.map((item) => renderAgendaItem(item, false))}
              </div>
            )}
          </div>

          {processedItems.length > 0 && (
            <div className="pt-1">
              <button
                type="button"
                onClick={() => setShowProcessed((v) => !v)}
                className="flex items-center gap-1.5 text-xs font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              >
                <ChevronDown
                  className={`h-3.5 w-3.5 transition ${showProcessed ? "rotate-180" : ""}`}
                />
                {t("agenda.processedTitle", { count: processedItems.length })}
              </button>
              {showProcessed && (
                <div className="mt-2 space-y-1.5">
                  {processedItems.map((item) => (
                    <div
                      key={item.id}
                      className="flex items-center justify-between gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)]/50 px-3 py-2 text-xs text-[var(--text-secondary)]"
                    >
                      <span className="truncate line-through">
                        {item.raw_text}
                      </span>
                      <div className="ml-2 flex shrink-0 items-center gap-1.5">
                        {item.triage_status === "dismissed" && (
                          <button
                            type="button"
                            onClick={() =>
                              void snoozeAgendaItem(item.id, selectedAgendaDate)
                            }
                            title={t("agenda.restorePending")}
                            aria-label={`${t("agenda.restorePending")}: ${item.raw_text}`}
                            className="rounded p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
                          >
                            <RotateCcw className="h-3 w-3" />
                          </button>
                        )}
                        <span className="rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 text-[10px]">
                          {item.triage_status === "promoted_to_task"
                            ? t("agenda.statusPromotedTask")
                            : item.triage_status === "promoted_to_event"
                              ? t("agenda.statusPromotedEvent")
                              : t("agenda.statusDismissed")}
                        </span>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}
        </section>

        {/* Columna derecha: Top 3 Prioridades + Eventos del día */}
        <section className="flex flex-col gap-5 lg:overflow-y-auto lg:pr-1">
          {/* Top 3 */}
          <div className="space-y-2">
            <h2 className="flex items-center gap-1.5 text-xs font-semibold tracking-wide text-[var(--text-secondary)] uppercase">
              <CheckCircle2 className="h-3.5 w-3.5 text-[var(--accent-focus)]" />
              {t("agenda.topPriorities")}
            </h2>
            {pinnedTasks.length === 0 ? (
              <div className="rounded-xl border border-dashed border-[var(--border-subtle)] p-4 text-center text-xs text-[var(--text-secondary)]">
                {t("agenda.topEmpty")}
              </div>
            ) : (
              <div className="space-y-2">
                {pinnedTasks.map((tw) => (
                  <div
                    key={tw.task.id}
                    data-testid="agenda-pinned-task"
                    className="flex items-center justify-between gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2.5"
                  >
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2">
                        {tw.category_color_hex && (
                          <span
                            className="h-2 w-2 shrink-0 rounded-full"
                            style={{ backgroundColor: tw.category_color_hex }}
                          />
                        )}
                        <span className="truncate text-sm font-medium text-[var(--text-primary)]">
                          {tw.task.title}
                        </span>
                      </div>
                      {tw.task.estimated_mins && (
                        <span className="tabular-nums text-[11px] text-[var(--text-secondary)]">
                          {tw.task.estimated_mins} min
                        </span>
                      )}
                    </div>
                    <div className="flex items-center gap-1.5">
                      <button
                        type="button"
                        onClick={() => focusOnTask(tw)}
                        className="inline-flex h-7 items-center gap-1 rounded-lg bg-[var(--accent-focus)] px-2.5 text-[11px] font-semibold text-white hover:brightness-110"
                      >
                        <Play className="h-3 w-3 fill-current" />
                        {t("reminder.focus")}
                      </button>
                      <button
                        type="button"
                        onClick={() => void pinTaskForDate(tw.task.id, null)}
                        title={t("agenda.unpinToday")}
                        aria-label={t("agenda.unpinToday")}
                        className="rounded-lg p-1.5 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                      >
                        <PinOff className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>

          {/* Eventos del día */}
          <div className="space-y-2">
            <div className="flex items-center justify-between">
              <h2 className="flex items-center gap-1.5 text-xs font-semibold tracking-wide text-[var(--text-secondary)] uppercase">
                <CalendarIcon className="h-3.5 w-3.5 text-[var(--accent-ok)]" />
                {t("agenda.eventsTitle")}
              </h2>
              <button
                type="button"
                onClick={() => {
                  resetEventDraft("", null);
                  setEventFormOpen(true);
                }}
                className="inline-flex h-7 items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-[11px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-elevated)]"
              >
                <Plus className="h-3 w-3" />
                {t("agenda.newEvent")}
              </button>
            </div>

            {eventFormOpen && renderEventForm(false)}

            {agendaEvents.length === 0 && externalVisible.length === 0 ? (
              <div className="rounded-xl border border-dashed border-[var(--border-subtle)] p-4 text-center text-xs text-[var(--text-secondary)]">
                {t("agenda.eventsEmpty")}
              </div>
            ) : (
              <div className="space-y-2">
                {agendaEvents.map((ev) => (
                  <div
                    key={ev.id}
                    data-testid="agenda-local-event"
                    className="rounded-xl border border-[var(--border-subtle)] border-l-4 bg-[var(--bg-surface)] p-3"
                    style={{ borderLeftColor: ev.color_hex }}
                  >
                    <div className="flex items-start justify-between gap-2">
                      <div className="min-w-0 flex-1">
                        <div className="flex flex-wrap items-center gap-1.5 text-[11px] text-[var(--text-secondary)]">
                          <span className="tabular-nums font-medium text-[var(--text-primary)]">
                            {ev.all_day
                              ? t("agenda.eventAllDay")
                              : `${formatHm(ev.starts_at_ms)} – ${formatHm(ev.ends_at_ms)}`}
                          </span>
                          <span className="rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 text-[10px]">
                            {t("agenda.localBadge")}
                          </span>
                          {ev.reminder_offsets_mins === null ||
                          ev.reminder_offsets_mins.length > 0 ? (
                            <Bell className="h-3 w-3 text-[var(--accent-ok)]" />
                          ) : null}
                        </div>
                        <button
                          type="button"
                          onClick={() => openEditEvent(ev)}
                          className="mt-0.5 text-left text-sm font-medium text-[var(--text-primary)] hover:underline"
                        >
                          {ev.title}
                        </button>
                        {ev.location && (
                          <p className="mt-0.5 flex items-center gap-1 text-[11px] text-[var(--text-secondary)]">
                            <MapPin className="h-3 w-3 shrink-0" />
                            <span>{ev.location}</span>
                          </p>
                        )}
                        {ev.description && (
                          <p className="mt-0.5 text-[11px] whitespace-pre-line text-[var(--text-secondary)]">
                            {ev.description}
                          </p>
                        )}
                      </div>

                      <div className="flex items-center gap-1">
                        {ev.meeting_url && (
                          <a
                            href={ev.meeting_url}
                            target="_blank"
                            rel="noreferrer"
                            title={t("calendar.joinMeeting")}
                            className="rounded-lg p-1.5 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                          >
                            <ExternalLink className="h-3.5 w-3.5" />
                          </a>
                        )}
                        <button
                          type="button"
                          onClick={() => focusOnAgendaEvent(ev)}
                          title={t("reminder.focus")}
                          aria-label={t("reminder.focus")}
                          className="rounded-lg p-1.5 text-[var(--accent-focus)] hover:bg-[var(--bg-elevated)]"
                        >
                          <Play className="h-3.5 w-3.5 fill-current" />
                        </button>
                        <button
                          type="button"
                          onClick={() => void deleteAgendaEvent(ev.id)}
                          title={t("agenda.delete")}
                          aria-label={t("agenda.delete")}
                          className="rounded-lg p-1.5 text-[var(--text-secondary)] hover:text-[var(--accent-focus)]"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    </div>
                  </div>
                ))}

                {externalVisible.map((ev) => (
                  <div
                    key={ev.id}
                    className="rounded-xl border border-[var(--border-subtle)] border-l-4 bg-[var(--bg-surface)]/65 p-3"
                    style={{ borderLeftColor: ev.color_hex }}
                  >
                    <div className="flex items-start justify-between gap-2">
                      <div className="min-w-0 flex-1">
                        <div className="flex flex-wrap items-center gap-1.5 text-[11px] text-[var(--text-secondary)]">
                          <span className="tabular-nums font-medium text-[var(--text-primary)]">
                            {ev.all_day
                              ? t("agenda.eventAllDay")
                              : `${formatHm(ev.starts_at_ms)} – ${formatHm(ev.ends_at_ms)}`}
                          </span>
                          <span className="rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 text-[10px]">
                            {ev.calendar_name}
                          </span>
                        </div>
                        <div className="mt-0.5 text-sm font-medium text-[var(--text-primary)]">
                          {ev.title}
                        </div>
                      </div>
                      <div className="flex items-center gap-1">
                        {ev.meeting_url && (
                          <a
                            href={ev.meeting_url}
                            target="_blank"
                            rel="noreferrer"
                            className="rounded-lg p-1.5 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                          >
                            <ExternalLink className="h-3.5 w-3.5" />
                          </a>
                        )}
                        <button
                          type="button"
                          onClick={() => focusOnExternalEvent(ev)}
                          title={t("reminder.focus")}
                          aria-label={t("reminder.focus")}
                          className="rounded-lg p-1.5 text-[var(--accent-focus)] hover:bg-[var(--bg-elevated)]"
                        >
                          <Play className="h-3.5 w-3.5 fill-current" />
                        </button>
                      </div>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>
        </section>
      </div>

      {ritualMode && (
        <DailyRitualModal
          mode={ritualMode}
          onClose={() => setRitualMode(null)}
        />
      )}
    </div>
  );
}
