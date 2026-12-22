export type TimerPhase =
  | "idle"
  | "breathing"
  | "focusing"
  | "paused"
  | "focus_overflow"
  | "reflecting"
  | "on_break"
  | "break_overflow";

export type BreakKind = "short" | "long";
export type SessionKind = "focus" | "short_break" | "long_break";
export type SessionStatus = "active" | "completed" | "abandoned";
export type FocusRating = "focused" | "neutral" | "distracted";
export type BackgroundSound = "none" | "ticking" | "brown_noise" | "rain";
export type BlockRuleType = "website" | "app";

export interface BlockPack {
  id: string;
  name_es: string;
  name_en: string;
  description_es: string;
  description_en: string;
  domains: string[];
}

export interface DiscoveredApp {
  display_name: string;
  process_name: string;
  identifier: string;
  is_running: boolean;
}

export type Mood =
  | "energized"
  | "focused"
  | "neutral"
  | "tired"
  | "distracted";

export type ThemeMode = "system" | "light" | "dark";
export type UiLanguage = "es" | "en";
export type CalendarProviderKind =
  | "ics_feed"
  | "cal_dav"
  | "system_native"
  | "google"
  | "microsoft";

export type TaskStatus = "todo" | "in_progress" | "done" | "archived";
export type TaskPriority = "low" | "medium" | "high";

export interface TimerSnapshot {
  phase: TimerPhase;
  session_id: string | null;
  category_id: string | null;
  task_id?: string | null;
  intention: string;
  notes: string;
  remaining_ms: number;
  overtime_ms: number;
  planned_duration_ms: number;
  breathing_duration_ms?: number | null;
  started_at_utc_ms: number | null;
  formatted_remaining: string;
  suggested_break: BreakKind | null;
  active_break_kind: BreakKind | null;
  completed_focus_count: number;
  paused_total_ms?: number;
  live_source_device?: string | null;
}

export interface Category {
  id: string;
  name: string;
  color_hex: string;
  default_duration_mins: number;
  sort_order: number;
  created_at_ms: number;
  updated_at_ms: number;
  deleted_at_ms: number | null;
}

export interface Session {
  id: string;
  kind: SessionKind;
  category_id: string | null;
  task_id?: string | null;
  intention: string;
  notes: string;
  focus_rating: FocusRating | null;
  planned_duration_ms: number;
  actual_duration_ms: number;
  paused_duration_ms: number;
  status: SessionStatus;
  started_at_ms: number;
  ended_at_ms: number | null;
  updated_at_ms: number;
  deleted_at_ms: number | null;
}

export interface SessionHistoryItem {
  session: Session;
  category_name: string | null;
  category_color_hex: string | null;
  task_title?: string | null;
}

export type RecurrenceRule =
  | { kind: "daily" }
  | { kind: "weekdays" }
  | { kind: "weekly"; days: number[] };

export interface Task {
  id: string;
  title: string;
  description: string;
  category_id: string | null;
  status: TaskStatus;
  priority: TaskPriority;
  estimated_mins: number | null;
  due_at_ms: number | null;
  pinned_for_date?: string | null;
  recurrence_rule?: RecurrenceRule | null;
  source_plan_id?: string | null;
  external_key?: string | null;
  sort_order: number;
  completed_at_ms: number | null;
  created_at_ms: number;
  updated_at_ms: number;
  deleted_at_ms: number | null;
}

export interface TaskWithStats {
  task: Task;
  category_name: string | null;
  category_color_hex: string | null;
  actual_focus_ms: number;
  session_count: number;
}

export interface TaskTimeStats {
  task_id: string;
  title: string;
  status: TaskStatus;
  priority: TaskPriority;
  category_id: string | null;
  category_name: string | null;
  category_color_hex: string | null;
  estimated_mins: number | null;
  actual_focus_ms: number;
  session_count: number;
  completed_at_ms: number | null;
}

export interface SaveTaskPayload {
  id: string | null;
  title: string;
  description: string;
  category_id: string | null;
  status: TaskStatus | null;
  priority: TaskPriority | null;
  estimated_mins: number | null;
  due_at_ms: number | null;
  pinned_for_date?: string | null;
  recurrence_rule?: RecurrenceRule | null;
}

export interface IntentionSuggestion {
  intention: string;
  category_id: string | null;
  last_used_at_ms: number;
}

export interface BlockRule {
  id: string;
  rule_type: BlockRuleType;
  pattern: string;
  enabled: boolean;
  category_id: string | null;
  created_at_ms: number;
  updated_at_ms: number;
  deleted_at_ms: number | null;
}

export interface Preferences {
  focus_duration_mins: number;
  short_break_mins: number;
  long_break_mins: number;
  sessions_before_long_break: number;
  daily_goal_sessions: number;
  snap_interval_mins: number;
  breathing_enabled: boolean;
  breathing_duration_secs: number;
  overflow_enabled: boolean;
  auto_start_break: boolean;
  ask_for_reflection: boolean;
  ending_soon_enabled: boolean;
  ending_soon_mins: number;
  presence_interval_mins: number;
  sound_enabled: boolean;
  sound_volume: number;
  background_sound: BackgroundSound;
  theme: ThemeMode;
  language: UiLanguage;
  calendar_auto_export_focus: boolean;
  calendar_export_include_notes: boolean;
  calendar_export_include_breaks: boolean;
  calendar_refresh_interval_mins: number;
  blocker_enabled?: boolean;
  dnd_enabled?: boolean;
  native_audio_enabled?: boolean;
  event_reminders_enabled?: boolean;
  default_event_reminder_mins?: number[];
  event_reminders_during_focus?: EventReminderFocusPolicy;
  workday_duration_mins?: number;
  idle_detection_enabled?: boolean;
  idle_threshold_mins?: number;
  backup_retention_days?: number;
  mcp_enabled?: boolean;
  mcp_allow_timer_control?: boolean;
  mcp_allow_destructive_actions?: boolean;
  updated_at_ms: number;
}

export interface McpActivityEntry {
  timestamp_ms: number;
  tool_name: string;
  ok: boolean;
  error: string | null;
  duration_ms: number;
}

export interface McpStatus {
  bridge_active: boolean;
  bridge_port: number | null;
  binary_detected: boolean;
  data_dir: string;
  recommended_config_json: string;
  recent_activity: McpActivityEntry[];
}

export interface TodaySummary {
  completed_focus_sessions: number;
  total_focus_ms: number;
  abandoned_sessions: number;
  focused_count: number;
  neutral_count: number;
  distracted_count: number;
}

export interface DayBucket {
  day_start_utc_ms: number;
  focus_ms: number;
  break_ms: number;
  session_count: number;
}

export interface CategoryBreakdown {
  category_id: string | null;
  category_name: string;
  color_hex: string;
  focus_ms: number;
  session_count: number;
}

export interface AnalyticsReport {
  total_focus_ms: number;
  total_break_ms: number;
  completed_focus_sessions: number;
  avg_focus_per_day_ms: number;
  most_focused_slot: string | null;
  focused_count: number;
  neutral_count: number;
  distracted_count: number;
  daily_buckets: DayBucket[];
  category_breakdown: CategoryBreakdown[];
  task_breakdown?: TaskTimeStats[];
  sessions: SessionHistoryItem[];
}

export interface PlatformCapabilities {
  tray_text: boolean;
  floating_mini_timer: boolean;
  global_shortcuts: boolean;
  web_blocker: boolean;
  app_blocker: boolean;
  system_dnd: boolean;
  native_notifications: boolean;
  haptics: boolean;
  system_calendar_read: boolean;
  system_calendar_write: boolean;
  idle_detection?: boolean;
  prefer_native_audio?: boolean;
  url_scheme?: boolean;
}

export type SoundCue =
  | "session_start"
  | "session_complete"
  | "break_complete"
  | "distraction_blocked";

export type IdleResolution =
  | "keep_as_focus"
  | "deduct_as_pause"
  | "discard_idle_time";

export interface IdleDetectedEvent {
  session_id: string;
  idle_ms: number;
  detected_at_ms: number;
}

export interface BackupInfo {
  filename: string;
  path: string;
  size_bytes: number;
  created_at_ms: number;
}

export interface BackupRestoreReport {
  restored_from: string;
  safety_backup_path: string | null;
  integrity_ok: boolean;
}

export interface CalendarSubcalendar {
  href: string;
  display_name: string;
  color_hex: string;
  enabled: boolean;
}

export interface CalendarAccount {
  id: string;
  provider: CalendarProviderKind;
  display_name: string;
  endpoint_url: string;
  calendar_href: string | null;
  username: string | null;
  color_hex: string;
  read_enabled: boolean;
  write_target: boolean;
  subcalendars?: CalendarSubcalendar[];
  sync_cursor: string | null;
  last_synced_at_ms: number | null;
  last_error: string | null;
  created_at_ms: number;
  updated_at_ms: number;
  deleted_at_ms: number | null;
}

export interface RecoveryReport {
  resumed_session_id: string | null;
  finalized_expired_count: number;
  abandoned_stale_count: number;
}

export interface ExternalCalendarEvent {
  id: string;
  account_id: string;
  external_uid: string;
  title: string;
  description: string;
  location: string;
  meeting_url: string | null;
  starts_at_ms: number;
  ends_at_ms: number;
  all_day: boolean;
  color_hex: string;
  calendar_name: string;
  is_pomodorum_export: boolean;
  updated_at_ms: number;
}

export interface CalendarSyncSummary {
  synced_accounts: number;
  imported_events: number;
  exported_sessions: number;
  errors: string[];
}

export interface SaveCalendarAccountPayload {
  id: string | null;
  provider: CalendarProviderKind;
  display_name: string;
  endpoint_url: string;
  calendar_href: string | null;
  username: string | null;
  secret: string | null;
  color_hex: string;
  read_enabled: boolean;
  write_target: boolean;
}

export interface SystemCalendarInfo {
  id: string;
  name: string;
  color_hex: string;
  writable: boolean;
  source_hint: string;
}

export interface StartFocusPayload {
  category_id: string | null;
  task_id?: string | null;
  intention: string;
  notes?: string;
  duration_mins_override: number | null;
  skip_breathing: boolean;
}

export interface UpdateSessionPayload {
  session_id: string;
  category_id: string | null;
  task_id?: string | null;
  intention: string;
  notes: string;
  rating: FocusRating | null;
  started_at_ms?: number;
  ended_at_ms?: number;
  paused_duration_ms?: number;
}

export interface RescheduleSessionPayload {
  session_id: string;
  started_at_ms: number;
  ended_at_ms: number;
  paused_duration_ms?: number;
}

export interface DuplicateSessionPayload {
  session_id: string;
  started_at_ms?: number;
}

export interface SplitSessionPayload {
  session_id: string;
  split_at_ms: number;
}

export interface SplitSessionResult {
  first: Session;
  second: Session;
}

export interface MergeSessionsPayload {
  primary_session_id: string;
  secondary_session_id: string;
}

export interface SaveReflectionPayload {
  session_id: string;
  focus_score: number | null;
  mood: Mood | null;
  rating: FocusRating | null;
  notes: string;
  start_break: boolean;
  complete_task?: boolean;
}

export interface LogManualSessionPayload {
  category_id: string | null;
  task_id?: string | null;
  intention: string;
  notes: string;
  started_at_ms: number;
  duration_mins: number;
  rating: FocusRating | null;
}

export interface BlockerStatus {
  active: boolean;
  hosts_writable: boolean;
  dnd_available: boolean;
  native_audio_available: boolean;
  blocked_websites_count: number;
  blocked_apps_count: number;
  last_error: string | null;
  active_category_id?: string | null;
  watcher_active?: boolean;
}

export interface ExtensionBridgeStatus {
  running: boolean;
  port: number | null;
  token: string | null;
  pairing_uri: string | null;
  last_heartbeat_ms: number | null;
}

export type WebhookFormat =
  | "generic_json"
  | "slack"
  | "discord"
  | "home_assistant";

export type WebhookEventKind =
  | "session_started"
  | "session_completed"
  | "session_abandoned"
  | "break_started"
  | "break_completed";

export interface WebhookEndpoint {
  id: string;
  name: string;
  url: string;
  format: WebhookFormat;
  events: WebhookEventKind[];
  enabled: boolean;
  last_status_code: number | null;
  last_error: string | null;
  last_triggered_at_ms: number | null;
  created_at_ms: number;
  updated_at_ms: number;
  deleted_at_ms: number | null;
}

export interface SaveWebhookPayload {
  id: string | null;
  name: string;
  url: string;
  format: WebhookFormat;
  events: WebhookEventKind[];
  enabled: boolean;
  secret: string | null;
}

export interface WebhookDeliveryResult {
  status_code: number | null;
  ok: boolean;
  error: string | null;
}

export type AgendaItemKind = "task_draft" | "event_draft" | "note";
export type AgendaTriageStatus =
  | "pending"
  | "promoted_to_task"
  | "promoted_to_event"
  | "snoozed"
  | "dismissed";

export interface AgendaItem {
  id: string;
  agenda_date: string;
  raw_text: string;
  notes: string;
  kind: AgendaItemKind;
  triage_status: AgendaTriageStatus;
  promoted_task_id: string | null;
  promoted_event_id: string | null;
  source_plan_id?: string | null;
  external_key?: string | null;
  captured_at_ms: number;
  updated_at_ms: number;
  deleted_at_ms: number | null;
}

export interface AgendaEvent {
  id: string;
  title: string;
  description: string;
  location: string;
  meeting_url: string | null;
  category_id: string | null;
  linked_task_id: string | null;
  starts_at_ms: number;
  ends_at_ms: number;
  all_day: boolean;
  color_hex: string;
  reminder_offsets_mins: number[] | null;
  source_plan_id?: string | null;
  external_key?: string | null;
  created_at_ms: number;
  updated_at_ms: number;
  deleted_at_ms: number | null;
}

export type EventReminderSource = "agenda" | "external";
export type EventReminderFocusPolicy =
  | "banner_only"
  | "os_notification"
  | "muted";

export interface UpcomingEventReminder {
  event_source: EventReminderSource;
  event_key: string;
  title: string;
  location: string;
  meeting_url: string | null;
  category_id: string | null;
  linked_task_id: string | null;
  starts_at_ms: number;
  ends_at_ms: number;
  offset_mins: number;
  minutes_until_start: number;
  color_hex: string;
  silent_during_focus: boolean;
}

export interface TimeBudgetSummary {
  agenda_date: string;
  workday_mins: number;
  scheduled_events_mins: number;
  available_focus_mins: number;
  planned_tasks_mins: number;
  overload_mins: number;
  pinned_task_count: number;
}

export interface CaptureAgendaItemPayload {
  agenda_date: string;
  raw_text: string;
  notes: string;
  kind: AgendaItemKind;
}

export interface UpdateAgendaItemPayload {
  id: string;
  agenda_date: string;
  raw_text: string;
  notes: string;
  kind: AgendaItemKind;
}

export interface PromoteAgendaToTaskPayload {
  item_id: string;
  category_id: string | null;
  priority: TaskPriority | null;
  estimated_mins: number | null;
  due_at_ms: number | null;
  pinned_for_date?: string | null;
  recurrence_rule?: RecurrenceRule | null;
}

export interface PromoteAgendaToEventPayload {
  item_id: string;
  title: string | null;
  description: string;
  location: string;
  meeting_url: string | null;
  category_id: string | null;
  linked_task_id: string | null;
  starts_at_ms: number;
  ends_at_ms: number;
  all_day: boolean;
  color_hex: string;
  reminder_offsets_mins?: number[] | null;
}

export interface SaveAgendaEventPayload {
  id: string | null;
  title: string;
  description: string;
  location: string;
  meeting_url: string | null;
  category_id: string | null;
  linked_task_id: string | null;
  starts_at_ms: number;
  ends_at_ms: number;
  all_day: boolean;
  color_hex: string;
  reminder_offsets_mins?: number[] | null;
}

export interface RescheduleAgendaEventPayload {
  id: string;
  starts_at_ms: number;
  ends_at_ms: number;
}

export interface AgendaTaskPromotionResult {
  item: AgendaItem;
  task: Task;
}

export interface AgendaEventPromotionResult {
  item: AgendaItem;
  event: AgendaEvent;
}

export type ImportConflictPolicy = "skip" | "update" | "duplicate";
export type PpfIssueSeverity = "error" | "warning";
export type PpfTaskDestination = "todo" | "agenda_inbox";
export type PpfItemAction = "create" | "update" | "skip" | "duplicate";

export interface PpfValidationIssue {
  path: string;
  message: string;
  severity: PpfIssueSeverity;
}

export interface PpfPreviewCategory {
  name: string;
  color_hex: string;
  default_duration_mins: number;
  action: PpfItemAction;
}

export interface PpfPreviewTask {
  index: number;
  external_key: string | null;
  title: string;
  category_name: string | null;
  priority: TaskPriority;
  estimated_mins: number | null;
  target_date: string | null;
  destination: PpfTaskDestination;
  recurrence_rule: RecurrenceRule | null;
  action: PpfItemAction;
}

export interface PpfPreviewEvent {
  index: number;
  external_key: string | null;
  title: string;
  category_name: string | null;
  starts_at_ms: number;
  ends_at_ms: number;
  all_day: boolean;
  date_iso: string;
  linked_task_key: string | null;
  action: PpfItemAction;
}

export interface PpfDayBudgetPreview {
  agenda_date: string;
  before: TimeBudgetSummary;
  after: TimeBudgetSummary;
}

export interface PpfPreview {
  valid: boolean;
  plan_id: string | null;
  title: string;
  description: string;
  resolved_anchor_date: string;
  resolved_timezone: string;
  can_import: boolean;
  issues: PpfValidationIssue[];
  categories: PpfPreviewCategory[];
  tasks: PpfPreviewTask[];
  events: PpfPreviewEvent[];
  day_budgets: PpfDayBudgetPreview[];
  total_estimated_task_mins: number;
  total_event_mins: number;
}

export interface PlanImportSummary {
  categories_created: number;
  tasks_created: number;
  tasks_updated: number;
  agenda_items_created: number;
  events_created: number;
  events_updated: number;
  skipped_count: number;
}

export interface PlanImportRecord {
  id: string;
  plan_key: string | null;
  title: string;
  anchor_date: string | null;
  summary: PlanImportSummary;
  imported_at_ms: number;
  undone_at_ms: number | null;
}

export interface PlanTemplate {
  id: string;
  name: string;
  description: string;
  ppf_json: string;
  created_at_ms: number;
  updated_at_ms: number;
  deleted_at_ms: number | null;
}

export interface PreviewPlanImportPayload {
  raw_json: string;
  anchor_date_override?: string | null;
  conflict_policy: ImportConflictPolicy;
  default_timezone?: string | null;
  excluded_task_indices?: number[];
  excluded_event_indices?: number[];
  create_missing_categories?: boolean;
}

export interface ExecutePlanImportPayload {
  raw_json: string;
  anchor_date_override?: string | null;
  conflict_policy: ImportConflictPolicy;
  default_timezone?: string | null;
  excluded_task_indices?: number[];
  excluded_event_indices?: number[];
  create_missing_categories?: boolean;
}

export interface ExportPlanPayload {
  title: string;
  anchor_date: string;
  start_ms: number;
  end_ms: number;
  timezone: string;
  include_tasks?: boolean;
  include_agenda_items?: boolean;
  include_events?: boolean;
  relative_dates?: boolean;
}

export interface SavePlanTemplatePayload {
  id: string | null;
  name: string;
  description: string;
  ppf_json: string;
}

export type SyncTransportKind = "disabled" | "folder" | "http_server" | "p2p";

export interface PairedPeer {
  peer_id: string;
  name: string;
  address: string;
  last_seen_ms: number | null;
  created_at_ms: number;
  updated_at_ms: number;
}

export interface SyncStatusSnapshot {
  device_id: string;
  device_name: string;
  mode: SyncTransportKind;
  folder_path: string | null;
  server_url: string | null;
  fallback_server_url: string | null;
  e2ee_enabled: boolean;
  has_e2ee_passphrase: boolean;
  has_server_token: boolean;
  auto_sync_enabled: boolean;
  sync_interval_secs: number;
  p2p_port: number;
  p2p_listening_port: number | null;
  live_session_sync_enabled: boolean;
  live_sync_apply_blocker: boolean;
  live_sync_mute_remote_audio: boolean;
  pending_outbox_count: number;
  last_sync_at_ms: number | null;
  last_error: string | null;
  paired_peers: PairedPeer[];
}

export interface P2pPairCodeInfo {
  uri: string;
  host: string;
  port: number;
  device_id: string;
  device_name: string;
  e2ee_enabled: boolean;
}

export interface DiscoveredLanPeer {
  device_id: string;
  device_name: string;
  host: string;
  port: number;
  e2ee_enabled: boolean;
}

export interface SaveSyncConfigPayload {
  device_name: string;
  mode: SyncTransportKind;
  folder_path: string | null;
  server_url: string | null;
  fallback_server_url: string | null;
  e2ee_enabled: boolean;
  e2ee_passphrase: string | null;
  auto_sync_enabled: boolean;
  sync_interval_secs: number;
  p2p_port: number;
  live_session_sync_enabled?: boolean;
  live_sync_apply_blocker?: boolean;
  live_sync_mute_remote_audio?: boolean;
}

export interface LiveSyncConflictPayload {
  remote_session_id: string | null;
  owner_device_name: string;
  phase: string;
  intention: string;
  remaining_ms: number;
}

export type LiveSyncConnectionState =
  | "disabled"
  | "unpaired"
  | "connecting"
  | "connected"
  | "disconnected";

export interface LiveSyncStatus {
  state: LiveSyncConnectionState;
  active_url: string | null;
  last_event_at_ms: number | null;
  last_error: string | null;
  revision: number;
}

export interface PairSyncServerPayload {
  server_url: string;
  fallback_server_url?: string | null;
  pairing_secret: string | null;
  device_name: string | null;
}

export interface SyncRunReport {
  mode: SyncTransportKind;
  pushed_ops: number;
  pulled_batches: number;
  applied: number;
  skipped_duplicate: number;
  skipped_stale: number;
  bootstrapped: boolean;
  compacted: boolean;
  synced_at_ms: number;
}

export interface AppUpdateInfo {
  current_version: string;
  available: boolean;
  latest_version: string | null;
  release_notes: string | null;
  published_at: string | null;
  release_url: string;
  can_install_in_app: boolean;
  unsupported_reason: string | null;
}

export interface UpdaterProgressEvent {
  downloaded_bytes: number;
  total_bytes: number | null;
}

export const CATEGORY_SWATCHES = [
  "#DF4848",
  "#E5953C",
  "#3DA68A",
  "#5B6EE1",
  "#9B5DE5",
  "#E06D94",
  "#3A9BDC",
  "#78B833",
] as const;
