import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import { BrowserPreviewBridge } from "./previewBridge";
import { isWebServerRuntime, webInvoke, webListen } from "./webBridge";
import type {
  AgendaEvent,
  AgendaEventPromotionResult,
  AgendaItem,
  AgendaTaskPromotionResult,
  AnalyticsReport,
  AppUpdateInfo,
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
  EventReminderSource,
  ExecutePlanImportPayload,
  ExportPlanPayload,
  ExtensionBridgeStatus,
  ExternalCalendarEvent,
  IdleDetectedEvent,
  IdleResolution,
  IntentionSuggestion,
  LogManualSessionPayload,
  McpStatus,
  MergeSessionsPayload,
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
  SaveReflectionPayload,
  SaveSyncConfigPayload,
  SaveTaskPayload,
  SaveWebhookPayload,
  Session,
  SessionHistoryItem,
  SoundCue,
  SplitSessionPayload,
  SplitSessionResult,
  StartFocusPayload,
  SyncRunReport,
  SyncStatusSnapshot,
  SystemCalendarInfo,
  Task,
  TaskStatus,
  TaskWithStats,
  UpdaterProgressEvent,
  TimeBudgetSummary,
  TimerSnapshot,
  TodaySummary,
  UpcomingEventReminder,
  UpdateAgendaItemPayload,
  UpdateSessionPayload,
  WebhookDeliveryResult,
  WebhookEndpoint,
} from "./types";

export interface PomodorumApi {
  subscribeTimer(cb: (snap: TimerSnapshot) => void): Promise<() => void>;
  subscribePreferences?(cb: (prefs: Preferences) => void): Promise<() => void>;
  getSnapshot(): Promise<TimerSnapshot>;
  startFocus(payload: StartFocusPayload): Promise<TimerSnapshot>;
  startBreak(durationMins?: number): Promise<TimerSnapshot>;
  skipBreathing(): Promise<TimerSnapshot>;
  pause(): Promise<TimerSnapshot>;
  resume(): Promise<TimerSnapshot>;
  extend(extraMins: number): Promise<TimerSnapshot>;
  adjustDuration(deltaMins: number): Promise<TimerSnapshot>;
  updateActiveNotes(notes: string): Promise<TimerSnapshot>;
  updateActiveDetails(
    categoryId: string | null,
    intention: string,
    taskId?: string | null,
  ): Promise<TimerSnapshot>;
  completeEarly(): Promise<TimerSnapshot>;
  abandon(): Promise<TimerSnapshot>;
  takeBreakFromOverflow(): Promise<TimerSnapshot>;
  finishSession(skipReflection: boolean): Promise<TimerSnapshot>;
  saveReflection(payload: SaveReflectionPayload): Promise<TimerSnapshot>;
  skipBreak(): Promise<TimerSnapshot>;
  logManualSession(payload: LogManualSessionPayload): Promise<Session>;
  updateSession(payload: UpdateSessionPayload): Promise<void>;
  rescheduleSession?(payload: RescheduleSessionPayload): Promise<Session>;
  restoreSession?(sessionId: string): Promise<Session>;
  duplicateSession?(payload: DuplicateSessionPayload): Promise<Session>;
  splitSession?(payload: SplitSessionPayload): Promise<SplitSessionResult>;
  mergeSessions?(payload: MergeSessionsPayload): Promise<Session>;
  deleteSession(sessionId: string): Promise<void>;
  listCategories(): Promise<Category[]>;
  createCategory(
    name: string,
    colorHex: string,
    defaultDurationMins: number,
  ): Promise<Category>;
  updateCategory(
    id: string,
    name: string,
    colorHex: string,
    defaultDurationMins: number,
  ): Promise<Category>;
  archiveCategory(id: string): Promise<void>;
  listBlockRules(): Promise<BlockRule[]>;
  upsertBlockRule(
    id: string | null,
    ruleType: BlockRuleType,
    pattern: string,
    enabled: boolean,
    categoryId?: string | null,
  ): Promise<BlockRule>;
  deleteBlockRule(id: string): Promise<void>;
  listBlockPacks?(): Promise<BlockPack[]>;
  applyBlockPack?(
    packId: string,
    enabled: boolean,
    categoryId?: string | null,
  ): Promise<BlockRule[]>;
  discoverInstalledApps?(): Promise<DiscoveredApp[]>;
  getPreferences(): Promise<Preferences>;
  updatePreferences(prefs: Preferences): Promise<Preferences>;
  todaySummary(): Promise<TodaySummary>;
  sessionsInRange(
    startUtcMs: number,
    endUtcMs: number,
  ): Promise<SessionHistoryItem[]>;
  recentIntentions(limit: number): Promise<IntentionSuggestion[]>;
  analyticsReport(
    startUtcMs: number,
    endUtcMs: number,
  ): Promise<AnalyticsReport>;
  platformCapabilities(): Promise<PlatformCapabilities>;
  listCalendarAccounts(): Promise<CalendarAccount[]>;
  discoverSystemCalendars(): Promise<SystemCalendarInfo[]>;
  saveCalendarAccount(
    payload: SaveCalendarAccountPayload,
  ): Promise<CalendarAccount>;
  deleteCalendarAccount(id: string): Promise<void>;
  syncCalendars(): Promise<CalendarSyncSummary>;
  listExternalEvents(
    startUtcMs: number,
    endUtcMs: number,
  ): Promise<ExternalCalendarEvent[]>;
  toggleMiniTimer(): Promise<boolean>;
  focusMainWindow(): Promise<void>;
  sendTestNotification(): Promise<void>;
  playSoundCue?(cue: SoundCue): Promise<void>;
  previewBackgroundSound?(sound: BackgroundSound): Promise<void>;
  updateCalendarSubcalendars?(
    accountId: string,
    subcalendars: CalendarSubcalendar[],
    writeCalendarHref: string | null,
  ): Promise<CalendarAccount>;
  takeRecoveryReport?(): Promise<RecoveryReport | null>;
  listTasks?(): Promise<TaskWithStats[]>;
  saveTask?(payload: SaveTaskPayload): Promise<Task>;
  setTaskStatus?(id: string, status: TaskStatus): Promise<Task>;
  deleteTask?(id: string): Promise<void>;
  listWebhooks?(): Promise<WebhookEndpoint[]>;
  saveWebhook?(payload: SaveWebhookPayload): Promise<WebhookEndpoint>;
  deleteWebhook?(id: string): Promise<void>;
  testWebhook?(id: string): Promise<WebhookDeliveryResult>;
  getBlockerStatus?(): Promise<BlockerStatus>;
  getExtensionBridgeStatus?(): Promise<ExtensionBridgeStatus>;
  rotateExtensionBridgeToken?(): Promise<ExtensionBridgeStatus>;
  onExtensionDataChanged?(cb: () => void): Promise<() => void>;
  subscribeUpcomingReminder?(
    cb: (reminder: UpcomingEventReminder) => void,
  ): Promise<() => void>;
  listAgendaItems?(agendaDate: string): Promise<AgendaItem[]>;
  captureAgendaItem?(payload: CaptureAgendaItemPayload): Promise<AgendaItem>;
  updateAgendaItem?(payload: UpdateAgendaItemPayload): Promise<AgendaItem>;
  snoozeAgendaItem?(id: string, nextDate: string): Promise<AgendaItem>;
  dismissAgendaItem?(id: string): Promise<AgendaItem>;
  deleteAgendaItem?(id: string): Promise<void>;
  promoteAgendaItemToTask?(
    payload: PromoteAgendaToTaskPayload,
  ): Promise<AgendaTaskPromotionResult>;
  promoteAgendaItemToEvent?(
    payload: PromoteAgendaToEventPayload,
  ): Promise<AgendaEventPromotionResult>;
  listAgendaEvents?(startMs: number, endMs: number): Promise<AgendaEvent[]>;
  saveAgendaEvent?(payload: SaveAgendaEventPayload): Promise<AgendaEvent>;
  deleteAgendaEvent?(id: string): Promise<void>;
  rescheduleAgendaEvent?(
    payload: RescheduleAgendaEventPayload,
  ): Promise<AgendaEvent>;
  restoreAgendaEvent?(id: string): Promise<AgendaEvent>;
  pinTaskForDate?(id: string, date: string | null): Promise<Task>;
  dailyTimeBudget?(
    agendaDate: string,
    dayStartMs: number,
    dayEndMs: number,
  ): Promise<TimeBudgetSummary>;
  snoozeEventReminder?(
    source: EventReminderSource,
    eventKey: string,
    offsetMins: number,
    scheduledForMs: number,
    snoozeMins: number,
  ): Promise<void>;
  dismissEventReminder?(
    source: EventReminderSource,
    eventKey: string,
    offsetMins: number,
    scheduledForMs: number,
  ): Promise<void>;
  previewPlanImport?(payload: PreviewPlanImportPayload): Promise<PpfPreview>;
  executePlanImport?(payload: ExecutePlanImportPayload): Promise<PlanImportRecord>;
  listPlanImports?(limit: number): Promise<PlanImportRecord[]>;
  undoPlanImport?(id: string): Promise<PlanImportRecord>;
  exportPlanPpf?(payload: ExportPlanPayload): Promise<string>;
  listPlanTemplates?(): Promise<PlanTemplate[]>;
  savePlanTemplate?(payload: SavePlanTemplatePayload): Promise<PlanTemplate>;
  deletePlanTemplate?(id: string): Promise<void>;
  getPpfAiPrompt?(todayIso: string, timezone: string): Promise<string>;
  subscribeIdleDetected?(
    cb: (ev: IdleDetectedEvent) => void,
  ): Promise<() => void>;
  getPendingIdle?(): Promise<IdleDetectedEvent | null>;
  resolveIdle?(
    idleMs: number,
    resolution: IdleResolution,
  ): Promise<TimerSnapshot>;
  listBackups?(): Promise<BackupInfo[]>;
  createBackupNow?(): Promise<BackupInfo>;
  exportBackupToPath?(destinationPath: string): Promise<BackupInfo>;
  restoreBackup?(backupPath: string): Promise<BackupRestoreReport>;
  getMcpStatus?(): Promise<McpStatus>;
  onMcpDataChanged?(cb: () => void): Promise<() => void>;
  getSyncStatus?(): Promise<SyncStatusSnapshot>;
  saveSyncConfig?(payload: SaveSyncConfigPayload): Promise<SyncStatusSnapshot>;
  pairSyncServer?(payload: PairSyncServerPayload): Promise<SyncStatusSnapshot>;
  syncNow?(): Promise<SyncRunReport>;
  onSyncDataChanged?(cb: () => void): Promise<() => void>;
  getLiveSyncStatus?(): Promise<import("./types").LiveSyncStatus>;
  onLiveSyncConflict?(cb: (payload: import("./types").LiveSyncConflictPayload) => void): Promise<() => void>;
  resolveLiveSyncConflict?(acceptRemote: boolean): Promise<void>;
  generateP2pPairCode?(hostOverride?: string | null): Promise<P2pPairCodeInfo>;
  pairP2pPeer?(pairUri: string): Promise<SyncStatusSnapshot>;
  removeP2pPeer?(peerId: string): Promise<SyncStatusSnapshot>;
  discoverP2pPeers?(): Promise<DiscoveredLanPeer[]>;
  openExternalUrl?(url: string): Promise<void>;
  checkForUpdates?(): Promise<AppUpdateInfo>;
  installAvailableUpdate?(): Promise<void>;
  onUpdaterProgress?(cb: (progress: UpdaterProgressEvent) => void): Promise<() => void>;
  saveTextExport?(
    defaultFilename: string,
    content: string,
    extension: string,
  ): Promise<string | null>;
}

export { isWebServerRuntime };

export function isTauriRuntime(): boolean {
  return (
    typeof window !== "undefined" &&
    "__TAURI_INTERNALS__" in (window as unknown as Record<string, unknown>)
  );
}

type RpcInvoke = <T>(
  cmd: string,
  args?: Record<string, unknown>,
) => Promise<T>;
type RpcListen = <T>(
  eventName: string,
  cb: (payload: T) => void,
) => Promise<() => void>;

function buildRpcApi(rpcInvoke: RpcInvoke, rpcListen: RpcListen): PomodorumApi {
  return {
    subscribeTimer: (cb) => rpcListen<TimerSnapshot>("timer:state", cb),
    subscribePreferences: (cb) =>
      rpcListen<Preferences>("preferences:updated", cb),
    getSnapshot: () => rpcInvoke<TimerSnapshot>("get_timer_snapshot"),
    startFocus: (payload) =>
      rpcInvoke<TimerSnapshot>("start_focus", { cmd: payload }),
    startBreak: (durationMins) =>
      rpcInvoke<TimerSnapshot>("start_break", {
        durationMins: durationMins ?? null,
      }),
    skipBreathing: () => rpcInvoke<TimerSnapshot>("skip_breathing"),
    pause: () => rpcInvoke<TimerSnapshot>("pause_session"),
    resume: () => rpcInvoke<TimerSnapshot>("resume_session"),
    extend: (extraMins) =>
      rpcInvoke<TimerSnapshot>("extend_session", { extraMins }),
    adjustDuration: (deltaMins) =>
      rpcInvoke<TimerSnapshot>("adjust_duration", { deltaMins }),
    updateActiveNotes: (notes) =>
      rpcInvoke<TimerSnapshot>("update_active_notes", { notes }),
    updateActiveDetails: (categoryId, intention, taskId = null) =>
      rpcInvoke<TimerSnapshot>("update_active_details", {
        categoryId,
        taskId,
        intention,
      }),
    completeEarly: () => rpcInvoke<TimerSnapshot>("complete_early"),
    abandon: () => rpcInvoke<TimerSnapshot>("abandon_session"),
    takeBreakFromOverflow: () =>
      rpcInvoke<TimerSnapshot>("take_break_from_overflow"),
    finishSession: (skipReflection) =>
      rpcInvoke<TimerSnapshot>("finish_session", { skipReflection }),
    saveReflection: (payload) =>
      rpcInvoke<TimerSnapshot>("save_reflection", { cmd: payload }),
    skipBreak: () => rpcInvoke<TimerSnapshot>("skip_break"),
    logManualSession: (payload) =>
      rpcInvoke<Session>("log_manual_session", { cmd: payload }),
    updateSession: (payload) =>
      rpcInvoke<void>("update_session", { cmd: payload }),
    rescheduleSession: (payload) =>
      rpcInvoke<Session>("reschedule_session", { cmd: payload }),
    restoreSession: (sessionId) =>
      rpcInvoke<Session>("restore_session", { id: sessionId }),
    duplicateSession: (payload) =>
      rpcInvoke<Session>("duplicate_session", { cmd: payload }),
    splitSession: (payload) =>
      rpcInvoke<SplitSessionResult>("split_session", { cmd: payload }),
    mergeSessions: (payload) =>
      rpcInvoke<Session>("merge_sessions", { cmd: payload }),
    deleteSession: (sessionId) =>
      rpcInvoke<void>("delete_session", { id: sessionId }),
    listCategories: () => rpcInvoke<Category[]>("list_categories"),
    createCategory: (name, colorHex, defaultDurationMins) =>
      rpcInvoke<Category>("create_category", {
        name,
        colorHex,
        defaultDurationMins,
      }),
    updateCategory: (id, name, colorHex, defaultDurationMins) =>
      rpcInvoke<Category>("update_category", {
        id,
        name,
        colorHex,
        defaultDurationMins,
      }),
    archiveCategory: (id) => rpcInvoke<void>("archive_category", { id }),
    listBlockRules: () => rpcInvoke<BlockRule[]>("list_block_rules"),
    upsertBlockRule: (id, ruleType, pattern, enabled, categoryId = null) =>
      rpcInvoke<BlockRule>("upsert_block_rule", {
        id,
        ruleType,
        pattern,
        enabled,
        categoryId,
      }),
    deleteBlockRule: (id) => rpcInvoke<void>("delete_block_rule", { id }),
    listBlockPacks: () => rpcInvoke<BlockPack[]>("list_block_packs"),
    applyBlockPack: (packId, enabled, categoryId = null) =>
      rpcInvoke<BlockRule[]>("apply_block_pack", {
        packId,
        enabled,
        categoryId,
      }),
    discoverInstalledApps: () =>
      rpcInvoke<DiscoveredApp[]>("discover_installed_apps"),
    getPreferences: () => rpcInvoke<Preferences>("get_preferences"),
    updatePreferences: (prefs) =>
      rpcInvoke<Preferences>("update_preferences", { prefs }),
    todaySummary: () => rpcInvoke<TodaySummary>("today_summary"),
    sessionsInRange: (startUtcMs, endUtcMs) =>
      rpcInvoke<SessionHistoryItem[]>("sessions_in_range", {
        startUtcMs,
        endUtcMs,
      }),
    recentIntentions: (limit) =>
      rpcInvoke<IntentionSuggestion[]>("recent_intentions", { limit }),
    analyticsReport: (startUtcMs, endUtcMs) =>
      rpcInvoke<AnalyticsReport>("analytics_report", { startUtcMs, endUtcMs }),
    platformCapabilities: () =>
      rpcInvoke<PlatformCapabilities>("platform_capabilities"),
    listCalendarAccounts: () =>
      rpcInvoke<CalendarAccount[]>("list_calendar_accounts"),
    discoverSystemCalendars: () =>
      rpcInvoke<SystemCalendarInfo[]>("discover_system_calendars"),
    saveCalendarAccount: (payload) =>
      rpcInvoke<CalendarAccount>("save_calendar_account", { cmd: payload }),
    deleteCalendarAccount: (id) =>
      rpcInvoke<void>("delete_calendar_account", { id }),
    syncCalendars: () => rpcInvoke<CalendarSyncSummary>("sync_calendars"),
    listExternalEvents: (startUtcMs, endUtcMs) =>
      rpcInvoke<ExternalCalendarEvent[]>("list_external_events", {
        startUtcMs,
        endUtcMs,
      }),
    toggleMiniTimer: () => rpcInvoke<boolean>("toggle_mini_timer"),
    focusMainWindow: () => rpcInvoke<void>("focus_main_window"),
    sendTestNotification: () => rpcInvoke<void>("send_test_notification"),
    playSoundCue: (cue) => rpcInvoke<void>("play_sound_cue", { cue }),
    previewBackgroundSound: (sound) =>
      rpcInvoke<void>("preview_background_sound", { sound }),
    updateCalendarSubcalendars: (accountId, subcalendars, writeCalendarHref) =>
      rpcInvoke<CalendarAccount>("update_calendar_subcalendars", {
        accountId,
        subcalendars,
        writeCalendarHref,
      }),
    takeRecoveryReport: () =>
      rpcInvoke<RecoveryReport | null>("take_recovery_report"),
    listTasks: () => rpcInvoke<TaskWithStats[]>("list_tasks"),
    saveTask: (payload) => rpcInvoke<Task>("save_task", { cmd: payload }),
    setTaskStatus: (id, status) =>
      rpcInvoke<Task>("set_task_status", { id, status }),
    deleteTask: (id) => rpcInvoke<void>("delete_task", { id }),
    listWebhooks: () => rpcInvoke<WebhookEndpoint[]>("list_webhooks"),
    saveWebhook: (payload) =>
      rpcInvoke<WebhookEndpoint>("save_webhook", { cmd: payload }),
    deleteWebhook: (id) => rpcInvoke<void>("delete_webhook", { id }),
    testWebhook: (id) => rpcInvoke<WebhookDeliveryResult>("test_webhook", { id }),
    getBlockerStatus: () => rpcInvoke<BlockerStatus>("get_blocker_status"),
    getExtensionBridgeStatus: () =>
      rpcInvoke<ExtensionBridgeStatus>("get_extension_bridge_status"),
    rotateExtensionBridgeToken: () =>
      rpcInvoke<ExtensionBridgeStatus>("rotate_extension_bridge_token"),
    onExtensionDataChanged: (cb) =>
      rpcListen<void>("blocker:extension_changed", () => cb()),
    subscribeUpcomingReminder: (cb) =>
      rpcListen<UpcomingEventReminder>("agenda:upcoming_reminder", cb),
    listAgendaItems: (agendaDate) =>
      rpcInvoke<AgendaItem[]>("list_agenda_items", { agendaDate }),
    captureAgendaItem: (payload) =>
      rpcInvoke<AgendaItem>("capture_agenda_item", { cmd: payload }),
    updateAgendaItem: (payload) =>
      rpcInvoke<AgendaItem>("update_agenda_item", { cmd: payload }),
    snoozeAgendaItem: (id, nextDate) =>
      rpcInvoke<AgendaItem>("snooze_agenda_item", { id, nextDate }),
    dismissAgendaItem: (id) => rpcInvoke<AgendaItem>("dismiss_agenda_item", { id }),
    deleteAgendaItem: (id) => rpcInvoke<void>("delete_agenda_item", { id }),
    promoteAgendaItemToTask: (payload) =>
      rpcInvoke<AgendaTaskPromotionResult>("promote_agenda_item_to_task", {
        cmd: payload,
      }),
    promoteAgendaItemToEvent: (payload) =>
      rpcInvoke<AgendaEventPromotionResult>("promote_agenda_item_to_event", {
        cmd: payload,
      }),
    listAgendaEvents: (startMs, endMs) =>
      rpcInvoke<AgendaEvent[]>("list_agenda_events", { startMs, endMs }),
    saveAgendaEvent: (payload) =>
      rpcInvoke<AgendaEvent>("save_agenda_event", { cmd: payload }),
    deleteAgendaEvent: (id) => rpcInvoke<void>("delete_agenda_event", { id }),
    rescheduleAgendaEvent: (payload) =>
      rpcInvoke<AgendaEvent>("reschedule_agenda_event", { cmd: payload }),
    restoreAgendaEvent: (id) =>
      rpcInvoke<AgendaEvent>("restore_agenda_event", { id }),
    pinTaskForDate: (id, date) =>
      rpcInvoke<Task>("pin_task_for_date", { id, date }),
    dailyTimeBudget: (agendaDate, dayStartMs, dayEndMs) =>
      rpcInvoke<TimeBudgetSummary>("daily_time_budget", {
        agendaDate,
        dayStartMs,
        dayEndMs,
      }),
    snoozeEventReminder: (
      source,
      eventKey,
      offsetMins,
      scheduledForMs,
      snoozeMins,
    ) =>
      rpcInvoke<void>("snooze_event_reminder", {
        source,
        eventKey,
        offsetMins,
        scheduledForMs,
        snoozeMins,
      }),
    dismissEventReminder: (source, eventKey, offsetMins, scheduledForMs) =>
      rpcInvoke<void>("dismiss_event_reminder", {
        source,
        eventKey,
        offsetMins,
        scheduledForMs,
      }),
    previewPlanImport: (payload) =>
      rpcInvoke<PpfPreview>("preview_plan_import", { cmd: payload }),
    executePlanImport: (payload) =>
      rpcInvoke<PlanImportRecord>("execute_plan_import", { cmd: payload }),
    listPlanImports: (limit) =>
      rpcInvoke<PlanImportRecord[]>("list_plan_imports", { limit }),
    undoPlanImport: (id) => rpcInvoke<PlanImportRecord>("undo_plan_import", { id }),
    exportPlanPpf: (payload) =>
      rpcInvoke<string>("export_plan_ppf", { cmd: payload }),
    listPlanTemplates: () => rpcInvoke<PlanTemplate[]>("list_plan_templates"),
    savePlanTemplate: (payload) =>
      rpcInvoke<PlanTemplate>("save_plan_template", { cmd: payload }),
    deletePlanTemplate: (id) => rpcInvoke<void>("delete_plan_template", { id }),
    getPpfAiPrompt: (todayIso, timezone) =>
      rpcInvoke<string>("get_ppf_ai_prompt", { todayIso, timezone }),
    subscribeIdleDetected: (cb) =>
      rpcListen<IdleDetectedEvent>("timer:idle_detected", cb),
    getPendingIdle: () => rpcInvoke<IdleDetectedEvent | null>("get_pending_idle"),
    resolveIdle: (idleMs, resolution) =>
      rpcInvoke<TimerSnapshot>("resolve_idle", { idleMs, resolution }),
    listBackups: () => rpcInvoke<BackupInfo[]>("list_backups"),
    createBackupNow: () => rpcInvoke<BackupInfo>("create_backup_now"),
    exportBackupToPath: (destinationPath) =>
      rpcInvoke<BackupInfo>("export_backup_to_path", { destinationPath }),
    restoreBackup: (backupPath) =>
      rpcInvoke<BackupRestoreReport>("restore_backup", { backupPath }),
    getMcpStatus: () => rpcInvoke<McpStatus>("get_mcp_status"),
    onMcpDataChanged: (cb) => rpcListen<void>("mcp:data_changed", () => cb()),
    getSyncStatus: () => rpcInvoke<SyncStatusSnapshot>("get_sync_status"),
    saveSyncConfig: (cmd) =>
      rpcInvoke<SyncStatusSnapshot>("save_sync_config", { cmd }),
    pairSyncServer: (cmd) =>
      rpcInvoke<SyncStatusSnapshot>("pair_sync_server", { cmd }),
    syncNow: () => rpcInvoke<SyncRunReport>("sync_now"),
    onSyncDataChanged: (cb) => rpcListen<void>("sync:data_changed", () => cb()),
    getLiveSyncStatus: () =>
      rpcInvoke<import("./types").LiveSyncStatus>("get_live_sync_status"),
    onLiveSyncConflict: (cb) =>
      rpcListen<import("./types").LiveSyncConflictPayload>("live:conflict", cb),
    resolveLiveSyncConflict: (acceptRemote) =>
      rpcInvoke<void>("resolve_live_sync_conflict", { acceptRemote }),
    generateP2pPairCode: (hostOverride) =>
      rpcInvoke<P2pPairCodeInfo>("generate_p2p_pair_code", {
        hostOverride: hostOverride ?? null,
      }),
    pairP2pPeer: (pairUri) =>
      rpcInvoke<SyncStatusSnapshot>("pair_p2p_peer", { pairUri }),
    removeP2pPeer: (peerId) =>
      rpcInvoke<SyncStatusSnapshot>("remove_p2p_peer", { peerId }),
    discoverP2pPeers: () => rpcInvoke<DiscoveredLanPeer[]>("discover_p2p_peers"),
    openExternalUrl: (url) => rpcInvoke<void>("open_external_url", { url }),
    checkForUpdates: () => rpcInvoke<AppUpdateInfo>("check_for_updates"),
    installAvailableUpdate: () => rpcInvoke<void>("install_available_update"),
    onUpdaterProgress: (cb) =>
      rpcListen<UpdaterProgressEvent>("updater:progress", cb),
  };
}

const tauriListen: RpcListen = async (eventName, cb) => {
  const unlisten = await listen(eventName, (event) => {
    cb(event.payload as never);
  });
  return unlisten;
};

const tauriApi: PomodorumApi = {
  ...buildRpcApi(invoke, tauriListen),
  saveTextExport: (defaultFilename, content, extension) =>
    invoke<string | null>("save_text_export", {
      defaultFilename,
      content,
      extension,
    }),
};

const webApi: PomodorumApi = {
  ...buildRpcApi(webInvoke, webListen),
  openExternalUrl: async (url) => {
    if (typeof window !== "undefined") {
      window.open(url, "_blank", "noopener,noreferrer");
    }
  },
  sendTestNotification: async () => {
    if (
      typeof Notification !== "undefined" &&
      Notification.permission === "granted"
    ) {
      new Notification("Pomodorum", {
        body: "Notificación web de prueba activa.",
      });
    }
  },
};

const previewBridge = new BrowserPreviewBridge();

const previewApi: PomodorumApi = {
  subscribeTimer: async (cb) => previewBridge.subscribe(cb),
  subscribePreferences: async (cb) => previewBridge.subscribePreferences(cb),
  getSnapshot: () => previewBridge.getSnapshot(),
  startFocus: (p) => previewBridge.startFocus(p),
  startBreak: (m) => previewBridge.startBreak(m),
  skipBreathing: () => previewBridge.skipBreathing(),
  pause: () => previewBridge.pause(),
  resume: () => previewBridge.resume(),
  extend: (m) => previewBridge.extend(m),
  adjustDuration: (d) => previewBridge.adjustDuration(d),
  updateActiveNotes: (n) => previewBridge.updateActiveNotes(n),
  updateActiveDetails: (c, i, t = null) =>
    previewBridge.updateActiveDetails(c, i, t),
  completeEarly: () => previewBridge.completeEarly(),
  abandon: () => previewBridge.abandon(),
  takeBreakFromOverflow: () => previewBridge.takeBreakFromOverflow(),
  finishSession: (s) => previewBridge.finishSession(s),
  saveReflection: (p) => previewBridge.saveReflection(p),
  skipBreak: () => previewBridge.skipBreak(),
  logManualSession: (p) => previewBridge.logManualSession(p),
  updateSession: (p) => previewBridge.updateSession(p),
  rescheduleSession: (p) => previewBridge.rescheduleSession(p),
  restoreSession: (id) => previewBridge.restoreSession(id),
  duplicateSession: (p) => previewBridge.duplicateSession(p),
  splitSession: (p) => previewBridge.splitSession(p),
  mergeSessions: (p) => previewBridge.mergeSessions(p),
  deleteSession: (id) => previewBridge.deleteSession(id),
  listCategories: () => previewBridge.listCategories(),
  createCategory: (n, c, d) => previewBridge.createCategory(n, c, d),
  updateCategory: (id, n, c, d) => previewBridge.updateCategory(id, n, c, d),
  archiveCategory: (id) => previewBridge.archiveCategory(id),
  listBlockRules: () => previewBridge.listBlockRules(),
  upsertBlockRule: (id, t, p, e, categoryId = null) =>
    previewBridge.upsertBlockRule(id, t, p, e, categoryId),
  deleteBlockRule: (id) => previewBridge.deleteBlockRule(id),
  listBlockPacks: () => previewBridge.listBlockPacks(),
  applyBlockPack: (packId, enabled, categoryId = null) =>
    previewBridge.applyBlockPack(packId, enabled, categoryId),
  discoverInstalledApps: () => previewBridge.discoverInstalledApps(),
  getPreferences: () => previewBridge.getPreferences(),
  updatePreferences: (p) => previewBridge.updatePreferences(p),
  todaySummary: () => previewBridge.todaySummary(),
  sessionsInRange: (s, e) => previewBridge.sessionsInRange(s, e),
  recentIntentions: (l) => previewBridge.recentIntentions(l),
  analyticsReport: (s, e) => previewBridge.analyticsReport(s, e),
  platformCapabilities: () => previewBridge.platformCapabilities(),
  listCalendarAccounts: () => previewBridge.listCalendarAccounts(),
  discoverSystemCalendars: () => previewBridge.discoverSystemCalendars(),
  saveCalendarAccount: (p) => previewBridge.saveCalendarAccount(p),
  deleteCalendarAccount: (id) => previewBridge.deleteCalendarAccount(id),
  syncCalendars: () => previewBridge.syncCalendars(),
  listExternalEvents: (s, e) => previewBridge.listExternalEvents(s, e),
  toggleMiniTimer: () => previewBridge.toggleMiniTimer(),
  focusMainWindow: () => previewBridge.focusMainWindow(),
  sendTestNotification: () => previewBridge.sendTestNotification(),
  playSoundCue: (cue) => previewBridge.playSoundCue(cue),
  previewBackgroundSound: (sound) => previewBridge.previewBackgroundSound(sound),
  updateCalendarSubcalendars: (id, subs, href) =>
    previewBridge.updateCalendarSubcalendars(id, subs, href),
  takeRecoveryReport: () => previewBridge.takeRecoveryReport(),
  listTasks: () => previewBridge.listTasks(),
  saveTask: (p) => previewBridge.saveTask(p),
  setTaskStatus: (id, status) => previewBridge.setTaskStatus(id, status),
  deleteTask: (id) => previewBridge.deleteTask(id),
  listWebhooks: () => previewBridge.listWebhooks(),
  saveWebhook: (p) => previewBridge.saveWebhook(p),
  deleteWebhook: (id) => previewBridge.deleteWebhook(id),
  testWebhook: (id) => previewBridge.testWebhook(id),
  getBlockerStatus: () => previewBridge.getBlockerStatus(),
  getExtensionBridgeStatus: () => previewBridge.getExtensionBridgeStatus(),
  rotateExtensionBridgeToken: () => previewBridge.rotateExtensionBridgeToken(),
  onExtensionDataChanged: async () => () => {},
  subscribeUpcomingReminder: async (cb) =>
    previewBridge.subscribeUpcomingReminder(cb),
  listAgendaItems: (agendaDate) => previewBridge.listAgendaItems(agendaDate),
  captureAgendaItem: (p) => previewBridge.captureAgendaItem(p),
  updateAgendaItem: (p) => previewBridge.updateAgendaItem(p),
  snoozeAgendaItem: (id, nextDate) =>
    previewBridge.snoozeAgendaItem(id, nextDate),
  dismissAgendaItem: (id) => previewBridge.dismissAgendaItem(id),
  deleteAgendaItem: (id) => previewBridge.deleteAgendaItem(id),
  promoteAgendaItemToTask: (p) => previewBridge.promoteAgendaItemToTask(p),
  promoteAgendaItemToEvent: (p) => previewBridge.promoteAgendaItemToEvent(p),
  listAgendaEvents: (s, e) => previewBridge.listAgendaEvents(s, e),
  saveAgendaEvent: (p) => previewBridge.saveAgendaEvent(p),
  deleteAgendaEvent: (id) => previewBridge.deleteAgendaEvent(id),
  rescheduleAgendaEvent: (p) => previewBridge.rescheduleAgendaEvent(p),
  restoreAgendaEvent: (id) => previewBridge.restoreAgendaEvent(id),
  pinTaskForDate: (id, date) => previewBridge.pinTaskForDate(id, date),
  dailyTimeBudget: (agendaDate, dayStartMs, dayEndMs) =>
    previewBridge.dailyTimeBudget(agendaDate, dayStartMs, dayEndMs),
  snoozeEventReminder: (source, key, offset, scheduledFor, snoozeMins) =>
    previewBridge.snoozeEventReminder(
      source,
      key,
      offset,
      scheduledFor,
      snoozeMins,
    ),
  dismissEventReminder: (source, key, offset, scheduledFor) =>
    previewBridge.dismissEventReminder(source, key, offset, scheduledFor),
  previewPlanImport: (p) => previewBridge.previewPlanImport(p),
  executePlanImport: (p) => previewBridge.executePlanImport(p),
  listPlanImports: (limit) => previewBridge.listPlanImports(limit),
  undoPlanImport: (id) => previewBridge.undoPlanImport(id),
  exportPlanPpf: (p) => previewBridge.exportPlanPpf(p),
  listPlanTemplates: () => previewBridge.listPlanTemplates(),
  savePlanTemplate: (p) => previewBridge.savePlanTemplate(p),
  deletePlanTemplate: (id) => previewBridge.deletePlanTemplate(id),
  getPpfAiPrompt: (todayIso, timezone) =>
    previewBridge.getPpfAiPrompt(todayIso, timezone),
  subscribeIdleDetected: async (cb) => previewBridge.subscribeIdleDetected(cb),
  getPendingIdle: () => previewBridge.getPendingIdle(),
  resolveIdle: (idleMs, resolution) =>
    previewBridge.resolveIdle(idleMs, resolution),
  listBackups: () => previewBridge.listBackups(),
  createBackupNow: () => previewBridge.createBackupNow(),
  exportBackupToPath: (dest) => previewBridge.exportBackupToPath(dest),
  restoreBackup: (backupPath) => previewBridge.restoreBackup(backupPath),
  getMcpStatus: () => previewBridge.getMcpStatus(),
  onMcpDataChanged: async (cb) => previewBridge.onMcpDataChanged(cb),
  getSyncStatus: () => previewBridge.getSyncStatus(),
  saveSyncConfig: (p) => previewBridge.saveSyncConfig(p),
  pairSyncServer: (p) => previewBridge.pairSyncServer(p),
  syncNow: () => previewBridge.syncNow(),
  onSyncDataChanged: async (cb) => previewBridge.onSyncDataChanged(cb),
  getLiveSyncStatus: () => previewBridge.getLiveSyncStatus(),
  onLiveSyncConflict: async (cb) => previewBridge.onLiveSyncConflict(cb),
  resolveLiveSyncConflict: (acceptRemote) =>
    previewBridge.resolveLiveSyncConflict(acceptRemote),
  generateP2pPairCode: (hostOverride) =>
    previewBridge.generateP2pPairCode(hostOverride),
  pairP2pPeer: (pairUri) => previewBridge.pairP2pPeer(pairUri),
  removeP2pPeer: (peerId) => previewBridge.removeP2pPeer(peerId),
  discoverP2pPeers: () => previewBridge.discoverP2pPeers(),
  openExternalUrl: async (url) => {
    if (typeof window !== "undefined") {
      window.open(url, "_blank", "noopener,noreferrer");
    }
  },
  checkForUpdates: () => previewBridge.checkForUpdates(),
  installAvailableUpdate: () => previewBridge.installAvailableUpdate(),
  onUpdaterProgress: async () => () => {},
};

export function createPomodorumApi(): PomodorumApi {
  if (isTauriRuntime()) {
    return tauriApi;
  }
  if (isWebServerRuntime()) {
    return webApi;
  }
  return previewApi;
}

export const pomodorumApi: PomodorumApi = createPomodorumApi();
