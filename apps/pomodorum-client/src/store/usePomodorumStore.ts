import { create } from "zustand";

import { sessionAudio } from "../lib/audio";
import { isTauriRuntime, pomodorumApi, type PomodorumApi } from "../lib/ipc";
import { formatIpcError } from "../lib/ipcError";
import type {
  AgendaEvent,
  AgendaItem,
  AnalyticsReport,
  BackgroundSound,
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
  DiscoveredApp,
  DiscoveredLanPeer,
  DuplicateSessionPayload,
  ExecutePlanImportPayload,
  ExportPlanPayload,
  ExtensionBridgeStatus,
  ExternalCalendarEvent,
  FocusRating,
  IdleDetectedEvent,
  IdleResolution,
  IntentionSuggestion,
  LogManualSessionPayload,
  McpStatus,
  MergeSessionsPayload,
  Mood,
  P2pPairCodeInfo,
  PairSyncServerPayload,
  PlanImportRecord,
  PlanTemplate,
  PlatformCapabilities,
  PpfPreview,
  Preferences,
  PreviewPlanImportPayload,
  PromoteAgendaToEventPayload,
  PromoteAgendaToTaskPayload,
  RecoveryReport,
  RescheduleAgendaEventPayload,
  RescheduleSessionPayload,
  SaveAgendaEventPayload,
  SaveCalendarAccountPayload,
  SavePlanTemplatePayload,
  SaveSyncConfigPayload,
  SaveTaskPayload,
  SaveWebhookPayload,
  Session,
  SessionHistoryItem,
  SoundCue,
  SplitSessionPayload,
  SplitSessionResult,
  SyncRunReport,
  SyncStatusSnapshot,
  LiveSyncConflictPayload,
  SystemCalendarInfo,
  TaskStatus,
  TaskWithStats,
  TimeBudgetSummary,
  TimerSnapshot,
  TodaySummary,
  UpcomingEventReminder,
  UpdateAgendaItemPayload,
  UpdateSessionPayload,
  WebhookDeliveryResult,
  WebhookEndpoint,
} from "../lib/types";

export type MainView =
  | "focus"
  | "agenda"
  | "tasks"
  | "analytics"
  | "notes"
  | "settings";
export type RightPaneMode = "calendar" | "notes" | "tasks";
export type DialMode = "focus" | "break";

interface PomodorumStoreState {
  initialized: boolean;
  audioEnabled: boolean;
  error: string | null;
  activeView: MainView;
  rightPaneMode: RightPaneMode;
  categoriesModalOpen: boolean;
  dialMode: DialMode;
  selectedCategoryId: string | null;
  selectedTaskId: string | null;
  selectedDurationMins: number;
  selectedBreakMins: number;
  intentionDraft: string;
  notesDraft: string;
  darkMode: boolean;
  selectedCalendarDayMs: number;
  selectedAgendaDate: string;
  lastKnownTodayMs: number;
  lastKnownTodayIso: string;
  checkDayRollover: () => Promise<boolean>;
  lastAnalyticsRange: {
    startMs: number;
    endMs: number;
    prevStartMs?: number;
    prevEndMs?: number;
  } | null;

  snapshot: TimerSnapshot;
  categories: Category[];
  tasks: TaskWithStats[];
  agendaItems: AgendaItem[];
  agendaEvents: AgendaEvent[];
  agendaExternalEvents: ExternalCalendarEvent[];
  calendarAgendaEvents: AgendaEvent[];
  timeBudget: TimeBudgetSummary | null;
  activeReminder: UpcomingEventReminder | null;
  quickCaptureOpen: boolean;
  importPlanModalOpen: boolean;
  importPlanInitialTab: "import" | "templates" | "history";
  planTemplates: PlanTemplate[];
  planImports: PlanImportRecord[];
  blockRules: BlockRule[];
  blockPacks: BlockPack[];
  discoveredApps: DiscoveredApp[];
  loadingDiscoveredApps: boolean;
  preferences: Preferences | null;
  todaySummary: TodaySummary;
  recentIntentions: IntentionSuggestion[];
  calendarSessions: SessionHistoryItem[];
  recentNotesSessions: SessionHistoryItem[];
  analyticsReport: AnalyticsReport | null;
  previousAnalyticsReport: AnalyticsReport | null;
  sessionLogSessions: SessionHistoryItem[];
  sessionLogLoaded: boolean;
  sessionLogLoading: boolean;
  capabilities: PlatformCapabilities | null;
  calendarAccounts: CalendarAccount[];
  systemCalendars: SystemCalendarInfo[];
  loadingSystemCalendars: boolean;
  externalEvents: ExternalCalendarEvent[];
  syncingCalendars: boolean;
  lastCalendarSyncSummary: CalendarSyncSummary | null;
  webhooks: WebhookEndpoint[];
  blockerStatus: BlockerStatus | null;
  extensionBridgeStatus: ExtensionBridgeStatus | null;
  testingWebhookId: string | null;
  miniTimerOpen: boolean;
  recoveryNotice: RecoveryReport | null;
  commandPaletteOpen: boolean;
  requestedRitualMode: "startup" | "shutdown" | null;
  requestedSettingsSection: string | null;
  pendingIdle: IdleDetectedEvent | null;
  backups: BackupInfo[];
  backupsLoading: boolean;
  lastRestoreReport: BackupRestoreReport | null;
  mcpStatus: McpStatus | null;
  syncStatus: SyncStatusSnapshot | null;
  syncRunning: boolean;
  lastSyncReport: SyncRunReport | null;
  liveSyncConflict: LiveSyncConflictPayload | null;
  p2pPairCode: P2pPairCodeInfo | null;
  discoveredLanPeers: DiscoveredLanPeer[];
  discoveringPeers: boolean;

  initialize: (
    api?: PomodorumApi,
    options?: { enableAudio?: boolean; lightweight?: boolean },
  ) => Promise<() => void>;
  setActiveView: (view: MainView) => void;
  setRightPaneMode: (mode: RightPaneMode) => void;
  setCategoriesModalOpen: (open: boolean) => void;
  setDialSelection: (mode: DialMode, mins: number) => void;
  setSelectedCategoryId: (id: string | null) => void;
  setSelectedTaskId: (id: string | null) => void;
  setSelectedDurationMins: (mins: number) => void;
  setIntentionDraft: (text: string) => void;
  setNotesDraft: (text: string) => void;
  setSelectedCalendarDayMs: (dayStartMs: number) => void;
  setSelectedAgendaDate: (isoDate: string) => Promise<void>;
  setQuickCaptureOpen: (open: boolean) => void;
  setCommandPaletteOpen: (open: boolean) => void;
  requestRitual: (mode: "startup" | "shutdown" | null) => void;
  requestSettingsSection: (section: string | null) => void;
  setPendingIdle: (ev: IdleDetectedEvent | null) => void;
  resolveIdle: (idleMs: number, resolution: IdleResolution) => Promise<void>;
  loadBackups: () => Promise<void>;
  createBackupNow: () => Promise<BackupInfo | null>;
  exportBackupToPath: (destinationPath: string) => Promise<BackupInfo | null>;
  restoreBackup: (backupPath: string) => Promise<BackupRestoreReport | null>;
  loadMcpStatus: () => Promise<void>;
  loadSyncStatus: () => Promise<void>;
  saveSyncConfig: (payload: SaveSyncConfigPayload) => Promise<void>;
  pairSyncServer: (payload: PairSyncServerPayload) => Promise<void>;
  runSyncNow: () => Promise<SyncRunReport | null>;
  resolveLiveSyncConflict: (acceptRemote: boolean) => Promise<void>;
  generateP2pPairCode: (hostOverride?: string | null) => Promise<void>;
  pairP2pPeer: (pairUri: string) => Promise<void>;
  removeP2pPeer: (peerId: string) => Promise<void>;
  discoverP2pPeers: () => Promise<void>;
  setImportPlanModalOpen: (
    open: boolean,
    tab?: "import" | "templates" | "history",
  ) => void;
  refreshPlanData: () => Promise<void>;
  previewPlanImport: (payload: PreviewPlanImportPayload) => Promise<PpfPreview | null>;
  executePlanImport: (
    payload: ExecutePlanImportPayload,
  ) => Promise<PlanImportRecord | null>;
  undoPlanImport: (id: string) => Promise<PlanImportRecord | null>;
  exportPlanPpf: (payload: ExportPlanPayload) => Promise<string | null>;
  savePlanTemplate: (payload: SavePlanTemplatePayload) => Promise<PlanTemplate | null>;
  deletePlanTemplate: (id: string) => Promise<void>;
  getPpfAiPrompt: (todayIso: string, timezone: string) => Promise<string | null>;
  toggleDarkMode: () => void;
  clearError: () => void;
  toggleMiniTimer: () => Promise<void>;
  focusMainWindow: () => Promise<void>;
  sendTestNotification: () => Promise<void>;
  playSoundCue: (cue: SoundCue) => Promise<void>;
  previewBackgroundSound: (sound: BackgroundSound) => Promise<void>;
  clearRecoveryNotice: () => void;
  updateCalendarSubcalendars: (
    accountId: string,
    subcalendars: CalendarSubcalendar[],
    writeCalendarHref: string | null,
  ) => Promise<void>;

  startFocus: (skipBreathing?: boolean) => Promise<void>;
  startBreak: (durationMins?: number) => Promise<void>;
  skipBreathing: () => Promise<void>;
  pause: () => Promise<void>;
  resume: () => Promise<void>;
  extend: (mins: number) => Promise<void>;
  adjustDuration: (deltaMins: number) => Promise<void>;
  updateActiveNotes: (notes: string) => Promise<void>;
  updateActiveDetails: (
    categoryId: string | null,
    intention: string,
    taskId?: string | null,
  ) => Promise<void>;
  completeEarly: () => Promise<void>;
  abandon: () => Promise<void>;
  takeBreakFromOverflow: () => Promise<void>;
  finishSession: (skipReflection: boolean) => Promise<void>;
  saveReflection: (
    focusScore: number | null,
    mood: Mood | null,
    rating: FocusRating | null,
    notes: string,
    startBreak: boolean,
    completeTask?: boolean,
  ) => Promise<void>;
  skipBreak: () => Promise<void>;
  logManualSession: (payload: LogManualSessionPayload) => Promise<Session>;
  updateSession: (payload: UpdateSessionPayload) => Promise<void>;
  rescheduleSession: (payload: RescheduleSessionPayload) => Promise<void>;
  restoreSession: (sessionId: string) => Promise<void>;
  duplicateSession: (payload: DuplicateSessionPayload) => Promise<Session | null>;
  splitSession: (
    payload: SplitSessionPayload,
  ) => Promise<SplitSessionResult | null>;
  mergeSessions: (payload: MergeSessionsPayload) => Promise<Session | null>;
  deleteSession: (sessionId: string) => Promise<void>;

  refreshWorkspaceData: () => Promise<void>;
  loadAnalyticsRange: (
    startMs: number,
    endMs: number,
    prevStartMs?: number,
    prevEndMs?: number,
  ) => Promise<void>;
  loadAllSessionLog: () => Promise<void>;
  createCategory: (
    name: string,
    colorHex: string,
    defaultDurationMins: number,
  ) => Promise<void>;
  updateCategory: (
    id: string,
    name: string,
    colorHex: string,
    defaultDurationMins: number,
  ) => Promise<void>;
  archiveCategory: (id: string) => Promise<void>;
  upsertBlockRule: (
    id: string | null,
    ruleType: BlockRuleType,
    pattern: string,
    enabled: boolean,
    categoryId?: string | null,
  ) => Promise<void>;
  deleteBlockRule: (id: string) => Promise<void>;
  applyBlockPack: (
    packId: string,
    enabled: boolean,
    categoryId?: string | null,
  ) => Promise<void>;
  loadDiscoveredApps: () => Promise<void>;
  updatePreferences: (prefs: Preferences) => Promise<void>;
  saveCalendarAccount: (payload: SaveCalendarAccountPayload) => Promise<void>;
  loadSystemCalendars: () => Promise<void>;
  connectSystemCalendar: (
    cal: SystemCalendarInfo,
    writeTarget: boolean,
  ) => Promise<void>;
  deleteCalendarAccount: (id: string) => Promise<void>;
  syncCalendars: () => Promise<CalendarSyncSummary>;
  focusOnExternalEvent: (event: ExternalCalendarEvent) => void;
  focusOnAgendaEvent: (event: AgendaEvent) => void;
  focusOnReminder: (reminder: UpcomingEventReminder) => void;
  refreshAgendaData: () => Promise<void>;
  captureAgendaItem: (payload: CaptureAgendaItemPayload) => Promise<void>;
  updateAgendaItem: (payload: UpdateAgendaItemPayload) => Promise<void>;
  snoozeAgendaItem: (id: string, nextDate: string) => Promise<void>;
  dismissAgendaItem: (id: string) => Promise<void>;
  deleteAgendaItem: (id: string) => Promise<void>;
  promoteAgendaItemToTask: (payload: PromoteAgendaToTaskPayload) => Promise<void>;
  promoteAgendaItemToEvent: (
    payload: PromoteAgendaToEventPayload,
  ) => Promise<void>;
  saveAgendaEvent: (
    payload: SaveAgendaEventPayload,
  ) => Promise<AgendaEvent | null>;
  deleteAgendaEvent: (id: string) => Promise<void>;
  rescheduleAgendaEvent: (payload: RescheduleAgendaEventPayload) => Promise<void>;
  restoreAgendaEvent: (id: string) => Promise<void>;
  pinTaskForDate: (id: string, date: string | null) => Promise<void>;
  snoozeActiveReminder: (snoozeMins: number) => Promise<void>;
  dismissActiveReminder: () => Promise<void>;
  saveTask: (payload: SaveTaskPayload) => Promise<void>;
  setTaskStatus: (id: string, status: TaskStatus) => Promise<void>;
  deleteTask: (id: string) => Promise<void>;
  focusOnTask: (item: TaskWithStats) => void;
  saveWebhook: (payload: SaveWebhookPayload) => Promise<void>;
  deleteWebhook: (id: string) => Promise<void>;
  testWebhook: (id: string) => Promise<WebhookDeliveryResult | null>;
  refreshBlockerStatus: () => Promise<void>;
  loadExtensionBridgeStatus: () => Promise<void>;
  rotateExtensionBridgeToken: () => Promise<void>;
}

const DAY_MS = 86_400_000;

export function startOfTodayLocalMs(): number {
  const now = new Date();
  return new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
}

export function formatLocalIsoDate(ms: number): string {
  const d = new Date(ms);
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

export function dayRangeForIsoDate(isoDate: string): [number, number] {
  const [y, m, d] = isoDate.split("-").map(Number);
  const start = new Date(y, (m || 1) - 1, d || 1).getTime();
  return [start, start + DAY_MS];
}

const EMPTY_SNAPSHOT: TimerSnapshot = {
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
  completed_focus_count: 0,
};

let activeApi: PomodorumApi = pomodorumApi;
let lastPresenceMinute = -1;
let playedEndingSoon = false;

export const usePomodorumStore = create<PomodorumStoreState>((set, get) => ({
  initialized: false,
  audioEnabled: true,
  error: null,
  activeView: "focus",
  rightPaneMode: "calendar",
  categoriesModalOpen: false,
  dialMode: "focus",
  selectedCategoryId: null,
  selectedTaskId: null,
  selectedDurationMins: 25,
  selectedBreakMins: 5,
  intentionDraft: "",
  notesDraft: "",
  darkMode: true,
  selectedCalendarDayMs: startOfTodayLocalMs(),
  selectedAgendaDate: formatLocalIsoDate(Date.now()),
  lastKnownTodayMs: startOfTodayLocalMs(),
  lastKnownTodayIso: formatLocalIsoDate(Date.now()),
  lastAnalyticsRange: null,

  snapshot: EMPTY_SNAPSHOT,
  categories: [],
  tasks: [],
  agendaItems: [],
  agendaEvents: [],
  agendaExternalEvents: [],
  calendarAgendaEvents: [],
  timeBudget: null,
  activeReminder: null,
  quickCaptureOpen: false,
  importPlanModalOpen: false,
  importPlanInitialTab: "import",
  planTemplates: [],
  planImports: [],
  blockRules: [],
  preferences: null,
  todaySummary: {
    completed_focus_sessions: 0,
    total_focus_ms: 0,
    abandoned_sessions: 0,
    focused_count: 0,
    neutral_count: 0,
    distracted_count: 0,
  },
  recentIntentions: [],
  calendarSessions: [],
  recentNotesSessions: [],
  analyticsReport: null,
  previousAnalyticsReport: null,
  sessionLogSessions: [],
  sessionLogLoaded: false,
  sessionLogLoading: false,
  capabilities: null,
  calendarAccounts: [],
  systemCalendars: [],
  loadingSystemCalendars: false,
  externalEvents: [],
  syncingCalendars: false,
  lastCalendarSyncSummary: null,
  webhooks: [],
  blockPacks: [],
  discoveredApps: [],
  loadingDiscoveredApps: false,
  blockerStatus: null,
  extensionBridgeStatus: null,
  testingWebhookId: null,
  miniTimerOpen: false,
  recoveryNotice: null,
  commandPaletteOpen: false,
  requestedRitualMode: null,
  requestedSettingsSection: null,
  pendingIdle: null,
  backups: [],
  backupsLoading: false,
  lastRestoreReport: null,
  mcpStatus: null,
  syncStatus: null,
  syncRunning: false,
  lastSyncReport: null,
  liveSyncConflict: null,
  p2pPairCode: null,
  discoveredLanPeers: [],
  discoveringPeers: false,

  initialize: async (api = pomodorumApi, options) => {
    activeApi = api;
    const enableAudio = options?.enableAudio ?? true;
    const lightweight = options?.lightweight ?? false;
    set({ audioEnabled: enableAudio });
    try {
      if (lightweight) {
        const [snapshot, categories, preferences] = await Promise.all([
          activeApi.getSnapshot(),
          activeApi.listCategories(),
          activeApi.getPreferences(),
        ]);
        const firstCategory = categories[0] ?? null;
        set({
          initialized: true,
          error: null,
          snapshot,
          categories,
          preferences,
          darkMode: preferences.theme !== "light",
          selectedCategoryId: firstCategory ? firstCategory.id : null,
          selectedDurationMins:
            firstCategory?.default_duration_mins ??
            preferences.focus_duration_mins,
          selectedBreakMins: preferences.short_break_mins,
        });

        const unlisten = await activeApi.subscribeTimer((nextSnap) => {
          set({ snapshot: nextSnap });
        });
        const unlistenPrefs = activeApi.subscribePreferences
          ? await activeApi.subscribePreferences((prefs) => {
              set({
                preferences: prefs,
                darkMode: prefs.theme !== "light",
              });
            })
          : () => {};

        return () => {
          unlisten();
          unlistenPrefs();
        };
      }

      const todayStart = startOfTodayLocalMs();
      const agendaDate = get().selectedAgendaDate;
      const [agStart, agEnd] = dayRangeForIsoDate(agendaDate);
      const [
        snapshot,
        categories,
        blockRules,
        preferences,
        todaySummary,
        recentIntentions,
        calendarSessions,
        recentNotesSessions,
        capabilities,
        calendarAccounts,
        externalEvents,
        calendarAgendaEvents,
        agendaItems,
        agendaEvents,
        timeBudget,
        tasks,
        webhooks,
        blockerStatus,
        blockPacks,
        extensionBridgeStatus,
      ] = await Promise.all([
        activeApi.getSnapshot(),
        activeApi.listCategories(),
        activeApi.listBlockRules(),
        activeApi.getPreferences(),
        activeApi.todaySummary(),
        activeApi.recentIntentions(8),
        activeApi.sessionsInRange(todayStart, todayStart + DAY_MS),
        activeApi.sessionsInRange(todayStart - 30 * DAY_MS, todayStart + DAY_MS),
        activeApi.platformCapabilities(),
        activeApi.listCalendarAccounts(),
        activeApi.listExternalEvents(todayStart, todayStart + DAY_MS),
        activeApi.listAgendaEvents
          ? activeApi.listAgendaEvents(todayStart, todayStart + DAY_MS)
          : Promise.resolve([]),
        activeApi.listAgendaItems
          ? activeApi.listAgendaItems(agendaDate)
          : Promise.resolve([]),
        activeApi.listAgendaEvents
          ? activeApi.listAgendaEvents(agStart, agEnd)
          : Promise.resolve([]),
        activeApi.dailyTimeBudget
          ? activeApi.dailyTimeBudget(agendaDate, agStart, agEnd)
          : Promise.resolve(null),
        activeApi.listTasks ? activeApi.listTasks() : Promise.resolve([]),
        activeApi.listWebhooks ? activeApi.listWebhooks() : Promise.resolve([]),
        activeApi.getBlockerStatus ? activeApi.getBlockerStatus() : Promise.resolve(null),
        activeApi.listBlockPacks ? activeApi.listBlockPacks() : Promise.resolve([]),
        activeApi.getExtensionBridgeStatus
          ? activeApi.getExtensionBridgeStatus()
          : Promise.resolve(null),
      ]);

      const firstCategory = categories[0] ?? null;
      if (enableAudio) {
        sessionAudio.setVolume(preferences.sound_volume ?? 70);
        if (
          isTauriRuntime() &&
          (preferences.native_audio_enabled || capabilities?.prefer_native_audio)
        ) {
          sessionAudio.stopPreview();
          sessionAudio.stopBackground();
        }
      }
      set({
        initialized: true,
        error: null,
        snapshot,
        categories,
        tasks,
        agendaItems,
        agendaEvents,
        agendaExternalEvents: externalEvents,
        calendarAgendaEvents,
        timeBudget,
        blockRules,
        preferences,
        todaySummary,
        recentIntentions,
        calendarSessions,
        recentNotesSessions,
        capabilities,
        calendarAccounts,
        externalEvents,
        webhooks,
        blockerStatus,
        blockPacks,
        extensionBridgeStatus,
        darkMode: preferences.theme !== "light",
        lastKnownTodayMs: todayStart,
        lastKnownTodayIso: formatLocalIsoDate(todayStart),
        selectedCategoryId: firstCategory ? firstCategory.id : null,
        selectedDurationMins:
          firstCategory?.default_duration_mins ?? preferences.focus_duration_mins,
        selectedBreakMins: preferences.short_break_mins,
      });

      const unlisten = await activeApi.subscribeTimer(async (nextSnap) => {
        const prevSnap = get().snapshot;
        const prefs = get().preferences;
        const currentIdle = get().pendingIdle;
        if (
          currentIdle &&
          (!["focusing", "paused", "focus_overflow"].includes(nextSnap.phase) ||
            nextSnap.session_id !== currentIdle.session_id)
        ) {
          set({ snapshot: nextSnap, pendingIdle: null });
        } else {
          set({ snapshot: nextSnap });
        }

        // Audio cues & ambient sound (only in main window, skipped when Rust native audio is active on Tauri)
        const caps = get().capabilities;
        const muteRemoteAudio = Boolean(
          nextSnap.live_source_device &&
            get().syncStatus?.live_sync_mute_remote_audio !== false,
        );
        const useWebAudio =
          Boolean(prefs && get().audioEnabled) &&
          !muteRemoteAudio &&
          !(
            isTauriRuntime() &&
            (prefs?.native_audio_enabled || caps?.prefer_native_audio)
          );
        if (prefs && useWebAudio) {
          if (prevSnap.phase !== nextSnap.phase) {
            lastPresenceMinute = -1;
            playedEndingSoon = false;
            if (nextSnap.phase === "focusing") {
              sessionAudio.playCue("start", prefs.sound_enabled);
            } else if (
              nextSnap.phase === "focus_overflow" ||
              nextSnap.phase === "reflecting"
            ) {
              sessionAudio.playCue("complete", prefs.sound_enabled);
            } else if (
              nextSnap.phase === "break_overflow" ||
              (prevSnap.phase === "on_break" && nextSnap.phase === "idle")
            ) {
              sessionAudio.playCue("break_complete", prefs.sound_enabled);
            }
          }

          const isFocusing = nextSnap.phase === "focusing";
          sessionAudio.setBackgroundSound(
            prefs.background_sound,
            isFocusing && prefs.sound_enabled,
          );

          if (isFocusing && prefs.sound_enabled) {
            const elapsedMins = Math.floor(
              (nextSnap.planned_duration_ms - nextSnap.remaining_ms) / 60_000,
            );
            if (
              prefs.presence_interval_mins > 0 &&
              elapsedMins > 0 &&
              elapsedMins % prefs.presence_interval_mins === 0 &&
              elapsedMins !== lastPresenceMinute
            ) {
              lastPresenceMinute = elapsedMins;
              sessionAudio.playCue("presence", true);
            }

            if (
              prefs.ending_soon_enabled &&
              !playedEndingSoon &&
              nextSnap.remaining_ms > 0 &&
              nextSnap.remaining_ms <= prefs.ending_soon_mins * 60_000
            ) {
              playedEndingSoon = true;
              sessionAudio.playCue("ending_soon", true);
            }
          }
        }

        if (
          prevSnap.phase !== nextSnap.phase &&
          (nextSnap.phase === "focus_overflow" ||
            nextSnap.phase === "reflecting" ||
            nextSnap.phase === "idle")
        ) {
          await get().refreshWorkspaceData();
        }
      });

      const unlistenPrefs = activeApi.subscribePreferences
        ? await activeApi.subscribePreferences((prefs) => {
            set({
              preferences: prefs,
              darkMode: prefs.theme !== "light",
            });
          })
        : () => {};

      const unlistenReminder = activeApi.subscribeUpcomingReminder
        ? await activeApi.subscribeUpcomingReminder((reminder) => {
            set({ activeReminder: reminder });
          })
        : () => {};

      const unlistenIdle = activeApi.subscribeIdleDetected
        ? await activeApi.subscribeIdleDetected((idleEv) => {
            set({ pendingIdle: idleEv });
          })
        : () => {};

      const unlistenMcp = activeApi.onMcpDataChanged
        ? await activeApi.onMcpDataChanged(() => {
            void (async () => {
              try {
                const categories = await activeApi.listCategories();
                set({ categories });
              } catch {
                // Ignorar error puntual de recarga
              }
              await get().refreshWorkspaceData();
              await get().refreshPlanData();
              await get().loadMcpStatus();
              const range = get().lastAnalyticsRange;
              if (range) {
                await get().loadAnalyticsRange(
                  range.startMs,
                  range.endMs,
                  range.prevStartMs,
                  range.prevEndMs,
                );
              }
              if (get().sessionLogLoaded) {
                await get().loadAllSessionLog();
              }
            })();
          })
        : () => {};

      const unlistenSync = activeApi.onSyncDataChanged
        ? await activeApi.onSyncDataChanged(() => {
            void (async () => {
              try {
                const [categories, preferences, blockRules, webhooks, calendarAccounts] =
                  await Promise.all([
                    activeApi.listCategories(),
                    activeApi.getPreferences(),
                    activeApi.listBlockRules(),
                    activeApi.listWebhooks ? activeApi.listWebhooks() : Promise.resolve([]),
                    activeApi.listCalendarAccounts(),
                  ]);
                set({
                  categories,
                  preferences,
                  darkMode: preferences.theme !== "light",
                  blockRules,
                  webhooks,
                  calendarAccounts,
                });
              } catch {
                // Ignorar error puntual de recarga
              }
              await get().refreshWorkspaceData();
              await get().refreshPlanData();
              await get().loadSyncStatus();
              const range = get().lastAnalyticsRange;
              if (range) {
                await get().loadAnalyticsRange(
                  range.startMs,
                  range.endMs,
                  range.prevStartMs,
                  range.prevEndMs,
                );
              }
              if (get().sessionLogLoaded) {
                await get().loadAllSessionLog();
              }
            })();
          })
        : () => {};

      const unlistenExtension = activeApi.onExtensionDataChanged
        ? await activeApi.onExtensionDataChanged(() => {
            void (async () => {
              try {
                const [blockRules, blockerStatus, extensionBridgeStatus, nextSnap] =
                  await Promise.all([
                    activeApi.listBlockRules(),
                    activeApi.getBlockerStatus
                      ? activeApi.getBlockerStatus()
                      : Promise.resolve(get().blockerStatus),
                    activeApi.getExtensionBridgeStatus
                      ? activeApi.getExtensionBridgeStatus()
                      : Promise.resolve(get().extensionBridgeStatus),
                    activeApi.getSnapshot(),
                  ]);
                set({
                  blockRules,
                  blockerStatus,
                  extensionBridgeStatus,
                  snapshot: nextSnap,
                });
              } catch {
                // Ignorar error puntual de recarga
              }
            })();
          })
        : () => {};

      const unlistenLiveConflict = activeApi.onLiveSyncConflict
        ? await activeApi.onLiveSyncConflict((payload) => {
            set({ liveSyncConflict: payload });
          })
        : () => {};

      if (activeApi.getPendingIdle) {
        const pendingIdle = await activeApi.getPendingIdle();
        if (pendingIdle) {
          set({ pendingIdle });
        }
      }

      if (enableAudio && activeApi.takeRecoveryReport) {
        const recovery = await activeApi.takeRecoveryReport();
        if (recovery) {
          set({ recoveryNotice: recovery });
        }
      }

      return () => {
        unlisten();
        unlistenPrefs();
        unlistenReminder();
        unlistenIdle();
        unlistenMcp();
        unlistenSync();
        unlistenExtension();
        unlistenLiveConflict();
      };
    } catch (err) {
      set({ error: formatIpcError(err) });
      return () => {};
    }
  },

  checkDayRollover: async () => {
    const nextTodayMs = startOfTodayLocalMs();
    const nextTodayIso = formatLocalIsoDate(nextTodayMs);
    const {
      lastKnownTodayMs,
      lastKnownTodayIso,
      selectedCalendarDayMs,
      selectedAgendaDate,
    } = get();
    if (
      nextTodayMs === lastKnownTodayMs &&
      nextTodayIso === lastKnownTodayIso
    ) {
      return false;
    }
    const nextState: Partial<PomodorumStoreState> = {
      lastKnownTodayMs: nextTodayMs,
      lastKnownTodayIso: nextTodayIso,
    };
    if (selectedCalendarDayMs === lastKnownTodayMs) {
      nextState.selectedCalendarDayMs = nextTodayMs;
    }
    if (selectedAgendaDate === lastKnownTodayIso) {
      nextState.selectedAgendaDate = nextTodayIso;
    }
    set(nextState);
    if (get().initialized) {
      await get().refreshWorkspaceData();
    }
    return true;
  },

  refreshWorkspaceData: async () => {
    const dayStart = get().selectedCalendarDayMs;
    const todayStart = startOfTodayLocalMs();
    const agendaDate = get().selectedAgendaDate;
    const [agStart, agEnd] = dayRangeForIsoDate(agendaDate);
    const [
      todaySummary,
      recentIntentions,
      calendarSessions,
      recentNotesSessions,
      externalEvents,
      calendarAgendaEvents,
      tasks,
      agendaItems,
      agendaEvents,
      agendaExternalEvents,
      timeBudget,
    ] = await Promise.all([
      activeApi.todaySummary(),
      activeApi.recentIntentions(8),
      activeApi.sessionsInRange(dayStart, dayStart + DAY_MS),
      activeApi.sessionsInRange(todayStart - 30 * DAY_MS, todayStart + DAY_MS),
      activeApi.listExternalEvents(dayStart, dayStart + DAY_MS),
      activeApi.listAgendaEvents
        ? activeApi.listAgendaEvents(dayStart, dayStart + DAY_MS)
        : Promise.resolve(get().calendarAgendaEvents),
      activeApi.listTasks ? activeApi.listTasks() : Promise.resolve(get().tasks),
      activeApi.listAgendaItems
        ? activeApi.listAgendaItems(agendaDate)
        : Promise.resolve(get().agendaItems),
      activeApi.listAgendaEvents
        ? activeApi.listAgendaEvents(agStart, agEnd)
        : Promise.resolve(get().agendaEvents),
      activeApi.listExternalEvents(agStart, agEnd),
      activeApi.dailyTimeBudget
        ? activeApi.dailyTimeBudget(agendaDate, agStart, agEnd)
        : Promise.resolve(get().timeBudget),
    ]);
    set({
      todaySummary,
      recentIntentions,
      calendarSessions,
      recentNotesSessions,
      externalEvents,
      calendarAgendaEvents,
      tasks,
      agendaItems,
      agendaEvents,
      agendaExternalEvents,
      timeBudget,
    });
  },

  loadAnalyticsRange: async (startMs, endMs, prevStartMs, prevEndMs) => {
    const hasPrev =
      typeof prevStartMs === "number" && typeof prevEndMs === "number";
    const [analyticsReport, previousAnalyticsReport] = await Promise.all([
      activeApi.analyticsReport(startMs, endMs),
      hasPrev
        ? activeApi.analyticsReport(prevStartMs, prevEndMs)
        : Promise.resolve(null),
    ]);
    set({
      analyticsReport,
      previousAnalyticsReport,
      lastAnalyticsRange: { startMs, endMs, prevStartMs, prevEndMs },
    });
  },

  loadAllSessionLog: async () => {
    set({ sessionLogLoading: true });
    try {
      const sessionLogSessions = await activeApi.sessionsInRange(
        0,
        Date.now() + 2 * 86_400_000,
      );
      set({
        sessionLogSessions,
        sessionLogLoaded: true,
        sessionLogLoading: false,
      });
    } catch (err) {
      set({
        sessionLogLoading: false,
        error: formatIpcError(err),
      });
    }
  },

  setActiveView: (activeView) => set({ activeView }),
  setRightPaneMode: (rightPaneMode) => set({ rightPaneMode }),
  setCategoriesModalOpen: (categoriesModalOpen) => set({ categoriesModalOpen }),

  setDialSelection: (dialMode, mins) => {
    if (dialMode === "focus") {
      set({ dialMode, selectedDurationMins: mins });
    } else {
      set({ dialMode, selectedBreakMins: mins });
    }
  },

  setSelectedCategoryId: (id) => {
    const cat = get().categories.find((c) => c.id === id);
    const currentPhase = get().snapshot.phase;
    const isRunningFocus =
      currentPhase === "focusing" ||
      currentPhase === "paused" ||
      currentPhase === "focus_overflow";
    if (isRunningFocus) {
      void get().updateActiveDetails(
        id,
        get().snapshot.intention,
        get().snapshot.task_id ?? get().selectedTaskId,
      );
      set({ selectedCategoryId: id });
      return;
    }
    set({
      selectedCategoryId: id,
      dialMode: "focus",
      selectedDurationMins: cat
        ? cat.default_duration_mins
        : get().selectedDurationMins,
    });
  },

  setSelectedTaskId: (id) => {
    const currentPhase = get().snapshot.phase;
    const isRunningFocus =
      currentPhase === "focusing" ||
      currentPhase === "paused" ||
      currentPhase === "focus_overflow";
    if (isRunningFocus) {
      void get().updateActiveDetails(
        get().snapshot.category_id,
        get().snapshot.intention,
        id,
      );
    }
    set({ selectedTaskId: id });
  },

  setSelectedDurationMins: (selectedDurationMins) =>
    set({ dialMode: "focus", selectedDurationMins }),

  setIntentionDraft: (intentionDraft) => set({ intentionDraft }),
  setNotesDraft: (notesDraft) => set({ notesDraft }),

  setSelectedCalendarDayMs: async (dayStartMs) => {
    set({ selectedCalendarDayMs: dayStartMs });
    const [calendarSessions, externalEvents, calendarAgendaEvents] =
      await Promise.all([
        activeApi.sessionsInRange(dayStartMs, dayStartMs + DAY_MS),
        activeApi.listExternalEvents(dayStartMs, dayStartMs + DAY_MS),
        activeApi.listAgendaEvents
          ? activeApi.listAgendaEvents(dayStartMs, dayStartMs + DAY_MS)
          : Promise.resolve(get().calendarAgendaEvents),
      ]);
    set({ calendarSessions, externalEvents, calendarAgendaEvents });
  },

  setSelectedAgendaDate: async (isoDate) => {
    set({ selectedAgendaDate: isoDate });
    await get().refreshAgendaData();
  },

  setQuickCaptureOpen: (quickCaptureOpen) => set({ quickCaptureOpen }),

  toggleDarkMode: () => {
    const nextDark = !get().darkMode;
    set({ darkMode: nextDark });
    const prefs = get().preferences;
    if (prefs) {
      void get().updatePreferences({
        ...prefs,
        theme: nextDark ? "dark" : "light",
      });
    }
  },
  clearError: () => set({ error: null }),

  startFocus: async (skipBreathing = false) => {
    try {
      const {
        selectedCategoryId,
        selectedTaskId,
        intentionDraft,
        notesDraft,
        selectedDurationMins,
      } = get();
      const snapshot = await activeApi.startFocus({
        category_id: selectedCategoryId,
        task_id: selectedTaskId,
        intention: intentionDraft,
        notes: notesDraft,
        duration_mins_override: selectedDurationMins,
        skip_breathing: skipBreathing,
      });
      await get().refreshWorkspaceData();
      set({ snapshot, notesDraft: "", error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  startBreak: async (durationMins) => {
    try {
      const mins = durationMins ?? get().selectedBreakMins;
      const snapshot = await activeApi.startBreak(mins);
      set({ snapshot, error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  skipBreathing: async () => {
    const snapshot = await activeApi.skipBreathing();
    set({ snapshot });
  },

  pause: async () => {
    const snapshot = await activeApi.pause();
    set({ snapshot });
  },

  resume: async () => {
    const snapshot = await activeApi.resume();
    set({ snapshot });
  },

  extend: async (mins) => {
    const snapshot = await activeApi.extend(mins);
    set({ snapshot });
  },

  adjustDuration: async (deltaMins) => {
    const snapshot = await activeApi.adjustDuration(deltaMins);
    set({ snapshot });
  },

  updateActiveNotes: async (notes) => {
    const snapshot = await activeApi.updateActiveNotes(notes);
    set({ snapshot });
  },

  updateActiveDetails: async (categoryId, intention, taskId) => {
    const resolvedTaskId =
      taskId !== undefined ? taskId : (get().snapshot.task_id ?? null);
    const snapshot = await activeApi.updateActiveDetails(
      categoryId,
      intention,
      resolvedTaskId,
    );
    set({ snapshot });
  },

  completeEarly: async () => {
    const snapshot = await activeApi.completeEarly();
    await get().refreshWorkspaceData();
    set({ snapshot });
  },

  abandon: async () => {
    sessionAudio.stopBackground();
    const snapshot = await activeApi.abandon();
    await get().refreshWorkspaceData();
    set({ snapshot });
  },

  takeBreakFromOverflow: async () => {
    sessionAudio.stopBackground();
    const snapshot = await activeApi.takeBreakFromOverflow();
    await get().refreshWorkspaceData();
    set({ snapshot });
  },

  finishSession: async (skipReflection) => {
    sessionAudio.stopBackground();
    const snapshot = await activeApi.finishSession(skipReflection);
    await get().refreshWorkspaceData();
    set({ snapshot });
  },

  saveReflection: async (
    focusScore,
    mood,
    rating,
    notes,
    startBreak,
    completeTask = false,
  ) => {
    const sessionId = get().snapshot.session_id;
    if (!sessionId) return;
    const snapshot = await activeApi.saveReflection({
      session_id: sessionId,
      focus_score: focusScore,
      mood,
      rating,
      notes,
      start_break: startBreak,
      complete_task: completeTask,
    });
    await get().refreshWorkspaceData();
    set({
      snapshot,
      intentionDraft: "",
      selectedTaskId: completeTask ? null : get().selectedTaskId,
    });
  },

  skipBreak: async () => {
    const snapshot = await activeApi.skipBreak();
    await get().refreshWorkspaceData();
    set({ snapshot });
  },

  logManualSession: async (payload) => {
    const created = await activeApi.logManualSession(payload);
    await get().refreshWorkspaceData();
    const range = get().lastAnalyticsRange;
    if (range) {
      await get().loadAnalyticsRange(
        range.startMs,
        range.endMs,
        range.prevStartMs,
        range.prevEndMs,
      );
    }
    if (get().sessionLogLoaded) {
      await get().loadAllSessionLog();
    }
    return created;
  },

  updateSession: async (payload) => {
    await activeApi.updateSession(payload);
    await get().refreshWorkspaceData();
    const range = get().lastAnalyticsRange;
    if (range) {
      await get().loadAnalyticsRange(
        range.startMs,
        range.endMs,
        range.prevStartMs,
        range.prevEndMs,
      );
    }
    if (get().sessionLogLoaded) {
      await get().loadAllSessionLog();
    }
  },

  rescheduleSession: async (payload) => {
    if (!activeApi.rescheduleSession) return;
    try {
      await activeApi.rescheduleSession(payload);
      await get().refreshWorkspaceData();
      const range = get().lastAnalyticsRange;
      if (range) {
        await get().loadAnalyticsRange(
          range.startMs,
          range.endMs,
          range.prevStartMs,
          range.prevEndMs,
        );
      }
      if (get().sessionLogLoaded) {
        await get().loadAllSessionLog();
      }
      set({ error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  restoreSession: async (sessionId) => {
    if (!activeApi.restoreSession) return;
    try {
      await activeApi.restoreSession(sessionId);
      await get().refreshWorkspaceData();
      const range = get().lastAnalyticsRange;
      if (range) {
        await get().loadAnalyticsRange(
          range.startMs,
          range.endMs,
          range.prevStartMs,
          range.prevEndMs,
        );
      }
      if (get().sessionLogLoaded) {
        await get().loadAllSessionLog();
      }
      set({ error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  duplicateSession: async (payload) => {
    if (!activeApi.duplicateSession) return null;
    try {
      const dup = await activeApi.duplicateSession(payload);
      await get().refreshWorkspaceData();
      const range = get().lastAnalyticsRange;
      if (range) {
        await get().loadAnalyticsRange(
          range.startMs,
          range.endMs,
          range.prevStartMs,
          range.prevEndMs,
        );
      }
      if (get().sessionLogLoaded) {
        await get().loadAllSessionLog();
      }
      set({ error: null });
      return dup;
    } catch (err) {
      set({ error: formatIpcError(err) });
      return null;
    }
  },

  splitSession: async (payload) => {
    if (!activeApi.splitSession) return null;
    try {
      const res = await activeApi.splitSession(payload);
      await get().refreshWorkspaceData();
      const range = get().lastAnalyticsRange;
      if (range) {
        await get().loadAnalyticsRange(
          range.startMs,
          range.endMs,
          range.prevStartMs,
          range.prevEndMs,
        );
      }
      if (get().sessionLogLoaded) {
        await get().loadAllSessionLog();
      }
      set({ error: null });
      return res;
    } catch (err) {
      set({ error: formatIpcError(err) });
      return null;
    }
  },

  mergeSessions: async (payload) => {
    if (!activeApi.mergeSessions) return null;
    try {
      const merged = await activeApi.mergeSessions(payload);
      await get().refreshWorkspaceData();
      const range = get().lastAnalyticsRange;
      if (range) {
        await get().loadAnalyticsRange(
          range.startMs,
          range.endMs,
          range.prevStartMs,
          range.prevEndMs,
        );
      }
      if (get().sessionLogLoaded) {
        await get().loadAllSessionLog();
      }
      set({ error: null });
      return merged;
    } catch (err) {
      set({ error: formatIpcError(err) });
      return null;
    }
  },

  deleteSession: async (sessionId) => {
    await activeApi.deleteSession(sessionId);
    await get().refreshWorkspaceData();
    const range = get().lastAnalyticsRange;
    if (range) {
      await get().loadAnalyticsRange(
        range.startMs,
        range.endMs,
        range.prevStartMs,
        range.prevEndMs,
      );
    }
    if (get().sessionLogLoaded) {
      await get().loadAllSessionLog();
    }
  },

  createCategory: async (name, colorHex, defaultDurationMins) => {
    await activeApi.createCategory(name, colorHex, defaultDurationMins);
    const categories = await activeApi.listCategories();
    set({ categories });
  },

  updateCategory: async (id, name, colorHex, defaultDurationMins) => {
    await activeApi.updateCategory(id, name, colorHex, defaultDurationMins);
    const categories = await activeApi.listCategories();
    set({ categories });
  },

  archiveCategory: async (id) => {
    await activeApi.archiveCategory(id);
    const categories = await activeApi.listCategories();
    const selectedCategoryId =
      get().selectedCategoryId === id
        ? (categories[0]?.id ?? null)
        : get().selectedCategoryId;
    set({ categories, selectedCategoryId });
  },

  upsertBlockRule: async (id, ruleType, pattern, enabled, categoryId = null) => {
    await activeApi.upsertBlockRule(id, ruleType, pattern, enabled, categoryId);
    const [blockRules, blockerStatus] = await Promise.all([
      activeApi.listBlockRules(),
      activeApi.getBlockerStatus ? activeApi.getBlockerStatus() : Promise.resolve(get().blockerStatus),
    ]);
    set({ blockRules, blockerStatus });
  },

  deleteBlockRule: async (id) => {
    await activeApi.deleteBlockRule(id);
    const [blockRules, blockerStatus] = await Promise.all([
      activeApi.listBlockRules(),
      activeApi.getBlockerStatus ? activeApi.getBlockerStatus() : Promise.resolve(get().blockerStatus),
    ]);
    set({ blockRules, blockerStatus });
  },

  applyBlockPack: async (packId, enabled, categoryId = null) => {
    if (!activeApi.applyBlockPack) return;
    const blockRules = await activeApi.applyBlockPack(packId, enabled, categoryId);
    const blockerStatus = activeApi.getBlockerStatus
      ? await activeApi.getBlockerStatus()
      : get().blockerStatus;
    set({ blockRules, blockerStatus });
  },

  loadDiscoveredApps: async () => {
    if (!activeApi.discoverInstalledApps) return;
    set({ loadingDiscoveredApps: true });
    try {
      const discoveredApps = await activeApi.discoverInstalledApps();
      set({ discoveredApps, loadingDiscoveredApps: false });
    } catch {
      set({ loadingDiscoveredApps: false });
    }
  },

  updatePreferences: async (prefs) => {
    const updated = await activeApi.updatePreferences(prefs);
    const caps = get().capabilities;
    if (get().audioEnabled) {
      sessionAudio.setVolume(updated.sound_volume ?? 70);
      if (
        updated.background_sound === "none" ||
        !updated.sound_enabled ||
        (isTauriRuntime() &&
          (updated.native_audio_enabled || caps?.prefer_native_audio))
      ) {
        sessionAudio.stopPreview();
        sessionAudio.stopBackground();
      } else {
        sessionAudio.setBackgroundSound(
          updated.background_sound,
          get().snapshot.phase === "focusing",
        );
      }
    }
    const blockerStatus = activeApi.getBlockerStatus
      ? await activeApi.getBlockerStatus()
      : get().blockerStatus;
    set({
      preferences: updated,
      darkMode: updated.theme !== "light",
      blockerStatus,
    });
    await get().refreshAgendaData();
  },

  saveCalendarAccount: async (payload) => {
    try {
      await activeApi.saveCalendarAccount(payload);
      const calendarAccounts = await activeApi.listCalendarAccounts();
      set({ calendarAccounts, error: null });
      await get().syncCalendars();
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  loadSystemCalendars: async () => {
    set({ loadingSystemCalendars: true });
    try {
      const systemCalendars = await activeApi.discoverSystemCalendars();
      set({ systemCalendars, loadingSystemCalendars: false });
    } catch (err) {
      set({
        loadingSystemCalendars: false,
        error: formatIpcError(err),
      });
    }
  },

  connectSystemCalendar: async (cal, writeTarget) => {
    await get().saveCalendarAccount({
      id: null,
      provider: "system_native",
      display_name: cal.name,
      endpoint_url: cal.id,
      calendar_href: null,
      username: null,
      secret: null,
      color_hex: cal.color_hex,
      read_enabled: true,
      write_target: writeTarget && cal.writable,
    });
  },

  deleteCalendarAccount: async (id) => {
    await activeApi.deleteCalendarAccount(id);
    const dayStart = get().selectedCalendarDayMs;
    const [calendarAccounts, externalEvents] = await Promise.all([
      activeApi.listCalendarAccounts(),
      activeApi.listExternalEvents(dayStart, dayStart + DAY_MS),
    ]);
    set({ calendarAccounts, externalEvents });
  },

  syncCalendars: async () => {
    set({ syncingCalendars: true });
    try {
      const summary = await activeApi.syncCalendars();
      const dayStart = get().selectedCalendarDayMs;
      const [calendarAccounts, externalEvents] = await Promise.all([
        activeApi.listCalendarAccounts(),
        activeApi.listExternalEvents(dayStart, dayStart + DAY_MS),
      ]);
      set({
        calendarAccounts,
        externalEvents,
        lastCalendarSyncSummary: summary,
        syncingCalendars: false,
      });
      return summary;
    } catch (err) {
      set({
        syncingCalendars: false,
        error: formatIpcError(err),
      });
      return {
        synced_accounts: 0,
        imported_events: 0,
        exported_sessions: 0,
        errors: [formatIpcError(err)],
      };
    }
  },

  focusOnExternalEvent: (event) => {
    const durMins = Math.max(
      5,
      Math.min(120, Math.round((event.ends_at_ms - event.starts_at_ms) / 60_000)),
    );
    const snap = get().preferences?.snap_interval_mins ?? 5;
    const snapped = Math.max(snap, Math.min(120, Math.round(durMins / snap) * snap));
    set({
      intentionDraft: event.title,
      dialMode: "focus",
      selectedDurationMins: event.all_day ? get().selectedDurationMins : snapped,
      activeView: "focus",
    });
  },

  focusOnAgendaEvent: (event) => {
    const durMins = Math.max(
      5,
      Math.min(120, Math.round((event.ends_at_ms - event.starts_at_ms) / 60_000)),
    );
    const snap = get().preferences?.snap_interval_mins ?? 5;
    const snapped = Math.max(snap, Math.min(120, Math.round(durMins / snap) * snap));
    set({
      intentionDraft: event.title,
      selectedCategoryId: event.category_id ?? get().selectedCategoryId,
      selectedTaskId: event.linked_task_id ?? null,
      dialMode: "focus",
      selectedDurationMins: event.all_day ? get().selectedDurationMins : snapped,
      activeView: "focus",
    });
  },

  focusOnReminder: (reminder) => {
    const durMins = Math.max(
      5,
      Math.min(
        120,
        Math.round((reminder.ends_at_ms - reminder.starts_at_ms) / 60_000),
      ),
    );
    const snap = get().preferences?.snap_interval_mins ?? 5;
    const snapped = Math.max(
      snap,
      Math.min(120, Math.round(durMins / snap) * snap),
    );
    set({
      intentionDraft: reminder.title,
      selectedCategoryId: reminder.category_id ?? get().selectedCategoryId,
      selectedTaskId: reminder.linked_task_id ?? null,
      dialMode: "focus",
      selectedDurationMins: snapped,
      activeView: "focus",
    });
  },

  refreshAgendaData: async () => {
    const agendaDate = get().selectedAgendaDate;
    const [agStart, agEnd] = dayRangeForIsoDate(agendaDate);
    const calDayStart = get().selectedCalendarDayMs;
    const [
      agendaItems,
      agendaEvents,
      agendaExternalEvents,
      calendarAgendaEvents,
      timeBudget,
      tasks,
    ] = await Promise.all([
      activeApi.listAgendaItems
        ? activeApi.listAgendaItems(agendaDate)
        : Promise.resolve(get().agendaItems),
      activeApi.listAgendaEvents
        ? activeApi.listAgendaEvents(agStart, agEnd)
        : Promise.resolve(get().agendaEvents),
      activeApi.listExternalEvents(agStart, agEnd),
      activeApi.listAgendaEvents
        ? activeApi.listAgendaEvents(calDayStart, calDayStart + DAY_MS)
        : Promise.resolve(get().calendarAgendaEvents),
      activeApi.dailyTimeBudget
        ? activeApi.dailyTimeBudget(agendaDate, agStart, agEnd)
        : Promise.resolve(get().timeBudget),
      activeApi.listTasks ? activeApi.listTasks() : Promise.resolve(get().tasks),
    ]);
    set({
      agendaItems,
      agendaEvents,
      agendaExternalEvents,
      calendarAgendaEvents,
      timeBudget,
      tasks,
    });
  },

  captureAgendaItem: async (payload) => {
    if (!activeApi.captureAgendaItem) return;
    try {
      await activeApi.captureAgendaItem(payload);
      await get().refreshAgendaData();
      set({ error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  updateAgendaItem: async (payload) => {
    if (!activeApi.updateAgendaItem) return;
    try {
      await activeApi.updateAgendaItem(payload);
      await get().refreshAgendaData();
      set({ error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  snoozeAgendaItem: async (id, nextDate) => {
    if (!activeApi.snoozeAgendaItem) return;
    try {
      await activeApi.snoozeAgendaItem(id, nextDate);
      await get().refreshAgendaData();
      set({ error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  dismissAgendaItem: async (id) => {
    if (!activeApi.dismissAgendaItem) return;
    try {
      await activeApi.dismissAgendaItem(id);
      await get().refreshAgendaData();
      set({ error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  deleteAgendaItem: async (id) => {
    if (!activeApi.deleteAgendaItem) return;
    try {
      await activeApi.deleteAgendaItem(id);
      await get().refreshAgendaData();
      set({ error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  promoteAgendaItemToTask: async (payload) => {
    if (!activeApi.promoteAgendaItemToTask) return;
    try {
      await activeApi.promoteAgendaItemToTask(payload);
      await get().refreshWorkspaceData();
      set({ error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  promoteAgendaItemToEvent: async (payload) => {
    if (!activeApi.promoteAgendaItemToEvent) return;
    try {
      await activeApi.promoteAgendaItemToEvent(payload);
      await get().refreshWorkspaceData();
      set({ error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  saveAgendaEvent: async (payload) => {
    if (!activeApi.saveAgendaEvent) return null;
    try {
      const saved = await activeApi.saveAgendaEvent(payload);
      await get().refreshWorkspaceData();
      set({ error: null });
      return saved;
    } catch (err) {
      set({ error: formatIpcError(err) });
      return null;
    }
  },

  deleteAgendaEvent: async (id) => {
    if (!activeApi.deleteAgendaEvent) return;
    try {
      await activeApi.deleteAgendaEvent(id);
      await get().refreshWorkspaceData();
      set({ error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  rescheduleAgendaEvent: async (payload) => {
    if (!activeApi.rescheduleAgendaEvent) return;
    try {
      await activeApi.rescheduleAgendaEvent(payload);
      await get().refreshWorkspaceData();
      set({ error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  restoreAgendaEvent: async (id) => {
    if (!activeApi.restoreAgendaEvent) return;
    try {
      await activeApi.restoreAgendaEvent(id);
      await get().refreshWorkspaceData();
      set({ error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  pinTaskForDate: async (id, date) => {
    if (!activeApi.pinTaskForDate) return;
    try {
      await activeApi.pinTaskForDate(id, date);
      await get().refreshAgendaData();
      set({ error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  snoozeActiveReminder: async (snoozeMins) => {
    const rem = get().activeReminder;
    if (!rem || !activeApi.snoozeEventReminder) {
      set({ activeReminder: null });
      return;
    }
    try {
      await activeApi.snoozeEventReminder(
        rem.event_source,
        rem.event_key,
        rem.offset_mins,
        rem.starts_at_ms,
        snoozeMins,
      );
      set({ activeReminder: null, error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  dismissActiveReminder: async () => {
    const rem = get().activeReminder;
    if (!rem || !activeApi.dismissEventReminder) {
      set({ activeReminder: null });
      return;
    }
    try {
      await activeApi.dismissEventReminder(
        rem.event_source,
        rem.event_key,
        rem.offset_mins,
        rem.starts_at_ms,
      );
      set({ activeReminder: null, error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  toggleMiniTimer: async () => {
    try {
      const open = await activeApi.toggleMiniTimer();
      set({ miniTimerOpen: open });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  focusMainWindow: async () => {
    try {
      await activeApi.focusMainWindow();
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  sendTestNotification: async () => {
    try {
      await activeApi.sendTestNotification();
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  playSoundCue: async (cue) => {
    try {
      if (activeApi.playSoundCue) {
        await activeApi.playSoundCue(cue);
      }
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  previewBackgroundSound: async (sound) => {
    try {
      if (activeApi.previewBackgroundSound) {
        await activeApi.previewBackgroundSound(sound);
      }
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  clearRecoveryNotice: () => set({ recoveryNotice: null }),

  updateCalendarSubcalendars: async (
    accountId,
    subcalendars,
    writeCalendarHref,
  ) => {
    if (!activeApi.updateCalendarSubcalendars) return;
    try {
      const updated = await activeApi.updateCalendarSubcalendars(
        accountId,
        subcalendars,
        writeCalendarHref,
      );
      set((state) => ({
        calendarAccounts: state.calendarAccounts.map((acc) =>
          acc.id === updated.id ? updated : acc,
        ),
        error: null,
      }));
      await get().syncCalendars();
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  saveTask: async (payload) => {
    if (!activeApi.saveTask) return;
    try {
      await activeApi.saveTask(payload);
      await get().refreshWorkspaceData();
      set({ error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  setTaskStatus: async (id, status) => {
    if (!activeApi.setTaskStatus) return;
    try {
      await activeApi.setTaskStatus(id, status);
      await get().refreshWorkspaceData();
      set({ error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  deleteTask: async (id) => {
    if (!activeApi.deleteTask) return;
    try {
      await activeApi.deleteTask(id);
      if (get().selectedTaskId === id) {
        set({ selectedTaskId: null });
      }
      await get().refreshWorkspaceData();
      set({ error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  focusOnTask: (item) => {
    const { task } = item;
    const snap = get().preferences?.snap_interval_mins ?? 5;
    let durationMins = get().selectedDurationMins;

    if (task.estimated_mins && task.estimated_mins > 0) {
      const actualMins = Math.round(item.actual_focus_ms / 60_000);
      const remainingEst = Math.max(snap, task.estimated_mins - actualMins);
      durationMins = Math.max(
        5,
        Math.min(90, Math.round(remainingEst / snap) * snap),
      );
    } else if (task.category_id) {
      const cat = get().categories.find((c) => c.id === task.category_id);
      if (cat) {
        durationMins = cat.default_duration_mins;
      }
    }

    set({
      selectedTaskId: task.id,
      intentionDraft: task.title,
      selectedCategoryId: task.category_id ?? get().selectedCategoryId,
      dialMode: "focus",
      selectedDurationMins: durationMins,
      activeView: "focus",
    });
  },

  saveWebhook: async (payload) => {
    if (!activeApi.saveWebhook) return;
    try {
      await activeApi.saveWebhook(payload);
      const webhooks = activeApi.listWebhooks
        ? await activeApi.listWebhooks()
        : get().webhooks;
      set({ webhooks, error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  deleteWebhook: async (id) => {
    if (!activeApi.deleteWebhook) return;
    try {
      await activeApi.deleteWebhook(id);
      const webhooks = activeApi.listWebhooks
        ? await activeApi.listWebhooks()
        : get().webhooks;
      set({ webhooks, error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  testWebhook: async (id) => {
    if (!activeApi.testWebhook) return null;
    set({ testingWebhookId: id });
    try {
      const result = await activeApi.testWebhook(id);
      const webhooks = activeApi.listWebhooks
        ? await activeApi.listWebhooks()
        : get().webhooks;
      set({ webhooks, testingWebhookId: null, error: null });
      return result;
    } catch (err) {
      set({
        testingWebhookId: null,
        error: formatIpcError(err),
      });
      return null;
    }
  },

  refreshBlockerStatus: async () => {
    if (!activeApi.getBlockerStatus) return;
    try {
      const blockerStatus = await activeApi.getBlockerStatus();
      set({ blockerStatus });
    } catch {
      // Non-fatal diagnostics refresh
    }
  },

  loadExtensionBridgeStatus: async () => {
    if (!activeApi.getExtensionBridgeStatus) return;
    try {
      const extensionBridgeStatus = await activeApi.getExtensionBridgeStatus();
      set({ extensionBridgeStatus });
    } catch {
      // Non-fatal diagnostics refresh
    }
  },

  rotateExtensionBridgeToken: async () => {
    if (!activeApi.rotateExtensionBridgeToken) return;
    try {
      const extensionBridgeStatus = await activeApi.rotateExtensionBridgeToken();
      set({ extensionBridgeStatus });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  setImportPlanModalOpen: (open, tab) => {
    set((state) => ({
      importPlanModalOpen: open,
      importPlanInitialTab: tab ?? state.importPlanInitialTab,
    }));
    if (open) {
      void get().refreshPlanData();
    }
  },

  refreshPlanData: async () => {
    try {
      const [planTemplates, planImports] = await Promise.all([
        activeApi.listPlanTemplates
          ? activeApi.listPlanTemplates()
          : Promise.resolve(get().planTemplates),
        activeApi.listPlanImports
          ? activeApi.listPlanImports(20)
          : Promise.resolve(get().planImports),
      ]);
      set({ planTemplates, planImports });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  previewPlanImport: async (payload) => {
    if (!activeApi.previewPlanImport) return null;
    try {
      const res = await activeApi.previewPlanImport(payload);
      set({ error: null });
      return res;
    } catch (err) {
      set({ error: formatIpcError(err) });
      return null;
    }
  },

  executePlanImport: async (payload) => {
    if (!activeApi.executePlanImport) return null;
    try {
      const record = await activeApi.executePlanImport(payload);
      const [categories] = await Promise.all([
        activeApi.listCategories(),
        get().refreshWorkspaceData(),
        get().refreshPlanData(),
      ]);
      set({ categories, error: null });
      return record;
    } catch (err) {
      set({ error: formatIpcError(err) });
      return null;
    }
  },

  undoPlanImport: async (id) => {
    if (!activeApi.undoPlanImport) return null;
    try {
      const record = await activeApi.undoPlanImport(id);
      const [categories] = await Promise.all([
        activeApi.listCategories(),
        get().refreshWorkspaceData(),
        get().refreshPlanData(),
      ]);
      set({ categories, error: null });
      return record;
    } catch (err) {
      set({ error: formatIpcError(err) });
      return null;
    }
  },

  exportPlanPpf: async (payload) => {
    if (!activeApi.exportPlanPpf) return null;
    try {
      const json = await activeApi.exportPlanPpf(payload);
      set({ error: null });
      return json;
    } catch (err) {
      set({ error: formatIpcError(err) });
      return null;
    }
  },

  savePlanTemplate: async (payload) => {
    if (!activeApi.savePlanTemplate) return null;
    try {
      const tpl = await activeApi.savePlanTemplate(payload);
      await get().refreshPlanData();
      set({ error: null });
      return tpl;
    } catch (err) {
      set({ error: formatIpcError(err) });
      return null;
    }
  },

  deletePlanTemplate: async (id) => {
    if (!activeApi.deletePlanTemplate) return;
    try {
      await activeApi.deletePlanTemplate(id);
      await get().refreshPlanData();
      set({ error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  getPpfAiPrompt: async (todayIso, timezone) => {
    if (!activeApi.getPpfAiPrompt) return null;
    try {
      return await activeApi.getPpfAiPrompt(todayIso, timezone);
    } catch (err) {
      set({ error: formatIpcError(err) });
      return null;
    }
  },

  setCommandPaletteOpen: (open) => set({ commandPaletteOpen: open }),
  requestRitual: (mode) => set({ requestedRitualMode: mode }),
  requestSettingsSection: (section) => set({ requestedSettingsSection: section }),
  setPendingIdle: (ev) => set({ pendingIdle: ev }),

  resolveIdle: async (idleMs, resolution) => {
    if (!activeApi.resolveIdle) {
      set({ pendingIdle: null });
      return;
    }
    try {
      const snapshot = await activeApi.resolveIdle(idleMs, resolution);
      set({ snapshot, pendingIdle: null, error: null });
    } catch (err) {
      set({
        pendingIdle: null,
        error: formatIpcError(err),
      });
    }
  },

  loadBackups: async () => {
    if (!activeApi.listBackups) return;
    set({ backupsLoading: true });
    try {
      const backups = await activeApi.listBackups();
      set({ backups, backupsLoading: false, error: null });
    } catch (err) {
      set({
        backupsLoading: false,
        error: formatIpcError(err),
      });
    }
  },

  createBackupNow: async () => {
    if (!activeApi.createBackupNow) return null;
    try {
      const info = await activeApi.createBackupNow();
      await get().loadBackups();
      set({ error: null });
      return info;
    } catch (err) {
      set({ error: formatIpcError(err) });
      return null;
    }
  },

  exportBackupToPath: async (destinationPath) => {
    if (!activeApi.exportBackupToPath) return null;
    try {
      const info = await activeApi.exportBackupToPath(destinationPath);
      set({ error: null });
      return info;
    } catch (err) {
      set({ error: formatIpcError(err) });
      return null;
    }
  },

  restoreBackup: async (backupPath) => {
    if (!activeApi.restoreBackup) return null;
    try {
      const report = await activeApi.restoreBackup(backupPath);
      const [
        categories,
        preferences,
        blockRules,
        webhooks,
        calendarAccounts,
        blockerStatus,
      ] = await Promise.all([
        activeApi.listCategories(),
        activeApi.getPreferences(),
        activeApi.listBlockRules(),
        activeApi.listWebhooks ? activeApi.listWebhooks() : Promise.resolve([]),
        activeApi.listCalendarAccounts(),
        activeApi.getBlockerStatus ? activeApi.getBlockerStatus() : Promise.resolve(null),
      ]);
      set({
        categories,
        preferences,
        darkMode: preferences.theme !== "light",
        blockRules,
        webhooks,
        calendarAccounts,
        blockerStatus,
        lastRestoreReport: report,
        error: null,
      });
      await get().refreshWorkspaceData();
      await get().refreshPlanData();
      await get().loadBackups();
      const range = get().lastAnalyticsRange;
      if (range) {
        await get().loadAnalyticsRange(
          range.startMs,
          range.endMs,
          range.prevStartMs,
          range.prevEndMs,
        );
      }
      if (get().sessionLogLoaded) {
        await get().loadAllSessionLog();
      }
      return report;
    } catch (err) {
      set({ error: formatIpcError(err) });
      return null;
    }
  },

  loadMcpStatus: async () => {
    if (!activeApi.getMcpStatus) return;
    try {
      const mcpStatus = await activeApi.getMcpStatus();
      set({ mcpStatus });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  loadSyncStatus: async () => {
    if (!activeApi.getSyncStatus) return;
    try {
      const syncStatus = await activeApi.getSyncStatus();
      set({ syncStatus });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  saveSyncConfig: async (payload) => {
    if (!activeApi.saveSyncConfig) return;
    try {
      const syncStatus = await activeApi.saveSyncConfig(payload);
      set({ syncStatus, error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  pairSyncServer: async (payload) => {
    if (!activeApi.pairSyncServer) return;
    set({ syncRunning: true });
    try {
      const syncStatus = await activeApi.pairSyncServer(payload);
      set({ syncStatus, syncRunning: false, error: null });
    } catch (err) {
      set({
        syncRunning: false,
        error: formatIpcError(err),
      });
      await get().loadSyncStatus();
    }
  },

  resolveLiveSyncConflict: async (acceptRemote) => {
    set({ liveSyncConflict: null });
    if (activeApi.resolveLiveSyncConflict) {
      await activeApi.resolveLiveSyncConflict(acceptRemote);
    }
  },

  runSyncNow: async () => {
    if (!activeApi.syncNow) return null;
    set({ syncRunning: true });
    try {
      const report = await activeApi.syncNow();
      set({ lastSyncReport: report, syncRunning: false, error: null });
      await get().loadSyncStatus();
      if (report.applied > 0) {
        const [categories, preferences, blockRules, webhooks] = await Promise.all([
          activeApi.listCategories(),
          activeApi.getPreferences(),
          activeApi.listBlockRules(),
          activeApi.listWebhooks ? activeApi.listWebhooks() : Promise.resolve([]),
        ]);
        set({
          categories,
          preferences,
          darkMode: preferences.theme !== "light",
          blockRules,
          webhooks,
        });
        await get().refreshWorkspaceData();
        await get().refreshPlanData();
      }
      return report;
    } catch (err) {
      set({
        syncRunning: false,
        lastSyncReport: null,
        error: formatIpcError(err),
      });
      await get().loadSyncStatus();
      return null;
    }
  },

  generateP2pPairCode: async (hostOverride) => {
    if (!activeApi.generateP2pPairCode) return;
    try {
      const p2pPairCode = await activeApi.generateP2pPairCode(hostOverride);
      set({ p2pPairCode, error: null });
      await get().loadSyncStatus();
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  pairP2pPeer: async (pairUri) => {
    if (!activeApi.pairP2pPeer) return;
    try {
      const syncStatus = await activeApi.pairP2pPeer(pairUri);
      set({ syncStatus, error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  removeP2pPeer: async (peerId) => {
    if (!activeApi.removeP2pPeer) return;
    try {
      const syncStatus = await activeApi.removeP2pPeer(peerId);
      set({ syncStatus, error: null });
    } catch (err) {
      set({ error: formatIpcError(err) });
    }
  },

  discoverP2pPeers: async () => {
    if (!activeApi.discoverP2pPeers) return;
    set({ discoveringPeers: true });
    try {
      const discoveredLanPeers = await activeApi.discoverP2pPeers();
      set({ discoveredLanPeers, discoveringPeers: false, error: null });
    } catch (err) {
      set({
        discoveringPeers: false,
        error: formatIpcError(err),
      });
    }
  },
}));
