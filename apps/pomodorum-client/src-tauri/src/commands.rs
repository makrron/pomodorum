use std::sync::Arc;

use pomodorum_app::{
    AgendaEventPromotionResult, AgendaTaskPromotionResult, AppService, CaptureAgendaItemCommand,
    DuplicateSessionCommand, ExecutePlanImportCommand, ExportPlanCommand, LogManualSessionCommand,
    MergeSessionsCommand, PreviewPlanImportCommand, PromoteAgendaToEventCommand,
    PromoteAgendaToTaskCommand, RecoveryReport, RescheduleAgendaEventCommand,
    RescheduleSessionCommand, SaveAgendaEventCommand, SaveCalendarAccountCommand,
    SavePlanTemplateCommand, SaveReflectionCommand, SaveTaskCommand, SaveWebhookCommand,
    SplitSessionCommand, SplitSessionResult, StartFocusCommand, TimerSnapshot,
    UpdateAgendaItemCommand, UpdateSessionCommand,
};
use pomodorum_domain::{
    AgendaEvent, AgendaEventId, AgendaItem, AgendaItemId, AnalyticsReport, BackgroundSound,
    BackupInfo, BackupRestoreReport, BlockPack, BlockRule, BlockRuleId, BlockRuleType,
    BlockerStatus, CalendarAccount, CalendarAccountId, CalendarSubcalendar, CalendarSyncSummary,
    Category, CategoryId, DiscoveredApp, EventReminderSource, ExtensionBridgeStatus,
    ExternalCalendarEvent, IdleDetectedEvent, IdleResolution, IntentionSuggestion, PlanImportId,
    PlanImportRecord, PlanTemplate, PlanTemplateId, PlatformCapabilities, PpfPreview, Preferences,
    Session, SessionHistoryItem, SessionId, SoundCue, SystemCalendarInfo, Task, TaskId, TaskStatus,
    TaskWithStats, TimeBudgetSummary, TodaySummary, WebhookDeliveryResult, WebhookEndpoint,
    WebhookId,
};
use tauri::{Emitter, State};
use uuid::Uuid;

use crate::dto::IpcError;
use crate::platform::TauriPlatformAdapter;

#[tauri::command]
pub async fn get_timer_snapshot(
    service: State<'_, Arc<AppService>>,
) -> Result<TimerSnapshot, IpcError> {
    Ok(service.snapshot().await)
}

#[tauri::command]
pub async fn start_focus(
    service: State<'_, Arc<AppService>>,
    cmd: StartFocusCommand,
) -> Result<TimerSnapshot, IpcError> {
    service.start_focus(cmd).await.map_err(Into::into)
}

#[tauri::command]
pub async fn start_break(
    service: State<'_, Arc<AppService>>,
    duration_mins: Option<u16>,
) -> Result<TimerSnapshot, IpcError> {
    service.start_break(duration_mins).await.map_err(Into::into)
}

#[tauri::command]
pub async fn skip_breathing(
    service: State<'_, Arc<AppService>>,
) -> Result<TimerSnapshot, IpcError> {
    service.skip_breathing().await.map_err(Into::into)
}

#[tauri::command]
pub async fn pause_session(service: State<'_, Arc<AppService>>) -> Result<TimerSnapshot, IpcError> {
    service.pause().await.map_err(Into::into)
}

#[tauri::command]
pub async fn resume_session(
    service: State<'_, Arc<AppService>>,
) -> Result<TimerSnapshot, IpcError> {
    service.resume().await.map_err(Into::into)
}

#[tauri::command]
pub async fn extend_session(
    service: State<'_, Arc<AppService>>,
    extra_mins: u16,
) -> Result<TimerSnapshot, IpcError> {
    service.extend(extra_mins).await.map_err(Into::into)
}

#[tauri::command]
pub async fn adjust_duration(
    service: State<'_, Arc<AppService>>,
    delta_mins: i16,
) -> Result<TimerSnapshot, IpcError> {
    service
        .adjust_duration(delta_mins)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn update_active_notes(
    service: State<'_, Arc<AppService>>,
    notes: String,
) -> Result<TimerSnapshot, IpcError> {
    service.update_active_notes(notes).await.map_err(Into::into)
}

#[tauri::command]
pub async fn update_active_details(
    service: State<'_, Arc<AppService>>,
    category_id: Option<String>,
    task_id: Option<String>,
    intention: String,
) -> Result<TimerSnapshot, IpcError> {
    let parsed_cat = category_id
        .map(|raw| Uuid::parse_str(&raw).map(CategoryId))
        .transpose()
        .map_err(|e| IpcError::from(e.to_string()))?;
    let parsed_task = task_id
        .map(|raw| Uuid::parse_str(&raw).map(TaskId))
        .transpose()
        .map_err(|e| IpcError::from(e.to_string()))?;
    service
        .update_active_details(parsed_cat, parsed_task, intention)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn complete_early(
    service: State<'_, Arc<AppService>>,
) -> Result<TimerSnapshot, IpcError> {
    service.complete_early().await.map_err(Into::into)
}

#[tauri::command]
pub async fn abandon_session(
    service: State<'_, Arc<AppService>>,
) -> Result<TimerSnapshot, IpcError> {
    service.abandon().await.map_err(Into::into)
}

#[tauri::command]
pub async fn take_break_from_overflow(
    service: State<'_, Arc<AppService>>,
) -> Result<TimerSnapshot, IpcError> {
    service.take_break_from_overflow().await.map_err(Into::into)
}

#[tauri::command]
pub async fn finish_session(
    service: State<'_, Arc<AppService>>,
    skip_reflection: bool,
) -> Result<TimerSnapshot, IpcError> {
    service
        .finish_session(skip_reflection)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn save_reflection(
    service: State<'_, Arc<AppService>>,
    cmd: SaveReflectionCommand,
) -> Result<TimerSnapshot, IpcError> {
    service.save_reflection(cmd).await.map_err(Into::into)
}

#[tauri::command]
pub async fn skip_break(service: State<'_, Arc<AppService>>) -> Result<TimerSnapshot, IpcError> {
    service.skip_break().await.map_err(Into::into)
}

#[tauri::command]
pub async fn log_manual_session(
    service: State<'_, Arc<AppService>>,
    cmd: LogManualSessionCommand,
) -> Result<Session, IpcError> {
    service.log_manual_session(cmd).await.map_err(Into::into)
}

#[tauri::command]
pub async fn update_session(
    service: State<'_, Arc<AppService>>,
    cmd: UpdateSessionCommand,
) -> Result<(), IpcError> {
    service.update_session(cmd).await.map_err(Into::into)
}

#[tauri::command]
pub async fn reschedule_session(
    service: State<'_, Arc<AppService>>,
    cmd: RescheduleSessionCommand,
) -> Result<Session, IpcError> {
    service.reschedule_session(cmd).await.map_err(Into::into)
}

#[tauri::command]
pub async fn restore_session(
    service: State<'_, Arc<AppService>>,
    id: String,
) -> Result<Session, IpcError> {
    let parsed = Uuid::parse_str(&id).map_err(|e| IpcError::from(e.to_string()))?;
    service
        .restore_session(SessionId(parsed))
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn duplicate_session(
    service: State<'_, Arc<AppService>>,
    cmd: DuplicateSessionCommand,
) -> Result<Session, IpcError> {
    service.duplicate_session(cmd).await.map_err(Into::into)
}

#[tauri::command]
pub async fn split_session(
    service: State<'_, Arc<AppService>>,
    cmd: SplitSessionCommand,
) -> Result<SplitSessionResult, IpcError> {
    service.split_session(cmd).await.map_err(Into::into)
}

#[tauri::command]
pub async fn merge_sessions(
    service: State<'_, Arc<AppService>>,
    cmd: MergeSessionsCommand,
) -> Result<Session, IpcError> {
    service.merge_sessions(cmd).await.map_err(Into::into)
}

#[tauri::command]
pub async fn delete_session(
    service: State<'_, Arc<AppService>>,
    id: String,
) -> Result<(), IpcError> {
    let parsed = Uuid::parse_str(&id).map_err(|e| IpcError::from(e.to_string()))?;
    service
        .delete_session(SessionId(parsed))
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn list_categories(
    service: State<'_, Arc<AppService>>,
) -> Result<Vec<Category>, IpcError> {
    service.list_categories().await.map_err(Into::into)
}

#[tauri::command]
pub async fn create_category(
    service: State<'_, Arc<AppService>>,
    name: String,
    color_hex: String,
    default_duration_mins: u16,
) -> Result<Category, IpcError> {
    service
        .create_category(name, color_hex, default_duration_mins)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn update_category(
    service: State<'_, Arc<AppService>>,
    id: String,
    name: String,
    color_hex: String,
    default_duration_mins: u16,
) -> Result<Category, IpcError> {
    let parsed = Uuid::parse_str(&id).map_err(|e| IpcError::from(e.to_string()))?;
    service
        .update_category(CategoryId(parsed), name, color_hex, default_duration_mins)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn archive_category(
    service: State<'_, Arc<AppService>>,
    id: String,
) -> Result<(), IpcError> {
    let parsed = Uuid::parse_str(&id).map_err(|e| IpcError::from(e.to_string()))?;
    service
        .archive_category(CategoryId(parsed))
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn list_block_rules(
    service: State<'_, Arc<AppService>>,
) -> Result<Vec<BlockRule>, IpcError> {
    service.list_block_rules().await.map_err(Into::into)
}

#[tauri::command]
pub async fn upsert_block_rule(
    service: State<'_, Arc<AppService>>,
    id: Option<String>,
    rule_type: BlockRuleType,
    pattern: String,
    enabled: bool,
    category_id: Option<String>,
) -> Result<BlockRule, IpcError> {
    let parsed_id = id
        .map(|raw| Uuid::parse_str(&raw).map(BlockRuleId))
        .transpose()
        .map_err(|e| IpcError::from(e.to_string()))?;
    let parsed_cat = category_id
        .map(|raw| Uuid::parse_str(&raw).map(CategoryId))
        .transpose()
        .map_err(|e| IpcError::from(e.to_string()))?;
    service
        .upsert_block_rule(parsed_id, rule_type, pattern, enabled, parsed_cat)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn delete_block_rule(
    service: State<'_, Arc<AppService>>,
    id: String,
) -> Result<(), IpcError> {
    let parsed = Uuid::parse_str(&id).map_err(|e| IpcError::from(e.to_string()))?;
    service
        .delete_block_rule(BlockRuleId(parsed))
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn get_preferences(service: State<'_, Arc<AppService>>) -> Result<Preferences, IpcError> {
    service.get_preferences().await.map_err(Into::into)
}

#[tauri::command]
pub async fn update_preferences(
    app: tauri::AppHandle,
    service: State<'_, Arc<AppService>>,
    platform: State<'_, Arc<TauriPlatformAdapter>>,
    prefs: Preferences,
) -> Result<Preferences, IpcError> {
    let updated = service.update_preferences(prefs).await?;
    platform.set_language(updated.language);
    crate::platform::apply_window_theme(&app, updated.theme);
    let _ = app.emit("preferences:updated", &updated);
    Ok(updated)
}

#[tauri::command]
pub async fn today_summary(service: State<'_, Arc<AppService>>) -> Result<TodaySummary, IpcError> {
    service.today_summary().await.map_err(Into::into)
}

#[tauri::command]
pub async fn sessions_in_range(
    service: State<'_, Arc<AppService>>,
    start_utc_ms: i64,
    end_utc_ms: i64,
) -> Result<Vec<SessionHistoryItem>, IpcError> {
    service
        .sessions_in_range(start_utc_ms, end_utc_ms)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn recent_intentions(
    service: State<'_, Arc<AppService>>,
    limit: u32,
) -> Result<Vec<IntentionSuggestion>, IpcError> {
    service.recent_intentions(limit).await.map_err(Into::into)
}

#[tauri::command]
pub async fn analytics_report(
    service: State<'_, Arc<AppService>>,
    start_utc_ms: i64,
    end_utc_ms: i64,
) -> Result<AnalyticsReport, IpcError> {
    service
        .analytics_report(start_utc_ms, end_utc_ms)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub fn platform_capabilities(service: State<'_, Arc<AppService>>) -> PlatformCapabilities {
    service.platform_capabilities()
}

#[tauri::command]
pub async fn list_calendar_accounts(
    service: State<'_, Arc<AppService>>,
) -> Result<Vec<CalendarAccount>, IpcError> {
    service.list_calendar_accounts().await.map_err(Into::into)
}

#[tauri::command]
pub async fn discover_system_calendars(
    service: State<'_, Arc<AppService>>,
) -> Result<Vec<SystemCalendarInfo>, IpcError> {
    service
        .discover_system_calendars()
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn save_calendar_account(
    service: State<'_, Arc<AppService>>,
    cmd: SaveCalendarAccountCommand,
) -> Result<CalendarAccount, IpcError> {
    service.save_calendar_account(cmd).await.map_err(Into::into)
}

#[tauri::command]
pub async fn delete_calendar_account(
    service: State<'_, Arc<AppService>>,
    id: String,
) -> Result<(), IpcError> {
    let parsed = Uuid::parse_str(&id).map_err(|e| IpcError::from(e.to_string()))?;
    service
        .delete_calendar_account(CalendarAccountId(parsed))
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn sync_calendars(
    service: State<'_, Arc<AppService>>,
) -> Result<CalendarSyncSummary, IpcError> {
    service.sync_calendars_now().await.map_err(Into::into)
}

#[tauri::command]
pub async fn list_external_events(
    service: State<'_, Arc<AppService>>,
    start_utc_ms: i64,
    end_utc_ms: i64,
) -> Result<Vec<ExternalCalendarEvent>, IpcError> {
    service
        .list_external_events(start_utc_ms, end_utc_ms)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn toggle_mini_timer(app: tauri::AppHandle) -> Result<bool, IpcError> {
    crate::platform::toggle_mini_timer_window(&app).map_err(IpcError::from)
}

#[tauri::command]
pub fn focus_main_window(app: tauri::AppHandle) -> Result<(), IpcError> {
    crate::platform::show_main_window(&app);
    Ok(())
}

#[tauri::command]
pub fn send_test_notification(service: State<'_, Arc<AppService>>) -> Result<(), IpcError> {
    service.send_test_notification().map_err(Into::into)
}

#[tauri::command]
pub async fn play_sound_cue(
    service: State<'_, Arc<AppService>>,
    cue: SoundCue,
) -> Result<(), IpcError> {
    service.play_sound_cue(cue).await.map_err(Into::into)
}

#[tauri::command]
pub async fn preview_background_sound(
    service: State<'_, Arc<AppService>>,
    sound: BackgroundSound,
) -> Result<(), IpcError> {
    service
        .preview_background_sound(sound)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn update_calendar_subcalendars(
    service: State<'_, Arc<AppService>>,
    account_id: String,
    subcalendars: Vec<CalendarSubcalendar>,
    write_calendar_href: Option<String>,
) -> Result<CalendarAccount, IpcError> {
    let parsed = Uuid::parse_str(&account_id).map_err(|e| IpcError::from(e.to_string()))?;
    service
        .update_calendar_subcalendars(CalendarAccountId(parsed), subcalendars, write_calendar_href)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn take_recovery_report(
    service: State<'_, Arc<AppService>>,
) -> Result<Option<RecoveryReport>, IpcError> {
    Ok(service.take_recovery_report().await)
}

#[tauri::command]
pub async fn list_tasks(
    service: State<'_, Arc<AppService>>,
) -> Result<Vec<TaskWithStats>, IpcError> {
    service.list_tasks().await.map_err(Into::into)
}

#[tauri::command]
pub async fn save_task(
    service: State<'_, Arc<AppService>>,
    cmd: SaveTaskCommand,
) -> Result<Task, IpcError> {
    service.save_task(cmd).await.map_err(Into::into)
}

#[tauri::command]
pub async fn set_task_status(
    service: State<'_, Arc<AppService>>,
    id: String,
    status: TaskStatus,
) -> Result<Task, IpcError> {
    let parsed = Uuid::parse_str(&id).map_err(|e| IpcError::from(e.to_string()))?;
    service
        .set_task_status(TaskId(parsed), status)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn delete_task(service: State<'_, Arc<AppService>>, id: String) -> Result<(), IpcError> {
    let parsed = Uuid::parse_str(&id).map_err(|e| IpcError::from(e.to_string()))?;
    service
        .delete_task(TaskId(parsed))
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn list_webhooks(
    service: State<'_, Arc<AppService>>,
) -> Result<Vec<WebhookEndpoint>, IpcError> {
    service.list_webhooks().await.map_err(Into::into)
}

#[tauri::command]
pub async fn save_webhook(
    service: State<'_, Arc<AppService>>,
    cmd: SaveWebhookCommand,
) -> Result<WebhookEndpoint, IpcError> {
    service.save_webhook(cmd).await.map_err(Into::into)
}

#[tauri::command]
pub async fn delete_webhook(
    service: State<'_, Arc<AppService>>,
    id: String,
) -> Result<(), IpcError> {
    let parsed = Uuid::parse_str(&id).map_err(|e| IpcError::from(e.to_string()))?;
    service
        .delete_webhook(WebhookId(parsed))
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn test_webhook(
    service: State<'_, Arc<AppService>>,
    id: String,
) -> Result<WebhookDeliveryResult, IpcError> {
    let parsed = Uuid::parse_str(&id).map_err(|e| IpcError::from(e.to_string()))?;
    service
        .test_webhook(WebhookId(parsed))
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub fn get_blocker_status(service: State<'_, Arc<AppService>>) -> BlockerStatus {
    service.blocker_status()
}

#[tauri::command]
pub fn list_block_packs(service: State<'_, Arc<AppService>>) -> Vec<BlockPack> {
    service.list_block_packs()
}

#[tauri::command]
pub async fn apply_block_pack(
    service: State<'_, Arc<AppService>>,
    pack_id: String,
    enabled: bool,
    category_id: Option<String>,
) -> Result<Vec<BlockRule>, IpcError> {
    let parsed_cat = category_id
        .map(|raw| Uuid::parse_str(&raw).map(CategoryId))
        .transpose()
        .map_err(|e| IpcError::from(e.to_string()))?;
    service
        .apply_block_pack(&pack_id, enabled, parsed_cat)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn discover_installed_apps(
    service: State<'_, Arc<AppService>>,
) -> Result<Vec<DiscoveredApp>, IpcError> {
    service.discover_installed_apps().await.map_err(Into::into)
}

#[tauri::command]
pub async fn get_extension_bridge_status(
    service: State<'_, Arc<AppService>>,
    ext_bridge: State<'_, Arc<crate::extension_bridge::ExtensionBridgeState>>,
) -> Result<ExtensionBridgeStatus, IpcError> {
    Ok(ext_bridge.status(&service).await)
}

#[tauri::command]
pub async fn rotate_extension_bridge_token(
    service: State<'_, Arc<AppService>>,
    ext_bridge: State<'_, Arc<crate::extension_bridge::ExtensionBridgeState>>,
) -> Result<ExtensionBridgeStatus, IpcError> {
    ext_bridge.rotate_token().map_err(IpcError::from)?;
    Ok(ext_bridge.status(&service).await)
}

#[tauri::command]
pub async fn list_agenda_items(
    service: State<'_, Arc<AppService>>,
    agenda_date: String,
) -> Result<Vec<AgendaItem>, IpcError> {
    service
        .list_agenda_items(&agenda_date)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn capture_agenda_item(
    service: State<'_, Arc<AppService>>,
    cmd: CaptureAgendaItemCommand,
) -> Result<AgendaItem, IpcError> {
    service.capture_agenda_item(cmd).await.map_err(Into::into)
}

#[tauri::command]
pub async fn update_agenda_item(
    service: State<'_, Arc<AppService>>,
    cmd: UpdateAgendaItemCommand,
) -> Result<AgendaItem, IpcError> {
    service.update_agenda_item(cmd).await.map_err(Into::into)
}

#[tauri::command]
pub async fn snooze_agenda_item(
    service: State<'_, Arc<AppService>>,
    id: String,
    next_date: String,
) -> Result<AgendaItem, IpcError> {
    let parsed = Uuid::parse_str(&id).map_err(|e| IpcError::from(e.to_string()))?;
    service
        .snooze_agenda_item(AgendaItemId(parsed), next_date)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn dismiss_agenda_item(
    service: State<'_, Arc<AppService>>,
    id: String,
) -> Result<AgendaItem, IpcError> {
    let parsed = Uuid::parse_str(&id).map_err(|e| IpcError::from(e.to_string()))?;
    service
        .dismiss_agenda_item(AgendaItemId(parsed))
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn delete_agenda_item(
    service: State<'_, Arc<AppService>>,
    id: String,
) -> Result<(), IpcError> {
    let parsed = Uuid::parse_str(&id).map_err(|e| IpcError::from(e.to_string()))?;
    service
        .delete_agenda_item(AgendaItemId(parsed))
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn promote_agenda_item_to_task(
    service: State<'_, Arc<AppService>>,
    cmd: PromoteAgendaToTaskCommand,
) -> Result<AgendaTaskPromotionResult, IpcError> {
    service
        .promote_agenda_item_to_task(cmd)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn promote_agenda_item_to_event(
    service: State<'_, Arc<AppService>>,
    cmd: PromoteAgendaToEventCommand,
) -> Result<AgendaEventPromotionResult, IpcError> {
    service
        .promote_agenda_item_to_event(cmd)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn list_agenda_events(
    service: State<'_, Arc<AppService>>,
    start_ms: i64,
    end_ms: i64,
) -> Result<Vec<AgendaEvent>, IpcError> {
    service
        .list_agenda_events(start_ms, end_ms)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn save_agenda_event(
    service: State<'_, Arc<AppService>>,
    cmd: SaveAgendaEventCommand,
) -> Result<AgendaEvent, IpcError> {
    service.save_agenda_event(cmd).await.map_err(Into::into)
}

#[tauri::command]
pub async fn delete_agenda_event(
    service: State<'_, Arc<AppService>>,
    id: String,
) -> Result<(), IpcError> {
    let parsed = Uuid::parse_str(&id).map_err(|e| IpcError::from(e.to_string()))?;
    service
        .delete_agenda_event(AgendaEventId(parsed))
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn reschedule_agenda_event(
    service: State<'_, Arc<AppService>>,
    cmd: RescheduleAgendaEventCommand,
) -> Result<AgendaEvent, IpcError> {
    service
        .reschedule_agenda_event(cmd)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn restore_agenda_event(
    service: State<'_, Arc<AppService>>,
    id: String,
) -> Result<AgendaEvent, IpcError> {
    let parsed = Uuid::parse_str(&id).map_err(|e| IpcError::from(e.to_string()))?;
    service
        .restore_agenda_event(AgendaEventId(parsed))
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn pin_task_for_date(
    service: State<'_, Arc<AppService>>,
    id: String,
    date: Option<String>,
) -> Result<Task, IpcError> {
    let parsed = Uuid::parse_str(&id).map_err(|e| IpcError::from(e.to_string()))?;
    service
        .pin_task_for_date(TaskId(parsed), date)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn daily_time_budget(
    service: State<'_, Arc<AppService>>,
    agenda_date: String,
    day_start_ms: i64,
    day_end_ms: i64,
) -> Result<TimeBudgetSummary, IpcError> {
    service
        .daily_time_budget(&agenda_date, day_start_ms, day_end_ms)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn snooze_event_reminder(
    service: State<'_, Arc<AppService>>,
    source: EventReminderSource,
    event_key: String,
    offset_mins: u16,
    scheduled_for_ms: i64,
    snooze_mins: u16,
) -> Result<(), IpcError> {
    service
        .snooze_event_reminder(
            source,
            event_key,
            offset_mins,
            scheduled_for_ms,
            snooze_mins,
        )
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn dismiss_event_reminder(
    service: State<'_, Arc<AppService>>,
    source: EventReminderSource,
    event_key: String,
    offset_mins: u16,
    scheduled_for_ms: i64,
) -> Result<(), IpcError> {
    service
        .dismiss_event_reminder(source, event_key, offset_mins, scheduled_for_ms)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn preview_plan_import(
    service: State<'_, Arc<AppService>>,
    cmd: PreviewPlanImportCommand,
) -> Result<PpfPreview, IpcError> {
    service.preview_plan_import(cmd).await.map_err(Into::into)
}

#[tauri::command]
pub async fn execute_plan_import(
    service: State<'_, Arc<AppService>>,
    cmd: ExecutePlanImportCommand,
) -> Result<PlanImportRecord, IpcError> {
    service.execute_plan_import(cmd).await.map_err(Into::into)
}

#[tauri::command]
pub async fn list_plan_imports(
    service: State<'_, Arc<AppService>>,
    limit: u32,
) -> Result<Vec<PlanImportRecord>, IpcError> {
    service.list_plan_imports(limit).await.map_err(Into::into)
}

#[tauri::command]
pub async fn undo_plan_import(
    service: State<'_, Arc<AppService>>,
    id: String,
) -> Result<PlanImportRecord, IpcError> {
    let parsed = Uuid::parse_str(&id).map_err(|e| IpcError::from(e.to_string()))?;
    service
        .undo_plan_import(PlanImportId(parsed))
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn export_plan_ppf(
    service: State<'_, Arc<AppService>>,
    cmd: ExportPlanCommand,
) -> Result<String, IpcError> {
    service.export_plan_ppf(cmd).await.map_err(Into::into)
}

#[tauri::command]
pub async fn list_plan_templates(
    service: State<'_, Arc<AppService>>,
) -> Result<Vec<PlanTemplate>, IpcError> {
    service.list_plan_templates().await.map_err(Into::into)
}

#[tauri::command]
pub async fn save_plan_template(
    service: State<'_, Arc<AppService>>,
    cmd: SavePlanTemplateCommand,
) -> Result<PlanTemplate, IpcError> {
    service.save_plan_template(cmd).await.map_err(Into::into)
}

#[tauri::command]
pub async fn delete_plan_template(
    service: State<'_, Arc<AppService>>,
    id: String,
) -> Result<(), IpcError> {
    let parsed = Uuid::parse_str(&id).map_err(|e| IpcError::from(e.to_string()))?;
    service
        .delete_plan_template(PlanTemplateId(parsed))
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn get_ppf_ai_prompt(
    service: State<'_, Arc<AppService>>,
    today_iso: String,
    timezone: String,
) -> Result<String, IpcError> {
    service
        .get_ppf_ai_prompt(today_iso, timezone)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn get_pending_idle(
    service: State<'_, Arc<AppService>>,
) -> Result<Option<IdleDetectedEvent>, IpcError> {
    Ok(service.get_pending_idle().await)
}

#[tauri::command]
pub async fn resolve_idle(
    service: State<'_, Arc<AppService>>,
    idle_ms: u64,
    resolution: IdleResolution,
) -> Result<TimerSnapshot, IpcError> {
    service
        .resolve_idle(idle_ms, resolution)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn list_backups(
    service: State<'_, Arc<AppService>>,
) -> Result<Vec<BackupInfo>, IpcError> {
    service.list_backups().await.map_err(Into::into)
}

#[tauri::command]
pub async fn create_backup_now(
    service: State<'_, Arc<AppService>>,
) -> Result<BackupInfo, IpcError> {
    service.create_backup_now().await.map_err(Into::into)
}

#[tauri::command]
pub async fn export_backup_to_path(
    service: State<'_, Arc<AppService>>,
    destination_path: String,
) -> Result<BackupInfo, IpcError> {
    service
        .export_backup_to_path(&destination_path)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn restore_backup(
    app: tauri::AppHandle,
    service: State<'_, Arc<AppService>>,
    platform: State<'_, Arc<TauriPlatformAdapter>>,
    backup_path: String,
) -> Result<BackupRestoreReport, IpcError> {
    let report = service.restore_backup(&backup_path).await?;
    if let Ok(prefs) = service.get_preferences().await {
        platform.set_language(prefs.language);
        let _ = app.emit("preferences:updated", &prefs);
    }
    Ok(report)
}

#[tauri::command]
pub async fn get_mcp_status(
    mcp_state: State<'_, Arc<crate::McpBridgeState>>,
) -> Result<crate::dto::McpStatusDto, IpcError> {
    Ok(crate::dto::McpStatusDto {
        bridge_active: mcp_state.is_active(),
        bridge_port: mcp_state.port,
        binary_detected: pomodorum_mcp::resolve_mcp_binary_path().is_some(),
        data_dir: mcp_state.data_dir.to_string_lossy().to_string(),
        recommended_config_json: pomodorum_mcp::recommended_mcp_config_json(&mcp_state.data_dir),
        recent_activity: mcp_state.recent_activity(),
    })
}

#[tauri::command]
pub async fn get_sync_status(
    sync_coord: State<'_, Arc<pomodorum_sync_client::SyncCoordinator>>,
) -> Result<pomodorum_sync_client::SyncStatusSnapshot, IpcError> {
    sync_coord
        .status()
        .await
        .map_err(|e| IpcError::from(e.to_string()))
}

#[tauri::command]
pub async fn save_sync_config(
    app: tauri::AppHandle,
    sync_coord: State<'_, Arc<pomodorum_sync_client::SyncCoordinator>>,
    live_handle: State<'_, pomodorum_sync_client::LiveSyncHandle>,
    cmd: pomodorum_sync_client::SaveSyncConfigCommand,
) -> Result<pomodorum_sync_client::SyncStatusSnapshot, IpcError> {
    let prev = sync_coord.status().await.ok();
    let is_p2p = cmd.mode == pomodorum_sync_client::SyncTransportKind::P2p;
    let status = sync_coord
        .save_config(cmd)
        .await
        .map_err(|e| IpcError::from(e.to_string()))?;
    live_handle.notify_config_changed();
    if is_p2p {
        let should_restart = prev.is_some_and(|p| {
            p.p2p_port != status.p2p_port
                || p.device_name != status.device_name
                || p.e2ee_enabled != status.e2ee_enabled
        });
        if should_restart {
            sync_coord.stop_p2p_listener().await;
        }
        let emit_handle = app.clone();
        let _ = sync_coord
            .ensure_p2p_listener(
                None,
                true,
                Arc::new(move || {
                    let _ = emit_handle.emit("sync:data_changed", ());
                }),
            )
            .await;
        return sync_coord
            .status()
            .await
            .map_err(|e| IpcError::from(e.to_string()));
    } else {
        sync_coord.stop_p2p_listener().await;
    }
    Ok(status)
}

#[tauri::command]
pub async fn pair_sync_server(
    sync_coord: State<'_, Arc<pomodorum_sync_client::SyncCoordinator>>,
    live_handle: State<'_, pomodorum_sync_client::LiveSyncHandle>,
    cmd: pomodorum_sync_client::PairSyncServerCommand,
) -> Result<pomodorum_sync_client::SyncStatusSnapshot, IpcError> {
    let status = sync_coord.pair_http_server(cmd).await.map_err(|e| {
        tracing::warn!(error = %e, "error emparejando con servidor de sync");
        eprintln!("[pomodorum-sync] error emparejando con servidor: {e}");
        IpcError::from(e.to_string())
    })?;
    live_handle.notify_config_changed();
    Ok(status)
}

#[tauri::command]
pub async fn sync_now(
    app: tauri::AppHandle,
    sync_coord: State<'_, Arc<pomodorum_sync_client::SyncCoordinator>>,
) -> Result<pomodorum_sync_client::SyncRunReport, IpcError> {
    let report = sync_coord.sync_now().await.map_err(|e| {
        tracing::warn!(error = %e, "error ejecutando sincronización");
        eprintln!("[pomodorum-sync] error ejecutando sincronización: {e}");
        IpcError::from(e.to_string())
    })?;
    if report.applied > 0 {
        let _ = app.emit("sync:data_changed", ());
    }
    Ok(report)
}

#[tauri::command]
pub async fn generate_p2p_pair_code(
    app: tauri::AppHandle,
    sync_coord: State<'_, Arc<pomodorum_sync_client::SyncCoordinator>>,
    host_override: Option<String>,
) -> Result<pomodorum_sync_client::P2pPairCodeInfo, IpcError> {
    let emit_handle = app.clone();
    sync_coord
        .generate_p2p_pair_code(
            host_override,
            Arc::new(move || {
                let _ = emit_handle.emit("sync:data_changed", ());
            }),
        )
        .await
        .map_err(|e| IpcError::from(e.to_string()))
}

#[tauri::command]
pub async fn pair_p2p_peer(
    app: tauri::AppHandle,
    sync_coord: State<'_, Arc<pomodorum_sync_client::SyncCoordinator>>,
    pair_uri: String,
) -> Result<pomodorum_sync_client::SyncStatusSnapshot, IpcError> {
    let status = sync_coord
        .pair_p2p_peer(&pair_uri)
        .await
        .map_err(|e| IpcError::from(e.to_string()))?;
    if status.mode == pomodorum_sync_client::SyncTransportKind::P2p {
        let emit_handle = app.clone();
        let _ = sync_coord
            .ensure_p2p_listener(
                None,
                true,
                Arc::new(move || {
                    let _ = emit_handle.emit("sync:data_changed", ());
                }),
            )
            .await;
        return sync_coord
            .status()
            .await
            .map_err(|e| IpcError::from(e.to_string()));
    }
    Ok(status)
}

#[tauri::command]
pub async fn remove_p2p_peer(
    sync_coord: State<'_, Arc<pomodorum_sync_client::SyncCoordinator>>,
    peer_id: String,
) -> Result<pomodorum_sync_client::SyncStatusSnapshot, IpcError> {
    let parsed = Uuid::parse_str(&peer_id).map_err(|e| IpcError::from(e.to_string()))?;
    sync_coord
        .remove_p2p_peer(parsed)
        .await
        .map_err(|e| IpcError::from(e.to_string()))
}

#[tauri::command]
pub async fn discover_p2p_peers(
    sync_coord: State<'_, Arc<pomodorum_sync_client::SyncCoordinator>>,
) -> Result<Vec<pomodorum_sync_client::DiscoveredLanPeer>, IpcError> {
    sync_coord
        .discover_p2p_peers(1_500)
        .await
        .map_err(|e| IpcError::from(e.to_string()))
}

#[tauri::command]
pub async fn open_external_url(url: String) -> Result<(), IpcError> {
    let trimmed = url.trim().to_string();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://"))
        || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(IpcError::from(
            "URL inválida: debe empezar por http:// o https:// sin espacios".to_string(),
        ));
    }

    #[cfg(target_os = "linux")]
    let spawn_res = pomodorum_platform::host_command("xdg-open")
        .arg(&trimmed)
        .spawn();

    #[cfg(target_os = "macos")]
    let spawn_res = pomodorum_platform::host_command("open")
        .arg(&trimmed)
        .spawn();

    #[cfg(target_os = "windows")]
    let spawn_res = pomodorum_platform::host_command("cmd")
        .args(["/C", "start", "", &trimmed])
        .spawn();

    spawn_res
        .map(|_| ())
        .map_err(|e| IpcError::from(format!("no se pudo abrir la URL: {e}")))
}

const RELEASES_URL: &str = "https://github.com/makrron/pomodorum/releases";

#[derive(Debug, Clone, serde::Serialize)]
pub struct AppUpdateInfo {
    pub current_version: String,
    pub available: bool,
    pub latest_version: Option<String>,
    pub release_notes: Option<String>,
    pub published_at: Option<String>,
    pub release_url: String,
    pub can_install_in_app: bool,
    pub unsupported_reason: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct UpdaterProgressPayload {
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
}

fn in_app_update_capability() -> (bool, Option<String>) {
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("APPIMAGE").is_some() {
            (true, None)
        } else {
            (
                false,
                Some(
                    "En Linux la actualización automática en 1 clic solo aplica a AppImage; para paquetes .deb/.rpm descarga la release oficial."
                        .to_string(),
                ),
            )
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        (true, None)
    }
}

#[tauri::command]
pub async fn get_live_sync_status(
    live_handle: State<'_, pomodorum_sync_client::LiveSyncHandle>,
) -> Result<pomodorum_sync_client::LiveSyncStatus, IpcError> {
    Ok(live_handle.status())
}

#[tauri::command]
pub async fn resolve_live_sync_conflict(
    accept_remote: bool,
    live_handle: State<'_, pomodorum_sync_client::LiveSyncHandle>,
) -> Result<(), IpcError> {
    if accept_remote {
        live_handle.accept_pending_remote().await;
    } else {
        live_handle.force_push_current().await;
    }
    Ok(())
}

#[tauri::command]
pub async fn check_for_updates(app: tauri::AppHandle) -> Result<AppUpdateInfo, IpcError> {
    let current_version = app.package_info().version.to_string();
    let (can_install_in_app, unsupported_reason) = in_app_update_capability();

    #[cfg(desktop)]
    {
        use tauri_plugin_updater::UpdaterExt;
        let updater = app
            .updater()
            .map_err(|e| IpcError::from(format!("error inicializando updater: {e}")))?;
        let maybe_update = updater
            .check()
            .await
            .map_err(|e| IpcError::from(format!("error comprobando actualizaciones: {e}")))?;

        if let Some(update) = maybe_update {
            return Ok(AppUpdateInfo {
                current_version,
                available: true,
                latest_version: Some(update.version),
                release_notes: update.body,
                published_at: update.date.map(|d| d.to_string()),
                release_url: RELEASES_URL.to_string(),
                can_install_in_app,
                unsupported_reason,
            });
        }
    }

    Ok(AppUpdateInfo {
        current_version,
        available: false,
        latest_version: None,
        release_notes: None,
        published_at: None,
        release_url: RELEASES_URL.to_string(),
        can_install_in_app,
        unsupported_reason,
    })
}

#[tauri::command]
pub async fn install_available_update(app: tauri::AppHandle) -> Result<(), IpcError> {
    let (can_install_in_app, unsupported_reason) = in_app_update_capability();
    if !can_install_in_app {
        return Err(IpcError::from(unsupported_reason.unwrap_or_else(|| {
            "Actualización automática no soportada en este paquete".to_string()
        })));
    }

    #[cfg(desktop)]
    {
        use tauri::Emitter;
        use tauri_plugin_updater::UpdaterExt;

        let updater = app
            .updater()
            .map_err(|e| IpcError::from(format!("error inicializando updater: {e}")))?;
        let Some(update) = updater
            .check()
            .await
            .map_err(|e| IpcError::from(format!("error comprobando actualizaciones: {e}")))?
        else {
            return Err(IpcError::from(
                "No hay ninguna actualización pendiente".to_string(),
            ));
        };

        let progress_app = app.clone();
        let mut downloaded_bytes: u64 = 0;
        update
            .download_and_install(
                move |chunk_len, total_bytes| {
                    downloaded_bytes = downloaded_bytes.saturating_add(chunk_len as u64);
                    let _ = progress_app.emit(
                        "updater:progress",
                        UpdaterProgressPayload {
                            downloaded_bytes,
                            total_bytes,
                        },
                    );
                },
                || {},
            )
            .await
            .map_err(|e| IpcError::from(format!("error instalando actualización: {e}")))?;

        app.restart();
    }

    #[cfg(not(desktop))]
    {
        let _ = app;
        Err(IpcError::from(
            "Actualización automática solo disponible en Desktop".to_string(),
        ))
    }
}

fn sanitize_export_filename(raw: &str, ext: &str) -> String {
    let base = std::path::Path::new(raw.trim())
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("pomodorum-export");
    let cleaned: String = base
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .collect();
    let trimmed = cleaned.trim_matches('.');
    let clean_ext: String = ext
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase();
    if trimmed.is_empty() {
        if clean_ext.is_empty() {
            "pomodorum-export.txt".to_string()
        } else {
            format!("pomodorum-export.{clean_ext}")
        }
    } else if !clean_ext.is_empty()
        && !trimmed
            .to_ascii_lowercase()
            .ends_with(&format!(".{clean_ext}"))
    {
        format!("{trimmed}.{clean_ext}")
    } else {
        trimmed.to_string()
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn default_export_dir() -> std::path::PathBuf {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(std::path::PathBuf::from);
    if let Some(h) = home {
        for candidate in ["Downloads", "Descargas", "Documents", "Documentos"] {
            let p = h.join(candidate);
            if p.is_dir() {
                return p;
            }
        }
        return h;
    }
    std::env::temp_dir()
}

fn pick_native_save_path(
    default_filename: &str,
    extension: &str,
) -> Result<Option<std::path::PathBuf>, String> {
    let safe_name = sanitize_export_filename(default_filename, extension);

    #[cfg(target_os = "macos")]
    {
        let esc = safe_name.replace('\\', "\\\\").replace('"', "\\\"");
        let script = format!(
            "POSIX path of (choose file name with prompt \"Exportar archivo de Pomodorum\" default name \"{esc}\")"
        );
        let output = pomodorum_platform::host_command("osascript")
            .args(["-e", &script])
            .output()
            .map_err(|e| format!("no se pudo abrir el diálogo de guardado en macOS: {e}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if stderr.contains("-128") || stderr.to_ascii_lowercase().contains("cancel") {
                return Ok(None);
            }
            return Err(format!(
                "error en el diálogo de guardado de macOS: {}",
                stderr.trim()
            ));
        }
        let chosen = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if chosen.is_empty() {
            Ok(None)
        } else {
            Ok(Some(std::path::PathBuf::from(chosen)))
        }
    }

    #[cfg(target_os = "linux")]
    {
        let default_path = default_export_dir().join(&safe_name);
        let default_str = default_path.to_string_lossy().to_string();

        if let Ok(output) = pomodorum_platform::host_command("zenity")
            .args([
                "--file-selection",
                "--save",
                "--confirm-overwrite",
                "--title=Exportar archivo de Pomodorum",
                &format!("--filename={default_str}"),
            ])
            .output()
        {
            if output.status.success() {
                let chosen = String::from_utf8_lossy(&output.stdout).trim().to_string();
                return Ok((!chosen.is_empty()).then(|| std::path::PathBuf::from(chosen)));
            }
            if output.status.code() == Some(1) {
                return Ok(None);
            }
        }

        if let Ok(output) = pomodorum_platform::host_command("kdialog")
            .args(["--getsavefilename", &default_str, &format!("*.{extension}")])
            .output()
        {
            if output.status.success() {
                let chosen = String::from_utf8_lossy(&output.stdout).trim().to_string();
                return Ok((!chosen.is_empty()).then(|| std::path::PathBuf::from(chosen)));
            }
            if output.status.code() == Some(1) {
                return Ok(None);
            }
        }

        Ok(Some(default_path))
    }

    #[cfg(target_os = "windows")]
    {
        let esc_name = safe_name.replace('\'', "''");
        let clean_ext: String = extension
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase();
        let filter = if clean_ext.is_empty() {
            "All files (*.*)|*.*".to_string()
        } else {
            format!(
                "{} (*.{clean_ext})|*.{clean_ext}|All files (*.*)|*.*",
                clean_ext.to_ascii_uppercase()
            )
        };
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
$d = New-Object System.Windows.Forms.SaveFileDialog; \
$d.FileName = '{esc_name}'; \
$d.Filter = '{filter}'; \
$d.OverwritePrompt = $true; \
if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ Write-Output $d.FileName }}"
        );
        let output = pomodorum_platform::host_command("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-STA",
                "-WindowStyle",
                "Hidden",
                "-Command",
                &script,
            ])
            .output()
            .map_err(|e| format!("no se pudo abrir el diálogo de guardado en Windows: {e}"))?;
        if !output.status.success() {
            return Ok(None);
        }
        let chosen = String::from_utf8_lossy(&output.stdout).trim().to_string();
        Ok((!chosen.is_empty()).then(|| std::path::PathBuf::from(chosen)))
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = extension;
        Ok(Some(default_export_dir().join(safe_name)))
    }
}

/// Abre un diálogo nativo de guardado y escribe un archivo de texto (CSV/JSON/PPF) de forma atómica.
/// Evita que `wry` en macOS cancele descargas Blob de navegador.
#[tauri::command]
pub async fn save_text_export(
    default_filename: String,
    content: String,
    extension: String,
) -> Result<Option<String>, IpcError> {
    tokio::task::spawn_blocking(move || {
        let Some(dest_path) = pick_native_save_path(&default_filename, &extension)? else {
            return Ok(None);
        };
        if let Some(parent) = dest_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("no se pudo crear el directorio destino: {e}"))?;
            }
        }
        let tmp_path = dest_path.with_extension(format!("{}.tmp", uuid::Uuid::now_v7()));
        std::fs::write(&tmp_path, content.as_bytes())
            .map_err(|e| format!("error escribiendo archivo temporal de exportación: {e}"))?;
        if let Err(err) = std::fs::rename(&tmp_path, &dest_path) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(format!("error guardando archivo exportado: {err}"));
        }
        Ok(Some(dest_path.to_string_lossy().to_string()))
    })
    .await
    .map_err(|e| IpcError::from(format!("tarea de exportación interrumpida: {e}")))?
    .map_err(IpcError::from)
}
