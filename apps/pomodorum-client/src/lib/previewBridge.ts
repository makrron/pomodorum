import { sessionAudio } from "./audio";
import { trimTrailingChar } from "./stringUtils";

function randomHex(byteLen: number): string {
  const bytes = new Uint8Array(byteLen);
  globalThis.crypto.getRandomValues(bytes);
  return Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
}
import type {
  AgendaEvent,
  AppUpdateInfo,
  BackgroundSound,
  AgendaEventPromotionResult,
  AgendaItem,
  AgendaTaskPromotionResult,
  AnalyticsReport,
  BackupInfo,
  BackupRestoreReport,
  BlockPack,
  BlockRule,
  BlockRuleType,
  BlockerStatus,
  CalendarAccount,
  CalendarSubcalendar,
  CalendarSyncSummary,
  CaptureAgendaItemPayload,
  Category,
  CategoryBreakdown,
  DayBucket,
  DiscoveredApp,
  DiscoveredLanPeer,
  DuplicateSessionPayload,
  EventReminderSource,
  ExecutePlanImportPayload,
  ExportPlanPayload,
  ExtensionBridgeStatus,
  ExternalCalendarEvent,
  FocusRating,
  IdleDetectedEvent,
  IdleResolution,
  ImportConflictPolicy,
  IntentionSuggestion,
  LogManualSessionPayload,
  McpStatus,
  MergeSessionsPayload,
  P2pPairCodeInfo,
  PairSyncServerPayload,
  PlanImportRecord,
  PlanTemplate,
  PlatformCapabilities,
  PpfDayBudgetPreview,
  PpfItemAction,
  PpfPreview,
  PpfPreviewCategory,
  PpfPreviewEvent,
  PpfPreviewTask,
  PpfTaskDestination,
  PpfValidationIssue,
  Preferences,
  PreviewPlanImportPayload,
  PromoteAgendaToEventPayload,
  PromoteAgendaToTaskPayload,
  RecoveryReport,
  RecurrenceRule,
  RescheduleAgendaEventPayload,
  RescheduleSessionPayload,
  SaveAgendaEventPayload,
  SaveCalendarAccountPayload,
  SavePlanTemplatePayload,
  SaveReflectionPayload,
  SaveSyncConfigPayload,
  SaveTaskPayload,
  SaveWebhookPayload,
  Session,
  SessionHistoryItem,
  SplitSessionPayload,
  SplitSessionResult,
  StartFocusPayload,
  SyncRunReport,
  SyncStatusSnapshot,
  SystemCalendarInfo,
  Task,
  TaskStatus,
  TaskTimeStats,
  TaskWithStats,
  TimeBudgetSummary,
  TimerSnapshot,
  TodaySummary,
  UpcomingEventReminder,
  UpdateAgendaItemPayload,
  UpdateSessionPayload,
  WebhookDeliveryResult,
  WebhookEndpoint,
} from "./types";

const DAY_MS = 86_400_000;
const STORAGE_KEY = "pomodorum_preview_state_v1";

interface PersistedPreviewState {
  categories: Category[];
  sessions: Session[];
  tasks?: Task[];
  agendaItems?: AgendaItem[];
  agendaEvents?: AgendaEvent[];
  planImports?: PlanImportRecord[];
  planTemplates?: PlanTemplate[];
  webhooks?: WebhookEndpoint[];
  blockRules: BlockRule[];
  preferences: Preferences;
  calendarAccounts: CalendarAccount[];
  externalEvents: ExternalCalendarEvent[];
}

const DEFAULT_PREFERENCES: Preferences = {
  focus_duration_mins: 25,
  short_break_mins: 5,
  long_break_mins: 15,
  sessions_before_long_break: 4,
  daily_goal_sessions: 8,
  snap_interval_mins: 5,
  breathing_enabled: true,
  breathing_duration_secs: 10,
  overflow_enabled: true,
  auto_start_break: false,
  ask_for_reflection: true,
  ending_soon_enabled: true,
  ending_soon_mins: 2,
  presence_interval_mins: 10,
  sound_enabled: true,
  sound_volume: 70,
  background_sound: "none",
  theme: "dark",
  language: "es",
  calendar_auto_export_focus: false,
  calendar_export_include_notes: true,
  calendar_export_include_breaks: false,
  calendar_refresh_interval_mins: 10,
  blocker_enabled: false,
  dnd_enabled: false,
  native_audio_enabled: false,
  event_reminders_enabled: true,
  default_event_reminder_mins: [15, 5],
  event_reminders_during_focus: "banner_only",
  workday_duration_mins: 480,
  idle_detection_enabled: true,
  idle_threshold_mins: 5,
  backup_retention_days: 14,
  mcp_enabled: true,
  mcp_allow_timer_control: false,
  mcp_allow_destructive_actions: false,
  updated_at_ms: 0,
};

function formatMmSs(ms: number): string {
  const totalSecs = ms <= 0 ? 0 : Math.ceil(ms / 1000);
  const mins = Math.floor(totalSecs / 60);
  const secs = totalSecs % 60;
  return `${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
}

function moodToRating(mood: SaveReflectionPayload["mood"]): FocusRating | null {
  if (!mood) return null;
  if (mood === "energized" || mood === "focused") return "focused";
  if (mood === "distracted") return "distracted";
  return "neutral";
}

function buildSeedSessions(categories: Category[]): Session[] {
  const now = Date.now();
  const d = new Date(now);
  const todayStart = new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const c0 = categories[0]?.id ?? null;
  const c1 = categories[1]?.id ?? null;
  const c2 = categories[2]?.id ?? null;

  return [
    {
      id: "seed-1",
      kind: "focus",
      category_id: c0,
      task_id: "task-seed-1",
      intention: "Write article about Pomodoro",
      notes: "Estructurada la introducción y el flujo de overflow.",
      focus_rating: "focused",
      planned_duration_ms: 39 * 60_000,
      actual_duration_ms: 39 * 60_000,
      paused_duration_ms: 0,
      status: "completed",
      started_at_ms: todayStart + 9 * 3_600_000 + 15 * 60_000,
      ended_at_ms: todayStart + 9 * 3_600_000 + 54 * 60_000,
      updated_at_ms: now,
      deleted_at_ms: null,
    },
    {
      id: "seed-2",
      kind: "short_break",
      category_id: null,
      intention: "Descanso corto",
      notes: "",
      focus_rating: null,
      planned_duration_ms: 5 * 60_000,
      actual_duration_ms: 5 * 60_000,
      paused_duration_ms: 0,
      status: "completed",
      started_at_ms: todayStart + 9 * 3_600_000 + 55 * 60_000,
      ended_at_ms: todayStart + 10 * 3_600_000,
      updated_at_ms: now,
      deleted_at_ms: null,
    },
    {
      id: "seed-3",
      kind: "focus",
      category_id: c1,
      intention: "Research SwiftUI & Rust IPC",
      notes: "Revisado tauri-specta y BoxFuture en dominio.",
      focus_rating: "focused",
      planned_duration_ms: 25 * 60_000,
      actual_duration_ms: 28 * 60_000,
      paused_duration_ms: 0,
      status: "completed",
      started_at_ms: todayStart - DAY_MS + 11 * 3_600_000,
      ended_at_ms: todayStart - DAY_MS + 11 * 3_600_000 + 28 * 60_000,
      updated_at_ms: now,
      deleted_at_ms: null,
    },
    {
      id: "seed-4",
      kind: "focus",
      category_id: c2,
      intention: "Design Session Dial & Calendar",
      notes: "Ajustado snap de 5 min y bloque rayado de preview.",
      focus_rating: "neutral",
      planned_duration_ms: 45 * 60_000,
      actual_duration_ms: 45 * 60_000,
      paused_duration_ms: 60_000,
      status: "completed",
      started_at_ms: todayStart - 2 * DAY_MS + 16 * 3_600_000,
      ended_at_ms: todayStart - 2 * DAY_MS + 16 * 3_600_000 + 45 * 60_000,
      updated_at_ms: now,
      deleted_at_ms: null,
    },
  ];
}

function buildSeedTasks(categories: Category[]): Task[] {
  const now = Date.now();
  const c0 = categories[0]?.id ?? null;
  const c1 = categories[1]?.id ?? null;
  const c2 = categories[2]?.id ?? null;
  return [
    {
      id: "task-seed-1",
      title: "Write article about Pomodoro",
      description: "Borrador de arquitectura y flujo de overflow.",
      category_id: c0,
      status: "in_progress",
      priority: "high",
      estimated_mins: 75,
      due_at_ms: null,
      sort_order: 0,
      completed_at_ms: null,
      created_at_ms: now - 2 * DAY_MS,
      updated_at_ms: now,
      deleted_at_ms: null,
    },
    {
      id: "task-seed-2",
      title: "Review CalDAV timezone tests",
      description: "Validar cambios de horario DST en chrono-tz.",
      category_id: c1,
      status: "todo",
      priority: "medium",
      estimated_mins: 50,
      due_at_ms: null,
      sort_order: 1,
      completed_at_ms: null,
      created_at_ms: now - DAY_MS,
      updated_at_ms: now,
      deleted_at_ms: null,
    },
    {
      id: "task-seed-3",
      title: "Polish light theme dial ticks",
      description: "",
      category_id: c2,
      status: "done",
      priority: "low",
      estimated_mins: 25,
      due_at_ms: null,
      sort_order: 2,
      completed_at_ms: now - DAY_MS,
      created_at_ms: now - 3 * DAY_MS,
      updated_at_ms: now - DAY_MS,
      deleted_at_ms: null,
    },
  ];
}
export class BrowserPreviewBridge {
  private previewBackups: BackupInfo[] = [];
  private categories: Category[] = [
    {
      id: "cat-session",
      name: "Session",
      color_hex: "#DF4848",
      default_duration_mins: 25,
      sort_order: 0,
      created_at_ms: 0,
      updated_at_ms: 0,
      deleted_at_ms: null,
    },
    {
      id: "cat-learn",
      name: "Learn",
      color_hex: "#78B833",
      default_duration_mins: 25,
      sort_order: 1,
      created_at_ms: 0,
      updated_at_ms: 0,
      deleted_at_ms: null,
    },
    {
      id: "cat-design",
      name: "Design",
      color_hex: "#3DA68A",
      default_duration_mins: 45,
      sort_order: 2,
      created_at_ms: 0,
      updated_at_ms: 0,
      deleted_at_ms: null,
    },
    {
      id: "cat-personal",
      name: "Personal",
      color_hex: "#9B5DE5",
      default_duration_mins: 15,
      sort_order: 3,
      created_at_ms: 0,
      updated_at_ms: 0,
      deleted_at_ms: null,
    },
  ];

  private sessions: Session[];
  private tasks: Task[];
  private agendaItems: AgendaItem[] = [];
  private agendaEvents: AgendaEvent[] = [];
  private planImports: PlanImportRecord[] = [];
  private planTemplates: PlanTemplate[] = [];
  private webhooks: WebhookEndpoint[] = [];
  private blockRules: BlockRule[] = [
    {
      id: "rule-1",
      rule_type: "website",
      pattern: "x.com",
      enabled: true,
      category_id: null,
      created_at_ms: 0,
      updated_at_ms: 0,
      deleted_at_ms: null,
    },
    {
      id: "rule-2",
      rule_type: "website",
      pattern: "youtube.com",
      enabled: true,
      category_id: null,
      created_at_ms: 0,
      updated_at_ms: 0,
      deleted_at_ms: null,
    },
  ];

  private preferences: Preferences = { ...DEFAULT_PREFERENCES };
  private previewExtensionToken = "preview-ext-token-0123456789abcdef0123456789abcdef";
  private calendarAccounts: CalendarAccount[] = [];
  private externalEvents: ExternalCalendarEvent[] = [];
  private miniTimerVisible = false;
  private snapshot: TimerSnapshot = {
    phase: "idle",
    session_id: null,
    category_id: null,
    task_id: null,
    intention: "",
    notes: "",
    remaining_ms: 0,
    overtime_ms: 0,
    planned_duration_ms: 0,
    started_at_utc_ms: null,
    formatted_remaining: "00:00",
    suggested_break: null,
    active_break_kind: null,
    completed_focus_count: 1,
  };

  private listeners = new Set<(snap: TimerSnapshot) => void>();
  private prefListeners = new Set<(prefs: Preferences) => void>();
  private reminderListeners = new Set<(rem: UpcomingEventReminder) => void>();
  private reminderDeliveries = new Map<
    string,
    { snoozedUntilMs: number | null; dismissedAtMs: number | null }
  >();
  private ticker: number | null = null;
  private pendingFocusMs = 25 * 60_000;

  constructor() {
    const restored = this.loadFromStorage();
    if (restored) {
      this.categories = restored.categories;
      this.sessions = restored.sessions;
      this.tasks = Array.isArray(restored.tasks)
        ? restored.tasks
        : buildSeedTasks(this.categories);
      this.agendaItems = Array.isArray(restored.agendaItems)
        ? restored.agendaItems
        : [];
      this.agendaEvents = Array.isArray(restored.agendaEvents)
        ? restored.agendaEvents
        : [];
      this.planImports = Array.isArray(restored.planImports)
        ? restored.planImports
        : [];
      this.planTemplates = Array.isArray(restored.planTemplates)
        ? restored.planTemplates
        : [];
      this.webhooks = Array.isArray(restored.webhooks) ? restored.webhooks : [];
      this.blockRules = (restored.blockRules ?? []).map((r) => ({
        ...r,
        category_id: r.category_id ?? null,
      }));
      this.preferences = { ...DEFAULT_PREFERENCES, ...restored.preferences };
      this.calendarAccounts = restored.calendarAccounts;
      this.externalEvents = restored.externalEvents;
      return;
    }

    this.sessions = buildSeedSessions(this.categories);
    this.tasks = buildSeedTasks(this.categories);
    const now = Date.now();
    const d = new Date(now);
    const todayStart = new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
    this.calendarAccounts = [
      {
        id: "cal-preview-1",
        provider: "cal_dav",
        display_name: "Trabajo (Demo)",
        endpoint_url: "https://my-server.local:5232/demo/work",
        calendar_href: "/demo/work",
        username: "demo",
        color_hex: "#5B6EE1",
        read_enabled: true,
        write_target: false,
        sync_cursor: null,
        last_synced_at_ms: now,
        last_error: null,
        created_at_ms: now,
        updated_at_ms: now,
        deleted_at_ms: null,
      },
    ];
    this.externalEvents = [
      {
        id: "ext-allday-1",
        account_id: "cal-preview-1",
        external_uid: "demo-allday-1",
        title: "Release Week · Q4",
        description: "",
        location: "",
        meeting_url: null,
        starts_at_ms: todayStart,
        ends_at_ms: todayStart + DAY_MS,
        all_day: true,
        color_hex: "#5B6EE1",
        calendar_name: "Trabajo (Demo)",
        is_pomodorum_export: false,
        updated_at_ms: now,
      },
      {
        id: "ext-ev-1",
        account_id: "cal-preview-1",
        external_uid: "demo-ev-1",
        title: "Design Sync",
        description: "Revisión de interfaz de calendario",
        location: "Google Meet",
        meeting_url: "https://meet.google.com/demo-sync",
        starts_at_ms: todayStart + 12 * 3_600_000,
        ends_at_ms: todayStart + 12 * 3_600_000 + 30 * 60_000,
        all_day: false,
        color_hex: "#5B6EE1",
        calendar_name: "Trabajo (Demo)",
        is_pomodorum_export: false,
        updated_at_ms: now,
      },
    ];
  }

  private loadFromStorage(): PersistedPreviewState | null {
    if (typeof window === "undefined") return null;
    try {
      const storage = window.localStorage;
      if (!storage || typeof storage.getItem !== "function") return null;
      const raw = storage.getItem(STORAGE_KEY);
      if (!raw) return null;
      const parsed = JSON.parse(raw) as Partial<PersistedPreviewState>;
      if (
        !Array.isArray(parsed.categories) ||
        !Array.isArray(parsed.sessions) ||
        !Array.isArray(parsed.blockRules) ||
        !Array.isArray(parsed.calendarAccounts) ||
        !Array.isArray(parsed.externalEvents) ||
        !parsed.preferences
      ) {
        return null;
      }
      return parsed as PersistedPreviewState;
    } catch {
      return null;
    }
  }

  private persist(): void {
    if (typeof window === "undefined") return;
    try {
      const storage = window.localStorage;
      if (!storage || typeof storage.setItem !== "function") return;
      const state: PersistedPreviewState = {
        categories: this.categories,
        sessions: this.sessions,
        tasks: this.tasks,
        agendaItems: this.agendaItems,
        agendaEvents: this.agendaEvents,
        planImports: this.planImports,
        planTemplates: this.planTemplates,
        webhooks: this.webhooks,
        blockRules: this.blockRules,
        preferences: this.preferences,
        calendarAccounts: this.calendarAccounts,
        externalEvents: this.externalEvents,
      };
      storage.setItem(STORAGE_KEY, JSON.stringify(state));
    } catch {
      // Ignorar cuota llena o restricciones de almacenamiento
    }
  }

  private emit(): void {
    for (const cb of this.listeners) {
      cb({ ...this.snapshot });
    }
  }

  private ensureTicker(): void {
    if (this.ticker !== null) return;
    this.ticker = window.setInterval(() => {
      const p = this.snapshot.phase;
      if (p === "focus_overflow" || p === "break_overflow") {
        const nextOvertime = this.snapshot.overtime_ms + 1000;
        this.snapshot = {
          ...this.snapshot,
          overtime_ms: nextOvertime,
          formatted_remaining: formatMmSs(nextOvertime),
        };
        this.emit();
        return;
      }

      if (p !== "breathing" && p !== "focusing" && p !== "on_break") {
        return;
      }

      const nextRemaining = Math.max(0, this.snapshot.remaining_ms - 1000);
      if (nextRemaining === 0) {
        if (p === "breathing") {
          this.enterFocusing(
            this.snapshot.session_id!,
            this.snapshot.category_id,
            this.snapshot.task_id ?? null,
            this.snapshot.intention,
            this.pendingFocusMs,
          );
        } else if (p === "focusing") {
          const count = this.snapshot.completed_focus_count + 1;
          const suggested =
            count % this.preferences.sessions_before_long_break === 0
              ? "long"
              : "short";
          if (
            this.preferences.overflow_enabled &&
            !this.preferences.auto_start_break
          ) {
            this.snapshot = {
              ...this.snapshot,
              phase: "focus_overflow",
              remaining_ms: 0,
              overtime_ms: 0,
              formatted_remaining: "00:00",
              suggested_break: suggested,
              completed_focus_count: count,
            };
          } else {
            this.finalizeCurrentSession("completed", this.snapshot.planned_duration_ms);
            this.snapshot = {
              ...this.snapshot,
              phase: this.preferences.ask_for_reflection ? "reflecting" : "idle",
              remaining_ms: 0,
              formatted_remaining: "00:00",
              suggested_break: suggested,
              completed_focus_count: count,
            };
          }
        } else {
          if (this.preferences.overflow_enabled) {
            this.snapshot = {
              ...this.snapshot,
              phase: "break_overflow",
              remaining_ms: 0,
              overtime_ms: 0,
              formatted_remaining: "00:00",
            };
          } else {
            this.finalizeCurrentSession("completed", this.snapshot.planned_duration_ms);
            this.resetToIdle();
          }
        }
      } else {
        this.snapshot = {
          ...this.snapshot,
          remaining_ms: nextRemaining,
          formatted_remaining: formatMmSs(nextRemaining),
        };
      }
      this.emit();
    }, 1000);
  }

  private enterFocusing(
    sessionId: string,
    categoryId: string | null,
    taskId: string | null,
    intention: string,
    durationMs: number,
  ): void {
    const now = Date.now();
    this.sessions.unshift({
      id: sessionId,
      kind: "focus",
      category_id: categoryId,
      task_id: taskId,
      intention,
      notes: this.snapshot.notes,
      focus_rating: null,
      planned_duration_ms: durationMs,
      actual_duration_ms: 0,
      paused_duration_ms: 0,
      status: "active",
      started_at_ms: now,
      ended_at_ms: null,
      updated_at_ms: now,
      deleted_at_ms: null,
    });
    this.snapshot = {
      ...this.snapshot,
      phase: "focusing",
      session_id: sessionId,
      category_id: categoryId,
      task_id: taskId,
      intention,
      remaining_ms: durationMs,
      overtime_ms: 0,
      planned_duration_ms: durationMs,
      started_at_utc_ms: now,
      formatted_remaining: formatMmSs(durationMs),
    };
    this.persist();
  }

  private finalizeCurrentSession(
    status: "completed" | "abandoned",
    actualMs: number,
  ): void {
    const sid = this.snapshot.session_id;
    if (!sid) return;
    const now = Date.now();
    this.sessions = this.sessions.map((s) =>
      s.id === sid
        ? {
            ...s,
            status,
            actual_duration_ms: actualMs,
            notes: this.snapshot.notes || s.notes,
            ended_at_ms: now,
            updated_at_ms: now,
          }
        : s,
    );
    this.persist();
  }

  private resetToIdle(): void {
    this.snapshot = {
      ...this.snapshot,
      phase: "idle",
      session_id: null,
      task_id: null,
      intention: "",
      notes: "",
      remaining_ms: 0,
      overtime_ms: 0,
      planned_duration_ms: 0,
      started_at_utc_ms: null,
      formatted_remaining: "00:00",
      suggested_break: null,
      active_break_kind: null,
    };
  }

  subscribe(cb: (snap: TimerSnapshot) => void): () => void {
    this.listeners.add(cb);
    return () => {
      this.listeners.delete(cb);
    };
  }

  subscribePreferences(cb: (prefs: Preferences) => void): () => void {
    this.prefListeners.add(cb);
    return () => {
      this.prefListeners.delete(cb);
    };
  }

  async getSnapshot(): Promise<TimerSnapshot> {
    return { ...this.snapshot };
  }

  async startFocus(payload: StartFocusPayload): Promise<TimerSnapshot> {
    const mins =
      payload.duration_mins_override ?? this.preferences.focus_duration_mins;
    this.pendingFocusMs = mins * 60_000;
    const sessionId = `preview-${Date.now()}`;
    const taskId = payload.task_id ?? null;
    const linkedTask = taskId
      ? this.tasks.find((t) => t.id === taskId && t.deleted_at_ms === null)
      : undefined;
    let intention = payload.intention.trim();
    let categoryId = payload.category_id;
    if (linkedTask) {
      if (!intention) intention = linkedTask.title;
      if (!categoryId) categoryId = linkedTask.category_id;
      if (linkedTask.status === "todo") {
        this.tasks = this.tasks.map((t) =>
          t.id === linkedTask.id
            ? { ...t, status: "in_progress", updated_at_ms: Date.now() }
            : t,
        );
        this.persist();
      }
    }
    const initialNotes = payload.notes?.trim() ?? "";
    if (!payload.skip_breathing && this.preferences.breathing_enabled) {
      const bMs = this.preferences.breathing_duration_secs * 1000;
      this.snapshot = {
        ...this.snapshot,
        phase: "breathing",
        session_id: sessionId,
        category_id: categoryId,
        task_id: taskId,
        intention,
        notes: initialNotes,
        remaining_ms: bMs,
        overtime_ms: 0,
        planned_duration_ms: this.pendingFocusMs,
        breathing_duration_ms: bMs,
        started_at_utc_ms: null,
        formatted_remaining: formatMmSs(bMs),
      };
    } else {
      this.snapshot.notes = initialNotes;
      this.enterFocusing(
        sessionId,
        categoryId,
        taskId,
        intention,
        this.pendingFocusMs,
      );
    }
    this.ensureTicker();
    this.emit();
    return { ...this.snapshot };
  }

  async startBreak(durationMins?: number): Promise<TimerSnapshot> {
    const mins = durationMins ?? this.preferences.short_break_mins;
    const ms = mins * 60_000;
    const kind = mins >= this.preferences.long_break_mins ? "long" : "short";
    const now = Date.now();
    const sid = `break-${now}`;
    this.sessions.unshift({
      id: sid,
      kind: kind === "long" ? "long_break" : "short_break",
      category_id: null,
      intention: kind === "long" ? "Descanso largo" : "Descanso corto",
      notes: "",
      focus_rating: null,
      planned_duration_ms: ms,
      actual_duration_ms: 0,
      paused_duration_ms: 0,
      status: "active",
      started_at_ms: now,
      ended_at_ms: null,
      updated_at_ms: now,
      deleted_at_ms: null,
    });
    this.snapshot = {
      ...this.snapshot,
      phase: "on_break",
      session_id: sid,
      category_id: null,
      intention: kind === "long" ? "Descanso largo" : "Descanso corto",
      notes: "",
      remaining_ms: ms,
      overtime_ms: 0,
      planned_duration_ms: ms,
      started_at_utc_ms: now,
      formatted_remaining: formatMmSs(ms),
      active_break_kind: kind,
    };
    this.ensureTicker();
    this.emit();
    return { ...this.snapshot };
  }

  async skipBreathing(): Promise<TimerSnapshot> {
    this.enterFocusing(
      this.snapshot.session_id ?? `preview-${Date.now()}`,
      this.snapshot.category_id,
      this.snapshot.task_id ?? null,
      this.snapshot.intention,
      this.pendingFocusMs,
    );
    this.emit();
    return { ...this.snapshot };
  }

  async pause(): Promise<TimerSnapshot> {
    this.snapshot = { ...this.snapshot, phase: "paused" };
    this.emit();
    return { ...this.snapshot };
  }

  async resume(): Promise<TimerSnapshot> {
    this.snapshot = { ...this.snapshot, phase: "focusing" };
    this.emit();
    return { ...this.snapshot };
  }

  async extend(extraMins: number): Promise<TimerSnapshot> {
    return this.adjustDuration(extraMins);
  }

  async adjustDuration(deltaMins: number): Promise<TimerSnapshot> {
    const delta = deltaMins * 60_000;
    const nextRemaining = Math.max(60_000, this.snapshot.remaining_ms + delta);
    const diff = nextRemaining - this.snapshot.remaining_ms;
    const nextPlanned = Math.max(60_000, this.snapshot.planned_duration_ms + diff);
    this.snapshot = {
      ...this.snapshot,
      remaining_ms: nextRemaining,
      planned_duration_ms: nextPlanned,
      formatted_remaining: formatMmSs(nextRemaining),
    };
    this.emit();
    return { ...this.snapshot };
  }

  async updateActiveNotes(notes: string): Promise<TimerSnapshot> {
    this.snapshot = { ...this.snapshot, notes };
    if (this.snapshot.session_id) {
      this.sessions = this.sessions.map((s) =>
        s.id === this.snapshot.session_id
          ? { ...s, notes, updated_at_ms: Date.now() }
          : s,
      );
      this.persist();
    }
    this.emit();
    return { ...this.snapshot };
  }

  async updateActiveDetails(
    categoryId: string | null,
    intention: string,
    taskId: string | null = null,
  ): Promise<TimerSnapshot> {
    const trimmed = intention.trim();
    this.snapshot = {
      ...this.snapshot,
      category_id: categoryId,
      task_id: taskId,
      intention: trimmed,
    };
    if (this.snapshot.session_id) {
      this.sessions = this.sessions.map((s) =>
        s.id === this.snapshot.session_id
          ? {
              ...s,
              category_id: categoryId,
              task_id: taskId,
              intention: trimmed,
            }
          : s,
      );
      this.persist();
    }
    this.emit();
    return { ...this.snapshot };
  }

  async completeEarly(): Promise<TimerSnapshot> {
    const actual = Math.max(
      60_000,
      this.snapshot.planned_duration_ms - this.snapshot.remaining_ms,
    );
    const count = this.snapshot.completed_focus_count + 1;
    this.finalizeCurrentSession("completed", actual);
    const suggested =
      count % this.preferences.sessions_before_long_break === 0
        ? "long"
        : "short";
    this.snapshot = {
      ...this.snapshot,
      phase: this.preferences.ask_for_reflection ? "reflecting" : "idle",
      remaining_ms: 0,
      formatted_remaining: "00:00",
      suggested_break: suggested,
      completed_focus_count: count,
    };
    if (!this.preferences.ask_for_reflection) {
      this.resetToIdle();
    }
    this.emit();
    return { ...this.snapshot };
  }

  async abandon(): Promise<TimerSnapshot> {
    if (this.snapshot.session_id) {
      const actual =
        this.snapshot.phase === "focus_overflow"
          ? this.snapshot.planned_duration_ms + this.snapshot.overtime_ms
          : Math.max(
              0,
              this.snapshot.planned_duration_ms - this.snapshot.remaining_ms,
            );
      this.finalizeCurrentSession("abandoned", actual);
    }
    this.resetToIdle();
    this.emit();
    return { ...this.snapshot };
  }

  async takeBreakFromOverflow(): Promise<TimerSnapshot> {
    const actual = this.snapshot.planned_duration_ms + this.snapshot.overtime_ms;
    this.finalizeCurrentSession("completed", actual);
    const kind = this.snapshot.suggested_break ?? "short";
    const mins =
      kind === "long"
        ? this.preferences.long_break_mins
        : this.preferences.short_break_mins;
    return this.startBreak(mins);
  }

  async finishSession(skipReflection: boolean): Promise<TimerSnapshot> {
    if (this.snapshot.phase === "focus_overflow") {
      const actual =
        this.snapshot.planned_duration_ms + this.snapshot.overtime_ms;
      this.finalizeCurrentSession("completed", actual);
      if (!skipReflection && this.preferences.ask_for_reflection) {
        this.snapshot = {
          ...this.snapshot,
          phase: "reflecting",
          overtime_ms: 0,
          formatted_remaining: "00:00",
        };
        this.emit();
        return { ...this.snapshot };
      }
      this.resetToIdle();
      this.emit();
      return { ...this.snapshot };
    }
    if (
      this.snapshot.phase === "on_break" ||
      this.snapshot.phase === "break_overflow"
    ) {
      const actual =
        this.snapshot.phase === "break_overflow"
          ? this.snapshot.planned_duration_ms + this.snapshot.overtime_ms
          : this.snapshot.planned_duration_ms - this.snapshot.remaining_ms;
      this.finalizeCurrentSession("completed", actual);
      this.resetToIdle();
      this.emit();
      return { ...this.snapshot };
    }
    return this.completeEarly();
  }

  async saveReflection(payload: SaveReflectionPayload): Promise<TimerSnapshot> {
    const rating = payload.rating ?? moodToRating(payload.mood);
    const now = Date.now();
    const targetSession = this.sessions.find((s) => s.id === payload.session_id);
    this.sessions = this.sessions.map((s) =>
      s.id === payload.session_id
        ? {
            ...s,
            focus_rating: rating,
            notes: payload.notes.trim() || s.notes,
            updated_at_ms: now,
          }
        : s,
    );
    if (payload.complete_task && targetSession?.task_id) {
      this.applyCompleteTaskWithRecurrence(targetSession.task_id, now);
    }
    this.persist();
    if (payload.start_break) {
      const kind = this.snapshot.suggested_break ?? "short";
      const mins =
        kind === "long"
          ? this.preferences.long_break_mins
          : this.preferences.short_break_mins;
      return this.startBreak(mins);
    }
    this.resetToIdle();
    this.emit();
    return { ...this.snapshot };
  }

  async skipBreak(): Promise<TimerSnapshot> {
    return this.finishSession(true);
  }

  async logManualSession(payload: LogManualSessionPayload): Promise<Session> {
    const durationMs = payload.duration_mins * 60_000;
    const now = Date.now();
    const session: Session = {
      id: `manual-${now}`,
      kind: "focus",
      category_id: payload.category_id,
      task_id: payload.task_id ?? null,
      intention: payload.intention.trim(),
      notes: payload.notes.trim(),
      focus_rating: payload.rating,
      planned_duration_ms: durationMs,
      actual_duration_ms: durationMs,
      paused_duration_ms: 0,
      status: "completed",
      started_at_ms: payload.started_at_ms,
      ended_at_ms: payload.started_at_ms + durationMs,
      updated_at_ms: now,
      deleted_at_ms: null,
    };
    this.sessions.unshift(session);
    this.persist();
    return session;
  }

  private applySessionTimePatch(
    session: Session,
    startedAtMs: number,
    endedAtMs: number,
    now: number,
    pausedDurationMsOverride?: number,
  ): Session {
    if (
      session.status === "active" ||
      this.snapshot.session_id === session.id
    ) {
      throw new Error("no se puede modificar el horario de la sesión actualmente activa");
    }
    if (endedAtMs <= startedAtMs) {
      throw new Error("el fin debe ser posterior al inicio");
    }
    const spanMs = endedAtMs - startedAtMs;
    const minMs = 60_000;
    const maxMs = 43_200_000;
    if (spanMs < minMs || spanMs > maxMs) {
      throw new Error("duración de sesión fuera de límites (1 a 720 minutos)");
    }
    const pausedMs =
      pausedDurationMsOverride ?? (session.paused_duration_ms ?? 0);
    const [actualDurationMs, pausedDurationMs] =
      spanMs >= pausedMs + minMs
        ? [spanMs - pausedMs, pausedMs]
        : [minMs, spanMs - minMs];
    return {
      ...session,
      started_at_ms: startedAtMs,
      ended_at_ms: endedAtMs,
      actual_duration_ms: actualDurationMs,
      paused_duration_ms: pausedDurationMs,
      updated_at_ms: now,
    };
  }

  async updateSession(payload: UpdateSessionPayload): Promise<void> {
    const now = Date.now();
    this.sessions = this.sessions.map((s) => {
      if (s.id !== payload.session_id) return s;
      let next = s;
      if (
        payload.started_at_ms !== undefined ||
        payload.ended_at_ms !== undefined ||
        payload.paused_duration_ms !== undefined
      ) {
        const currentSpan =
          s.ended_at_ms !== null
            ? s.ended_at_ms - s.started_at_ms
            : s.actual_duration_ms + s.paused_duration_ms;
        const startedAtMs =
          payload.started_at_ms ??
          (payload.ended_at_ms !== undefined
            ? payload.ended_at_ms - currentSpan
            : s.started_at_ms);
        const endedAtMs = payload.ended_at_ms ?? startedAtMs + currentSpan;
        next = this.applySessionTimePatch(
          s,
          startedAtMs,
          endedAtMs,
          now,
          payload.paused_duration_ms,
        );
      }
      return {
        ...next,
        category_id: payload.category_id,
        task_id:
          payload.task_id !== undefined ? payload.task_id : (next.task_id ?? null),
        intention: payload.intention.trim(),
        notes: payload.notes.trim(),
        focus_rating: payload.rating,
        updated_at_ms: now,
      };
    });
    this.persist();
  }

  async rescheduleSession(
    payload: RescheduleSessionPayload,
  ): Promise<Session> {
    const now = Date.now();
    const prev = this.sessions.find(
      (s) => s.id === payload.session_id && s.deleted_at_ms === null,
    );
    if (!prev) throw new Error("Sesión no encontrada");
    const updated = this.applySessionTimePatch(
      prev,
      payload.started_at_ms,
      payload.ended_at_ms,
      now,
      payload.paused_duration_ms,
    );
    this.sessions = this.sessions.map((s) =>
      s.id === payload.session_id ? updated : s,
    );
    this.persist();
    return updated;
  }

  async restoreSession(sessionId: string): Promise<Session> {
    const now = Date.now();
    const prev = this.sessions.find(
      (s) => s.id === sessionId && s.deleted_at_ms !== null,
    );
    if (!prev) throw new Error("Sesión eliminada no encontrada");
    const restored: Session = {
      ...prev,
      deleted_at_ms: null,
      updated_at_ms: now,
    };
    this.sessions = this.sessions.map((s) =>
      s.id === sessionId ? restored : s,
    );
    this.persist();
    return restored;
  }

  async duplicateSession(payload: DuplicateSessionPayload): Promise<Session> {
    const prev = this.sessions.find(
      (s) => s.id === payload.session_id && s.deleted_at_ms === null,
    );
    if (!prev) throw new Error("Sesión no encontrada");
    if (prev.status === "active" || this.snapshot.session_id === prev.id) {
      throw new Error("no se puede duplicar la sesión actualmente activa");
    }
    const durMs = Math.max(
      60_000,
      Math.min(43_200_000, prev.actual_duration_ms || prev.planned_duration_ms),
    );
    const startMs =
      payload.started_at_ms ??
      prev.ended_at_ms ??
      prev.started_at_ms + durMs;
    const now = Date.now();
    const dup: Session = {
      ...prev,
      id: `ses-${now}-${randomHex(4)}`,
      planned_duration_ms: durMs,
      actual_duration_ms: durMs,
      paused_duration_ms: 0,
      status: "completed",
      started_at_ms: startMs,
      ended_at_ms: startMs + durMs,
      updated_at_ms: now,
      deleted_at_ms: null,
    };
    this.sessions.push(dup);
    this.persist();
    return dup;
  }

  async splitSession(
    payload: SplitSessionPayload,
  ): Promise<SplitSessionResult> {
    const prev = this.sessions.find(
      (s) => s.id === payload.session_id && s.deleted_at_ms === null,
    );
    if (!prev) throw new Error("Sesión no encontrada");
    if (prev.status === "active" || this.snapshot.session_id === prev.id) {
      throw new Error("no se puede dividir la sesión actualmente activa");
    }
    const endedAt =
      prev.ended_at_ms ??
      prev.started_at_ms + prev.actual_duration_ms + prev.paused_duration_ms;
    const minMs = 60_000;
    if (
      payload.split_at_ms - prev.started_at_ms < minMs ||
      endedAt - payload.split_at_ms < minMs
    ) {
      throw new Error("punto de corte inválido");
    }
    const firstSpan = payload.split_at_ms - prev.started_at_ms;
    const secondSpan = endedAt - payload.split_at_ms;
    const totalSpan = firstSpan + secondSpan;
    const totalActual = Math.min(prev.actual_duration_ms, totalSpan);
    let firstActual = Math.floor((totalActual * firstSpan) / totalSpan);
    if (totalActual >= 2 * minMs) {
      const minFirst = Math.max(minMs, totalActual - secondSpan);
      const maxFirst = Math.min(firstSpan, totalActual - minMs);
      firstActual = Math.max(minFirst, Math.min(maxFirst, firstActual));
    }
    const secondActual = Math.max(0, totalActual - firstActual);
    const now = Date.now();
    const first: Session = {
      ...prev,
      planned_duration_ms: firstActual,
      actual_duration_ms: firstActual,
      paused_duration_ms: Math.max(0, firstSpan - firstActual),
      ended_at_ms: payload.split_at_ms,
      updated_at_ms: now,
    };
    const second: Session = {
      ...prev,
      id: `ses-${now}-${randomHex(4)}`,
      planned_duration_ms: secondActual,
      actual_duration_ms: secondActual,
      paused_duration_ms: Math.max(0, secondSpan - secondActual),
      started_at_ms: payload.split_at_ms,
      ended_at_ms: endedAt,
      updated_at_ms: now,
      deleted_at_ms: null,
    };
    this.sessions = this.sessions.map((s) =>
      s.id === prev.id ? first : s,
    );
    this.sessions.push(second);
    this.persist();
    return { first, second };
  }

  async mergeSessions(payload: MergeSessionsPayload): Promise<Session> {
    const primary = this.sessions.find(
      (s) => s.id === payload.primary_session_id && s.deleted_at_ms === null,
    );
    const secondary = this.sessions.find(
      (s) => s.id === payload.secondary_session_id && s.deleted_at_ms === null,
    );
    if (!primary || !secondary) throw new Error("Sesión no encontrada");
    if (
      primary.status === "active" ||
      secondary.status === "active" ||
      this.snapshot.session_id === primary.id ||
      this.snapshot.session_id === secondary.id
    ) {
      throw new Error("no se puede fusionar una sesión activa");
    }
    if (primary.id === secondary.id || primary.kind !== secondary.kind) {
      throw new Error("las sesiones no son compatibles para fusionar");
    }
    const pEnd =
      primary.ended_at_ms ??
      primary.started_at_ms +
        primary.actual_duration_ms +
        primary.paused_duration_ms;
    const sEnd =
      secondary.ended_at_ms ??
      secondary.started_at_ms +
        secondary.actual_duration_ms +
        secondary.paused_duration_ms;
    const startedAt = Math.min(primary.started_at_ms, secondary.started_at_ms);
    const endedAt = Math.max(pEnd, sEnd);
    const span = endedAt - startedAt;
    if (span < 60_000 || span > 43_200_000) {
      throw new Error("duración combinada fuera de límites");
    }
    const actual = Math.max(
      60_000,
      Math.min(span, primary.actual_duration_ms + secondary.actual_duration_ms),
    );
    const pNotes = primary.notes.trim();
    const sNotes = secondary.notes.trim();
    const notes =
      pNotes && sNotes
        ? pNotes === sNotes
          ? pNotes
          : `${pNotes}\n---\n${sNotes}`
        : pNotes || sNotes;
    const now = Date.now();
    const merged: Session = {
      ...primary,
      category_id: primary.category_id ?? secondary.category_id,
      task_id: primary.task_id ?? secondary.task_id ?? null,
      intention: primary.intention.trim()
        ? primary.intention
        : secondary.intention,
      notes,
      focus_rating: primary.focus_rating ?? secondary.focus_rating,
      planned_duration_ms: actual,
      actual_duration_ms: actual,
      paused_duration_ms: Math.max(0, span - actual),
      started_at_ms: startedAt,
      ended_at_ms: endedAt,
      updated_at_ms: now,
    };
    this.sessions = this.sessions.map((s) => {
      if (s.id === primary.id) return merged;
      if (s.id === secondary.id) {
        return { ...s, deleted_at_ms: now, updated_at_ms: now };
      }
      return s;
    });
    this.persist();
    return merged;
  }

  async deleteSession(sessionId: string): Promise<void> {
    const now = Date.now();
    this.sessions = this.sessions.map((s) =>
      s.id === sessionId ? { ...s, deleted_at_ms: now, updated_at_ms: now } : s,
    );
    this.persist();
  }

  async listCategories(): Promise<Category[]> {
    return this.categories.filter((c) => c.deleted_at_ms === null);
  }

  async createCategory(
    name: string,
    color_hex: string,
    default_duration_mins: number,
  ): Promise<Category> {
    const cat: Category = {
      id: `cat-${Date.now()}`,
      name,
      color_hex,
      default_duration_mins,
      sort_order: this.categories.length,
      created_at_ms: Date.now(),
      updated_at_ms: Date.now(),
      deleted_at_ms: null,
    };
    this.categories.push(cat);
    this.persist();
    return cat;
  }

  async updateCategory(
    id: string,
    name: string,
    color_hex: string,
    default_duration_mins: number,
  ): Promise<Category> {
    const idx = this.categories.findIndex((c) => c.id === id);
    if (idx === -1) throw new Error("Categoría no encontrada");
    this.categories[idx] = {
      ...this.categories[idx],
      name,
      color_hex,
      default_duration_mins,
      updated_at_ms: Date.now(),
    };
    this.persist();
    return this.categories[idx];
  }

  async archiveCategory(id: string): Promise<void> {
    this.categories = this.categories.map((c) =>
      c.id === id ? { ...c, deleted_at_ms: Date.now() } : c,
    );
    this.persist();
  }

  async listBlockRules(): Promise<BlockRule[]> {
    return this.blockRules.filter((r) => r.deleted_at_ms === null);
  }

  async upsertBlockRule(
    id: string | null,
    ruleType: BlockRuleType,
    pattern: string,
    enabled: boolean,
    categoryId: string | null = null,
  ): Promise<BlockRule> {
    const trimmed = pattern.trim();
    if (!trimmed) {
      throw new Error("El patrón de la regla de bloqueo no puede estar vacío");
    }
    const now = Date.now();
    if (id) {
      this.blockRules = this.blockRules.map((r) =>
        r.id === id
          ? {
              ...r,
              rule_type: ruleType,
              pattern: trimmed,
              enabled,
              category_id: categoryId ?? null,
              updated_at_ms: now,
            }
          : r,
      );
      this.persist();
      return this.blockRules.find((r) => r.id === id)!;
    }
    const rule: BlockRule = {
      id: `rule-${now}-${Math.random().toString(36).slice(2, 6)}`,
      rule_type: ruleType,
      pattern: trimmed,
      enabled,
      category_id: categoryId ?? null,
      created_at_ms: now,
      updated_at_ms: now,
      deleted_at_ms: null,
    };
    this.blockRules.push(rule);
    this.persist();
    return rule;
  }

  async deleteBlockRule(id: string): Promise<void> {
    this.blockRules = this.blockRules.map((r) =>
      r.id === id ? { ...r, deleted_at_ms: Date.now() } : r,
    );
    this.persist();
  }

  async listBlockPacks(): Promise<BlockPack[]> {
    return [
      {
        id: "social",
        name_es: "Redes Sociales",
        name_en: "Social Media",
        description_es: "Feeds sociales, microblogging y foros virales",
        description_en: "Social feeds, microblogging, and viral forums",
        domains: [
          "x.com",
          "twitter.com",
          "instagram.com",
          "facebook.com",
          "tiktok.com",
          "threads.net",
          "reddit.com",
          "linkedin.com",
        ],
      },
      {
        id: "video",
        name_es: "Video y Streaming",
        name_en: "Video & Streaming",
        description_es: "Plataformas de vídeo bajo demanda y directos",
        description_en: "On-demand video and live streaming platforms",
        domains: [
          "youtube.com",
          "youtu.be",
          "twitch.tv",
          "netflix.com",
          "primevideo.com",
        ],
      },
      {
        id: "news",
        name_es: "Noticias y Agregadores",
        name_en: "News & Aggregators",
        description_es: "Portales de noticias y agregadores de enlaces",
        description_en: "News portals and link aggregators",
        domains: [
          "news.ycombinator.com",
          "meneame.net",
          "elpais.com",
          "bbc.com",
          "theverge.com",
        ],
      },
      {
        id: "messaging",
        name_es: "Mensajería y Ocio",
        name_en: "Messaging & Gaming",
        description_es: "Chats web y plataformas de entretenimiento",
        description_en: "Web chats and gaming storefronts",
        domains: [
          "discord.com",
          "web.whatsapp.com",
          "web.telegram.org",
          "store.steampowered.com",
        ],
      },
    ];
  }

  async applyBlockPack(
    packId: string,
    enabled: boolean,
    categoryId: string | null = null,
  ): Promise<BlockRule[]> {
    const packs = await this.listBlockPacks();
    const pack = packs.find((p) => p.id === packId.trim().toLowerCase());
    if (!pack) {
      throw new Error(`Pack de bloqueo desconocido: '${packId}'`);
    }
    const now = Date.now();
    const scopeCat = categoryId ?? null;

    if (enabled) {
      for (const domain of pack.domains) {
        const existing = this.blockRules.find(
          (r) =>
            r.deleted_at_ms === null &&
            r.rule_type === "website" &&
            (r.category_id ?? null) === scopeCat &&
            r.pattern.trim().toLowerCase() === domain,
        );
        if (existing) {
          if (!existing.enabled) {
            this.blockRules = this.blockRules.map((r) =>
              r.id === existing.id
                ? { ...r, enabled: true, updated_at_ms: now }
                : r,
            );
          }
        } else {
          this.blockRules.push({
            id: `rule-${now}-${Math.random().toString(36).slice(2, 6)}`,
            rule_type: "website",
            pattern: domain,
            enabled: true,
            category_id: scopeCat,
            created_at_ms: now,
            updated_at_ms: now,
            deleted_at_ms: null,
          });
        }
      }
    } else {
      const domainSet = new Set(pack.domains.map((d) => d.toLowerCase()));
      this.blockRules = this.blockRules.map((r) =>
        r.deleted_at_ms === null &&
        r.rule_type === "website" &&
        (r.category_id ?? null) === scopeCat &&
        domainSet.has(r.pattern.trim().toLowerCase())
          ? { ...r, deleted_at_ms: now, updated_at_ms: now }
          : r,
      );
    }
    this.persist();
    return this.listBlockRules();
  }

  async discoverInstalledApps(): Promise<DiscoveredApp[]> {
    return [
      {
        display_name: "Slack",
        process_name: "slack",
        identifier: "slack.desktop",
        is_running: true,
      },
      {
        display_name: "Discord",
        process_name: "discord",
        identifier: "discord.desktop",
        is_running: true,
      },
      {
        display_name: "Telegram Desktop",
        process_name: "telegram-desktop",
        identifier: "org.telegram.desktop.desktop",
        is_running: false,
      },
      {
        display_name: "Steam",
        process_name: "steam",
        identifier: "steam.desktop",
        is_running: false,
      },
      {
        display_name: "Spotify",
        process_name: "spotify",
        identifier: "spotify.desktop",
        is_running: true,
      },
    ];
  }

  async getPreferences(): Promise<Preferences> {
    return { ...this.preferences };
  }

  async updatePreferences(prefs: Preferences): Promise<Preferences> {
    this.preferences = { ...prefs, updated_at_ms: Date.now() };
    this.persist();
    this.prefListeners.forEach((cb) => {
      cb({ ...this.preferences });
    });
    return { ...this.preferences };
  }

  private enrich(s: Session): SessionHistoryItem {
    const cat = this.categories.find((c) => c.id === s.category_id);
    const task = s.task_id
      ? this.tasks.find((t) => t.id === s.task_id)
      : undefined;
    return {
      session: s,
      category_name: cat?.name ?? null,
      category_color_hex: cat?.color_hex ?? null,
      task_title: task?.title ?? null,
    };
  }

  async todaySummary(): Promise<TodaySummary> {
    const now = new Date();
    const start = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
    const end = start + DAY_MS;
    const todayFocus = this.sessions.filter(
      (s) =>
        s.deleted_at_ms === null &&
        s.kind === "focus" &&
        s.started_at_ms >= start &&
        s.started_at_ms < end,
    );
    return {
      completed_focus_sessions: todayFocus.filter((s) => s.status === "completed").length,
      total_focus_ms: todayFocus
        .filter((s) => s.status === "completed")
        .reduce((acc, s) => acc + s.actual_duration_ms, 0),
      abandoned_sessions: todayFocus.filter((s) => s.status === "abandoned").length,
      focused_count: todayFocus.filter((s) => s.focus_rating === "focused").length,
      neutral_count: todayFocus.filter((s) => s.focus_rating === "neutral").length,
      distracted_count: todayFocus.filter((s) => s.focus_rating === "distracted").length,
    };
  }

  async sessionsInRange(
    startUtcMs: number,
    endUtcMs: number,
  ): Promise<SessionHistoryItem[]> {
    return this.sessions
      .filter(
        (s) =>
          s.deleted_at_ms === null &&
          s.started_at_ms >= startUtcMs &&
          s.started_at_ms < endUtcMs,
      )
      .sort((a, b) => b.started_at_ms - a.started_at_ms)
      .map((s) => this.enrich(s));
  }

  async recentIntentions(limit: number): Promise<IntentionSuggestion[]> {
    const map = new Map<string, IntentionSuggestion>();
    for (const s of [...this.sessions].sort(
      (a, b) => b.started_at_ms - a.started_at_ms,
    )) {
      if (s.kind !== "focus" || !s.intention.trim()) continue;
      const key = `${s.intention}::${s.category_id ?? ""}`;
      if (!map.has(key)) {
        map.set(key, {
          intention: s.intention,
          category_id: s.category_id,
          last_used_at_ms: s.started_at_ms,
        });
      }
      if (map.size >= limit) break;
    }
    return [...map.values()];
  }

  async analyticsReport(
    startUtcMs: number,
    endUtcMs: number,
  ): Promise<AnalyticsReport> {
    const items = await this.sessionsInRange(startUtcMs, endUtcMs);
    let totalFocusMs = 0;
    let totalBreakMs = 0;
    let completedFocus = 0;
    let focusedCount = 0;
    let neutralCount = 0;
    let distractedCount = 0;
    const buckets = new Map<number, DayBucket>();
    const catMap = new Map<string, CategoryBreakdown>();
    const taskMap = new Map<string, { focusMs: number; count: number }>();
    const slotTotals = new Map<string, number>();

    for (const item of items) {
      const s = item.session;
      const d = new Date(s.started_at_ms);
      const dayStart = new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
      const bucket = buckets.get(dayStart) ?? {
        day_start_utc_ms: dayStart,
        focus_ms: 0,
        break_ms: 0,
        session_count: 0,
      };

      if (s.kind === "focus") {
        if (s.status === "completed") {
          totalFocusMs += s.actual_duration_ms;
          completedFocus += 1;
          bucket.focus_ms += s.actual_duration_ms;
          bucket.session_count += 1;

          const h = d.getHours();
          const slot =
            h >= 5 && h <= 11
              ? "Morning"
              : h >= 12 && h <= 14
                ? "Noon"
                : h >= 15 && h <= 18
                  ? "Afternoon"
                  : "Evening";
          slotTotals.set(slot, (slotTotals.get(slot) ?? 0) + s.actual_duration_ms);

          const key = s.category_id ?? "none";
          const existing = catMap.get(key) ?? {
            category_id: s.category_id,
            category_name: item.category_name ?? "Sin categoría",
            color_hex: item.category_color_hex ?? "#DF4848",
            focus_ms: 0,
            session_count: 0,
          };
          existing.focus_ms += s.actual_duration_ms;
          existing.session_count += 1;
          catMap.set(key, existing);

          if (s.task_id) {
            const prev = taskMap.get(s.task_id) ?? { focusMs: 0, count: 0 };
            taskMap.set(s.task_id, {
              focusMs: prev.focusMs + s.actual_duration_ms,
              count: prev.count + 1,
            });
          }
        }
        if (s.focus_rating === "focused") focusedCount += 1;
        if (s.focus_rating === "neutral") neutralCount += 1;
        if (s.focus_rating === "distracted") distractedCount += 1;
      } else if (s.status !== "abandoned") {
        totalBreakMs += s.actual_duration_ms;
        bucket.break_ms += s.actual_duration_ms;
      }

      buckets.set(dayStart, bucket);
    }

    const activeDays = Math.max(1, buckets.size);
    let mostFocusedSlot: string | null = null;
    let bestSlotMs = -1;
    for (const [slot, ms] of slotTotals) {
      if (ms > bestSlotMs) {
        bestSlotMs = ms;
        mostFocusedSlot = slot;
      }
    }

    const taskBreakdown: TaskTimeStats[] = [];
    for (const [taskId, stats] of taskMap) {
      const task = this.tasks.find((t) => t.id === taskId);
      if (!task) continue;
      const cat = this.categories.find((c) => c.id === task.category_id);
      taskBreakdown.push({
        task_id: task.id,
        title: task.title,
        status: task.status,
        priority: task.priority,
        category_id: task.category_id,
        category_name: cat?.name ?? null,
        category_color_hex: cat?.color_hex ?? null,
        estimated_mins: task.estimated_mins,
        actual_focus_ms: stats.focusMs,
        session_count: stats.count,
        completed_at_ms: task.completed_at_ms,
      });
    }
    taskBreakdown.sort((a, b) => b.actual_focus_ms - a.actual_focus_ms);

    return {
      total_focus_ms: totalFocusMs,
      total_break_ms: totalBreakMs,
      completed_focus_sessions: completedFocus,
      avg_focus_per_day_ms: Math.floor(totalFocusMs / activeDays),
      most_focused_slot: mostFocusedSlot,
      focused_count: focusedCount,
      neutral_count: neutralCount,
      distracted_count: distractedCount,
      daily_buckets: [...buckets.values()].sort(
        (a, b) => a.day_start_utc_ms - b.day_start_utc_ms,
      ),
      category_breakdown: [...catMap.values()].sort(
        (a, b) => b.focus_ms - a.focus_ms,
      ),
      task_breakdown: taskBreakdown,
      sessions: items,
    };
  }

  async platformCapabilities(): Promise<PlatformCapabilities> {
    return {
      tray_text: false,
      floating_mini_timer: false,
      global_shortcuts: false,
      web_blocker: false,
      app_blocker: false,
      system_dnd: false,
      native_notifications: false,
      haptics: false,
      system_calendar_read: false,
      system_calendar_write: false,
      idle_detection: false,
      prefer_native_audio: false,
      url_scheme: false,
    };
  }

  async listCalendarAccounts(): Promise<CalendarAccount[]> {
    return this.calendarAccounts.filter((a) => a.deleted_at_ms === null);
  }

  async discoverSystemCalendars(): Promise<SystemCalendarInfo[]> {
    return [
      {
        id: "system://all",
        name: "Calendarios del sistema (Todos)",
        color_hex: "#3DA68A",
        writable: true,
        source_hint: "OS Native / Evolution / EventKit",
      },
      {
        id: "system://pomodorum-local",
        name: "Pomodorum Local (.ics)",
        color_hex: "#DF4848",
        writable: true,
        source_hint: "~/.local/share/pomodorum/calendars/pomodorum.ics",
      },
    ];
  }

  async saveCalendarAccount(
    payload: SaveCalendarAccountPayload,
  ): Promise<CalendarAccount> {
    const now = Date.now();
    if (payload.write_target) {
      this.calendarAccounts = this.calendarAccounts.map((a) => ({
        ...a,
        write_target: false,
      }));
    }
    if (payload.id) {
      this.calendarAccounts = this.calendarAccounts.map((a) =>
        a.id === payload.id
          ? {
              ...a,
              provider: payload.provider,
              display_name: payload.display_name.trim(),
              endpoint_url: payload.endpoint_url.trim(),
              calendar_href: payload.calendar_href,
              username: payload.username,
              color_hex: payload.color_hex,
              read_enabled: payload.read_enabled,
              write_target: payload.write_target,
              updated_at_ms: now,
            }
          : a,
      );
      this.persist();
      return this.calendarAccounts.find((a) => a.id === payload.id)!;
    }
    const created: CalendarAccount = {
      id: `cal-${now}`,
      provider: payload.provider,
      display_name: payload.display_name.trim(),
      endpoint_url: payload.endpoint_url.trim(),
      calendar_href: payload.calendar_href,
      username: payload.username,
      color_hex: payload.color_hex,
      read_enabled: payload.read_enabled,
      write_target: payload.write_target,
      sync_cursor: null,
      last_synced_at_ms: null,
      last_error: null,
      created_at_ms: now,
      updated_at_ms: now,
      deleted_at_ms: null,
    };
    this.calendarAccounts.push(created);
    this.persist();
    return created;
  }

  async deleteCalendarAccount(id: string): Promise<void> {
    const now = Date.now();
    this.calendarAccounts = this.calendarAccounts.map((a) =>
      a.id === id ? { ...a, deleted_at_ms: now, write_target: false } : a,
    );
    this.externalEvents = this.externalEvents.filter((e) => e.account_id !== id);
    this.persist();
  }

  async syncCalendars(): Promise<CalendarSyncSummary> {
    const now = Date.now();
    const active = this.calendarAccounts.filter(
      (a) => a.deleted_at_ms === null && a.read_enabled,
    );
    this.calendarAccounts = this.calendarAccounts.map((a) =>
      a.deleted_at_ms === null && a.read_enabled
        ? { ...a, last_synced_at_ms: now, last_error: null }
        : a,
    );
    this.persist();
    return {
      synced_accounts: active.length,
      imported_events: this.externalEvents.length,
      exported_sessions: 0,
      errors: [],
    };
  }

  async listExternalEvents(
    startUtcMs: number,
    endUtcMs: number,
  ): Promise<ExternalCalendarEvent[]> {
    const enabledIds = new Set(
      this.calendarAccounts
        .filter((a) => a.deleted_at_ms === null && a.read_enabled)
        .map((a) => a.id),
    );
    return this.externalEvents.filter(
      (e) =>
        enabledIds.has(e.account_id) &&
        e.ends_at_ms > startUtcMs &&
        e.starts_at_ms < endUtcMs,
    );
  }

  async toggleMiniTimer(): Promise<boolean> {
    this.miniTimerVisible = !this.miniTimerVisible;
    return this.miniTimerVisible;
  }

  async focusMainWindow(): Promise<void> {}

  async sendTestNotification(): Promise<void> {
    if (
      typeof window !== "undefined" &&
      "Notification" in window &&
      window.Notification.permission === "granted"
    ) {
      const notification = new window.Notification("Pomodorum", {
        body: "Notificaciones nativas activas y listas para tus sesiones.",
      });
      notification.onclick = () => {
        window.focus();
        notification.close();
      };
    }
  }

  async playSoundCue(cue: import("./types").SoundCue): Promise<void> {
    const mapped =
      cue === "session_start"
        ? "start"
        : cue === "break_complete"
          ? "break_complete"
          : "complete";
    sessionAudio.playCue(mapped, true);
  }

  async previewBackgroundSound(sound: BackgroundSound): Promise<void> {
    if (sound === "none") {
      sessionAudio.stopPreview();
    } else {
      sessionAudio.previewBackground(sound);
    }
  }

  async updateCalendarSubcalendars(
    accountId: string,
    subcalendars: CalendarSubcalendar[],
    writeCalendarHref: string | null,
  ): Promise<CalendarAccount> {
    const idx = this.calendarAccounts.findIndex((a) => a.id === accountId);
    if (idx < 0) {
      throw new Error(`calendar account ${accountId} not found`);
    }
    const updated: CalendarAccount = {
      ...this.calendarAccounts[idx],
      subcalendars,
      calendar_href:
        writeCalendarHref ?? this.calendarAccounts[idx].calendar_href,
      updated_at_ms: Date.now(),
    };
    this.calendarAccounts[idx] = updated;
    this.persist();
    return updated;
  }

  async takeRecoveryReport(): Promise<RecoveryReport | null> {
    return null;
  }

  async listTasks(): Promise<TaskWithStats[]> {
    const statusOrder: Record<TaskStatus, number> = {
      in_progress: 0,
      todo: 1,
      done: 2,
      archived: 3,
    };
    return this.tasks
      .filter((t) => t.deleted_at_ms === null)
      .sort(
        (a, b) =>
          statusOrder[a.status] - statusOrder[b.status] ||
          a.sort_order - b.sort_order ||
          b.created_at_ms - a.created_at_ms,
      )
      .map((task) => {
        const cat = this.categories.find((c) => c.id === task.category_id);
        const linked = this.sessions.filter(
          (s) =>
            s.deleted_at_ms === null &&
            s.kind === "focus" &&
            s.status === "completed" &&
            s.task_id === task.id,
        );
        return {
          task,
          category_name: cat?.name ?? null,
          category_color_hex: cat?.color_hex ?? null,
          actual_focus_ms: linked.reduce(
            (sum, s) => sum + s.actual_duration_ms,
            0,
          ),
          session_count: linked.length,
        };
      });
  }

  async saveTask(payload: SaveTaskPayload): Promise<Task> {
    const now = Date.now();
    const title = payload.title.trim();
    if (!title) {
      throw new Error("el título de la tarea no puede estar vacío");
    }
    if (payload.id) {
      const idx = this.tasks.findIndex(
        (t) => t.id === payload.id && t.deleted_at_ms === null,
      );
      if (idx === -1) throw new Error("Tarea no encontrada");
      const prev = this.tasks[idx];
      const wasDone = prev.status === "done";
      const nextStatus = payload.status ?? prev.status;
      const completed_at_ms =
        nextStatus === "done"
          ? (prev.completed_at_ms ?? now)
          : nextStatus === "archived"
            ? prev.completed_at_ms
            : null;
      const updated: Task = {
        ...prev,
        title,
        description: payload.description.trim(),
        category_id: payload.category_id,
        status: nextStatus,
        priority: payload.priority ?? prev.priority,
        estimated_mins:
          payload.estimated_mins && payload.estimated_mins > 0
            ? payload.estimated_mins
            : null,
        due_at_ms: payload.due_at_ms,
        pinned_for_date:
          payload.pinned_for_date !== undefined
            ? payload.pinned_for_date
            : (prev.pinned_for_date ?? null),
        recurrence_rule:
          payload.recurrence_rule !== undefined
            ? payload.recurrence_rule
            : (prev.recurrence_rule ?? null),
        completed_at_ms,
        updated_at_ms: now,
      };
      this.tasks[idx] = updated;
      if (!wasDone && nextStatus === "done" && updated.recurrence_rule) {
        const result = this.applyCompleteTaskWithRecurrence(updated.id, now);
        this.persist();
        return result ?? updated;
      }
      this.persist();
      return updated;
    }

    const status = payload.status ?? "todo";
    const created: Task = {
      id: `task-${now}`,
      title,
      description: payload.description.trim(),
      category_id: payload.category_id,
      status,
      priority: payload.priority ?? "medium",
      estimated_mins:
        payload.estimated_mins && payload.estimated_mins > 0
          ? payload.estimated_mins
          : null,
      due_at_ms: payload.due_at_ms,
      pinned_for_date: payload.pinned_for_date ?? null,
      recurrence_rule: payload.recurrence_rule ?? null,
      sort_order: this.tasks.length,
      completed_at_ms: status === "done" ? now : null,
      created_at_ms: now,
      updated_at_ms: now,
      deleted_at_ms: null,
    };
    this.tasks.unshift(created);
    this.persist();
    return created;
  }

  private applyCompleteTaskWithRecurrence(taskId: string, now: number): Task | null {
    const idx = this.tasks.findIndex(
      (t) => t.id === taskId && t.deleted_at_ms === null,
    );
    if (idx === -1) return null;
    const prev = this.tasks[idx];
    const completed: Task = {
      ...prev,
      status: "done",
      completed_at_ms: prev.completed_at_ms ?? now,
      updated_at_ms: now,
    };
    this.tasks[idx] = completed;

    if (prev.status !== "done" && prev.recurrence_rule) {
      const todayIso = formatIsoLocal(now);
      const baseMs = prev.due_at_ms ?? now;
      const d = new Date(baseMs);
      const baseIso =
        prev.due_at_ms !== null
          ? formatIsoLocal(prev.due_at_ms)
          : (prev.pinned_for_date ?? todayIso);
      const effectiveBase = baseIso < todayIso ? todayIso : baseIso;
      const nextIso = computeNextRecurrenceIso(effectiveBase, prev.recurrence_rule);
      const [ny, nm, nd] = nextIso.split("-").map(Number);
      const hh = prev.due_at_ms !== null ? d.getHours() : 12;
      const mm = prev.due_at_ms !== null ? d.getMinutes() : 0;
      const nextDue = new Date(ny, (nm || 1) - 1, nd || 1, hh, mm, 0, 0).getTime();

      const nextTask: Task = {
        id: `task-${now}-${Math.random().toString(36).slice(2, 6)}`,
        title: prev.title,
        description: prev.description,
        category_id: prev.category_id,
        status: "todo",
        priority: prev.priority,
        estimated_mins: prev.estimated_mins,
        due_at_ms: nextDue,
        pinned_for_date: null,
        recurrence_rule: prev.recurrence_rule,
        sort_order: prev.sort_order,
        completed_at_ms: null,
        created_at_ms: now,
        updated_at_ms: now,
        deleted_at_ms: null,
      };
      this.tasks.unshift(nextTask);
    }
    return completed;
  }

  async setTaskStatus(id: string, status: TaskStatus): Promise<Task> {
    const now = Date.now();
    const idx = this.tasks.findIndex(
      (t) => t.id === id && t.deleted_at_ms === null,
    );
    if (idx === -1) throw new Error("Tarea no encontrada");
    const prev = this.tasks[idx];
    if (status === "done" && prev.status !== "done") {
      const doneTask = this.applyCompleteTaskWithRecurrence(id, now);
      this.persist();
      return doneTask ?? prev;
    }
    const completed_at_ms =
      status === "done"
        ? (prev.completed_at_ms ?? now)
        : status === "archived"
          ? prev.completed_at_ms
          : null;
    const updated: Task = {
      ...prev,
      status,
      completed_at_ms,
      updated_at_ms: now,
    };
    this.tasks[idx] = updated;
    this.persist();
    return updated;
  }

  async deleteTask(id: string): Promise<void> {
    const now = Date.now();
    this.tasks = this.tasks.map((t) =>
      t.id === id ? { ...t, deleted_at_ms: now, updated_at_ms: now } : t,
    );
    this.persist();
  }

  async listWebhooks(): Promise<WebhookEndpoint[]> {
    return this.webhooks.filter((w) => w.deleted_at_ms === null);
  }

  async saveWebhook(payload: SaveWebhookPayload): Promise<WebhookEndpoint> {
    const now = Date.now();
    const name = payload.name.trim();
    if (!name) throw new Error("el nombre del webhook no puede estar vacío");
    const url = payload.url.trim();
    if (!url.startsWith("https://") && !url.startsWith("http://")) {
      throw new Error("URL de webhook inválida");
    }
    if (payload.id) {
      const idx = this.webhooks.findIndex(
        (w) => w.id === payload.id && w.deleted_at_ms === null,
      );
      if (idx === -1) throw new Error("Webhook no encontrado");
      const updated: WebhookEndpoint = {
        ...this.webhooks[idx],
        name,
        url,
        format: payload.format,
        events:
          payload.events.length > 0
            ? payload.events
            : ["session_started", "session_completed"],
        enabled: payload.enabled,
        updated_at_ms: now,
      };
      this.webhooks[idx] = updated;
      this.persist();
      return updated;
    }
    const created: WebhookEndpoint = {
      id: `hook-${now}`,
      name,
      url,
      format: payload.format,
      events:
        payload.events.length > 0
          ? payload.events
          : ["session_started", "session_completed"],
      enabled: payload.enabled,
      last_status_code: null,
      last_error: null,
      last_triggered_at_ms: null,
      created_at_ms: now,
      updated_at_ms: now,
      deleted_at_ms: null,
    };
    this.webhooks.push(created);
    this.persist();
    return created;
  }

  async deleteWebhook(id: string): Promise<void> {
    const now = Date.now();
    this.webhooks = this.webhooks.map((w) =>
      w.id === id ? { ...w, deleted_at_ms: now, updated_at_ms: now } : w,
    );
    this.persist();
  }

  async testWebhook(id: string): Promise<WebhookDeliveryResult> {
    const now = Date.now();
    this.webhooks = this.webhooks.map((w) =>
      w.id === id
        ? {
            ...w,
            last_status_code: 200,
            last_error: null,
            last_triggered_at_ms: now,
            updated_at_ms: now,
          }
        : w,
    );
    this.persist();
    return { status_code: 200, ok: true, error: null };
  }

  async getBlockerStatus(): Promise<BlockerStatus> {
    const active =
      this.snapshot.phase === "focusing" &&
      Boolean(this.preferences.blocker_enabled);
    const activeCat = active ? this.snapshot.category_id : null;
    const activeRules = this.blockRules.filter(
      (r) =>
        r.deleted_at_ms === null &&
        r.enabled &&
        (!active ||
          (r.category_id ?? null) === null ||
          r.category_id === activeCat),
    );
    const blockedAppsCount = activeRules.filter(
      (r) => r.rule_type === "app",
    ).length;
    return {
      active,
      hosts_writable: false,
      dnd_available: false,
      native_audio_available: false,
      blocked_websites_count: activeRules.filter(
        (r) => r.rule_type === "website",
      ).length,
      blocked_apps_count: blockedAppsCount,
      last_error: null,
      active_category_id: activeCat,
      watcher_active: active && blockedAppsCount > 0,
    };
  }

  async getExtensionBridgeStatus(): Promise<ExtensionBridgeStatus> {
    return {
      running: true,
      port: 47821,
      token: this.previewExtensionToken,
      pairing_uri: `pomodorum-ext://127.0.0.1:47821?token=${this.previewExtensionToken}`,
      last_heartbeat_ms: null,
    };
  }

  async rotateExtensionBridgeToken(): Promise<ExtensionBridgeStatus> {
    const suffix = randomHex(8);
    this.previewExtensionToken = `preview-ext-token-${Date.now().toString(16)}-${suffix}`;
    return this.getExtensionBridgeStatus();
  }

  subscribeUpcomingReminder(
    cb: (reminder: UpcomingEventReminder) => void,
  ): () => void {
    this.reminderListeners.add(cb);
    return () => {
      this.reminderListeners.delete(cb);
    };
  }

  async listAgendaItems(agendaDate: string): Promise<AgendaItem[]> {
    return this.agendaItems
      .filter(
        (item) =>
          item.deleted_at_ms === null &&
          (item.agenda_date === agendaDate ||
            (item.agenda_date < agendaDate &&
              item.triage_status === "pending")),
      )
      .sort(
        (a, b) =>
          (a.triage_status === "pending" ? 0 : 1) -
            (b.triage_status === "pending" ? 0 : 1) ||
          a.agenda_date.localeCompare(b.agenda_date) ||
          a.captured_at_ms - b.captured_at_ms,
      );
  }

  async captureAgendaItem(
    payload: CaptureAgendaItemPayload,
  ): Promise<AgendaItem> {
    const raw_text = payload.raw_text.trim();
    if (!raw_text) {
      throw new Error("el texto del ítem de agenda no puede estar vacío");
    }
    const now = Date.now();
    const created: AgendaItem = {
      id: `ag-item-${now}-${Math.random().toString(36).slice(2, 7)}`,
      agenda_date: payload.agenda_date.trim(),
      raw_text,
      notes: payload.notes.trim(),
      kind: payload.kind,
      triage_status: "pending",
      promoted_task_id: null,
      promoted_event_id: null,
      captured_at_ms: now,
      updated_at_ms: now,
      deleted_at_ms: null,
    };
    this.agendaItems.push(created);
    this.persist();
    return created;
  }

  async updateAgendaItem(
    payload: UpdateAgendaItemPayload,
  ): Promise<AgendaItem> {
    const raw_text = payload.raw_text.trim();
    if (!raw_text) {
      throw new Error("el texto del ítem de agenda no puede estar vacío");
    }
    const idx = this.agendaItems.findIndex(
      (i) => i.id === payload.id && i.deleted_at_ms === null,
    );
    if (idx < 0) throw new Error("Ítem de agenda no encontrado");
    const updated: AgendaItem = {
      ...this.agendaItems[idx],
      agenda_date: payload.agenda_date.trim(),
      raw_text,
      notes: payload.notes.trim(),
      kind: payload.kind,
      updated_at_ms: Date.now(),
    };
    this.agendaItems[idx] = updated;
    this.persist();
    return updated;
  }

  async snoozeAgendaItem(id: string, nextDate: string): Promise<AgendaItem> {
    const idx = this.agendaItems.findIndex(
      (i) => i.id === id && i.deleted_at_ms === null,
    );
    if (idx < 0) throw new Error("Ítem de agenda no encontrado");
    const updated: AgendaItem = {
      ...this.agendaItems[idx],
      agenda_date: nextDate.trim(),
      triage_status: "pending",
      updated_at_ms: Date.now(),
    };
    this.agendaItems[idx] = updated;
    this.persist();
    return updated;
  }

  async dismissAgendaItem(id: string): Promise<AgendaItem> {
    const idx = this.agendaItems.findIndex(
      (i) => i.id === id && i.deleted_at_ms === null,
    );
    if (idx < 0) throw new Error("Ítem de agenda no encontrado");
    const updated: AgendaItem = {
      ...this.agendaItems[idx],
      triage_status: "dismissed",
      updated_at_ms: Date.now(),
    };
    this.agendaItems[idx] = updated;
    this.persist();
    return updated;
  }

  async deleteAgendaItem(id: string): Promise<void> {
    const now = Date.now();
    this.agendaItems = this.agendaItems.map((i) =>
      i.id === id ? { ...i, deleted_at_ms: now, updated_at_ms: now } : i,
    );
    this.persist();
  }

  async promoteAgendaItemToTask(
    payload: PromoteAgendaToTaskPayload,
  ): Promise<AgendaTaskPromotionResult> {
    const idx = this.agendaItems.findIndex(
      (i) => i.id === payload.item_id && i.deleted_at_ms === null,
    );
    if (idx < 0) throw new Error("Ítem de agenda no encontrado");
    const item = this.agendaItems[idx];
    const now = Date.now();
    const task: Task = {
      id: `task-${now}-${Math.random().toString(36).slice(2, 6)}`,
      title: item.raw_text,
      description: item.notes,
      category_id: payload.category_id,
      status: "todo",
      priority: payload.priority ?? "medium",
      estimated_mins:
        payload.estimated_mins && payload.estimated_mins > 0
          ? payload.estimated_mins
          : null,
      due_at_ms: payload.due_at_ms,
      pinned_for_date: payload.pinned_for_date ?? null,
      recurrence_rule: payload.recurrence_rule ?? null,
      sort_order: this.tasks.length,
      completed_at_ms: null,
      created_at_ms: now,
      updated_at_ms: now,
      deleted_at_ms: null,
    };
    const updatedItem: AgendaItem = {
      ...item,
      triage_status: "promoted_to_task",
      promoted_task_id: task.id,
      updated_at_ms: now,
    };
    this.tasks.unshift(task);
    this.agendaItems[idx] = updatedItem;
    this.persist();
    return { item: updatedItem, task };
  }

  async promoteAgendaItemToEvent(
    payload: PromoteAgendaToEventPayload,
  ): Promise<AgendaEventPromotionResult> {
    const idx = this.agendaItems.findIndex(
      (i) => i.id === payload.item_id && i.deleted_at_ms === null,
    );
    if (idx < 0) throw new Error("Ítem de agenda no encontrado");
    if (payload.ends_at_ms <= payload.starts_at_ms) {
      throw new Error("El fin del evento debe ser posterior al inicio");
    }
    const item = this.agendaItems[idx];
    const now = Date.now();
    const event: AgendaEvent = {
      id: `ag-ev-${now}-${Math.random().toString(36).slice(2, 6)}`,
      title: payload.title?.trim() || item.raw_text,
      description: payload.description.trim() || item.notes,
      location: payload.location.trim(),
      meeting_url: payload.meeting_url?.trim() || null,
      category_id: payload.category_id,
      linked_task_id: payload.linked_task_id,
      starts_at_ms: payload.starts_at_ms,
      ends_at_ms: payload.ends_at_ms,
      all_day: payload.all_day,
      color_hex: payload.color_hex,
      reminder_offsets_mins: payload.reminder_offsets_mins ?? null,
      created_at_ms: now,
      updated_at_ms: now,
      deleted_at_ms: null,
    };
    const updatedItem: AgendaItem = {
      ...item,
      triage_status: "promoted_to_event",
      promoted_event_id: event.id,
      updated_at_ms: now,
    };
    this.agendaEvents.push(event);
    this.agendaItems[idx] = updatedItem;
    this.persist();
    return { item: updatedItem, event };
  }

  async listAgendaEvents(
    startMs: number,
    endMs: number,
  ): Promise<AgendaEvent[]> {
    return this.agendaEvents
      .filter(
        (e) =>
          e.deleted_at_ms === null &&
          e.ends_at_ms > startMs &&
          e.starts_at_ms < endMs,
      )
      .sort(
        (a, b) =>
          Number(b.all_day) - Number(a.all_day) ||
          a.starts_at_ms - b.starts_at_ms,
      );
  }

  async saveAgendaEvent(
    payload: SaveAgendaEventPayload,
  ): Promise<AgendaEvent> {
    const title = payload.title.trim();
    if (!title) throw new Error("el título del evento no puede estar vacío");
    if (payload.ends_at_ms <= payload.starts_at_ms) {
      throw new Error("El fin del evento debe ser posterior al inicio");
    }
    const now = Date.now();
    if (payload.id) {
      const idx = this.agendaEvents.findIndex(
        (e) => e.id === payload.id && e.deleted_at_ms === null,
      );
      if (idx < 0) throw new Error("Evento de agenda no encontrado");
      const updated: AgendaEvent = {
        ...this.agendaEvents[idx],
        title,
        description: payload.description.trim(),
        location: payload.location.trim(),
        meeting_url: payload.meeting_url?.trim() || null,
        category_id: payload.category_id,
        linked_task_id: payload.linked_task_id,
        starts_at_ms: payload.starts_at_ms,
        ends_at_ms: payload.ends_at_ms,
        all_day: payload.all_day,
        color_hex: payload.color_hex,
        reminder_offsets_mins: payload.reminder_offsets_mins ?? null,
        updated_at_ms: now,
      };
      this.agendaEvents[idx] = updated;
      this.persist();
      return updated;
    }
    const created: AgendaEvent = {
      id: `ag-ev-${now}-${Math.random().toString(36).slice(2, 6)}`,
      title,
      description: payload.description.trim(),
      location: payload.location.trim(),
      meeting_url: payload.meeting_url?.trim() || null,
      category_id: payload.category_id,
      linked_task_id: payload.linked_task_id,
      starts_at_ms: payload.starts_at_ms,
      ends_at_ms: payload.ends_at_ms,
      all_day: payload.all_day,
      color_hex: payload.color_hex,
      reminder_offsets_mins: payload.reminder_offsets_mins ?? null,
      created_at_ms: now,
      updated_at_ms: now,
      deleted_at_ms: null,
    };
    this.agendaEvents.push(created);
    this.persist();
    return created;
  }

  async deleteAgendaEvent(id: string): Promise<void> {
    const now = Date.now();
    this.agendaEvents = this.agendaEvents.map((e) =>
      e.id === id ? { ...e, deleted_at_ms: now, updated_at_ms: now } : e,
    );
    this.persist();
  }

  async rescheduleAgendaEvent(
    payload: RescheduleAgendaEventPayload,
  ): Promise<AgendaEvent> {
    if (payload.ends_at_ms <= payload.starts_at_ms) {
      throw new Error("el fin debe ser posterior al inicio");
    }
    const idx = this.agendaEvents.findIndex(
      (e) => e.id === payload.id && e.deleted_at_ms === null,
    );
    if (idx < 0) throw new Error("Evento de agenda no encontrado");
    const updated: AgendaEvent = {
      ...this.agendaEvents[idx],
      starts_at_ms: payload.starts_at_ms,
      ends_at_ms: payload.ends_at_ms,
      all_day: false,
      updated_at_ms: Date.now(),
    };
    this.agendaEvents[idx] = updated;
    this.persist();
    return updated;
  }

  async restoreAgendaEvent(id: string): Promise<AgendaEvent> {
    const idx = this.agendaEvents.findIndex(
      (e) => e.id === id && e.deleted_at_ms !== null,
    );
    if (idx < 0) throw new Error("Evento de agenda eliminado no encontrado");
    const restored: AgendaEvent = {
      ...this.agendaEvents[idx],
      deleted_at_ms: null,
      updated_at_ms: Date.now(),
    };
    this.agendaEvents[idx] = restored;
    this.persist();
    return restored;
  }

  async pinTaskForDate(id: string, date: string | null): Promise<Task> {
    const idx = this.tasks.findIndex(
      (t) => t.id === id && t.deleted_at_ms === null,
    );
    if (idx < 0) throw new Error("Tarea no encontrada");
    const updated: Task = {
      ...this.tasks[idx],
      pinned_for_date: date,
      updated_at_ms: Date.now(),
    };
    this.tasks[idx] = updated;
    this.persist();
    return updated;
  }

  async dailyTimeBudget(
    agendaDate: string,
    dayStartMs: number,
    dayEndMs: number,
  ): Promise<TimeBudgetSummary> {
    const intervals: [number, number][] = [];
    for (const ev of this.agendaEvents) {
      if (ev.deleted_at_ms === null && !ev.all_day) {
        const s = Math.max(ev.starts_at_ms, dayStartMs);
        const e = Math.min(ev.ends_at_ms, dayEndMs);
        if (e > s) intervals.push([s, e]);
      }
    }
    for (const ev of this.externalEvents) {
      if (!ev.all_day && !ev.is_pomodorum_export) {
        const s = Math.max(ev.starts_at_ms, dayStartMs);
        const e = Math.min(ev.ends_at_ms, dayEndMs);
        if (e > s) intervals.push([s, e]);
      }
    }
    intervals.sort((a, b) => a[0] - b[0]);
    let mergedMs = 0;
    let cur: [number, number] | null = null;
    for (const [s, e] of intervals) {
      if (cur && s <= cur[1]) {
        cur = [cur[0], Math.max(cur[1], e)];
      } else {
        if (cur) mergedMs += cur[1] - cur[0];
        cur = [s, e];
      }
    }
    if (cur) mergedMs += cur[1] - cur[0];

    const workdayMins = this.preferences.workday_duration_mins ?? 480;
    const scheduledEventsMins = Math.floor(mergedMs / 60_000);
    const availableFocusMins = Math.max(0, workdayMins - scheduledEventsMins);

    let plannedTasksMins = 0;
    let pinnedTaskCount = 0;
    for (const task of this.tasks) {
      if (
        task.deleted_at_ms !== null ||
        (task.status !== "todo" && task.status !== "in_progress")
      ) {
        continue;
      }
      const isPinned = task.pinned_for_date === agendaDate;
      const isDueToday =
        task.due_at_ms !== null &&
        task.due_at_ms >= dayStartMs &&
        task.due_at_ms < dayEndMs;
      if (isPinned) pinnedTaskCount += 1;
      if (isPinned || isDueToday) {
        plannedTasksMins += task.estimated_mins ?? 0;
      }
    }

    return {
      agenda_date: agendaDate,
      workday_mins: workdayMins,
      scheduled_events_mins: scheduledEventsMins,
      available_focus_mins: availableFocusMins,
      planned_tasks_mins: plannedTasksMins,
      overload_mins: Math.max(0, plannedTasksMins - availableFocusMins),
      pinned_task_count: pinnedTaskCount,
    };
  }

  async snoozeEventReminder(
    source: EventReminderSource,
    eventKey: string,
    offsetMins: number,
    scheduledForMs: number,
    snoozeMins: number,
  ): Promise<void> {
    this.reminderDeliveries.set(
      `${source}:${eventKey}:${offsetMins}:${scheduledForMs}`,
      {
        snoozedUntilMs: Date.now() + Math.max(1, snoozeMins) * 60_000,
        dismissedAtMs: null,
      },
    );
  }

  async dismissEventReminder(
    source: EventReminderSource,
    eventKey: string,
    offsetMins: number,
    scheduledForMs: number,
  ): Promise<void> {
    this.reminderDeliveries.set(
      `${source}:${eventKey}:${offsetMins}:${scheduledForMs}`,
      {
        snoozedUntilMs: null,
        dismissedAtMs: Date.now(),
      },
    );
  }

  private computeBudgetFromLists(
    agendaDate: string,
    dayStartMs: number,
    dayEndMs: number,
    agendaEventsList: AgendaEvent[],
    tasksList: Task[],
  ): TimeBudgetSummary {
    const intervals: [number, number][] = [];
    for (const ev of agendaEventsList) {
      if (ev.deleted_at_ms === null && !ev.all_day) {
        const s = Math.max(ev.starts_at_ms, dayStartMs);
        const e = Math.min(ev.ends_at_ms, dayEndMs);
        if (e > s) intervals.push([s, e]);
      }
    }
    for (const ev of this.externalEvents) {
      if (!ev.all_day && !ev.is_pomodorum_export) {
        const s = Math.max(ev.starts_at_ms, dayStartMs);
        const e = Math.min(ev.ends_at_ms, dayEndMs);
        if (e > s) intervals.push([s, e]);
      }
    }
    intervals.sort((a, b) => a[0] - b[0]);
    let mergedMs = 0;
    let cur: [number, number] | null = null;
    for (const [s, e] of intervals) {
      if (cur && s <= cur[1]) {
        cur = [cur[0], Math.max(cur[1], e)];
      } else {
        if (cur) mergedMs += cur[1] - cur[0];
        cur = [s, e];
      }
    }
    if (cur) mergedMs += cur[1] - cur[0];

    const workdayMins = this.preferences.workday_duration_mins ?? 480;
    const scheduledEventsMins = Math.floor(mergedMs / 60_000);
    const availableFocusMins = Math.max(0, workdayMins - scheduledEventsMins);

    let plannedTasksMins = 0;
    let pinnedTaskCount = 0;
    for (const task of tasksList) {
      if (
        task.deleted_at_ms !== null ||
        (task.status !== "todo" && task.status !== "in_progress")
      ) {
        continue;
      }
      const isPinned = task.pinned_for_date === agendaDate;
      const isDueToday =
        task.due_at_ms !== null &&
        task.due_at_ms >= dayStartMs &&
        task.due_at_ms < dayEndMs;
      if (isPinned) pinnedTaskCount += 1;
      if (isPinned || isDueToday) {
        plannedTasksMins += task.estimated_mins ?? 0;
      }
    }

    return {
      agenda_date: agendaDate,
      workday_mins: workdayMins,
      scheduled_events_mins: scheduledEventsMins,
      available_focus_mins: availableFocusMins,
      planned_tasks_mins: plannedTasksMins,
      overload_mins: Math.max(0, plannedTasksMins - availableFocusMins),
      pinned_task_count: pinnedTaskCount,
    };
  }

  private preparePpfImport(
    rawJson: string,
    anchorDateOverride: string | null | undefined,
    conflictPolicy: ImportConflictPolicy,
    defaultTimezone: string | null | undefined,
    excludedTasks: number[] = [],
    excludedEvents: number[] = [],
    createMissingCategories = true,
  ): {
    preview: PpfPreview;
    newCategories: Category[];
    newOrUpdatedTasks: Task[];
    newAgendaItems: AgendaItem[];
    newOrUpdatedEvents: AgendaEvent[];
    importId: string;
    planKey: string | null;
    title: string;
    anchorDate: string;
  } {
    const clean = stripJsonFence(rawJson);
    const fallbackAnchor = formatIsoLocal(Date.now());
    const resolvedTz = defaultTimezone?.trim() || Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";

    if (!clean) {
      return {
        preview: {
          valid: false,
          plan_id: null,
          title: "",
          description: "",
          resolved_anchor_date: fallbackAnchor,
          resolved_timezone: resolvedTz,
          can_import: false,
          issues: [{ path: "$", message: "el contenido JSON está vacío", severity: "error" }],
          categories: [],
          tasks: [],
          events: [],
          day_budgets: [],
          total_estimated_task_mins: 0,
          total_event_mins: 0,
        },
        newCategories: [],
        newOrUpdatedTasks: [],
        newAgendaItems: [],
        newOrUpdatedEvents: [],
        importId: `plan-imp-${Date.now()}`,
        planKey: null,
        title: "",
        anchorDate: fallbackAnchor,
      };
    }

    let parsed: Record<string, unknown>;
    try {
      parsed = JSON.parse(clean) as Record<string, unknown>;
    } catch (err) {
      return {
        preview: {
          valid: false,
          plan_id: null,
          title: "",
          description: "",
          resolved_anchor_date: fallbackAnchor,
          resolved_timezone: resolvedTz,
          can_import: false,
          issues: [
            {
              path: "$",
              message: `JSON inválido: ${err instanceof Error ? err.message : String(err)}`,
              severity: "error",
            },
          ],
          categories: [],
          tasks: [],
          events: [],
          day_budgets: [],
          total_estimated_task_mins: 0,
          total_event_mins: 0,
        },
        newCategories: [],
        newOrUpdatedTasks: [],
        newAgendaItems: [],
        newOrUpdatedEvents: [],
        importId: `plan-imp-${Date.now()}`,
        planKey: null,
        title: "",
        anchorDate: fallbackAnchor,
      };
    }

    const issues: PpfValidationIssue[] = [];
    if (String(parsed.schema ?? "").trim() !== "pomodorum.plan/v1") {
      issues.push({
        path: "schema",
        message: `se esperaba 'pomodorum.plan/v1', se recibió '${String(parsed.schema ?? "")}'`,
        severity: "error",
      });
    }

    const meta = (parsed.meta && typeof parsed.meta === "object"
      ? parsed.meta
      : {}) as Record<string, unknown>;
    const planId =
      typeof parsed.plan_id === "string" && parsed.plan_id.trim()
        ? parsed.plan_id.trim()
        : null;
    const rawAnchor =
      anchorDateOverride?.trim() ||
      (typeof meta.anchor_date === "string" ? meta.anchor_date.trim() : "") ||
      fallbackAnchor;
    if (!isValidIsoDate(rawAnchor)) {
      issues.push({
        path: anchorDateOverride?.trim() ? "anchor_date_override" : "meta.anchor_date",
        message: `fecha inválida '${rawAnchor}'; se espera YYYY-MM-DD`,
        severity: "error",
      });
    }
    const anchorDate = isValidIsoDate(rawAnchor) ? rawAnchor : fallbackAnchor;
    const now = Date.now();
    const importId = `plan-imp-${now}-${Math.random().toString(36).slice(2, 6)}`;

    const existingCats = this.categories.filter((c) => c.deleted_at_ms === null);
    const catByLower = new Map<string, Category>(
      existingCats.map((c) => [c.name.trim().toLowerCase(), c]),
    );
    const newCategories: Category[] = [];
    const previewCategories: PpfPreviewCategory[] = [];
    const rawCats = Array.isArray(parsed.categories) ? parsed.categories : [];

    rawCats.forEach((rawCat, idx) => {
      if (!rawCat || typeof rawCat !== "object") return;
      const c = rawCat as Record<string, unknown>;
      const name = String(c.name ?? "").trim();
      const color = String(c.color_hex ?? "").trim();
      const dur = Number(c.default_duration_mins ?? 25);
      if (!name) {
        issues.push({
          path: `categories[${idx}].name`,
          message: "el nombre de categoría no puede estar vacío",
          severity: "error",
        });
      }
      if (!/^#[0-9A-Fa-f]{6}$/.test(color)) {
        issues.push({
          path: `categories[${idx}].color_hex`,
          message: `color hexadecimal inválido '${color}'`,
          severity: "error",
        });
      }
      if (!Number.isFinite(dur) || dur < 1 || dur > 180) {
        issues.push({
          path: `categories[${idx}].default_duration_mins`,
          message: "default_duration_mins debe estar entre 1 y 180",
          severity: "error",
        });
      }
      if (!name) return;
      const lower = name.toLowerCase();
      const existing = catByLower.get(lower);
      if (existing) {
        previewCategories.push({
          name: existing.name,
          color_hex: existing.color_hex,
          default_duration_mins: existing.default_duration_mins,
          action: "skip",
        });
      } else if (createMissingCategories) {
        const created: Category = {
          id: `cat-${now}-${idx}`,
          name,
          color_hex: /^#[0-9A-Fa-f]{6}$/.test(color) ? color : "#3B82F6",
          default_duration_mins: Number.isFinite(dur) && dur >= 1 && dur <= 180 ? dur : 25,
          sort_order: existingCats.length + newCategories.length,
          created_at_ms: now,
          updated_at_ms: now,
          deleted_at_ms: null,
        };
        catByLower.set(lower, created);
        newCategories.push(created);
        previewCategories.push({
          name: created.name,
          color_hex: created.color_hex,
          default_duration_mins: created.default_duration_mins,
          action: "create",
        });
      } else {
        previewCategories.push({
          name,
          color_hex: color || "#3B82F6",
          default_duration_mins: dur || 25,
          action: "skip",
        });
      }
    });

    const excludedTaskSet = new Set(excludedTasks);
    const excludedEventSet = new Set(excludedEvents);
    const existingTasksByKey = new Map<string, Task>();
    for (const t of this.tasks) {
      if (t.deleted_at_ms === null && t.external_key) {
        existingTasksByKey.set(t.external_key, t);
      }
    }
    const existingEventsByKey = new Map<string, AgendaEvent>();
    for (const e of this.agendaEvents) {
      if (e.deleted_at_ms === null && e.external_key) {
        existingEventsByKey.set(e.external_key, e);
      }
    }

    const linkedTaskIds = new Map<string, string>(
      Array.from(existingTasksByKey.entries()).map(([k, t]) => [k, t.id]),
    );
    const previewTasks: PpfPreviewTask[] = [];
    const newOrUpdatedTasks: Task[] = [];
    const newAgendaItems: AgendaItem[] = [];
    let totalEstimatedTaskMins = 0;

    const rawTasks = Array.isArray(parsed.tasks) ? parsed.tasks : [];
    rawTasks.forEach((rawTask, idx) => {
      if (!rawTask || typeof rawTask !== "object") return;
      const t = rawTask as Record<string, unknown>;
      const title = String(t.title ?? "").trim();
      if (!title) {
        issues.push({
          path: `tasks[${idx}].title`,
          message: "el título de la tarea no puede estar vacío",
          severity: "error",
        });
      }
      const extKey =
        typeof t.external_key === "string" && t.external_key.trim()
          ? t.external_key.trim()
          : null;
      const catNameRaw =
        typeof t.category === "string" && t.category.trim()
          ? t.category.trim()
          : null;
      let resolvedCat = catNameRaw
        ? catByLower.get(catNameRaw.toLowerCase()) ?? null
        : null;
      if (catNameRaw && !resolvedCat && createMissingCategories) {
        resolvedCat = {
          id: `cat-${now}-t${idx}`,
          name: catNameRaw,
          color_hex: "#3B82F6",
          default_duration_mins: this.preferences.focus_duration_mins,
          sort_order: existingCats.length + newCategories.length,
          created_at_ms: now,
          updated_at_ms: now,
          deleted_at_ms: null,
        };
        catByLower.set(catNameRaw.toLowerCase(), resolvedCat);
        newCategories.push(resolvedCat);
        previewCategories.push({
          name: resolvedCat.name,
          color_hex: resolvedCat.color_hex,
          default_duration_mins: resolvedCat.default_duration_mins,
          action: "create",
        });
      }

      const catDur =
        resolvedCat?.default_duration_mins ?? this.preferences.focus_duration_mins;
      const estMins =
        typeof t.estimated_mins === "number"
          ? t.estimated_mins
          : typeof t.estimated_sessions === "number"
            ? t.estimated_sessions * catDur
            : null;
      if (typeof t.estimated_mins === "number" && t.estimated_mins <= 0) {
        issues.push({
          path: `tasks[${idx}].estimated_mins`,
          message: "estimated_mins debe ser mayor que 0",
          severity: "error",
        });
      }

      const destination: PpfTaskDestination =
        t.destination === "agenda_inbox" ? "agenda_inbox" : "todo";
      const priority =
        t.priority === "low" || t.priority === "high" ? t.priority : "medium";
      const pinned = Boolean(t.pinned);
      const recRes = parsePreviewRecurrence(t.recurrence);
      if (recRes.error) {
        issues.push({
          path: `tasks[${idx}].recurrence`,
          message: recRes.error,
          severity: "error",
        });
      }

      let dueAtMs: number | null = null;
      let targetDate: string | null = null;
      if (typeof t.due_at === "string" && t.due_at.trim()) {
        const ms = Date.parse(t.due_at.trim());
        if (Number.isNaN(ms)) {
          issues.push({
            path: `tasks[${idx}].due_at`,
            message: `fecha inválida '${t.due_at}'`,
            severity: "error",
          });
        } else {
          dueAtMs = ms;
          targetDate = formatIsoLocal(ms);
        }
      } else if (t.due_relative && typeof t.due_relative === "object") {
        const rel = t.due_relative as Record<string, unknown>;
        const offset = Number(rel.day_offset ?? 0);
        targetDate = shiftIsoDateLocal(anchorDate, offset);
        const hm = typeof rel.time === "string" ? rel.time.trim() : "18:00";
        if (typeof rel.time === "string" && !/^\d{2}:\d{2}$/.test(hm)) {
          issues.push({
            path: `tasks[${idx}].due_relative.time`,
            message: `hora '${hm}' inválida`,
            severity: "error",
          });
        }
        dueAtMs = combineIsoAndHmLocal(targetDate, /^\d{2}:\d{2}$/.test(hm) ? hm : "18:00");
      } else if (pinned || destination === "agenda_inbox") {
        targetDate = anchorDate;
      }

      const prevMatch = extKey ? existingTasksByKey.get(extKey) : undefined;
      let action: PpfItemAction = "create";
      if (excludedTaskSet.has(idx)) {
        action = "skip";
      } else if (destination === "todo" && prevMatch) {
        action =
          conflictPolicy === "update"
            ? "update"
            : conflictPolicy === "duplicate"
              ? "duplicate"
              : "skip";
      }

      if (!excludedTaskSet.has(idx) && action !== "skip") {
        totalEstimatedTaskMins += estMins ?? 0;
        if (destination === "todo") {
          const task: Task =
            action === "update" && prevMatch
              ? {
                  ...prevMatch,
                  title,
                  description: String(t.description ?? "").trim(),
                  category_id: resolvedCat?.id ?? null,
                  priority,
                  estimated_mins: estMins && estMins > 0 ? estMins : null,
                  due_at_ms: dueAtMs,
                  pinned_for_date: pinned
                    ? (targetDate ?? anchorDate)
                    : (prevMatch.pinned_for_date ?? null),
                  recurrence_rule: recRes.rule,
                  source_plan_id: prevMatch.source_plan_id ?? null,
                  updated_at_ms: now,
                }
              : {
                  id: `task-${now}-${idx}`,
                  title,
                  description: String(t.description ?? "").trim(),
                  category_id: resolvedCat?.id ?? null,
                  status: "todo",
                  priority,
                  estimated_mins: estMins && estMins > 0 ? estMins : null,
                  due_at_ms: dueAtMs,
                  pinned_for_date: pinned ? (targetDate ?? anchorDate) : null,
                  recurrence_rule: recRes.rule,
                  source_plan_id: importId,
                  external_key: extKey,
                  sort_order: this.tasks.length + newOrUpdatedTasks.length,
                  completed_at_ms: null,
                  created_at_ms: now,
                  updated_at_ms: now,
                  deleted_at_ms: null,
                };
          if (task.external_key) linkedTaskIds.set(task.external_key, task.id);
          newOrUpdatedTasks.push(task);
        } else {
          newAgendaItems.push({
            id: `ag-item-${now}-${idx}`,
            agenda_date: targetDate ?? anchorDate,
            raw_text: title,
            notes: String(t.description ?? "").trim(),
            kind: "task_draft",
            triage_status: "pending",
            promoted_task_id: null,
            promoted_event_id: null,
            source_plan_id: importId,
            external_key: extKey,
            captured_at_ms: now,
            updated_at_ms: now,
            deleted_at_ms: null,
          });
        }
      }

      previewTasks.push({
        index: idx,
        external_key: extKey,
        title,
        category_name: resolvedCat?.name ?? null,
        priority,
        estimated_mins: estMins,
        target_date: targetDate,
        destination,
        recurrence_rule: recRes.rule,
        action,
      });
    });

    const previewEvents: PpfPreviewEvent[] = [];
    const newOrUpdatedEvents: AgendaEvent[] = [];
    let totalEventMins = 0;

    const rawEvents = Array.isArray(parsed.events) ? parsed.events : [];
    rawEvents.forEach((rawEv, idx) => {
      if (!rawEv || typeof rawEv !== "object") return;
      const ev = rawEv as Record<string, unknown>;
      const title = String(ev.title ?? "").trim();
      if (!title) {
        issues.push({
          path: `events[${idx}].title`,
          message: "el título del evento no puede estar vacío",
          severity: "error",
        });
      }
      const extKey =
        typeof ev.external_key === "string" && ev.external_key.trim()
          ? ev.external_key.trim()
          : null;
      const catNameRaw =
        typeof ev.category === "string" && ev.category.trim()
          ? ev.category.trim()
          : null;
      let resolvedCat = catNameRaw
        ? catByLower.get(catNameRaw.toLowerCase()) ?? null
        : null;
      if (catNameRaw && !resolvedCat && createMissingCategories) {
        resolvedCat = {
          id: `cat-${now}-e${idx}`,
          name: catNameRaw,
          color_hex:
            typeof ev.color_hex === "string" && /^#[0-9A-Fa-f]{6}$/.test(ev.color_hex)
              ? ev.color_hex
              : "#3B82F6",
          default_duration_mins: this.preferences.focus_duration_mins,
          sort_order: existingCats.length + newCategories.length,
          created_at_ms: now,
          updated_at_ms: now,
          deleted_at_ms: null,
        };
        catByLower.set(catNameRaw.toLowerCase(), resolvedCat);
        newCategories.push(resolvedCat);
        previewCategories.push({
          name: resolvedCat.name,
          color_hex: resolvedCat.color_hex,
          default_duration_mins: resolvedCat.default_duration_mins,
          action: "create",
        });
      }

      const allDay = Boolean(ev.all_day);
      let startsAtMs = now;
      let endsAtMs = now + 30 * 60_000;
      let dateIso = anchorDate;

      if (ev.relative && typeof ev.relative === "object") {
        const rel = ev.relative as Record<string, unknown>;
        dateIso = shiftIsoDateLocal(anchorDate, Number(rel.day_offset ?? 0));
        if (allDay) {
          startsAtMs = combineIsoAndHmLocal(dateIso, "00:00");
          endsAtMs = combineIsoAndHmLocal(dateIso, "23:59");
        } else {
          const hm = typeof rel.start_time === "string" ? rel.start_time.trim() : "";
          if (!/^\d{2}:\d{2}$/.test(hm)) {
            issues.push({
              path: `events[${idx}].relative.start_time`,
              message: "falta relative.start_time (HH:MM)",
              severity: "error",
            });
          }
          const dur = Number(rel.duration_mins ?? 0);
          if (dur <= 0) {
            issues.push({
              path: `events[${idx}].relative.duration_mins`,
              message: "relative.duration_mins debe ser mayor que 0",
              severity: "error",
            });
          }
          startsAtMs = combineIsoAndHmLocal(dateIso, /^\d{2}:\d{2}$/.test(hm) ? hm : "09:00");
          endsAtMs = startsAtMs + Math.max(1, dur || 30) * 60_000;
        }
      } else if (typeof ev.starts_at === "string") {
        const sMs = Date.parse(ev.starts_at);
        const eMs =
          typeof ev.ends_at === "string"
            ? Date.parse(ev.ends_at)
            : allDay
              ? sMs + 86_340_000
              : Number.NaN;
        if (Number.isNaN(sMs)) {
          issues.push({
            path: `events[${idx}].starts_at`,
            message: "starts_at inválido",
            severity: "error",
          });
        }
        if (Number.isNaN(eMs) || eMs <= sMs) {
          issues.push({
            path: `events[${idx}].ends_at`,
            message: "ends_at debe ser posterior a starts_at",
            severity: "error",
          });
        }
        startsAtMs = Number.isNaN(sMs) ? now : sMs;
        endsAtMs = Number.isNaN(eMs) || eMs <= startsAtMs ? startsAtMs + 1_800_000 : eMs;
        dateIso = formatIsoLocal(startsAtMs);
      } else {
        issues.push({
          path: `events[${idx}]`,
          message: "el evento necesita starts_at/ends_at o relative",
          severity: "error",
        });
      }

      const prevMatch = extKey ? existingEventsByKey.get(extKey) : undefined;
      let action: PpfItemAction = "create";
      if (excludedEventSet.has(idx)) {
        action = "skip";
      } else if (prevMatch) {
        action =
          conflictPolicy === "update"
            ? "update"
            : conflictPolicy === "duplicate"
              ? "duplicate"
              : "skip";
      }

      const linkedTaskKey =
        typeof ev.linked_task_key === "string" && ev.linked_task_key.trim()
          ? ev.linked_task_key.trim()
          : null;
      const linkedTaskId = linkedTaskKey ? (linkedTaskIds.get(linkedTaskKey) ?? null) : null;
      const colorHex =
        typeof ev.color_hex === "string" && /^#[0-9A-Fa-f]{6}$/.test(ev.color_hex)
          ? ev.color_hex
          : (resolvedCat?.color_hex ?? "#3B82F6");

      if (!excludedEventSet.has(idx) && action !== "skip") {
        if (!allDay && endsAtMs > startsAtMs) {
          totalEventMins += Math.floor((endsAtMs - startsAtMs) / 60_000);
        }
        const eventObj: AgendaEvent =
          action === "update" && prevMatch
            ? {
                ...prevMatch,
                title,
                description: String(ev.description ?? "").trim(),
                location: String(ev.location ?? "").trim(),
                meeting_url:
                  typeof ev.meeting_url === "string" && ev.meeting_url.trim()
                    ? ev.meeting_url.trim()
                    : null,
                category_id: resolvedCat?.id ?? null,
                linked_task_id: linkedTaskId,
                starts_at_ms: startsAtMs,
                ends_at_ms: endsAtMs,
                all_day: allDay,
                color_hex: colorHex,
                reminder_offsets_mins: Array.isArray(ev.reminders_mins)
                  ? (ev.reminders_mins as number[])
                  : null,
                source_plan_id: prevMatch.source_plan_id ?? null,
                updated_at_ms: now,
              }
            : {
                id: `ag-ev-${now}-${idx}`,
                title,
                description: String(ev.description ?? "").trim(),
                location: String(ev.location ?? "").trim(),
                meeting_url:
                  typeof ev.meeting_url === "string" && ev.meeting_url.trim()
                    ? ev.meeting_url.trim()
                    : null,
                category_id: resolvedCat?.id ?? null,
                linked_task_id: linkedTaskId,
                starts_at_ms: startsAtMs,
                ends_at_ms: endsAtMs,
                all_day: allDay,
                color_hex: colorHex,
                reminder_offsets_mins: Array.isArray(ev.reminders_mins)
                  ? (ev.reminders_mins as number[])
                  : null,
                source_plan_id: importId,
                external_key: extKey,
                created_at_ms: now,
                updated_at_ms: now,
                deleted_at_ms: null,
              };
        newOrUpdatedEvents.push(eventObj);
      }

      previewEvents.push({
        index: idx,
        external_key: extKey,
        title,
        category_name: resolvedCat?.name ?? null,
        starts_at_ms: startsAtMs,
        ends_at_ms: endsAtMs,
        all_day: allDay,
        date_iso: dateIso,
        linked_task_key: linkedTaskKey,
        action,
      });
    });

    const affectedDates = new Set<string>();
    for (const pt of previewTasks) {
      if (pt.action !== "skip" && pt.destination === "todo" && pt.target_date) {
        affectedDates.add(pt.target_date);
      }
    }
    for (const pe of previewEvents) {
      if (pe.action !== "skip") affectedDates.add(pe.date_iso);
    }
    if (affectedDates.size === 0) affectedDates.add(anchorDate);

    const mergedTasks = [...this.tasks];
    for (const nt of newOrUpdatedTasks) {
      const idx = mergedTasks.findIndex((t) => t.id === nt.id);
      if (idx >= 0) mergedTasks[idx] = nt;
      else mergedTasks.unshift(nt);
    }
    const mergedEvents = [...this.agendaEvents];
    for (const ne of newOrUpdatedEvents) {
      const idx = mergedEvents.findIndex((e) => e.id === ne.id);
      if (idx >= 0) mergedEvents[idx] = ne;
      else mergedEvents.push(ne);
    }

    const dayBudgets: PpfDayBudgetPreview[] = Array.from(affectedDates)
      .sort((a, b) => a.localeCompare(b))
      .map((date) => {
        const dayStart = combineIsoAndHmLocal(date, "00:00");
        const dayEnd = dayStart + DAY_MS;
        return {
          agenda_date: date,
          before: this.computeBudgetFromLists(
            date,
            dayStart,
            dayEnd,
            this.agendaEvents,
            this.tasks,
          ),
          after: this.computeBudgetFromLists(
            date,
            dayStart,
            dayEnd,
            mergedEvents,
            mergedTasks,
          ),
        };
      });

    const hasErrors = issues.some((i) => i.severity === "error");
    const title =
      typeof meta.title === "string" && meta.title.trim()
        ? meta.title.trim()
        : planId ?? `Plan ${anchorDate}`;

    return {
      preview: {
        valid: !hasErrors,
        plan_id: planId,
        title,
        description: typeof meta.description === "string" ? meta.description.trim() : "",
        resolved_anchor_date: anchorDate,
        resolved_timezone: resolvedTz,
        can_import: !hasErrors,
        issues,
        categories: previewCategories,
        tasks: previewTasks,
        events: previewEvents,
        day_budgets: dayBudgets,
        total_estimated_task_mins: totalEstimatedTaskMins,
        total_event_mins: totalEventMins,
      },
      newCategories,
      newOrUpdatedTasks,
      newAgendaItems,
      newOrUpdatedEvents,
      importId,
      planKey: planId,
      title,
      anchorDate,
    };
  }

  async previewPlanImport(payload: PreviewPlanImportPayload): Promise<PpfPreview> {
    return this.preparePpfImport(
      payload.raw_json,
      payload.anchor_date_override,
      payload.conflict_policy,
      payload.default_timezone,
      payload.excluded_task_indices ?? [],
      payload.excluded_event_indices ?? [],
      payload.create_missing_categories ?? true,
    ).preview;
  }

  async executePlanImport(
    payload: ExecutePlanImportPayload,
  ): Promise<PlanImportRecord> {
    const prep = this.preparePpfImport(
      payload.raw_json,
      payload.anchor_date_override,
      payload.conflict_policy,
      payload.default_timezone,
      payload.excluded_task_indices ?? [],
      payload.excluded_event_indices ?? [],
      payload.create_missing_categories ?? true,
    );
    if (!prep.preview.can_import) {
      const firstErr = prep.preview.issues.find((i) => i.severity === "error");
      throw new Error(
        firstErr
          ? `${firstErr.path}: ${firstErr.message}`
          : "el documento PPF v1 contiene errores",
      );
    }

    for (const c of prep.newCategories) {
      this.categories.push(c);
    }
    for (const t of prep.newOrUpdatedTasks) {
      const idx = this.tasks.findIndex((prev) => prev.id === t.id);
      if (idx >= 0) this.tasks[idx] = t;
      else this.tasks.unshift(t);
    }
    for (const item of prep.newAgendaItems) {
      this.agendaItems.push(item);
    }
    for (const ev of prep.newOrUpdatedEvents) {
      const idx = this.agendaEvents.findIndex((prev) => prev.id === ev.id);
      if (idx >= 0) this.agendaEvents[idx] = ev;
      else this.agendaEvents.push(ev);
    }

    const record: PlanImportRecord = {
      id: prep.importId,
      plan_key: prep.planKey,
      title: prep.title,
      anchor_date: prep.anchorDate,
      summary: {
        categories_created: prep.newCategories.length,
        tasks_created: prep.preview.tasks.filter(
          (t) =>
            t.destination === "todo" &&
            (t.action === "create" || t.action === "duplicate"),
        ).length,
        tasks_updated: prep.preview.tasks.filter(
          (t) => t.destination === "todo" && t.action === "update",
        ).length,
        agenda_items_created: prep.newAgendaItems.length,
        events_created: prep.preview.events.filter(
          (e) => e.action === "create" || e.action === "duplicate",
        ).length,
        events_updated: prep.preview.events.filter((e) => e.action === "update")
          .length,
        skipped_count:
          prep.preview.tasks.filter((t) => t.action === "skip").length +
          prep.preview.events.filter((e) => e.action === "skip").length,
      },
      imported_at_ms: Date.now(),
      undone_at_ms: null,
    };
    this.planImports.unshift(record);
    this.persist();
    return record;
  }

  async listPlanImports(limit: number): Promise<PlanImportRecord[]> {
    return this.planImports.slice(0, Math.max(1, limit));
  }

  async undoPlanImport(id: string): Promise<PlanImportRecord> {
    const idx = this.planImports.findIndex((r) => r.id === id);
    if (idx < 0) throw new Error("Importación no encontrada");
    if (this.planImports[idx].undone_at_ms !== null) {
      throw new Error("La importación ya fue deshecha");
    }
    const now = Date.now();
    this.tasks = this.tasks.map((t) =>
      t.source_plan_id === id
        ? { ...t, deleted_at_ms: now, updated_at_ms: now }
        : t,
    );
    this.agendaItems = this.agendaItems.map((i) =>
      i.source_plan_id === id
        ? { ...i, deleted_at_ms: now, updated_at_ms: now }
        : i,
    );
    this.agendaEvents = this.agendaEvents.map((e) =>
      e.source_plan_id === id
        ? { ...e, deleted_at_ms: now, updated_at_ms: now }
        : e,
    );
    const updated = { ...this.planImports[idx], undone_at_ms: now };
    this.planImports[idx] = updated;
    this.persist();
    return updated;
  }

  async exportPlanPpf(payload: ExportPlanPayload): Promise<string> {
    const cats = this.categories.filter((c) => c.deleted_at_ms === null);
    const catNames = new Map(cats.map((c) => [c.id, c.name]));
    const taskKeys = new Map<string, string>();
    const activeTasks =
      payload.include_tasks === false
        ? []
        : this.tasks.filter(
            (t) =>
              t.deleted_at_ms === null &&
              (t.status === "todo" || t.status === "in_progress"),
          );

    const exportedTasks = activeTasks.map((t) => {
      const extKey = t.external_key ?? `task-${t.id}`;
      taskKeys.set(t.id, extKey);
      return {
        external_key: extKey,
        title: t.title,
        description: t.description,
        category: t.category_id ? (catNames.get(t.category_id) ?? null) : null,
        priority: t.priority,
        estimated_mins: t.estimated_mins,
        due_at:
          t.due_at_ms && !payload.relative_dates
            ? new Date(t.due_at_ms).toISOString()
            : undefined,
        due_relative:
          t.due_at_ms && payload.relative_dates
            ? {
                day_offset: diffIsoDays(
                  payload.anchor_date,
                  formatIsoLocal(t.due_at_ms),
                ),
                time: formatHmLocal(t.due_at_ms),
              }
            : undefined,
        pinned: t.pinned_for_date === payload.anchor_date,
        recurrence: t.recurrence_rule ?? undefined,
        destination: "todo",
      };
    });

    const exportedAgenda =
      payload.include_agenda_items === false
        ? []
        : this.agendaItems
            .filter(
              (i) =>
                i.deleted_at_ms === null && i.triage_status === "pending",
            )
            .map((i) => ({
              external_key: i.external_key ?? `agenda-${i.id}`,
              title: i.raw_text,
              description: i.notes,
              priority: "medium",
              due_at: payload.relative_dates ? undefined : i.agenda_date,
              due_relative: payload.relative_dates
                ? { day_offset: diffIsoDays(payload.anchor_date, i.agenda_date) }
                : undefined,
              destination: "agenda_inbox",
            }));

    const exportedEvents =
      payload.include_events === false
        ? []
        : this.agendaEvents
            .filter(
              (e) =>
                e.deleted_at_ms === null &&
                e.ends_at_ms > payload.start_ms &&
                e.starts_at_ms < payload.end_ms,
            )
            .map((e) => ({
              external_key: e.external_key ?? `evt-${e.id}`,
              title: e.title,
              description: e.description,
              location: e.location,
              meeting_url: e.meeting_url,
              category: e.category_id ? (catNames.get(e.category_id) ?? null) : null,
              starts_at: payload.relative_dates
                ? undefined
                : new Date(e.starts_at_ms).toISOString(),
              ends_at: payload.relative_dates
                ? undefined
                : new Date(e.ends_at_ms).toISOString(),
              relative: payload.relative_dates
                ? {
                    day_offset: diffIsoDays(
                      payload.anchor_date,
                      formatIsoLocal(e.starts_at_ms),
                    ),
                    start_time: e.all_day ? undefined : formatHmLocal(e.starts_at_ms),
                    duration_mins: e.all_day
                      ? undefined
                      : Math.max(1, Math.round((e.ends_at_ms - e.starts_at_ms) / 60_000)),
                  }
                : undefined,
              all_day: e.all_day,
              reminders_mins: e.reminder_offsets_mins,
              linked_task_key: e.linked_task_id
                ? (taskKeys.get(e.linked_task_id) ?? null)
                : null,
              color_hex: e.color_hex,
              target: "agenda",
            }));

    return JSON.stringify(
      {
        schema: "pomodorum.plan/v1",
        plan_id: `export-${payload.anchor_date}`,
        meta: {
          title: payload.title.trim() || `Pomodorum ${payload.anchor_date}`,
          description: "Exportado desde Pomodorum",
          timezone: payload.timezone,
          anchor_date: payload.anchor_date,
        },
        categories: cats.map((c) => ({
          name: c.name,
          color_hex: c.color_hex,
          default_duration_mins: c.default_duration_mins,
        })),
        tasks: [...exportedTasks, ...exportedAgenda],
        events: exportedEvents,
      },
      null,
      2,
    );
  }

  async listPlanTemplates(): Promise<PlanTemplate[]> {
    return this.planTemplates
      .filter((t) => t.deleted_at_ms === null)
      .sort((a, b) => b.updated_at_ms - a.updated_at_ms);
  }

  async savePlanTemplate(
    payload: SavePlanTemplatePayload,
  ): Promise<PlanTemplate> {
    const name = payload.name.trim();
    if (!name) throw new Error("el nombre de la plantilla no puede estar vacío");
    const cleanJson = stripJsonFence(payload.ppf_json);
    const check = this.preparePpfImport(
      cleanJson,
      null,
      "skip",
      null,
    );
    if (!check.preview.can_import) {
      const first = check.preview.issues.find((i) => i.severity === "error");
      throw new Error(
        first ? `${first.path}: ${first.message}` : "JSON PPF v1 inválido",
      );
    }
    const now = Date.now();
    if (payload.id) {
      const idx = this.planTemplates.findIndex(
        (t) => t.id === payload.id && t.deleted_at_ms === null,
      );
      if (idx < 0) throw new Error("Plantilla no encontrada");
      const updated: PlanTemplate = {
        ...this.planTemplates[idx],
        name,
        description: payload.description.trim(),
        ppf_json: cleanJson,
        updated_at_ms: now,
      };
      this.planTemplates[idx] = updated;
      this.persist();
      return updated;
    }
    const created: PlanTemplate = {
      id: `tpl-${now}-${Math.random().toString(36).slice(2, 6)}`,
      name,
      description: payload.description.trim(),
      ppf_json: cleanJson,
      created_at_ms: now,
      updated_at_ms: now,
      deleted_at_ms: null,
    };
    this.planTemplates.unshift(created);
    this.persist();
    return created;
  }

  async deletePlanTemplate(id: string): Promise<void> {
    const now = Date.now();
    this.planTemplates = this.planTemplates.map((t) =>
      t.id === id ? { ...t, deleted_at_ms: now, updated_at_ms: now } : t,
    );
    this.persist();
  }

  async getPpfAiPrompt(todayIso: string, timezone: string): Promise<string> {
    const example = JSON.stringify(
      {
        schema: "pomodorum.plan/v1",
        plan_id: "plan-ejemplo",
        meta: {
          title: "Planificación enfocada",
          timezone,
          anchor_date: todayIso,
        },
        categories: [
          { name: "Deep Work", color_hex: "#3B82F6", default_duration_mins: 50 },
        ],
        tasks: [
          {
            external_key: "task-1",
            title: "Bloque principal",
            category: "Deep Work",
            priority: "high",
            estimated_mins: 100,
            due_relative: { day_offset: 0, time: "18:00" },
            pinned: true,
            recurrence: "none",
            destination: "todo",
          },
        ],
        events: [
          {
            external_key: "evt-1",
            title: "Bloque reservado",
            category: "Deep Work",
            relative: { day_offset: 0, start_time: "09:30", duration_mins: 60 },
            reminders_mins: [15, 5],
            linked_task_key: "task-1",
            target: "agenda",
          },
        ],
      },
      null,
      2,
    );
    return this.preferences.language === "en"
      ? `Return ONLY valid JSON following pomodorum.plan/v1 (anchor_date: ${todayIso}, timezone: ${timezone}):\n\`\`\`json\n${example}\n\`\`\``
      : `Devuelve ÚNICAMENTE un JSON válido que siga pomodorum.plan/v1 (anchor_date: ${todayIso}, timezone: ${timezone}):\n\`\`\`json\n${example}\n\`\`\``;
  }

  async subscribeIdleDetected(
    _cb: (ev: IdleDetectedEvent) => void,
  ): Promise<() => void> {
    return () => {};
  }

  async getPendingIdle(): Promise<IdleDetectedEvent | null> {
    return null;
  }

  async resolveIdle(
    idleMs: number,
    resolution: IdleResolution,
  ): Promise<TimerSnapshot> {
    if (resolution === "deduct_as_pause" && this.snapshot.phase === "focusing") {
      const elapsed = Math.max(
        0,
        this.snapshot.planned_duration_ms - this.snapshot.remaining_ms,
      );
      const deduct = Math.min(idleMs, elapsed);
      this.snapshot = {
        ...this.snapshot,
        remaining_ms: this.snapshot.remaining_ms + deduct,
        formatted_remaining: formatMmSs(this.snapshot.remaining_ms + deduct),
      };
      this.emit();
    } else if (
      resolution === "discard_idle_time" &&
      this.snapshot.phase === "focusing"
    ) {
      const nextPlanned = Math.max(
        60_000,
        this.snapshot.remaining_ms,
        this.snapshot.planned_duration_ms - idleMs,
      );
      this.snapshot = {
        ...this.snapshot,
        planned_duration_ms: nextPlanned,
      };
      this.emit();
    }
    return this.snapshot;
  }

  async listBackups(): Promise<BackupInfo[]> {
    return this.previewBackups;
  }

  async createBackupNow(): Promise<BackupInfo> {
    const now = Date.now();
    const d = new Date(now);
    const pad = (n: number) => String(n).padStart(2, "0");
    const filename = `pomodorum-manual-${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}-${pad(d.getHours())}${pad(d.getMinutes())}${pad(d.getSeconds())}.sqlite`;
    const info: BackupInfo = {
      filename,
      path: `/preview-backups/${filename}`,
      size_bytes: 65_536,
      created_at_ms: now,
    };
    this.previewBackups = [info, ...this.previewBackups];
    return info;
  }

  async exportBackupToPath(destinationPath: string): Promise<BackupInfo> {
    const clean = destinationPath.trim() || "/preview-backups/export.sqlite";
    const parts = clean.split(/[/\\]/);
    return {
      filename: parts[parts.length - 1] || "export.sqlite",
      path: clean,
      size_bytes: 65_536,
      created_at_ms: Date.now(),
    };
  }

  async restoreBackup(backupPath: string): Promise<BackupRestoreReport> {
    return {
      restored_from: backupPath,
      safety_backup_path: "/preview-backups/pomodorum-pre-restore.sqlite",
      integrity_ok: true,
    };
  }

  async getMcpStatus(): Promise<McpStatus> {
    return {
      bridge_active: false,
      bridge_port: null,
      binary_detected: true,
      data_dir: "~/.local/share/io.github.makrron.pomodorum",
      recommended_config_json: JSON.stringify(
        {
          mcpServers: {
            pomodorum: {
              command: "pomodorum-mcp",
              args: ["--data-dir", "~/.local/share/io.github.makrron.pomodorum"],
            },
          },
        },
        null,
        2,
      ),
      recent_activity: [],
    };
  }

  onMcpDataChanged(_cb: () => void): () => void {
    return () => {};
  }

  private syncStatusState: SyncStatusSnapshot = {
    device_id: "01960000-0000-7000-8000-000000000001",
    device_name: "Pomodorum Preview",
    mode: "disabled",
    folder_path: null,
    server_url: null,
    fallback_server_url: null,
    e2ee_enabled: false,
    has_e2ee_passphrase: false,
    has_server_token: false,
    auto_sync_enabled: true,
    sync_interval_secs: 60,
    p2p_port: 47219,
    p2p_listening_port: null,
    live_session_sync_enabled: false,
    live_sync_apply_blocker: true,
    live_sync_mute_remote_audio: true,
    pending_outbox_count: 0,
    last_sync_at_ms: null,
    last_error: null,
    paired_peers: [],
  };

  async getSyncStatus(): Promise<SyncStatusSnapshot> {
    return { ...this.syncStatusState };
  }

  async saveSyncConfig(
    payload: SaveSyncConfigPayload,
  ): Promise<SyncStatusSnapshot> {
    this.syncStatusState = {
      ...this.syncStatusState,
      device_name:
        payload.device_name.trim() || this.syncStatusState.device_name,
      mode: payload.mode,
      folder_path: payload.folder_path?.trim() || null,
      server_url: payload.server_url?.trim() || null,
      fallback_server_url: payload.fallback_server_url?.trim() || null,
      e2ee_enabled: payload.e2ee_enabled,
      has_e2ee_passphrase:
        Boolean(payload.e2ee_passphrase?.trim()) ||
        this.syncStatusState.has_e2ee_passphrase,
      auto_sync_enabled: payload.auto_sync_enabled,
      sync_interval_secs: payload.sync_interval_secs,
      p2p_port: payload.p2p_port || 47219,
      live_session_sync_enabled:
        payload.live_session_sync_enabled ??
        this.syncStatusState.live_session_sync_enabled,
      live_sync_apply_blocker:
        payload.live_sync_apply_blocker ??
        this.syncStatusState.live_sync_apply_blocker,
      live_sync_mute_remote_audio:
        payload.live_sync_mute_remote_audio ??
        this.syncStatusState.live_sync_mute_remote_audio,
      last_error: null,
    };
    return { ...this.syncStatusState };
  }

  async pairSyncServer(
    payload: PairSyncServerPayload,
  ): Promise<SyncStatusSnapshot> {
    this.syncStatusState = {
      ...this.syncStatusState,
      server_url: payload.server_url.trim(),
      fallback_server_url:
        payload.fallback_server_url?.trim() ||
        this.syncStatusState.fallback_server_url,
      device_name:
        payload.device_name?.trim() || this.syncStatusState.device_name,
      has_server_token: true,
      mode:
        this.syncStatusState.mode === "disabled"
          ? "http_server"
          : this.syncStatusState.mode,
      last_error: null,
    };
    return { ...this.syncStatusState };
  }

  async checkForUpdates(): Promise<AppUpdateInfo> {
    return {
      current_version: "0.2.1",
      available: false,
      latest_version: null,
      release_notes: null,
      published_at: null,
      release_url: "https://github.com/makrron/pomodorum/releases",
      can_install_in_app: false,
      unsupported_reason:
        "Las actualizaciones automáticas solo están disponibles en la app Desktop.",
    };
  }

  async installAvailableUpdate(): Promise<void> {
    throw new Error("Solo disponible en Desktop");
  }

  async syncNow(): Promise<SyncRunReport> {
    const now = Date.now();
    this.syncStatusState = {
      ...this.syncStatusState,
      last_sync_at_ms: now,
      pending_outbox_count: 0,
      last_error: null,
    };
    return {
      mode: this.syncStatusState.mode,
      pushed_ops: 0,
      pulled_batches: 0,
      applied: 0,
      skipped_duplicate: 0,
      skipped_stale: 0,
      bootstrapped: false,
      compacted: false,
      synced_at_ms: now,
    };
  }

  onSyncDataChanged(_cb: () => void): () => void {
    return () => {};
  }

  async getLiveSyncStatus(): Promise<import("./types").LiveSyncStatus> {
    return {
      state: "disabled",
      active_url: null,
      last_event_at_ms: null,
      last_error: null,
      revision: 0,
    };
  }

  onLiveSyncConflict(
    _cb: (payload: import("./types").LiveSyncConflictPayload) => void,
  ): () => void {
    return () => {};
  }

  async resolveLiveSyncConflict(_acceptRemote: boolean): Promise<void> {}

  async generateP2pPairCode(
    hostOverride?: string | null,
  ): Promise<P2pPairCodeInfo> {
    const port = this.syncStatusState.p2p_port || 47219;
    const host = hostOverride?.trim() || "192.168.10.50";
    this.syncStatusState = {
      ...this.syncStatusState,
      p2p_listening_port: port,
    };
    const json = JSON.stringify({
      device_id: this.syncStatusState.device_id,
      device_name: this.syncStatusState.device_name,
      host,
      port,
      auth_token: "preview-token",
      e2ee_enabled: this.syncStatusState.e2ee_enabled,
    });
    const b64 = trimTrailingChar(
      btoa(json).replace(/\+/g, "-").replace(/\//g, "_"),
      "=",
    );
    return {
      uri: `pomodorum-pair://v1/${b64}`,
      host,
      port,
      device_id: this.syncStatusState.device_id,
      device_name: this.syncStatusState.device_name,
      e2ee_enabled: this.syncStatusState.e2ee_enabled,
    };
  }

  async pairP2pPeer(pairUri: string): Promise<SyncStatusSnapshot> {
    const trimmed = pairUri.trim();
    if (!trimmed.startsWith("pomodorum-pair://v1/")) {
      throw new Error("Código de emparejamiento inválido");
    }
    const now = Date.now();
    const id = `01960000-0000-7000-8000-${String(now).slice(-12).padStart(12, "0")}`;
    this.syncStatusState = {
      ...this.syncStatusState,
      paired_peers: [
        ...this.syncStatusState.paired_peers,
        {
          peer_id: id,
          name: "Dispositivo P2P",
          address: "192.168.10.88:47219",
          last_seen_ms: null,
          created_at_ms: now,
          updated_at_ms: now,
        },
      ],
    };
    return { ...this.syncStatusState };
  }

  async removeP2pPeer(peerId: string): Promise<SyncStatusSnapshot> {
    this.syncStatusState = {
      ...this.syncStatusState,
      paired_peers: this.syncStatusState.paired_peers.filter(
        (p) => p.peer_id !== peerId,
      ),
    };
    return { ...this.syncStatusState };
  }

  async discoverP2pPeers(): Promise<DiscoveredLanPeer[]> {
    return [];
  }
}

function stripJsonFence(raw: string): string {
  const trimmed = raw.trim();
  if (trimmed.startsWith("```")) {
    const nl = trimmed.indexOf("\n");
    if (nl >= 0) {
      const body = trimmed.slice(nl + 1);
      const end = body.lastIndexOf("```");
      return (end >= 0 ? body.slice(0, end) : body).trim();
    }
  }
  return trimmed;
}

function isValidIsoDate(raw: string): boolean {
  return /^\d{4}-\d{2}-\d{2}$/.test(raw);
}

function formatIsoLocal(ms: number): string {
  const d = new Date(ms);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

function formatHmLocal(ms: number): string {
  const d = new Date(ms);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

function shiftIsoDateLocal(baseIso: string, deltaDays: number): string {
  const [y, m, d] = baseIso.split("-").map(Number);
  const dt = new Date(y, (m || 1) - 1, (d || 1) + deltaDays);
  return formatIsoLocal(dt.getTime());
}

function combineIsoAndHmLocal(iso: string, hm: string): number {
  const [y, m, d] = iso.split("-").map(Number);
  const [hh, mm] = hm.split(":").map(Number);
  return new Date(y, (m || 1) - 1, d || 1, hh || 0, mm || 0, 0, 0).getTime();
}

function diffIsoDays(fromIso: string, toIso: string): number {
  const a = combineIsoAndHmLocal(fromIso, "12:00");
  const b = combineIsoAndHmLocal(toIso, "12:00");
  return Math.round((b - a) / DAY_MS);
}

function parsePreviewRecurrence(raw: unknown): {
  rule: RecurrenceRule | null;
  error?: string;
} {
  if (raw === undefined || raw === null) return { rule: null };
  if (typeof raw === "string") {
    const s = raw.trim().toLowerCase();
    if (!s || s === "none") return { rule: null };
    if (s === "daily") return { rule: { kind: "daily" } };
    if (s === "weekdays") return { rule: { kind: "weekdays" } };
    return { rule: null, error: `recurrencia '${s}' inválida` };
  }
  if (typeof raw === "object") {
    const obj = raw as Record<string, unknown>;
    if (obj.kind === "daily") return { rule: { kind: "daily" } };
    if (obj.kind === "weekdays") return { rule: { kind: "weekdays" } };
    if (obj.kind === "weekly" && Array.isArray(obj.days) && obj.days.length > 0) {
      const days = obj.days.map(Number).filter((d) => d >= 1 && d <= 7);
      if (days.length > 0) return { rule: { kind: "weekly", days } };
    }
    return { rule: null, error: "regla de recurrencia inválida" };
  }
  return { rule: null, error: "regla de recurrencia inválida" };
}

function computeNextRecurrenceIso(baseIso: string, rule: RecurrenceRule): string {
  if (rule.kind === "daily") {
    return shiftIsoDateLocal(baseIso, 1);
  }
  if (rule.kind === "weekdays") {
    for (let delta = 1; delta <= 7; delta++) {
      const cand = shiftIsoDateLocal(baseIso, delta);
      const [y, m, d] = cand.split("-").map(Number);
      const jsDay = new Date(y, m - 1, d).getDay();
      if (jsDay !== 0 && jsDay !== 6) return cand;
    }
    return shiftIsoDateLocal(baseIso, 1);
  }
  const isoDays = new Set(rule.days);
  for (let delta = 1; delta <= 7; delta++) {
    const cand = shiftIsoDateLocal(baseIso, delta);
    const [y, m, d] = cand.split("-").map(Number);
    const jsDay = new Date(y, m - 1, d).getDay();
    const isoWd = jsDay === 0 ? 7 : jsDay;
    if (isoDays.has(isoWd)) return cand;
  }
  return shiftIsoDateLocal(baseIso, 7);
}
