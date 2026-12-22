import { useEffect, useMemo, useRef, useState } from "react";
import {
  BarChart2,
  BookOpen,
  Bot,
  CalendarDays,
  CheckSquare,
  Clock,
  Database,
  FileUp,
  FolderKanban,
  Moon,
  PictureInPicture2,
  Play,
  Plus,
  Search,
  Settings,
  Sparkles,
  Sun,
  Tag,
} from "lucide-react";

import { useI18n } from "../lib/i18n";
import { usePomodorumStore } from "../store/usePomodorumStore";

interface PaletteItem {
  id: string;
  group: "capture" | "tasks" | "nav";
  label: string;
  subtitle?: string;
  icon: typeof Search;
  accentColor?: string;
  run: () => void | Promise<void>;
}

export function CommandPaletteModal() {
  const open = usePomodorumStore((s) => s.commandPaletteOpen);
  const setOpen = usePomodorumStore((s) => s.setCommandPaletteOpen);
  const tasks = usePomodorumStore((s) => s.tasks);
  const selectedAgendaDate = usePomodorumStore((s) => s.selectedAgendaDate);
  const setActiveView = usePomodorumStore((s) => s.setActiveView);
  const setQuickCaptureOpen = usePomodorumStore((s) => s.setQuickCaptureOpen);
  const setImportPlanModalOpen = usePomodorumStore(
    (s) => s.setImportPlanModalOpen,
  );
  const setCategoriesModalOpen = usePomodorumStore(
    (s) => s.setCategoriesModalOpen,
  );
  const requestRitual = usePomodorumStore((s) => s.requestRitual);
  const focusOnTask = usePomodorumStore((s) => s.focusOnTask);
  const captureAgendaItem = usePomodorumStore((s) => s.captureAgendaItem);
  const toggleMiniTimer = usePomodorumStore((s) => s.toggleMiniTimer);
  const toggleDarkMode = usePomodorumStore((s) => s.toggleDarkMode);
  const darkMode = usePomodorumStore((s) => s.darkMode);
  const createBackupNow = usePomodorumStore((s) => s.createBackupNow);
  const requestSettingsSection = usePomodorumStore(
    (s) => s.requestSettingsSection,
  );
  const { t } = useI18n();

  const [query, setQuery] = useState("");
  const [selectedIndex, setSelectedIndex] = useState(0);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const optionRefs = useRef<Record<number, HTMLButtonElement | null>>({});

  useEffect(() => {
    if (!open) {
      setQuery("");
      setSelectedIndex(0);
      return;
    }
    const timer = window.setTimeout(() => {
      inputRef.current?.focus();
    }, 0);
    return () => window.clearTimeout(timer);
  }, [open]);

  const items = useMemo<PaletteItem[]>(() => {
    const trimmed = query.trim();
    const isPlusCapture = trimmed.startsWith("+");
    const captureText = isPlusCapture ? trimmed.slice(1).trim() : trimmed;
    const captureOption: PaletteItem | null =
      captureText.length > 0
        ? {
            id: "capture-inline",
            group: "capture",
            label: t("cmdPalette.captureAction", { text: captureText }),
            icon: Plus,
            run: async () => {
              await captureAgendaItem({
                agenda_date: selectedAgendaDate,
                raw_text: captureText,
                notes: "",
                kind: "task_draft",
              });
            },
          }
        : null;

    if (isPlusCapture) {
      return captureOption ? [captureOption] : [];
    }

    const result: PaletteItem[] = [];

    const q = trimmed.toLowerCase();
    const activeTasks = tasks.filter(
      (item) => item.task.status !== "done" && item.task.status !== "archived",
    );
    for (const taskItem of activeTasks) {
      const title = taskItem.task.title;
      const cat = taskItem.category_name ?? "";
      if (
        q.length === 0 ||
        title.toLowerCase().includes(q) ||
        cat.toLowerCase().includes(q)
      ) {
        result.push({
          id: `task-${taskItem.task.id}`,
          group: "tasks",
          label: t("cmdPalette.focusTask", { title }),
          subtitle: cat || undefined,
          icon: Play,
          accentColor: taskItem.category_color_hex ?? undefined,
          run: () => {
            focusOnTask(taskItem);
          },
        });
      }
    }

    const navCommands: Omit<PaletteItem, "group">[] = [
      {
        id: "nav-focus",
        label: t("cmdPalette.goFocus"),
        icon: Clock,
        run: () => setActiveView("focus"),
      },
      {
        id: "nav-agenda",
        label: t("cmdPalette.goAgenda"),
        icon: CalendarDays,
        run: () => setActiveView("agenda"),
      },
      {
        id: "nav-tasks",
        label: t("cmdPalette.goTasks"),
        icon: CheckSquare,
        run: () => setActiveView("tasks"),
      },
      {
        id: "nav-analytics",
        label: t("cmdPalette.goAnalytics"),
        icon: BarChart2,
        run: () => setActiveView("analytics"),
      },
      {
        id: "nav-notes",
        label: t("cmdPalette.goNotes"),
        icon: BookOpen,
        run: () => setActiveView("notes"),
      },
      {
        id: "nav-settings",
        label: t("cmdPalette.goSettings"),
        icon: Settings,
        run: () => setActiveView("settings"),
      },
      {
        id: "nav-settings-mcp",
        label: t("cmdPalette.goMcp"),
        icon: Bot,
        run: () => {
          requestSettingsSection("mcp");
          setActiveView("settings");
        },
      },
      {
        id: "act-capture",
        label: t("cmdPalette.openQuickCapture"),
        icon: Plus,
        run: () => setQuickCaptureOpen(true),
      },
      {
        id: "act-import",
        label: t("cmdPalette.openImportPlan"),
        icon: FileUp,
        run: () => setImportPlanModalOpen(true, "import"),
      },
      {
        id: "act-templates",
        label: t("cmdPalette.openTemplates"),
        icon: FolderKanban,
        run: () => setImportPlanModalOpen(true, "templates"),
      },
      {
        id: "act-categories",
        label: t("cmdPalette.openCategories"),
        icon: Tag,
        run: () => setCategoriesModalOpen(true),
      },
      {
        id: "act-startup",
        label: t("cmdPalette.startStartupRitual"),
        icon: Sparkles,
        run: () => {
          requestRitual("startup");
          setActiveView("agenda");
        },
      },
      {
        id: "act-shutdown",
        label: t("cmdPalette.startShutdownRitual"),
        icon: Sparkles,
        run: () => {
          requestRitual("shutdown");
          setActiveView("agenda");
        },
      },
      {
        id: "act-mini",
        label: t("cmdPalette.toggleMiniTimer"),
        icon: PictureInPicture2,
        run: () => toggleMiniTimer(),
      },
      {
        id: "act-theme",
        label: t("cmdPalette.toggleTheme"),
        icon: darkMode ? Sun : Moon,
        run: () => toggleDarkMode(),
      },
      {
        id: "act-backup",
        label: t("cmdPalette.createBackup"),
        icon: Database,
        run: async () => {
          await createBackupNow();
        },
      },
    ];

    for (const cmd of navCommands) {
      if (q.length === 0 || cmd.label.toLowerCase().includes(q)) {
        result.push({ ...cmd, group: "nav" });
      }
    }

    if (captureOption) {
      result.push(captureOption);
    }

    return result;
  }, [
    captureAgendaItem,
    createBackupNow,
    darkMode,
    focusOnTask,
    query,
    requestRitual,
    selectedAgendaDate,
    setActiveView,
    setCategoriesModalOpen,
    setImportPlanModalOpen,
    setQuickCaptureOpen,
    t,
    tasks,
    toggleDarkMode,
    toggleMiniTimer,
  ]);

  const clampedIndex = Math.min(selectedIndex, Math.max(0, items.length - 1));

  useEffect(() => {
    if (!open) return;
    optionRefs.current[clampedIndex]?.scrollIntoView?.({ block: "nearest" });
  }, [clampedIndex, open]);

  if (!open) return null;

  const executeItem = async (item: PaletteItem | undefined) => {
    if (!item) return;
    setOpen(false);
    await item.run();
  };

  return (
    <div className="fixed inset-0 z-50 flex items-start justify-center bg-black/55 px-4 pt-20 backdrop-blur-xs">
      <button
        type="button"
        aria-label={t("common.close")}
        tabIndex={-1}
        onClick={() => setOpen(false)}
        className="absolute inset-0 cursor-default"
      />
      <div
        role="dialog"
        aria-modal="true"
        aria-label={t("cmdPalette.title")}
        data-testid="command-palette-modal"
        className="relative z-10 w-full max-w-xl overflow-hidden rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-2xl"
      >
        <div className="flex items-center gap-2.5 border-b border-[var(--border-subtle)] px-4 py-3">
          <Search className="h-4 w-4 shrink-0 text-[var(--text-secondary)]" />
          <input
            ref={inputRef}
            type="text"
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setSelectedIndex(0);
            }}
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                e.preventDefault();
                setOpen(false);
              } else if (e.key === "ArrowDown") {
                e.preventDefault();
                setSelectedIndex((prev) =>
                  items.length === 0 ? 0 : (prev + 1) % items.length,
                );
              } else if (e.key === "ArrowUp") {
                e.preventDefault();
                setSelectedIndex((prev) =>
                  items.length === 0
                    ? 0
                    : (prev - 1 + items.length) % items.length,
                );
              } else if (e.key === "Enter") {
                e.preventDefault();
                void executeItem(items[clampedIndex]);
              }
            }}
            placeholder={t("cmdPalette.placeholder")}
            aria-label={t("cmdPalette.placeholder")}
            className="w-full bg-transparent text-sm text-[var(--text-primary)] placeholder:text-[var(--text-secondary)] focus:outline-none"
          />
          <kbd className="rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--text-secondary)]">
            Esc
          </kbd>
        </div>

        <div className="max-h-80 overflow-y-auto p-2">
          {items.length === 0 ? (
            <div className="px-3 py-6 text-center text-xs text-[var(--text-secondary)]">
              {t("cmdPalette.empty")}
            </div>
          ) : (
            <ul role="listbox" className="space-y-0.5">
              {items.map((item, idx) => {
                const Icon = item.icon;
                const active = idx === clampedIndex;
                const showGroupHeader =
                  idx === 0 || items[idx - 1]?.group !== item.group;
                const groupLabel =
                  item.group === "capture"
                    ? t("cmdPalette.groupCapture")
                    : item.group === "tasks"
                      ? t("cmdPalette.groupTasks")
                      : t("cmdPalette.groupNav");
                return (
                  <li key={item.id}>
                    {showGroupHeader && (
                      <div className="px-3 pt-2 pb-1 text-[10px] font-semibold tracking-wider text-[var(--text-secondary)] uppercase">
                        {groupLabel}
                      </div>
                    )}
                    <button
                      ref={(el) => {
                        optionRefs.current[idx] = el;
                      }}
                      type="button"
                      role="option"
                      aria-selected={active}
                      onMouseEnter={() => setSelectedIndex(idx)}
                      onClick={() => void executeItem(item)}
                      className={`flex w-full items-center justify-between gap-3 rounded-xl px-3 py-2 text-left text-xs transition ${
                        active
                          ? "bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                          : "text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)]/60 hover:text-[var(--text-primary)]"
                      }`}
                    >
                      <span className="flex min-w-0 items-center gap-2.5">
                        <Icon
                          className="h-3.5 w-3.5 shrink-0"
                          style={
                            item.accentColor
                              ? { color: item.accentColor }
                              : undefined
                          }
                        />
                        <span className="truncate font-medium">
                          {item.label}
                        </span>
                      </span>
                      {item.subtitle && (
                        <span className="shrink-0 rounded-md bg-[var(--bg-canvas)] px-1.5 py-0.5 text-[10px] text-[var(--text-secondary)]">
                          {item.subtitle}
                        </span>
                      )}
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
        </div>

        <div className="border-t border-[var(--border-subtle)] bg-[var(--bg-canvas)]/60 px-4 py-2 text-[10px] text-[var(--text-secondary)]">
          {t("cmdPalette.footerHint")}
        </div>
      </div>
    </div>
  );
}
