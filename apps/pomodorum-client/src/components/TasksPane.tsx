import { useMemo, useState } from "react";
import {
  Archive,
  ArchiveRestore,
  Calendar,
  Check,
  CheckSquare,
  FileUp,
  Pencil,
  Pin,
  PinOff,
  Play,
  Plus,
  Repeat,
  Search,
  Trash2,
} from "lucide-react";

import { useI18n } from "../lib/i18n";
import {
  encodeTaskDragPayload,
  TASK_DRAG_MIME,
} from "../lib/timelineInteraction";
import type {
  RecurrenceRule,
  TaskPriority,
  TaskStatus,
  TaskWithStats,
} from "../lib/types";
import {
  formatLocalIsoDate,
  usePomodorumStore,
} from "../store/usePomodorumStore";
import { SessionSelect } from "./SessionSelect";

interface TasksPaneProps {
  compact?: boolean;
}

type TaskFilterMode = "active" | "done" | "archived" | "all";

function dateInputToMs(value: string): number | null {
  if (!value) return null;
  const [y, m, d] = value.split("-").map(Number);
  if (!y || !m || !d) return null;
  return new Date(y, m - 1, d, 12, 0, 0, 0).getTime();
}

function msToDateInput(ms: number | null): string {
  if (!ms) return "";
  const d = new Date(ms);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

function getDueBadgeState(dueMs: number, isDone: boolean): "overdue" | "today" | "upcoming" {
  if (isDone) return "upcoming";
  const now = new Date();
  const todayStart = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const dueDate = new Date(dueMs);
  const dueStart = new Date(dueDate.getFullYear(), dueDate.getMonth(), dueDate.getDate()).getTime();
  if (dueStart < todayStart) return "overdue";
  if (dueStart === todayStart) return "today";
  return "upcoming";
}

function formatMinsCompact(ms: number): string {
  const mins = Math.round(ms / 60_000);
  if (mins < 60) return `${mins}m`;
  const h = Math.floor(mins / 60);
  const m = mins % 60;
  return m > 0 ? `${h}h ${m}m` : `${h}h`;
}

type RecurrenceKindOption = "none" | "daily" | "weekdays" | "weekly";

function buildRecurrenceRule(
  kind: RecurrenceKindOption,
  days: number[],
): RecurrenceRule | null {
  if (kind === "daily") return { kind: "daily" };
  if (kind === "weekdays") return { kind: "weekdays" };
  if (kind === "weekly") {
    return { kind: "weekly", days: days.length > 0 ? days : [1] };
  }
  return null;
}

const WEEKDAY_CHIPS = [
  { iso: 1, es: "L", en: "M" },
  { iso: 2, es: "M", en: "T" },
  { iso: 3, es: "X", en: "W" },
  { iso: 4, es: "J", en: "T" },
  { iso: 5, es: "V", en: "F" },
  { iso: 6, es: "S", en: "S" },
  { iso: 7, es: "D", en: "S" },
] as const;

export function TasksPane({ compact = false }: TasksPaneProps) {
  const tasks = usePomodorumStore((s) => s.tasks);
  const categories = usePomodorumStore((s) => s.categories);
  const selectedTaskId = usePomodorumStore((s) => s.selectedTaskId);
  const saveTask = usePomodorumStore((s) => s.saveTask);
  const setTaskStatus = usePomodorumStore((s) => s.setTaskStatus);
  const deleteTask = usePomodorumStore((s) => s.deleteTask);
  const pinTaskForDate = usePomodorumStore((s) => s.pinTaskForDate);
  const focusOnTask = usePomodorumStore((s) => s.focusOnTask);
  const setImportPlanModalOpen = usePomodorumStore(
    (s) => s.setImportPlanModalOpen,
  );
  const { lang, locale, t } = useI18n();
  const todayIso = formatLocalIsoDate(Date.now());
  const pinnedTodayCount = tasks.filter(
    (tw) =>
      tw.task.deleted_at_ms === null &&
      (tw.task.status === "todo" || tw.task.status === "in_progress") &&
      tw.task.pinned_for_date === todayIso,
  ).length;

  const [filterMode, setFilterMode] = useState<TaskFilterMode>("active");
  const [categoryFilter, setCategoryFilter] = useState<string>("");
  const [search, setSearch] = useState("");

  // Formulario de creación rápida
  const [newTitle, setNewTitle] = useState("");
  const [newCategoryId, setNewCategoryId] = useState<string>("");
  const [newPriority, setNewPriority] = useState<TaskPriority>("medium");
  const [newEstimatedMins, setNewEstimatedMins] = useState<string>("25");
  const [newDueDate, setNewDueDate] = useState<string>("");
  const [newRecurrenceKind, setNewRecurrenceKind] =
    useState<RecurrenceKindOption>("none");
  const [newWeeklyDays, setNewWeeklyDays] = useState<number[]>([1, 3, 5]);

  // Edición inline
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editTitle, setEditTitle] = useState("");
  const [editDescription, setEditDescription] = useState("");
  const [editCategoryId, setEditCategoryId] = useState("");
  const [editPriority, setEditPriority] = useState<TaskPriority>("medium");
  const [editEstimatedMins, setEditEstimatedMins] = useState("");
  const [editDueDate, setEditDueDate] = useState<string>("");
  const [editRecurrenceKind, setEditRecurrenceKind] =
    useState<RecurrenceKindOption>("none");
  const [editWeeklyDays, setEditWeeklyDays] = useState<number[]>([1, 3, 5]);

  const filteredTasks = useMemo(() => {
    const q = search.trim().toLowerCase();
    return tasks.filter((item) => {
      const { task } = item;
      if (filterMode === "active" && (task.status === "done" || task.status === "archived")) {
        return false;
      }
      if (filterMode === "done" && task.status !== "done") {
        return false;
      }
      if (filterMode === "archived" && task.status !== "archived") {
        return false;
      }
      if (categoryFilter && task.category_id !== categoryFilter) {
        return false;
      }
      if (
        q &&
        !task.title.toLowerCase().includes(q) &&
        !task.description.toLowerCase().includes(q)
      ) {
        return false;
      }
      return true;
    });
  }, [categoryFilter, filterMode, search, tasks]);

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    const title = newTitle.trim();
    if (!title) return;
    const estNum = Number(newEstimatedMins);
    await saveTask({
      id: null,
      title,
      description: "",
      category_id: newCategoryId || null,
      status: "todo",
      priority: newPriority,
      estimated_mins: Number.isFinite(estNum) && estNum > 0 ? Math.round(estNum) : null,
      due_at_ms: dateInputToMs(newDueDate),
      recurrence_rule: buildRecurrenceRule(newRecurrenceKind, newWeeklyDays),
    });
    setNewTitle("");
    setNewDueDate("");
    setNewRecurrenceKind("none");
  };

  const beginEdit = (item: TaskWithStats) => {
    setEditingId(item.task.id);
    setEditTitle(item.task.title);
    setEditDescription(item.task.description);
    setEditCategoryId(item.task.category_id ?? "");
    setEditPriority(item.task.priority);
    setEditEstimatedMins(
      item.task.estimated_mins ? String(item.task.estimated_mins) : "",
    );
    setEditDueDate(msToDateInput(item.task.due_at_ms));
    const rec = item.task.recurrence_rule;
    setEditRecurrenceKind(rec ? rec.kind : "none");
    setEditWeeklyDays(rec?.kind === "weekly" ? rec.days : [1, 3, 5]);
  };

  const handleSaveEdit = async (item: TaskWithStats, e: React.FormEvent) => {
    e.preventDefault();
    const title = editTitle.trim();
    if (!title) return;
    const estNum = Number(editEstimatedMins);
    await saveTask({
      id: item.task.id,
      title,
      description: editDescription,
      category_id: editCategoryId || null,
      status: item.task.status,
      priority: editPriority,
      estimated_mins: Number.isFinite(estNum) && estNum > 0 ? Math.round(estNum) : null,
      due_at_ms: dateInputToMs(editDueDate),
      recurrence_rule: buildRecurrenceRule(editRecurrenceKind, editWeeklyDays),
    });
    setEditingId(null);
  };

  const priorityBadge = (priority: TaskPriority) => {
    if (priority === "high") {
      return {
        label: t("tasks.priorityHigh"),
        cls: "border-[#DF4848]/40 bg-[#DF4848]/15 text-[#DF4848]",
      };
    }
    if (priority === "low") {
      return {
        label: t("tasks.priorityLow"),
        cls: "border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--text-secondary)]",
      };
    }
    return {
      label: t("tasks.priorityMedium"),
      cls: "border-[#E5953C]/40 bg-[#E5953C]/15 text-[#E5953C]",
    };
  };

  const statusNext = (current: TaskStatus): TaskStatus =>
    current === "done" ? "todo" : "done";

  return (
    <div
      className={`flex h-full flex-col ${compact ? "px-4 pt-4 pb-16" : "p-6"}`}
    >
      {/* Cabecera + filtros */}
      <div className="flex flex-wrap items-center justify-between gap-2.5">
        <div className="flex items-center gap-2">
          <CheckSquare className="h-4 w-4 text-[var(--accent-focus)]" />
          <h2 className="text-sm font-semibold text-[var(--text-primary)]">
            {t("tasks.title")}
          </h2>
          <span className="tabular-nums rounded-full bg-[var(--bg-elevated)] px-2 py-0.5 text-[10px] font-medium text-[var(--text-secondary)]">
            {filteredTasks.length}
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          {(
            [
              { id: "active", label: t("tasks.filterActive") },
              { id: "done", label: t("tasks.filterDone") },
              { id: "archived", label: t("tasks.filterArchived") },
              { id: "all", label: t("tasks.filterAll") },
            ] as const
          ).map((tab) => (
            <button
              key={tab.id}
              type="button"
              onClick={() => setFilterMode(tab.id)}
              className={`rounded-lg px-2.5 py-1 text-[11px] font-medium transition ${
                filterMode === tab.id
                  ? "bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                  : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              }`}
            >
              {tab.label}
            </button>
          ))}

          <SessionSelect
            value={categoryFilter}
            onChange={setCategoryFilter}
            ariaLabel={t("tasks.allCategories")}
            align="right"
            buttonClassName="h-7 rounded-lg bg-[var(--bg-surface)] px-2.5 text-[11px]"
            menuClassName="w-44"
            options={[
              { value: "", label: t("tasks.allCategories") },
              ...categories.map((c) => ({
                value: c.id,
                label: c.name,
                dotColor: c.color_hex,
              })),
            ]}
          />

          {!compact && (
            <button
              type="button"
              onClick={() => setImportPlanModalOpen(true, "import")}
              title={t("plan.modalSubtitle")}
              className="inline-flex h-7 items-center gap-1 rounded-lg border border-[var(--accent-focus)]/40 bg-[var(--accent-focus)]/10 px-2.5 text-[11px] font-semibold text-[var(--accent-focus)] transition hover:bg-[var(--accent-focus)]/15"
            >
              <FileUp className="h-3 w-3" />
              {t("tasks.importPlanBtn")}
            </button>
          )}
        </div>
      </div>

      {/* Búsqueda */}
      <div className="relative mt-3">
        <Search className="pointer-events-none absolute top-1/2 left-3 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-secondary)]" />
        <input
          type="text"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          placeholder={t("tasks.searchPlaceholder")}
          className="min-h-[34px] w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]/70 pr-3 pl-8 text-xs text-[var(--text-primary)] placeholder:text-[var(--text-secondary)] focus:border-[var(--accent-focus)] focus:outline-none"
        />
      </div>

      {/* Formulario rápido de creación */}
      <form
        onSubmit={handleCreate}
        className="mt-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]/80 p-3"
      >
        <div className="flex gap-2">
          <input
            type="text"
            value={newTitle}
            onChange={(e) => setNewTitle(e.target.value)}
            placeholder={t("tasks.titlePlaceholder")}
            aria-label={t("tasks.titlePlaceholder")}
            className="min-h-[36px] flex-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-xs text-[var(--text-primary)] placeholder:text-[var(--text-secondary)] focus:border-[var(--accent-focus)] focus:outline-none"
          />
          <button
            type="submit"
            disabled={!newTitle.trim()}
            className="inline-flex min-h-[36px] items-center gap-1 rounded-xl bg-[var(--accent-focus)] px-3.5 text-xs font-semibold text-white transition hover:brightness-105 disabled:opacity-45"
          >
            <Plus className="h-3.5 w-3.5" />
            {t("tasks.add")}
          </button>
        </div>

        <div className="mt-2 flex flex-wrap items-center gap-2">
          <SessionSelect
            value={newCategoryId}
            onChange={setNewCategoryId}
            ariaLabel={t("manual.category")}
            align="left"
            buttonClassName="h-7 rounded-lg bg-[var(--bg-elevated)] px-2.5 text-[11px]"
            menuClassName="w-44"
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

          <SessionSelect<TaskPriority>
            value={newPriority}
            onChange={setNewPriority}
            ariaLabel={t("tasks.priorityMedium")}
            align="left"
            buttonClassName="h-7 rounded-lg bg-[var(--bg-elevated)] px-2.5 text-[11px]"
            menuClassName="w-32"
            options={[
              { value: "low", label: t("tasks.priorityLow") },
              { value: "medium", label: t("tasks.priorityMedium") },
              { value: "high", label: t("tasks.priorityHigh") },
            ]}
          />

          <div className="flex items-center gap-1.5">
            <input
              type="number"
              min={1}
              max={600}
              value={newEstimatedMins}
              onChange={(e) => setNewEstimatedMins(e.target.value)}
              placeholder={t("tasks.estimatedPlaceholder")}
              aria-label={t("tasks.estimatedPlaceholder")}
              className="tabular-nums h-7 w-20 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 text-[11px] text-[var(--text-primary)] outline-none focus:border-[var(--accent-focus)]"
            />
            <span className="text-[11px] text-[var(--text-secondary)]">
              min
            </span>
          </div>

          <input
            type="date"
            value={newDueDate}
            onChange={(e) => setNewDueDate(e.target.value)}
            aria-label={t("tasks.dueDate")}
            title={t("tasks.dueDate")}
            className="tabular-nums h-7 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 text-[11px] text-[var(--text-primary)] outline-none focus:border-[var(--accent-focus)]"
          />

          <SessionSelect<RecurrenceKindOption>
            value={newRecurrenceKind}
            onChange={setNewRecurrenceKind}
            ariaLabel={t("tasks.recurrenceLabel")}
            align="left"
            buttonClassName="h-7 rounded-lg bg-[var(--bg-elevated)] px-2.5 text-[11px]"
            menuClassName="w-40"
            options={[
              { value: "none", label: t("tasks.recurrenceNone") },
              { value: "daily", label: t("tasks.recurrenceDaily") },
              { value: "weekdays", label: t("tasks.recurrenceWeekdays") },
              { value: "weekly", label: t("tasks.recurrenceWeekly") },
            ]}
          />
        </div>
        {newRecurrenceKind === "weekly" && (
          <div className="mt-2 flex flex-wrap items-center gap-1">
            {WEEKDAY_CHIPS.map((d) => {
              const active = newWeeklyDays.includes(d.iso);
              return (
                <button
                  key={d.iso}
                  type="button"
                  onClick={() =>
                    setNewWeeklyDays((prev) =>
                      prev.includes(d.iso)
                        ? prev.length > 1
                          ? prev.filter((x) => x !== d.iso)
                          : prev
                        : [...prev, d.iso].sort((a, b) => a - b),
                    )
                  }
                  className={`h-6 w-6 rounded-md text-[10px] font-semibold transition ${
                    active
                      ? "bg-[var(--accent-focus)] text-white"
                      : "border border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--text-secondary)]"
                  }`}
                >
                  {lang === "en" ? d.en : d.es}
                </button>
              );
            })}
          </div>
        )}
      </form>

      {/* Listado de tareas */}
      <div className="mt-3 flex-1 space-y-2 overflow-y-auto pr-0.5">
        {filteredTasks.length === 0 ? (
          <p className="py-10 text-center text-xs text-[var(--text-secondary)]">
            {t("tasks.empty")}
          </p>
        ) : (
          filteredTasks.map((item) => {
            const { task } = item;
            const isDone = task.status === "done";
            const isLinked = selectedTaskId === task.id;
            const badge = priorityBadge(task.priority);
            const estMs = task.estimated_mins ? task.estimated_mins * 60_000 : 0;
            const pct =
              estMs > 0
                ? Math.min(100, Math.round((item.actual_focus_ms / estMs) * 100))
                : 0;
            const overEstimate = estMs > 0 && item.actual_focus_ms > estMs;

            if (editingId === task.id) {
              return (
                <form
                  key={task.id}
                  onSubmit={(e) => void handleSaveEdit(item, e)}
                  className="space-y-2.5 rounded-2xl border border-[var(--accent-focus)] bg-[var(--bg-surface)] p-3"
                >
                  <input
                    type="text"
                    value={editTitle}
                    onChange={(e) => setEditTitle(e.target.value)}
                    className="min-h-[34px] w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 text-xs text-[var(--text-primary)] outline-none focus:border-[var(--accent-focus)]"
                  />
                  <input
                    type="text"
                    value={editDescription}
                    onChange={(e) => setEditDescription(e.target.value)}
                    placeholder={t("tasks.descriptionPlaceholder")}
                    className="min-h-[32px] w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 text-[11px] text-[var(--text-primary)] outline-none focus:border-[var(--accent-focus)]"
                  />
                  <div className="flex flex-wrap items-center gap-2">
                    <SessionSelect
                      value={editCategoryId}
                      onChange={setEditCategoryId}
                      ariaLabel={t("manual.category")}
                      align="left"
                      buttonClassName="h-7 rounded-lg bg-[var(--bg-elevated)] px-2 text-[11px]"
                      menuClassName="w-44"
                      options={[
                        { value: "", label: "Session", dotColor: "#DF4848" },
                        ...categories.map((c) => ({
                          value: c.id,
                          label: c.name,
                          dotColor: c.color_hex,
                        })),
                      ]}
                    />
                    <SessionSelect<TaskPriority>
                      value={editPriority}
                      onChange={setEditPriority}
                      ariaLabel={t("tasks.priorityMedium")}
                      align="left"
                      buttonClassName="h-7 rounded-lg bg-[var(--bg-elevated)] px-2 text-[11px]"
                      menuClassName="w-32"
                      options={[
                        { value: "low", label: t("tasks.priorityLow") },
                        { value: "medium", label: t("tasks.priorityMedium") },
                        { value: "high", label: t("tasks.priorityHigh") },
                      ]}
                    />
                    <input
                      type="number"
                      min={1}
                      max={600}
                      value={editEstimatedMins}
                      onChange={(e) => setEditEstimatedMins(e.target.value)}
                      placeholder={t("tasks.estimatedPlaceholder")}
                      className="tabular-nums h-7 w-20 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 text-[11px] text-[var(--text-primary)] outline-none"
                    />
                    <input
                      type="date"
                      value={editDueDate}
                      onChange={(e) => setEditDueDate(e.target.value)}
                      aria-label={t("tasks.dueDate")}
                      className="tabular-nums h-7 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 text-[11px] text-[var(--text-primary)] outline-none"
                    />
                    <SessionSelect<RecurrenceKindOption>
                      value={editRecurrenceKind}
                      onChange={setEditRecurrenceKind}
                      ariaLabel={t("tasks.recurrenceLabel")}
                      align="left"
                      buttonClassName="h-7 rounded-lg bg-[var(--bg-elevated)] px-2 text-[11px]"
                      menuClassName="w-40"
                      options={[
                        { value: "none", label: t("tasks.recurrenceNone") },
                        { value: "daily", label: t("tasks.recurrenceDaily") },
                        { value: "weekdays", label: t("tasks.recurrenceWeekdays") },
                        { value: "weekly", label: t("tasks.recurrenceWeekly") },
                      ]}
                    />
                    <div className="ml-auto flex gap-1.5">
                      <button
                        type="button"
                        onClick={() => setEditingId(null)}
                        className="rounded-lg border border-[var(--border-subtle)] px-2.5 py-1 text-[11px] text-[var(--text-secondary)]"
                      >
                        {t("tasks.cancel")}
                      </button>
                      <button
                        type="submit"
                        className="rounded-lg bg-[var(--accent-focus)] px-3 py-1 text-[11px] font-semibold text-white"
                      >
                        {t("tasks.save")}
                      </button>
                    </div>
                  </div>
                  {editRecurrenceKind === "weekly" && (
                    <div className="flex flex-wrap items-center gap-1">
                      {WEEKDAY_CHIPS.map((d) => {
                        const active = editWeeklyDays.includes(d.iso);
                        return (
                          <button
                            key={d.iso}
                            type="button"
                            onClick={() =>
                              setEditWeeklyDays((prev) =>
                                prev.includes(d.iso)
                                  ? prev.length > 1
                                    ? prev.filter((x) => x !== d.iso)
                                    : prev
                                  : [...prev, d.iso].sort((a, b) => a - b),
                              )
                            }
                            className={`h-6 w-6 rounded-md text-[10px] font-semibold transition ${
                              active
                                ? "bg-[var(--accent-focus)] text-white"
                                : "border border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--text-secondary)]"
                            }`}
                          >
                            {lang === "en" ? d.en : d.es}
                          </button>
                        );
                      })}
                    </div>
                  )}
                </form>
              );
            }

            return (
              <div
                key={task.id}
                draggable={!isDone}
                onDragStart={(e) => {
                  if (isDone || !e.dataTransfer) return;
                  e.dataTransfer.effectAllowed = "copy";
                  e.dataTransfer.setData(
                    TASK_DRAG_MIME,
                    encodeTaskDragPayload({
                      taskId: task.id,
                      title: task.title,
                      categoryId: task.category_id ?? null,
                      colorHex: item.category_color_hex ?? null,
                      estimatedMins: task.estimated_mins ?? null,
                    }),
                  );
                }}
                className={`group rounded-2xl border p-3 transition ${
                  !isDone ? "cursor-grab active:cursor-grabbing" : ""
                } ${
                  isLinked
                    ? "border-[var(--accent-focus)] bg-[var(--bg-surface)]"
                    : "border-[var(--border-subtle)] bg-[var(--bg-surface)]/65 hover:bg-[var(--bg-surface)]"
                }`}
              >
                <div className="flex items-start gap-2.5">
                  <button
                    type="button"
                    onClick={() => void setTaskStatus(task.id, statusNext(task.status))}
                    aria-label={isDone ? t("tasks.markTodo") : t("tasks.markDone")}
                    className={`mt-0.5 flex h-4.5 w-4.5 shrink-0 items-center justify-center rounded-md border transition ${
                      isDone
                        ? "border-[var(--accent-focus)] bg-[var(--accent-focus)] text-white"
                        : "border-[var(--border-subtle)] hover:border-[var(--accent-focus)]"
                    }`}
                  >
                    {isDone && <Check className="h-3 w-3" />}
                  </button>

                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-1.5">
                      <p
                        className={`text-xs font-medium ${
                          isDone
                            ? "line-through text-[var(--text-secondary)]"
                            : "text-[var(--text-primary)]"
                        }`}
                      >
                        {task.title}
                      </p>
                      {task.pinned_for_date === todayIso && (
                        <span className="inline-flex items-center gap-0.5 rounded-full bg-[var(--accent-focus)]/15 px-2 py-0.5 text-[9px] font-semibold text-[var(--accent-focus)]">
                          <Pin className="h-2.5 w-2.5" />
                          {t("tasks.top3Badge")}
                        </span>
                      )}
                      {task.recurrence_rule && (
                        <span className="inline-flex items-center gap-0.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 py-0.5 text-[9px] font-medium text-[var(--text-secondary)]">
                          <Repeat className="h-2.5 w-2.5" />
                          {task.recurrence_rule.kind === "daily"
                            ? t("tasks.recurrenceBadgeDaily")
                            : task.recurrence_rule.kind === "weekdays"
                              ? t("tasks.recurrenceBadgeWeekdays")
                              : t("tasks.recurrenceBadgeWeekly")}
                        </span>
                      )}
                      <span
                        className={`rounded-full border px-1.5 py-0.5 text-[9px] font-semibold uppercase ${badge.cls}`}
                      >
                        {badge.label}
                      </span>
                      {item.category_name && (
                        <span className="inline-flex items-center gap-1 rounded-full bg-[var(--bg-elevated)] px-2 py-0.5 text-[10px] text-[var(--text-primary)]">
                          <span
                            className="h-1.5 w-1.5 rounded-full"
                            style={{
                              backgroundColor: item.category_color_hex ?? "#DF4848",
                            }}
                          />
                          {item.category_name}
                        </span>
                      )}
                      {task.due_at_ms && (() => {
                        const dueState = getDueBadgeState(task.due_at_ms, isDone);
                        const dueText =
                          dueState === "today"
                            ? t("tasks.dueToday")
                            : new Date(task.due_at_ms).toLocaleDateString(locale, {
                                day: "numeric",
                                month: "short",
                              });
                        const dueCls =
                          dueState === "overdue"
                            ? "border-[#DF4848]/40 bg-[#DF4848]/15 text-[#DF4848]"
                            : dueState === "today"
                              ? "border-[#E5953C]/40 bg-[#E5953C]/15 text-[#E5953C]"
                              : "border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--text-secondary)]";
                        return (
                          <span
                            className={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[10px] font-medium ${dueCls}`}
                            title={
                              dueState === "overdue" ? t("tasks.overdue") : undefined
                            }
                          >
                            <Calendar className="h-2.5 w-2.5" />
                            {dueText}
                          </span>
                        );
                      })()}
                    </div>

                    {task.description && (
                      <p className="mt-1 text-[11px] text-[var(--text-secondary)]">
                        {task.description}
                      </p>
                    )}

                    {/* Barra Estimado vs Real + sesiones */}
                    <div className="mt-2 flex items-center gap-2 text-[10px] text-[var(--text-secondary)]">
                      <span className="tabular-nums font-medium text-[var(--text-primary)]">
                        {estMs > 0
                          ? t("tasks.progressLabel", {
                              actual: formatMinsCompact(item.actual_focus_ms),
                              est: formatMinsCompact(estMs),
                            })
                          : `${formatMinsCompact(item.actual_focus_ms)} · ${t("tasks.noEstimate")}`}
                      </span>
                      <span>·</span>
                      <span className="tabular-nums">
                        {t("tasks.sessionsCount", { count: item.session_count })}
                      </span>
                    </div>

                    {estMs > 0 && (
                      <div className="mt-1.5 h-1.5 w-full overflow-hidden rounded-full bg-[var(--bg-elevated)]">
                        <div
                          className="h-full rounded-full transition-all"
                          style={{
                            width: `${pct}%`,
                            backgroundColor: overEstimate
                              ? "#E5953C"
                              : (item.category_color_hex ?? "#DF4848"),
                          }}
                        />
                      </div>
                    )}
                  </div>

                  {/* Acciones */}
                  <div className="flex shrink-0 items-center gap-1">
                    {!isDone && task.status !== "archived" && (
                      <>
                        <button
                          type="button"
                          disabled={
                            task.pinned_for_date !== todayIso &&
                            pinnedTodayCount >= 3
                          }
                          onClick={() =>
                            void pinTaskForDate(
                              task.id,
                              task.pinned_for_date === todayIso
                                ? null
                                : todayIso,
                            )
                          }
                          title={
                            task.pinned_for_date === todayIso
                              ? t("agenda.unpinToday")
                              : t("agenda.pinToday")
                          }
                          aria-label={`${
                            task.pinned_for_date === todayIso
                              ? t("agenda.unpinToday")
                              : t("agenda.pinToday")
                          }: ${task.title}`}
                          className={`rounded-lg p-1.5 transition disabled:opacity-35 ${
                            task.pinned_for_date === todayIso
                              ? "text-[var(--accent-focus)] hover:bg-[var(--bg-elevated)]"
                              : "text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
                          }`}
                        >
                          {task.pinned_for_date === todayIso ? (
                            <PinOff className="h-3.5 w-3.5" />
                          ) : (
                            <Pin className="h-3.5 w-3.5" />
                          )}
                        </button>
                        <button
                          type="button"
                          onClick={() => focusOnTask(item)}
                          aria-label={`${t("tasks.focus")}: ${task.title}`}
                          className="inline-flex items-center gap-1 rounded-lg bg-[var(--accent-focus)]/15 px-2 py-1 text-[11px] font-semibold text-[var(--accent-focus)] transition hover:bg-[var(--accent-focus)] hover:text-white"
                        >
                          <Play className="h-3 w-3 fill-current" />
                          {t("tasks.focus")}
                        </button>
                      </>
                    )}
                    <button
                      type="button"
                      onClick={() => beginEdit(item)}
                      aria-label={`${t("tasks.edit")}: ${task.title}`}
                      className="rounded-lg p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
                    >
                      <Pencil className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() =>
                        void setTaskStatus(
                          task.id,
                          task.status === "archived" ? "todo" : "archived",
                        )
                      }
                      aria-label={`${
                        task.status === "archived"
                          ? t("tasks.unarchive")
                          : t("tasks.archive")
                      }: ${task.title}`}
                      title={
                        task.status === "archived"
                          ? t("tasks.unarchive")
                          : t("tasks.archive")
                      }
                      className="rounded-lg p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
                    >
                      {task.status === "archived" ? (
                        <ArchiveRestore className="h-3.5 w-3.5" />
                      ) : (
                        <Archive className="h-3.5 w-3.5" />
                      )}
                    </button>
                    <button
                      type="button"
                      onClick={() => void deleteTask(task.id)}
                      aria-label={`${t("tasks.delete")}: ${task.title}`}
                      className="rounded-lg p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[#DF4848]"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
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
