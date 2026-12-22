import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type DragEvent,
  type FormEvent,
} from "react";
import {
  AlertCircle,
  AlertTriangle,
  BookmarkPlus,
  Check,
  CheckCircle2,
  ClipboardCopy,
  ClipboardPaste,
  Download,
  FileJson,
  FileUp,
  History,
  Layers,
  RotateCcw,
  Sparkles,
  Trash2,
  Upload,
  X,
} from "lucide-react";

import { saveTextFile } from "../lib/export";
import { useI18n } from "../lib/i18n";
import type {
  ImportConflictPolicy,
  PpfItemAction,
  PpfPreview,
} from "../lib/types";
import {
  dayRangeForIsoDate,
  formatLocalIsoDate,
  usePomodorumStore,
} from "../store/usePomodorumStore";
import { SessionSelect } from "./SessionSelect";

function formatMinsHm(totalMins: number): string {
  const h = Math.floor(totalMins / 60);
  const m = totalMins % 60;
  if (h === 0) return `${m}m`;
  if (m === 0) return `${h}h`;
  return `${h}h ${m}m`;
}

function formatHm(ms: number): string {
  const d = new Date(ms);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

function buildSamplePpf(todayIso: string, tz: string, lang: "es" | "en"): string {
  const isEn = lang === "en";
  return JSON.stringify(
    {
      schema: "pomodorum.plan/v1",
      plan_id: `plan-${todayIso}`,
      meta: {
        title: isEn ? "Weekly focus block" : "Bloque semanal de enfoque",
        description: isEn
          ? "Plan generated in PPF v1 format"
          : "Planificación generada en formato PPF v1",
        timezone: tz,
        anchor_date: todayIso,
      },
      categories: [
        { name: "Deep Work", color_hex: "#3B82F6", default_duration_mins: 50 },
        {
          name: isEn ? "Admin" : "Gestión",
          color_hex: "#E5953C",
          default_duration_mins: 25,
        },
      ],
      tasks: [
        {
          external_key: "task-core-1",
          title: isEn
            ? "Complete core module architecture"
            : "Completar arquitectura del módulo clave",
          description: isEn
            ? "Split into 50m deep focus blocks"
            : "Dividido en bloques profundos de 50m",
          category: "Deep Work",
          priority: "high",
          estimated_sessions: 2,
          due_relative: { day_offset: 0, time: "18:00" },
          pinned: true,
          recurrence: "none",
          destination: "todo",
        },
        {
          external_key: "inbox-sync-1",
          title: isEn
            ? "Review pending design notes"
            : "Revisar notas pendientes de diseño",
          category: isEn ? "Admin" : "Gestión",
          priority: "medium",
          due_relative: { day_offset: 0 },
          destination: "agenda_inbox",
        },
      ],
      events: [
        {
          external_key: "evt-deep-1",
          title: isEn ? "Protected deep block" : "Bloque profundo protegido",
          category: "Deep Work",
          relative: { day_offset: 0, start_time: "09:30", duration_mins: 90 },
          all_day: false,
          reminders_mins: [15, 5],
          linked_task_key: "task-core-1",
          target: "agenda",
        },
      ],
    },
    null,
    2,
  );
}

export function ImportPlanModal() {
  const open = usePomodorumStore((s) => s.importPlanModalOpen);
  const initialTab = usePomodorumStore((s) => s.importPlanInitialTab);
  const setImportPlanModalOpen = usePomodorumStore(
    (s) => s.setImportPlanModalOpen,
  );
  const selectedAgendaDate = usePomodorumStore((s) => s.selectedAgendaDate);
  const planTemplates = usePomodorumStore((s) => s.planTemplates);
  const planImports = usePomodorumStore((s) => s.planImports);

  const previewPlanImport = usePomodorumStore((s) => s.previewPlanImport);
  const executePlanImport = usePomodorumStore((s) => s.executePlanImport);
  const undoPlanImport = usePomodorumStore((s) => s.undoPlanImport);
  const exportPlanPpf = usePomodorumStore((s) => s.exportPlanPpf);
  const savePlanTemplate = usePomodorumStore((s) => s.savePlanTemplate);
  const deletePlanTemplate = usePomodorumStore((s) => s.deletePlanTemplate);
  const getPpfAiPrompt = usePomodorumStore((s) => s.getPpfAiPrompt);

  const { lang, locale, t } = useI18n();
  const todayIso = selectedAgendaDate || formatLocalIsoDate(Date.now());
  const localTz =
    Intl.DateTimeFormat().resolvedOptions().timeZone || "Europe/Madrid";

  const [tab, setTab] = useState<"import" | "templates" | "history">(
    initialTab,
  );
  const [rawJson, setRawJson] = useState("");
  const [anchorDateOverride, setAnchorDateOverride] = useState(todayIso);
  const [conflictPolicy, setConflictPolicy] =
    useState<ImportConflictPolicy>("skip");
  const [createMissingCats, setCreateMissingCats] = useState(true);
  const [preview, setPreview] = useState<PpfPreview | null>(null);
  const [excludedTasks, setExcludedTasks] = useState<number[]>([]);
  const [excludedEvents, setExcludedEvents] = useState<number[]>([]);
  const [draggingOver, setDraggingOver] = useState(false);

  const [promptCopied, setPromptCopied] = useState(false);
  const [statusBanner, setStatusBanner] = useState<string | null>(null);
  const [lastImportedId, setLastImportedId] = useState<string | null>(null);
  const [saveTplOpen, setSaveTplOpen] = useState(false);
  const [tplName, setTplName] = useState("");
  const [tplDesc, setTplDesc] = useState("");
  const [templateApplyAnchor, setTemplateApplyAnchor] = useState(todayIso);

  // Estado de exportación PPF v1
  const [exportTitle, setExportTitle] = useState(`Pomodorum ${todayIso}`);
  const [exportRelative, setExportRelative] = useState(true);
  const [exportedJson, setExportedJson] = useState("");
  const [exportCopied, setExportCopied] = useState(false);

  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const promptCopyTimerRef = useRef<number | null>(null);
  const exportCopyTimerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (promptCopyTimerRef.current !== null) {
        window.clearTimeout(promptCopyTimerRef.current);
      }
      if (exportCopyTimerRef.current !== null) {
        window.clearTimeout(exportCopyTimerRef.current);
      }
    };
  }, []);

  useEffect(() => {
    setTab(initialTab);
  }, [initialTab, open]);

  useEffect(() => {
    if (!open) return;
    setAnchorDateOverride(todayIso);
    setTemplateApplyAnchor(todayIso);
    setExportTitle(`Pomodorum ${todayIso}`);
    setStatusBanner(null);
    setLastImportedId(null);

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setImportPlanModalOpen(false);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, setImportPlanModalOpen, todayIso]);

  const runPreview = useCallback(
    async (
      jsonText: string,
      anchor: string,
      policy: ImportConflictPolicy,
      exTasks: number[],
      exEvents: number[],
      createCats: boolean,
    ) => {
      if (!jsonText.trim()) {
        setPreview(null);
        return;
      }
      const result = await previewPlanImport({
        raw_json: jsonText,
        anchor_date_override: anchor || null,
        conflict_policy: policy,
        default_timezone: localTz,
        excluded_task_indices: exTasks,
        excluded_event_indices: exEvents,
        create_missing_categories: createCats,
      });
      if (result) {
        setPreview(result);
      }
    },
    [localTz, previewPlanImport],
  );

  useEffect(() => {
    if (!open || tab !== "import") return;
    if (!rawJson.trim()) {
      setPreview(null);
      return;
    }
    const timer = window.setTimeout(() => {
      void runPreview(
        rawJson,
        anchorDateOverride,
        conflictPolicy,
        excludedTasks,
        excludedEvents,
        createMissingCats,
      );
    }, 150);
    return () => window.clearTimeout(timer);
  }, [
    anchorDateOverride,
    conflictPolicy,
    createMissingCats,
    excludedEvents,
    excludedTasks,
    open,
    rawJson,
    runPreview,
    tab,
  ]);

  if (!open) return null;

  const actionLabel = (action: PpfItemAction) => {
    switch (action) {
      case "create":
        return {
          text: t("plan.actionCreate"),
          cls: "bg-[var(--accent-ok)]/15 text-[var(--accent-ok)]",
        };
      case "update":
        return {
          text: t("plan.actionUpdate"),
          cls: "bg-[var(--accent-warn)]/15 text-[var(--accent-warn)]",
        };
      case "duplicate":
        return {
          text: t("plan.actionDuplicate"),
          cls: "bg-[#5B6EE1]/15 text-[#5B6EE1]",
        };
      case "skip":
        return {
          text: t("plan.actionSkip"),
          cls: "bg-[var(--bg-elevated)] text-[var(--text-secondary)]",
        };
    }
  };

  const handleCopyPrompt = async () => {
    const prompt = await getPpfAiPrompt(todayIso, localTz);
    if (!prompt) return;
    if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(prompt);
    }
    setPromptCopied(true);
    if (promptCopyTimerRef.current !== null) {
      window.clearTimeout(promptCopyTimerRef.current);
    }
    promptCopyTimerRef.current = window.setTimeout(() => {
      promptCopyTimerRef.current = null;
      setPromptCopied(false);
    }, 2200);
  };

  const applyNewJson = (text: string) => {
    setRawJson(text);
    setExcludedTasks([]);
    setExcludedEvents([]);
    setStatusBanner(null);
    setLastImportedId(null);
  };

  const handlePasteClipboard = async () => {
    if (
      typeof navigator === "undefined" ||
      !navigator.clipboard?.readText
    ) {
      return;
    }
    const text = await navigator.clipboard.readText();
    if (!text.trim()) return;
    applyNewJson(text);
  };

  const handleLoadFile = async (file: File) => {
    const text = await file.text();
    applyNewJson(text);
  };

  const handleDrop = (e: DragEvent<HTMLDivElement>) => {
    e.preventDefault();
    setDraggingOver(false);
    const file = e.dataTransfer.files?.[0];
    if (file) void handleLoadFile(file);
  };

  const handleExecuteImport = async () => {
    if (!preview?.can_import) return;
    const record = await executePlanImport({
      raw_json: rawJson,
      anchor_date_override: anchorDateOverride || null,
      conflict_policy: conflictPolicy,
      default_timezone: localTz,
      excluded_task_indices: excludedTasks,
      excluded_event_indices: excludedEvents,
      create_missing_categories: createMissingCats,
    });
    if (record) {
      setLastImportedId(record.id);
      setStatusBanner(
        t("plan.importedSuccess", {
          tasks: record.summary.tasks_created + record.summary.tasks_updated,
          inbox: record.summary.agenda_items_created,
          events: record.summary.events_created + record.summary.events_updated,
        }),
      );
      setPreview(null);
    }
  };

  const handleSaveTemplate = async (e: FormEvent) => {
    e.preventDefault();
    if (!tplName.trim() || !rawJson.trim()) return;
    const saved = await savePlanTemplate({
      id: null,
      name: tplName.trim(),
      description: tplDesc.trim(),
      ppf_json: rawJson,
    });
    if (saved) {
      setTplName("");
      setTplDesc("");
      setSaveTplOpen(false);
      setTab("templates");
    }
  };

  const handleApplyTemplate = (ppfJson: string) => {
    applyNewJson(ppfJson);
    setAnchorDateOverride(templateApplyAnchor);
    setTab("import");
  };

  const handleGenerateExport = async () => {
    const [startMs, endMs] = dayRangeForIsoDate(todayIso);
    const json = await exportPlanPpf({
      title: exportTitle.trim() || `Pomodorum ${todayIso}`,
      anchor_date: todayIso,
      start_ms: startMs,
      end_ms: endMs + 7 * 86_400_000,
      timezone: localTz,
      include_tasks: true,
      include_agenda_items: true,
      include_events: true,
      relative_dates: exportRelative,
    });
    if (json) setExportedJson(json);
  };

  const handleDownloadExport = () => {
    if (!exportedJson) return;
    void saveTextFile(
      `plan-${todayIso}.pomodorum.json`,
      exportedJson,
      "application/json;charset=utf-8",
      "json",
    )
      .then((saved) => {
        if (saved) {
          setStatusBanner(t("analytics.exportSaved", { path: saved }));
        }
      })
      .catch((err: unknown) => {
        const msg = err instanceof Error ? err.message : String(err);
        setStatusBanner(t("analytics.exportError", { error: msg }));
      });
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-label={t("plan.modalTitle")}
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) setImportPlanModalOpen(false);
      }}
    >
      <div className="flex max-h-[90vh] w-full max-w-4xl flex-col overflow-hidden rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-2xl">
        {/* Cabecera */}
        <div className="flex flex-col gap-3 border-b border-[var(--border-subtle)] px-5 py-3.5 sm:flex-row sm:flex-wrap sm:items-center sm:justify-between">
          <div className="flex items-start justify-between gap-3">
            <div className="flex items-center gap-2.5">
              <FileUp className="h-4.5 w-4.5 shrink-0 text-[var(--accent-focus)]" />
              <div>
                <h2 className="text-sm font-semibold text-[var(--text-primary)]">
                  {t("plan.modalTitle")}
                </h2>
                <p className="text-[11px] text-[var(--text-secondary)]">
                  {t("plan.modalSubtitle")}
                </p>
              </div>
            </div>
            <button
              type="button"
              onClick={() => setImportPlanModalOpen(false)}
              aria-label={t("common.close")}
              className="shrink-0 rounded-lg p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] sm:hidden"
            >
              <X className="h-4 w-4" />
            </button>
          </div>

          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-1">
              {(
                [
                  { id: "import", label: t("plan.tabImport"), icon: Upload },
                  { id: "templates", label: t("plan.tabTemplates"), icon: Layers },
                  { id: "history", label: t("plan.tabHistory"), icon: History },
                ] as const
              ).map((item) => {
                const Icon = item.icon;
                return (
                  <button
                    key={item.id}
                    type="button"
                    onClick={() => setTab(item.id)}
                    className={`inline-flex items-center gap-1.5 rounded-lg px-2.5 py-1 text-xs font-medium transition ${
                      tab === item.id
                        ? "bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs"
                        : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                    }`}
                  >
                    <Icon className="h-3.5 w-3.5" />
                    {item.label}
                  </button>
                );
              })}
            </div>

            <button
              type="button"
              onClick={() => setImportPlanModalOpen(false)}
              aria-label={t("common.close")}
              className="hidden shrink-0 rounded-lg p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] sm:inline-flex"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        {/* Cuerpo */}
        <div className="flex-1 space-y-4 overflow-y-auto p-5">
          {statusBanner && (
            <div className="flex items-center justify-between gap-2 rounded-xl border border-[var(--accent-ok)]/40 bg-[var(--accent-ok)]/10 px-3.5 py-2.5 text-xs font-medium text-[var(--accent-ok)]">
              <div className="flex items-center gap-2">
                <CheckCircle2 className="h-4 w-4 shrink-0" />
                <span>{statusBanner}</span>
              </div>
              {lastImportedId && (
                <button
                  type="button"
                  onClick={() => {
                    const id = lastImportedId;
                    setLastImportedId(null);
                    setStatusBanner(null);
                    void undoPlanImport(id);
                  }}
                  className="inline-flex h-7 items-center gap-1 rounded-lg border border-[var(--accent-ok)]/40 bg-[var(--bg-surface)] px-2.5 text-[11px] font-semibold text-[var(--text-primary)] hover:border-[var(--accent-focus)]"
                >
                  <RotateCcw className="h-3 w-3" />
                  {t("plan.undoNow")}
                </button>
              )}
            </div>
          )}

          {tab === "import" && (
            <>
              {/* Barra rápida para IAs y archivos */}
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2">
                  <button
                    type="button"
                    onClick={() => void handleCopyPrompt()}
                    className="inline-flex h-8 items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-xs font-medium text-[var(--text-primary)] hover:border-[var(--accent-focus)]"
                  >
                    {promptCopied ? (
                      <Check className="h-3.5 w-3.5 text-[var(--accent-ok)]" />
                    ) : (
                      <Sparkles className="h-3.5 w-3.5 text-[var(--accent-focus)]" />
                    )}
                    {promptCopied
                      ? t("plan.promptCopied")
                      : t("plan.copyAiPrompt")}
                  </button>
                  <button
                    type="button"
                    onClick={() => void handlePasteClipboard()}
                    className="inline-flex h-8 items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-xs font-medium text-[var(--text-primary)] hover:border-[var(--accent-focus)]"
                  >
                    <ClipboardPaste className="h-3.5 w-3.5 text-[var(--accent-focus)]" />
                    {t("plan.pasteClipboard")}
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      const sample = buildSamplePpf(
                        anchorDateOverride,
                        localTz,
                        lang,
                      );
                      applyNewJson(sample);
                    }}
                    className="inline-flex h-8 items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-xs font-medium text-[var(--text-primary)] hover:border-[var(--text-secondary)]"
                  >
                    <FileJson className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
                    {t("plan.loadExample")}
                  </button>
                  <button
                    type="button"
                    onClick={() => fileInputRef.current?.click()}
                    className="inline-flex h-8 items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-xs font-medium text-[var(--text-primary)] hover:border-[var(--text-secondary)]"
                  >
                    <Upload className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
                    {t("plan.loadFile")}
                  </button>
                  <input
                    ref={fileInputRef}
                    type="file"
                    accept=".json,.pomodorum.json,application/json"
                    className="hidden"
                    onChange={(e) => {
                      const f = e.target.files?.[0];
                      e.target.value = "";
                      if (f) void handleLoadFile(f);
                    }}
                  />
                </div>

                <div className="flex flex-wrap items-center gap-2">
                  <label className="flex items-center gap-1.5 text-[11px] text-[var(--text-secondary)]">
                    <span>{t("plan.anchorDate")}</span>
                    <input
                      type="date"
                      value={anchorDateOverride}
                      aria-label={t("plan.anchorDate")}
                      onChange={(e) => setAnchorDateOverride(e.target.value)}
                      className="tabular-nums h-8 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 text-xs text-[var(--text-primary)]"
                    />
                  </label>
                  <SessionSelect<ImportConflictPolicy>
                    ariaLabel={t("plan.conflictPolicy")}
                    value={conflictPolicy}
                    onChange={setConflictPolicy}
                    buttonClassName="h-8 rounded-lg bg-[var(--bg-elevated)] px-2.5 text-xs"
                    options={[
                      { value: "skip", label: t("plan.policySkip") },
                      { value: "update", label: t("plan.policyUpdate") },
                      { value: "duplicate", label: t("plan.policyDuplicate") },
                    ]}
                  />
                </div>
              </div>

              {/* Dropzone + Editor JSON */}
              <div
                onDragOver={(e) => {
                  e.preventDefault();
                  setDraggingOver(true);
                }}
                onDragLeave={() => setDraggingOver(false)}
                onDrop={handleDrop}
                className={`rounded-2xl border p-3 transition ${
                  draggingOver
                    ? "border-[var(--accent-focus)] bg-[var(--accent-focus)]/5"
                    : "border-[var(--border-subtle)] bg-[var(--bg-elevated)]/45"
                }`}
              >
                <p className="mb-2 text-[11px] text-[var(--text-secondary)]">
                  {t("plan.dropHint")}
                </p>
                <textarea
                  value={rawJson}
                  onChange={(e) => {
                    setRawJson(e.target.value);
                    setExcludedTasks([]);
                    setExcludedEvents([]);
                  }}
                  placeholder={t("plan.jsonPlaceholder")}
                  aria-label="JSON PPF v1"
                  rows={8}
                  className="w-full resize-y rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3 font-mono text-[11px] text-[var(--text-primary)] outline-none focus:border-[var(--accent-focus)]"
                />
                <div className="mt-2.5 flex flex-wrap items-center justify-between gap-2">
                  <label className="flex items-center gap-2 text-xs text-[var(--text-primary)]">
                    <input
                      type="checkbox"
                      checked={createMissingCats}
                      onChange={(e) => setCreateMissingCats(e.target.checked)}
                      className="h-3.5 w-3.5 accent-[var(--accent-focus)]"
                    />
                    <span>{t("plan.createMissingCategories")}</span>
                  </label>
                  <button
                    type="button"
                    disabled={!rawJson.trim()}
                    onClick={() =>
                      void runPreview(
                        rawJson,
                        anchorDateOverride,
                        conflictPolicy,
                        excludedTasks,
                        excludedEvents,
                        createMissingCats,
                      )
                    }
                    className="inline-flex h-8 items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 text-xs font-medium text-[var(--text-primary)] hover:border-[var(--accent-focus)] disabled:opacity-40"
                  >
                    {t("plan.previewBtn")}
                  </button>
                </div>
              </div>

              {/* Vista previa Dry-Run */}
              {preview && (
                <div
                  data-testid="ppf-preview-panel"
                  className="space-y-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)]/50 p-4"
                >
                  <div className="flex flex-wrap items-start justify-between gap-2">
                    <div>
                      <h3 className="text-sm font-semibold text-[var(--text-primary)]">
                        {preview.title || "PPF v1"}
                      </h3>
                      {preview.description && (
                        <p className="text-xs text-[var(--text-secondary)]">
                          {preview.description}
                        </p>
                      )}
                      <p className="tabular-nums mt-0.5 text-[11px] text-[var(--text-secondary)]">
                        {preview.resolved_anchor_date} ·{" "}
                        {preview.resolved_timezone}
                      </p>
                    </div>
                  </div>

                  {saveTplOpen && (
                    <form
                      onSubmit={(e) => void handleSaveTemplate(e)}
                      className="flex flex-wrap items-center gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3"
                    >
                      <input
                        type="text"
                        value={tplName}
                        onChange={(e) => setTplName(e.target.value)}
                        placeholder={t("plan.templateNamePlaceholder")}
                        className="h-8 min-w-[200px] flex-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 text-xs text-[var(--text-primary)]"
                      />
                      <input
                        type="text"
                        value={tplDesc}
                        onChange={(e) => setTplDesc(e.target.value)}
                        placeholder={t("plan.templateDescPlaceholder")}
                        className="h-8 min-w-[180px] flex-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 text-xs text-[var(--text-primary)]"
                      />
                      <button
                        type="submit"
                        disabled={!tplName.trim()}
                        className="h-8 rounded-lg bg-[var(--accent-focus)] px-3 text-xs font-semibold text-white disabled:opacity-40"
                      >
                        {t("agenda.save")}
                      </button>
                    </form>
                  )}

                  {/* Diagnóstico de errores y avisos */}
                  {preview.issues.length > 0 && (
                    <div className="space-y-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3">
                      <p className="text-[11px] font-semibold uppercase tracking-wide text-[var(--text-secondary)]">
                        {t("plan.issuesTitle")}
                      </p>
                      {preview.issues.map((issue, idx) => (
                        <div
                          key={`${issue.path}-${idx}`}
                          className={`flex items-start gap-2 text-xs ${
                            issue.severity === "error"
                              ? "text-[var(--accent-focus)]"
                              : "text-[var(--accent-warn)]"
                          }`}
                        >
                          {issue.severity === "error" ? (
                            <AlertCircle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                          ) : (
                            <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                          )}
                          <span>
                            <code className="font-mono text-[11px]">
                              {issue.path}
                            </code>
                            : {issue.message}
                          </span>
                        </div>
                      ))}
                    </div>
                  )}

                  {/* Resumen de conteos */}
                  <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
                    <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2.5">
                      <span className="text-[10px] uppercase text-[var(--text-secondary)]">
                        {t("plan.summaryCategories")}
                      </span>
                      <p className="tabular-nums text-base font-semibold text-[var(--text-primary)]">
                        {preview.categories.length}
                      </p>
                    </div>
                    <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2.5">
                      <span className="text-[10px] uppercase text-[var(--text-secondary)]">
                        {t("plan.summaryTasks")}
                      </span>
                      <p className="tabular-nums text-base font-semibold text-[var(--text-primary)]">
                        {preview.tasks.length - excludedTasks.length}
                      </p>
                    </div>
                    <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2.5">
                      <span className="text-[10px] uppercase text-[var(--text-secondary)]">
                        {t("plan.summaryEvents")}
                      </span>
                      <p className="tabular-nums text-base font-semibold text-[var(--text-primary)]">
                        {preview.events.length - excludedEvents.length}
                      </p>
                    </div>
                    <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2.5">
                      <span className="text-[10px] uppercase text-[var(--text-secondary)]">
                        {t("plan.summaryEstLoad")}
                      </span>
                      <p className="tabular-nums text-base font-semibold text-[var(--text-primary)]">
                        {formatMinsHm(preview.total_estimated_task_mins)}
                      </p>
                    </div>
                  </div>

                  {/* Impacto en Time Budget */}
                  {preview.day_budgets.length > 0 && (
                    <div className="space-y-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3">
                      <p className="text-[11px] font-semibold uppercase tracking-wide text-[var(--text-secondary)]">
                        {t("plan.budgetComparison")}
                      </p>
                      <div className="space-y-1">
                        {preview.day_budgets.map((b) => (
                          <div
                            key={b.agenda_date}
                            className="flex flex-wrap items-center justify-between gap-2 text-xs"
                          >
                            <span className="tabular-nums font-medium text-[var(--text-primary)]">
                              {b.agenda_date}
                            </span>
                            <span
                              className={`tabular-nums ${
                                b.after.overload_mins > 0
                                  ? "text-[var(--accent-warn)]"
                                  : "text-[var(--text-secondary)]"
                              }`}
                            >
                              {t("plan.budgetBeforeAfter", {
                                beforeFree: formatMinsHm(
                                  b.before.available_focus_mins,
                                ),
                                afterFree: formatMinsHm(
                                  b.after.available_focus_mins,
                                ),
                                afterPlanned: formatMinsHm(
                                  b.after.planned_tasks_mins,
                                ),
                              })}
                              {b.after.overload_mins > 0 &&
                                ` (+${formatMinsHm(b.after.overload_mins)})`}
                            </span>
                          </div>
                        ))}
                      </div>
                    </div>
                  )}

                  {/* Lista interactiva de tareas y eventos con exclusión */}
                  {preview.tasks.length > 0 && (
                    <div className="space-y-1.5">
                      <p className="text-[11px] font-semibold uppercase tracking-wide text-[var(--text-secondary)]">
                        {t("plan.summaryTasks")}
                      </p>
                      {preview.tasks.map((task) => {
                        const excluded = excludedTasks.includes(task.index);
                        const badge = actionLabel(
                          excluded ? "skip" : task.action,
                        );
                        return (
                          <label
                            key={task.index}
                            className={`flex items-center justify-between gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-xs ${
                              excluded ? "opacity-55" : ""
                            }`}
                          >
                            <div className="flex min-w-0 items-center gap-2">
                              <input
                                type="checkbox"
                                checked={!excluded}
                                onChange={(e) => {
                                  if (e.target.checked) {
                                    setExcludedTasks((prev) =>
                                      prev.filter((i) => i !== task.index),
                                    );
                                  } else {
                                    setExcludedTasks((prev) => [
                                      ...prev,
                                      task.index,
                                    ]);
                                  }
                                }}
                                className="h-3.5 w-3.5 accent-[var(--accent-focus)]"
                              />
                              <span className="truncate font-medium text-[var(--text-primary)]">
                                {task.title}
                              </span>
                              <span className="rounded bg-[var(--bg-elevated)] px-1.5 py-0.5 text-[10px] text-[var(--text-secondary)]">
                                {task.destination === "agenda_inbox"
                                  ? t("nav.agenda")
                                  : "To-Do"}
                              </span>
                              {task.estimated_mins && (
                                <span className="tabular-nums text-[10px] text-[var(--text-secondary)]">
                                  {task.estimated_mins}m
                                </span>
                              )}
                            </div>
                            <span
                              className={`shrink-0 rounded-full px-2 py-0.5 text-[10px] font-medium ${badge.cls}`}
                            >
                              {badge.text}
                            </span>
                          </label>
                        );
                      })}
                    </div>
                  )}

                  {preview.events.length > 0 && (
                    <div className="space-y-1.5">
                      <p className="text-[11px] font-semibold uppercase tracking-wide text-[var(--text-secondary)]">
                        {t("plan.summaryEvents")}
                      </p>
                      {preview.events.map((ev) => {
                        const excluded = excludedEvents.includes(ev.index);
                        const badge = actionLabel(
                          excluded ? "skip" : ev.action,
                        );
                        return (
                          <label
                            key={ev.index}
                            className={`flex items-center justify-between gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-xs ${
                              excluded ? "opacity-55" : ""
                            }`}
                          >
                            <div className="flex min-w-0 items-center gap-2">
                              <input
                                type="checkbox"
                                checked={!excluded}
                                onChange={(e) => {
                                  if (e.target.checked) {
                                    setExcludedEvents((prev) =>
                                      prev.filter((i) => i !== ev.index),
                                    );
                                  } else {
                                    setExcludedEvents((prev) => [
                                      ...prev,
                                      ev.index,
                                    ]);
                                  }
                                }}
                                className="h-3.5 w-3.5 accent-[var(--accent-focus)]"
                              />
                              <span className="truncate font-medium text-[var(--text-primary)]">
                                {ev.title}
                              </span>
                              <span className="tabular-nums text-[10px] text-[var(--text-secondary)]">
                                {ev.date_iso} ·{" "}
                                {ev.all_day
                                  ? t("agenda.eventAllDay")
                                  : `${formatHm(ev.starts_at_ms)}–${formatHm(ev.ends_at_ms)}`}
                              </span>
                            </div>
                            <span
                              className={`shrink-0 rounded-full px-2 py-0.5 text-[10px] font-medium ${badge.cls}`}
                            >
                              {badge.text}
                            </span>
                          </label>
                        );
                      })}
                    </div>
                  )}
                </div>
              )}
            </>
          )}

          {tab === "templates" && (
            <div className="space-y-3">
              <div className="flex items-center justify-between gap-2">
                <span className="text-xs text-[var(--text-secondary)]">
                  {t("plan.applyTemplate")}
                </span>
                <input
                  type="date"
                  value={templateApplyAnchor}
                  onChange={(e) => setTemplateApplyAnchor(e.target.value)}
                  className="tabular-nums h-8 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 text-xs text-[var(--text-primary)]"
                />
              </div>

              {planTemplates.length === 0 ? (
                <p className="rounded-2xl border border-dashed border-[var(--border-subtle)] p-6 text-center text-xs text-[var(--text-secondary)]">
                  {t("plan.templatesEmpty")}
                </p>
              ) : (
                <div className="space-y-2">
                  {planTemplates.map((tpl) => (
                    <div
                      key={tpl.id}
                      className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)]/55 p-3.5"
                    >
                      <div className="min-w-0 flex-1">
                        <p className="text-sm font-semibold text-[var(--text-primary)]">
                          {tpl.name}
                        </p>
                        {tpl.description && (
                          <p className="text-xs text-[var(--text-secondary)]">
                            {tpl.description}
                          </p>
                        )}
                      </div>
                      <div className="flex items-center gap-2">
                        <button
                          type="button"
                          onClick={() => handleApplyTemplate(tpl.ppf_json)}
                          className="h-8 rounded-xl bg-[var(--accent-focus)] px-3 text-xs font-semibold text-white hover:brightness-110"
                        >
                          {t("plan.applyTemplate")}
                        </button>
                        <button
                          type="button"
                          onClick={() => void deletePlanTemplate(tpl.id)}
                          aria-label={t("tasks.delete")}
                          className="rounded-lg p-1.5 text-[var(--text-secondary)] hover:text-[var(--accent-focus)]"
                        >
                          <Trash2 className="h-4 w-4" />
                        </button>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}

          {tab === "history" && (
            <div className="space-y-5">
              {/* Exportar PPF v1 */}
              <div className="space-y-2.5 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)]/45 p-4">
                <h3 className="text-xs font-semibold uppercase tracking-wide text-[var(--text-secondary)]">
                  {t("plan.exportTitle")}
                </h3>
                <div className="flex flex-wrap items-center gap-2.5">
                  <input
                    type="text"
                    value={exportTitle}
                    onChange={(e) => setExportTitle(e.target.value)}
                    placeholder={t("plan.exportPlanName")}
                    className="h-8 min-w-[180px] flex-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 text-xs text-[var(--text-primary)]"
                  />
                  <label className="flex items-center gap-1.5 text-xs text-[var(--text-primary)]">
                    <input
                      type="checkbox"
                      checked={exportRelative}
                      onChange={(e) => setExportRelative(e.target.checked)}
                      className="h-3.5 w-3.5 accent-[var(--accent-focus)]"
                    />
                    <span>{t("plan.exportRelative")}</span>
                  </label>
                  <button
                    type="button"
                    onClick={() => void handleGenerateExport()}
                    className="h-8 rounded-xl bg-[var(--accent-focus)] px-3 text-xs font-semibold text-white hover:brightness-110"
                  >
                    {t("plan.exportGenerate")}
                  </button>
                </div>

                {exportedJson && (
                  <div className="space-y-2">
                    <textarea
                      readOnly
                      value={exportedJson}
                      rows={6}
                      className="w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-2.5 font-mono text-[11px] text-[var(--text-primary)]"
                    />
                    <div className="flex items-center gap-2">
                      <button
                        type="button"
                        onClick={() => {
                          if (
                            typeof navigator !== "undefined" &&
                            navigator.clipboard?.writeText
                          ) {
                            void navigator.clipboard.writeText(exportedJson);
                          }
                          setExportCopied(true);
                          if (exportCopyTimerRef.current !== null) {
                            window.clearTimeout(exportCopyTimerRef.current);
                          }
                          exportCopyTimerRef.current = window.setTimeout(() => {
                            exportCopyTimerRef.current = null;
                            setExportCopied(false);
                          }, 2000);
                        }}
                        className="inline-flex h-8 items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 text-xs font-medium text-[var(--text-primary)]"
                      >
                        <ClipboardCopy className="h-3.5 w-3.5" />
                        {exportCopied ? "OK" : t("plan.exportCopy")}
                      </button>
                      <button
                        type="button"
                        onClick={handleDownloadExport}
                        className="inline-flex h-8 items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 text-xs font-medium text-[var(--text-primary)]"
                      >
                        <Download className="h-3.5 w-3.5" />
                        {t("plan.exportDownload")}
                      </button>
                    </div>
                  </div>
                )}
              </div>

              {/* Historial + Deshacer lote */}
              <div className="space-y-2">
                <h3 className="text-xs font-semibold uppercase tracking-wide text-[var(--text-secondary)]">
                  {t("plan.historyTitle")}
                </h3>
                {planImports.length === 0 ? (
                  <p className="rounded-2xl border border-dashed border-[var(--border-subtle)] p-6 text-center text-xs text-[var(--text-secondary)]">
                    {t("plan.historyEmpty")}
                  </p>
                ) : (
                  <div className="space-y-2">
                    {planImports.map((rec) => (
                      <div
                        key={rec.id}
                        className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)]/55 p-3"
                      >
                        <div>
                          <div className="flex items-center gap-2">
                            <p className="text-xs font-semibold text-[var(--text-primary)]">
                              {rec.title}
                            </p>
                            {rec.undone_at_ms !== null && (
                              <span className="rounded-full bg-[var(--bg-surface)] px-2 py-0.5 text-[10px] text-[var(--text-secondary)]">
                                {t("plan.undoneBadge")}
                              </span>
                            )}
                          </div>
                          <p className="tabular-nums mt-0.5 text-[11px] text-[var(--text-secondary)]">
                            {new Date(rec.imported_at_ms).toLocaleString(locale)}{" "}
                            ·{" "}
                            {rec.summary.tasks_created +
                              rec.summary.tasks_updated}{" "}
                            {t("plan.summaryTasks").toLowerCase()} ·{" "}
                            {rec.summary.events_created +
                              rec.summary.events_updated}{" "}
                            {t("plan.summaryEvents").toLowerCase()}
                          </p>
                        </div>

                        {rec.undone_at_ms === null && (
                          <button
                            type="button"
                            onClick={() => void undoPlanImport(rec.id)}
                            className="inline-flex h-8 items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 text-xs font-medium text-[var(--accent-focus)] hover:border-[var(--accent-focus)]"
                          >
                            <RotateCcw className="h-3.5 w-3.5" />
                            {t("plan.undoBtn")}
                          </button>
                        )}
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </div>
          )}
        </div>

        {/* Footer fijo en pestaña Importar */}
        {tab === "import" && (() => {
          const actionableTasks = preview
            ? preview.tasks.filter(
                (tk) =>
                  tk.action !== "skip" && !excludedTasks.includes(tk.index),
              ).length
            : 0;
          const actionableEvents = preview
            ? preview.events.filter(
                (ev) =>
                  ev.action !== "skip" && !excludedEvents.includes(ev.index),
              ).length
            : 0;
          const categoriesToCreate = preview
            ? preview.categories.filter((c) => c.action === "create").length
            : 0;
          const hasActionable =
            actionableTasks > 0 ||
            actionableEvents > 0 ||
            categoriesToCreate > 0;

          return (
            <div className="flex flex-wrap items-center justify-between gap-3 border-t border-[var(--border-subtle)] bg-[var(--bg-elevated)]/40 px-5 py-3">
              <span className="text-xs text-[var(--text-secondary)]">
                {!preview || !rawJson.trim()
                  ? t("plan.footerEmptyHint")
                  : !preview.can_import
                    ? t("plan.footerErrorsHint", {
                        count: preview.issues.filter(
                          (i) => i.severity === "error",
                        ).length,
                      })
                    : `${preview.resolved_anchor_date} · ${formatMinsHm(preview.total_estimated_task_mins)}`}
              </span>

              <div className="flex flex-wrap items-center gap-2">
                <button
                  type="button"
                  disabled={!preview?.can_import}
                  onClick={() => setSaveTplOpen((v) => !v)}
                  className="inline-flex h-9 items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 text-xs font-medium text-[var(--text-primary)] hover:border-[var(--accent-focus)] disabled:opacity-40"
                >
                  <BookmarkPlus className="h-3.5 w-3.5 text-[var(--accent-warn)]" />
                  {t("plan.saveAsTemplate")}
                </button>
                <button
                  type="button"
                  disabled={!preview?.can_import || !hasActionable}
                  onClick={() => void handleExecuteImport()}
                  className="inline-flex h-9 items-center gap-1.5 rounded-xl bg-[var(--accent-focus)] px-4 text-xs font-semibold text-white hover:brightness-110 disabled:opacity-40"
                >
                  <CheckCircle2 className="h-3.5 w-3.5" />
                  {preview?.can_import
                    ? t("plan.importBtnCount", {
                        tasks: actionableTasks,
                        events: actionableEvents,
                      })
                    : t("plan.importBtn")}
                </button>
              </div>
            </div>
          );
        })()}
      </div>
    </div>
  );
}
