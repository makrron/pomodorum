//! Despachador HTTP equivalente al contrato IPC de Tauri (`POST /api/v1/invoke/{command}`).

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::Json;
use pomodorum_app::{
    CaptureAgendaItemCommand, DuplicateSessionCommand, ExecutePlanImportCommand, ExportPlanCommand,
    LogManualSessionCommand, MergeSessionsCommand, PreviewPlanImportCommand,
    PromoteAgendaToEventCommand, PromoteAgendaToTaskCommand, RescheduleAgendaEventCommand,
    RescheduleSessionCommand, SaveAgendaEventCommand, SaveCalendarAccountCommand,
    SavePlanTemplateCommand, SaveReflectionCommand, SaveTaskCommand, SaveWebhookCommand,
    SplitSessionCommand, StartFocusCommand, UpdateAgendaItemCommand, UpdateSessionCommand,
};
use pomodorum_domain::{
    AgendaEventId, AgendaItemId, BlockRuleId, BlockRuleType, CalendarAccountId,
    CalendarSubcalendar, CategoryId, DiscoveredApp, EventReminderSource, ExtensionBridgeStatus,
    IdleResolution, PlanImportId, PlanTemplateId, Preferences, SessionId, SoundCue,
    SystemCalendarInfo, TaskId, TaskStatus, WebhookId,
};
use pomodorum_mcp::McpActivityEntry;
use pomodorum_sync_client::{
    DiscoveredLanPeer, PairSyncServerCommand, SaveSyncConfigCommand, SyncTransportKind,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::error::WebError;
use crate::events::WebEvent;
use crate::WebAppState;

const MAX_MCP_ACTIVITY: usize = 15;

#[derive(Serialize)]
struct McpStatusDto {
    bridge_active: bool,
    bridge_port: Option<u16>,
    binary_detected: bool,
    data_dir: String,
    recommended_config_json: String,
    recent_activity: Vec<McpActivityEntry>,
}

#[derive(Serialize)]
struct AppUpdateInfoDto {
    current_version: String,
    available: bool,
    latest_version: Option<String>,
    release_notes: Option<String>,
    published_at: Option<String>,
    release_url: String,
    can_install_in_app: bool,
    unsupported_reason: Option<String>,
}

#[derive(Deserialize)]
pub struct InternalMcpCallRequest {
    pub name: String,
    #[serde(default)]
    pub arguments: Value,
}

#[derive(Serialize)]
pub struct InternalMcpCallResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

fn parse_args<T: DeserializeOwned>(body: Value) -> Result<T, WebError> {
    let normalized = if body.is_null() { json!({}) } else { body };
    serde_json::from_value(normalized)
        .map_err(|err| WebError::BadRequest(format!("Parámetros inválidos: {err}")))
}

fn parse_uuid(raw: &str) -> Result<Uuid, WebError> {
    Uuid::parse_str(raw)
        .map_err(|err| WebError::BadRequest(format!("UUID inválido '{raw}': {err}")))
}

fn to_json<T: Serialize>(value: T) -> Result<Json<Value>, WebError> {
    serde_json::to_value(value)
        .map(Json)
        .map_err(|err| WebError::Internal(format!("Error serializando respuesta: {err}")))
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let a_bytes = a.as_bytes();
    let b_bytes = b.as_bytes();
    let mut diff = a_bytes.len() ^ b_bytes.len();
    let len = a_bytes.len().min(b_bytes.len());
    for i in 0..len {
        diff |= usize::from(a_bytes[i] ^ b_bytes[i]);
    }
    diff == 0
}

fn now_utc_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

/// Puente interno `POST /api/v1/internal/mcp/call` para `pomodorum-mcp --http`.
pub async fn internal_mcp_call_handler(
    State(state): State<Arc<WebAppState>>,
    headers: HeaderMap,
    Json(req): Json<InternalMcpCallRequest>,
) -> Result<Json<InternalMcpCallResponse>, WebError> {
    let Some(expected_token) = state.config.mcp_bridge_token.as_deref() else {
        return Err(WebError::NotFound(
            "Puente MCP interno no habilitado".to_string(),
        ));
    };

    let provided = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|raw| raw.strip_prefix("Bearer "))
        .map(str::trim)
        .unwrap_or("");

    if !constant_time_eq(provided, expected_token) {
        return Err(WebError::Unauthorized("Token Bearer inválido".to_string()));
    }

    let started = std::time::Instant::now();
    let exec_res =
        pomodorum_mcp::execute_tool(&state.service, &req.name, req.arguments, true).await;
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

    let (ok, error_msg, response) = match exec_res {
        Ok(result) => {
            if pomodorum_mcp::is_mutating_tool(&req.name) {
                let _ = state.events_tx.send(WebEvent::McpDataChanged);
            }
            (
                true,
                None,
                InternalMcpCallResponse {
                    ok: true,
                    result: Some(result),
                    error: None,
                },
            )
        }
        Err(err) => {
            let msg = err.to_string();
            (
                false,
                Some(msg.clone()),
                InternalMcpCallResponse {
                    ok: false,
                    result: None,
                    error: Some(msg),
                },
            )
        }
    };

    if let Ok(mut queue) = state.http_mcp_activity.lock() {
        if queue.len() >= MAX_MCP_ACTIVITY {
            queue.pop_back();
        }
        queue.push_front(McpActivityEntry {
            timestamp_ms: now_utc_ms(),
            tool_name: req.name,
            ok,
            error: error_msg,
            duration_ms,
        });
    }

    Ok(Json(response))
}

/// Despacha cualquier comando IPC sobre `AppService` y `SyncCoordinator`.
pub async fn invoke_command_handler(
    State(state): State<Arc<WebAppState>>,
    Path(command): Path<String>,
    body: Option<Json<Value>>,
) -> Result<Json<Value>, WebError> {
    let args = body.map(|j| j.0).unwrap_or_else(|| json!({}));
    let svc = &state.service;

    match command.as_str() {
        "get_timer_snapshot" => to_json(svc.snapshot().await),
        "start_focus" => {
            #[derive(Deserialize)]
            struct Args {
                cmd: StartFocusCommand,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.start_focus(p.cmd).await?)
        }
        "start_break" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                duration_mins: Option<u16>,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.start_break(p.duration_mins).await?)
        }
        "skip_breathing" => to_json(svc.skip_breathing().await?),
        "pause_session" => to_json(svc.pause().await?),
        "resume_session" => to_json(svc.resume().await?),
        "extend_session" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                extra_mins: u16,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.extend(p.extra_mins).await?)
        }
        "adjust_duration" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                delta_mins: i16,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.adjust_duration(p.delta_mins).await?)
        }
        "update_active_notes" => {
            #[derive(Deserialize)]
            struct Args {
                notes: String,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.update_active_notes(p.notes).await?)
        }
        "update_active_details" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                category_id: Option<String>,
                task_id: Option<String>,
                intention: String,
            }
            let p: Args = parse_args(args)?;
            let cat = p
                .category_id
                .map(|raw| parse_uuid(&raw).map(CategoryId))
                .transpose()?;
            let task = p
                .task_id
                .map(|raw| parse_uuid(&raw).map(TaskId))
                .transpose()?;
            to_json(svc.update_active_details(cat, task, p.intention).await?)
        }
        "complete_early" => to_json(svc.complete_early().await?),
        "abandon_session" => to_json(svc.abandon().await?),
        "take_break_from_overflow" => to_json(svc.take_break_from_overflow().await?),
        "finish_session" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                skip_reflection: bool,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.finish_session(p.skip_reflection).await?)
        }
        "save_reflection" => {
            #[derive(Deserialize)]
            struct Args {
                cmd: SaveReflectionCommand,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.save_reflection(p.cmd).await?)
        }
        "skip_break" => to_json(svc.skip_break().await?),
        "log_manual_session" => {
            #[derive(Deserialize)]
            struct Args {
                cmd: LogManualSessionCommand,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.log_manual_session(p.cmd).await?)
        }
        "update_session" => {
            #[derive(Deserialize)]
            struct Args {
                cmd: UpdateSessionCommand,
            }
            let p: Args = parse_args(args)?;
            svc.update_session(p.cmd).await?;
            to_json(Value::Null)
        }
        "reschedule_session" => {
            #[derive(Deserialize)]
            struct Args {
                cmd: RescheduleSessionCommand,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.reschedule_session(p.cmd).await?)
        }
        "restore_session" => {
            #[derive(Deserialize)]
            struct Args {
                id: String,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.restore_session(SessionId(parse_uuid(&p.id)?)).await?)
        }
        "duplicate_session" => {
            #[derive(Deserialize)]
            struct Args {
                cmd: DuplicateSessionCommand,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.duplicate_session(p.cmd).await?)
        }
        "split_session" => {
            #[derive(Deserialize)]
            struct Args {
                cmd: SplitSessionCommand,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.split_session(p.cmd).await?)
        }
        "merge_sessions" => {
            #[derive(Deserialize)]
            struct Args {
                cmd: MergeSessionsCommand,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.merge_sessions(p.cmd).await?)
        }
        "delete_session" => {
            #[derive(Deserialize)]
            struct Args {
                id: String,
            }
            let p: Args = parse_args(args)?;
            svc.delete_session(SessionId(parse_uuid(&p.id)?)).await?;
            to_json(Value::Null)
        }
        "list_categories" => to_json(svc.list_categories().await?),
        "create_category" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                name: String,
                color_hex: String,
                default_duration_mins: u16,
            }
            let p: Args = parse_args(args)?;
            to_json(
                svc.create_category(p.name, p.color_hex, p.default_duration_mins)
                    .await?,
            )
        }
        "update_category" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                id: String,
                name: String,
                color_hex: String,
                default_duration_mins: u16,
            }
            let p: Args = parse_args(args)?;
            to_json(
                svc.update_category(
                    CategoryId(parse_uuid(&p.id)?),
                    p.name,
                    p.color_hex,
                    p.default_duration_mins,
                )
                .await?,
            )
        }
        "archive_category" => {
            #[derive(Deserialize)]
            struct Args {
                id: String,
            }
            let p: Args = parse_args(args)?;
            svc.archive_category(CategoryId(parse_uuid(&p.id)?)).await?;
            to_json(Value::Null)
        }
        "list_block_rules" => to_json(svc.list_block_rules().await?),
        "upsert_block_rule" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                id: Option<String>,
                rule_type: BlockRuleType,
                pattern: String,
                enabled: bool,
                category_id: Option<String>,
            }
            let p: Args = parse_args(args)?;
            let parsed_id = p
                .id
                .map(|raw| parse_uuid(&raw).map(BlockRuleId))
                .transpose()?;
            let parsed_cat = p
                .category_id
                .map(|raw| parse_uuid(&raw).map(CategoryId))
                .transpose()?;
            to_json(
                svc.upsert_block_rule(parsed_id, p.rule_type, p.pattern, p.enabled, parsed_cat)
                    .await?,
            )
        }
        "delete_block_rule" => {
            #[derive(Deserialize)]
            struct Args {
                id: String,
            }
            let p: Args = parse_args(args)?;
            svc.delete_block_rule(BlockRuleId(parse_uuid(&p.id)?))
                .await?;
            to_json(Value::Null)
        }
        "list_block_packs" => to_json(svc.list_block_packs()),
        "apply_block_pack" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                pack_id: String,
                enabled: bool,
                category_id: Option<String>,
            }
            let p: Args = parse_args(args)?;
            let parsed_cat = p
                .category_id
                .map(|raw| parse_uuid(&raw).map(CategoryId))
                .transpose()?;
            to_json(svc.apply_block_pack(&p.pack_id, p.enabled, parsed_cat).await?)
        }
        "discover_installed_apps" => to_json(Vec::<DiscoveredApp>::new()),
        "get_preferences" => to_json(svc.get_preferences().await?),
        "update_preferences" => {
            #[derive(Deserialize)]
            struct Args {
                prefs: Preferences,
            }
            let p: Args = parse_args(args)?;
            let updated = svc.update_preferences(p.prefs).await?;
            let _ = state
                .events_tx
                .send(WebEvent::PreferencesUpdated(Box::new(updated.clone())));
            to_json(updated)
        }
        "today_summary" => to_json(svc.today_summary().await?),
        "sessions_in_range" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                start_utc_ms: i64,
                end_utc_ms: i64,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.sessions_in_range(p.start_utc_ms, p.end_utc_ms).await?)
        }
        "recent_intentions" => {
            #[derive(Deserialize)]
            struct Args {
                limit: u32,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.recent_intentions(p.limit).await?)
        }
        "analytics_report" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                start_utc_ms: i64,
                end_utc_ms: i64,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.analytics_report(p.start_utc_ms, p.end_utc_ms).await?)
        }
        "platform_capabilities" => to_json(svc.platform_capabilities()),
        "list_calendar_accounts" => to_json(svc.list_calendar_accounts().await?),
        "discover_system_calendars" => to_json(Vec::<SystemCalendarInfo>::new()),
        "save_calendar_account" => {
            #[derive(Deserialize)]
            struct Args {
                cmd: SaveCalendarAccountCommand,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.save_calendar_account(p.cmd).await?)
        }
        "delete_calendar_account" => {
            #[derive(Deserialize)]
            struct Args {
                id: String,
            }
            let p: Args = parse_args(args)?;
            svc.delete_calendar_account(CalendarAccountId(parse_uuid(&p.id)?))
                .await?;
            to_json(Value::Null)
        }
        "sync_calendars" => to_json(svc.sync_calendars_now().await?),
        "list_external_events" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                start_utc_ms: i64,
                end_utc_ms: i64,
            }
            let p: Args = parse_args(args)?;
            to_json(
                svc.list_external_events(p.start_utc_ms, p.end_utc_ms)
                    .await?,
            )
        }
        "toggle_mini_timer" => to_json(false),
        "focus_main_window" => to_json(Value::Null),
        "send_test_notification" => to_json(Value::Null),
        "play_sound_cue" => {
            #[derive(Deserialize)]
            struct Args {
                #[allow(dead_code)]
                cue: SoundCue,
            }
            let _: Args = parse_args(args)?;
            to_json(Value::Null)
        }
        "preview_background_sound" => {
            #[derive(Deserialize)]
            struct Args {
                #[allow(dead_code)]
                sound: pomodorum_domain::BackgroundSound,
            }
            let _: Args = parse_args(args)?;
            to_json(Value::Null)
        }
        "update_calendar_subcalendars" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                account_id: String,
                subcalendars: Vec<CalendarSubcalendar>,
                write_calendar_href: Option<String>,
            }
            let p: Args = parse_args(args)?;
            to_json(
                svc.update_calendar_subcalendars(
                    CalendarAccountId(parse_uuid(&p.account_id)?),
                    p.subcalendars,
                    p.write_calendar_href,
                )
                .await?,
            )
        }
        "take_recovery_report" => to_json(svc.take_recovery_report().await),
        "list_tasks" => to_json(svc.list_tasks().await?),
        "save_task" => {
            #[derive(Deserialize)]
            struct Args {
                cmd: SaveTaskCommand,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.save_task(p.cmd).await?)
        }
        "set_task_status" => {
            #[derive(Deserialize)]
            struct Args {
                id: String,
                status: TaskStatus,
            }
            let p: Args = parse_args(args)?;
            to_json(
                svc.set_task_status(TaskId(parse_uuid(&p.id)?), p.status)
                    .await?,
            )
        }
        "delete_task" => {
            #[derive(Deserialize)]
            struct Args {
                id: String,
            }
            let p: Args = parse_args(args)?;
            svc.delete_task(TaskId(parse_uuid(&p.id)?)).await?;
            to_json(Value::Null)
        }
        "list_webhooks" => to_json(svc.list_webhooks().await?),
        "save_webhook" => {
            #[derive(Deserialize)]
            struct Args {
                cmd: SaveWebhookCommand,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.save_webhook(p.cmd).await?)
        }
        "delete_webhook" => {
            #[derive(Deserialize)]
            struct Args {
                id: String,
            }
            let p: Args = parse_args(args)?;
            svc.delete_webhook(WebhookId(parse_uuid(&p.id)?)).await?;
            to_json(Value::Null)
        }
        "test_webhook" => {
            #[derive(Deserialize)]
            struct Args {
                id: String,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.test_webhook(WebhookId(parse_uuid(&p.id)?)).await?)
        }
        "get_blocker_status" => to_json(svc.blocker_status()),
        "get_extension_bridge_status" => to_json(ExtensionBridgeStatus {
            running: false,
            port: None,
            token: None,
            pairing_uri: None,
            last_heartbeat_ms: None,
        }),
        "rotate_extension_bridge_token" => Err(WebError::BadRequest(
            "El puente de extensión local solo está disponible en la app de escritorio".to_string(),
        )),
        "list_agenda_items" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                agenda_date: String,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.list_agenda_items(&p.agenda_date).await?)
        }
        "capture_agenda_item" => {
            #[derive(Deserialize)]
            struct Args {
                cmd: CaptureAgendaItemCommand,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.capture_agenda_item(p.cmd).await?)
        }
        "update_agenda_item" => {
            #[derive(Deserialize)]
            struct Args {
                cmd: UpdateAgendaItemCommand,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.update_agenda_item(p.cmd).await?)
        }
        "snooze_agenda_item" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                id: String,
                next_date: String,
            }
            let p: Args = parse_args(args)?;
            to_json(
                svc.snooze_agenda_item(AgendaItemId(parse_uuid(&p.id)?), p.next_date)
                    .await?,
            )
        }
        "dismiss_agenda_item" => {
            #[derive(Deserialize)]
            struct Args {
                id: String,
            }
            let p: Args = parse_args(args)?;
            to_json(
                svc.dismiss_agenda_item(AgendaItemId(parse_uuid(&p.id)?))
                    .await?,
            )
        }
        "delete_agenda_item" => {
            #[derive(Deserialize)]
            struct Args {
                id: String,
            }
            let p: Args = parse_args(args)?;
            svc.delete_agenda_item(AgendaItemId(parse_uuid(&p.id)?))
                .await?;
            to_json(Value::Null)
        }
        "promote_agenda_item_to_task" => {
            #[derive(Deserialize)]
            struct Args {
                cmd: PromoteAgendaToTaskCommand,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.promote_agenda_item_to_task(p.cmd).await?)
        }
        "promote_agenda_item_to_event" => {
            #[derive(Deserialize)]
            struct Args {
                cmd: PromoteAgendaToEventCommand,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.promote_agenda_item_to_event(p.cmd).await?)
        }
        "list_agenda_events" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                start_ms: i64,
                end_ms: i64,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.list_agenda_events(p.start_ms, p.end_ms).await?)
        }
        "save_agenda_event" => {
            #[derive(Deserialize)]
            struct Args {
                cmd: SaveAgendaEventCommand,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.save_agenda_event(p.cmd).await?)
        }
        "delete_agenda_event" => {
            #[derive(Deserialize)]
            struct Args {
                id: String,
            }
            let p: Args = parse_args(args)?;
            svc.delete_agenda_event(AgendaEventId(parse_uuid(&p.id)?))
                .await?;
            to_json(Value::Null)
        }
        "reschedule_agenda_event" => {
            #[derive(Deserialize)]
            struct Args {
                cmd: RescheduleAgendaEventCommand,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.reschedule_agenda_event(p.cmd).await?)
        }
        "restore_agenda_event" => {
            #[derive(Deserialize)]
            struct Args {
                id: String,
            }
            let p: Args = parse_args(args)?;
            to_json(
                svc.restore_agenda_event(AgendaEventId(parse_uuid(&p.id)?))
                    .await?,
            )
        }
        "pin_task_for_date" => {
            #[derive(Deserialize)]
            struct Args {
                id: String,
                date: Option<String>,
            }
            let p: Args = parse_args(args)?;
            to_json(
                svc.pin_task_for_date(TaskId(parse_uuid(&p.id)?), p.date)
                    .await?,
            )
        }
        "daily_time_budget" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                agenda_date: String,
                day_start_ms: i64,
                day_end_ms: i64,
            }
            let p: Args = parse_args(args)?;
            to_json(
                svc.daily_time_budget(&p.agenda_date, p.day_start_ms, p.day_end_ms)
                    .await?,
            )
        }
        "snooze_event_reminder" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                source: EventReminderSource,
                event_key: String,
                offset_mins: u16,
                scheduled_for_ms: i64,
                snooze_mins: u16,
            }
            let p: Args = parse_args(args)?;
            svc.snooze_event_reminder(
                p.source,
                p.event_key,
                p.offset_mins,
                p.scheduled_for_ms,
                p.snooze_mins,
            )
            .await?;
            to_json(Value::Null)
        }
        "dismiss_event_reminder" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                source: EventReminderSource,
                event_key: String,
                offset_mins: u16,
                scheduled_for_ms: i64,
            }
            let p: Args = parse_args(args)?;
            svc.dismiss_event_reminder(p.source, p.event_key, p.offset_mins, p.scheduled_for_ms)
                .await?;
            to_json(Value::Null)
        }
        "preview_plan_import" => {
            #[derive(Deserialize)]
            struct Args {
                cmd: PreviewPlanImportCommand,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.preview_plan_import(p.cmd).await?)
        }
        "execute_plan_import" => {
            #[derive(Deserialize)]
            struct Args {
                cmd: ExecutePlanImportCommand,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.execute_plan_import(p.cmd).await?)
        }
        "list_plan_imports" => {
            #[derive(Deserialize)]
            struct Args {
                limit: u32,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.list_plan_imports(p.limit).await?)
        }
        "undo_plan_import" => {
            #[derive(Deserialize)]
            struct Args {
                id: String,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.undo_plan_import(PlanImportId(parse_uuid(&p.id)?)).await?)
        }
        "export_plan_ppf" => {
            #[derive(Deserialize)]
            struct Args {
                cmd: ExportPlanCommand,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.export_plan_ppf(p.cmd).await?)
        }
        "list_plan_templates" => to_json(svc.list_plan_templates().await?),
        "save_plan_template" => {
            #[derive(Deserialize)]
            struct Args {
                cmd: SavePlanTemplateCommand,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.save_plan_template(p.cmd).await?)
        }
        "delete_plan_template" => {
            #[derive(Deserialize)]
            struct Args {
                id: String,
            }
            let p: Args = parse_args(args)?;
            svc.delete_plan_template(PlanTemplateId(parse_uuid(&p.id)?))
                .await?;
            to_json(Value::Null)
        }
        "get_ppf_ai_prompt" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                today_iso: String,
                timezone: String,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.get_ppf_ai_prompt(p.today_iso, p.timezone).await?)
        }
        "get_pending_idle" => to_json(svc.get_pending_idle().await),
        "resolve_idle" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                idle_ms: u64,
                resolution: IdleResolution,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.resolve_idle(p.idle_ms, p.resolution).await?)
        }
        "list_backups" => to_json(svc.list_backups().await?),
        "create_backup_now" => to_json(svc.create_backup_now().await?),
        "export_backup_to_path" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                destination_path: String,
            }
            let p: Args = parse_args(args)?;
            to_json(svc.export_backup_to_path(&p.destination_path).await?)
        }
        "restore_backup" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                backup_path: String,
            }
            let p: Args = parse_args(args)?;
            let report = svc.restore_backup(&p.backup_path).await?;
            if let Ok(prefs) = svc.get_preferences().await {
                let _ = state
                    .events_tx
                    .send(WebEvent::PreferencesUpdated(Box::new(prefs)));
            }
            to_json(report)
        }
        "get_mcp_status" => {
            let mut recent_activity = state
                .http_mcp_activity
                .lock()
                .map(|q| q.iter().cloned().collect::<Vec<_>>())
                .unwrap_or_default();
            if let Ok(guard) = state.mcp_bridge.lock() {
                if let Some(handle) = guard.as_ref() {
                    recent_activity.extend(handle.recent_activity());
                }
            }
            recent_activity.sort_by_key(|e| std::cmp::Reverse(e.timestamp_ms));
            recent_activity.truncate(MAX_MCP_ACTIVITY);

            let bridge_port = state
                .mcp_bridge
                .lock()
                .ok()
                .and_then(|g| g.as_ref().map(|h| h.port));
            let bridge_active = bridge_port.is_some() || state.config.mcp_bridge_token.is_some();

            let recommended_config_json = match state.config.mcp_public_url.as_deref() {
                Some(url) => serde_json::to_string_pretty(&json!({
                    "mcpServers": {
                        "pomodorum": {
                            "url": url,
                            "headers": {
                                "Authorization": "Bearer <MCP_AUTH_TOKEN>"
                            }
                        }
                    }
                }))
                .unwrap_or_default(),
                None => pomodorum_mcp::recommended_mcp_config_json(&state.config.data_dir),
            };

            to_json(McpStatusDto {
                bridge_active,
                bridge_port,
                binary_detected: pomodorum_mcp::resolve_mcp_binary_path().is_some(),
                data_dir: state.config.data_dir.to_string_lossy().to_string(),
                recommended_config_json,
                recent_activity,
            })
        }
        "get_sync_status" => {
            let status = state
                .sync_coordinator
                .status()
                .await
                .map_err(|e| WebError::BadRequest(e.to_string()))?;
            to_json(status)
        }
        "save_sync_config" => {
            #[derive(Deserialize)]
            struct Args {
                cmd: SaveSyncConfigCommand,
            }
            let p: Args = parse_args(args)?;
            let prev = state.sync_coordinator.status().await.ok();
            let is_p2p = p.cmd.mode == SyncTransportKind::P2p;
            let status = state
                .sync_coordinator
                .save_config(p.cmd)
                .await
                .map_err(|e| WebError::BadRequest(e.to_string()))?;
            state.live_handle.notify_config_changed();
            if is_p2p {
                let should_restart = prev.is_some_and(|pr| {
                    pr.p2p_port != status.p2p_port
                        || pr.device_name != status.device_name
                        || pr.e2ee_enabled != status.e2ee_enabled
                });
                if should_restart {
                    state.sync_coordinator.stop_p2p_listener().await;
                }
                let tx = state.events_tx.clone();
                let _ = state
                    .sync_coordinator
                    .ensure_p2p_listener(
                        None,
                        true,
                        Arc::new(move || {
                            let _ = tx.send(WebEvent::SyncDataChanged);
                        }),
                    )
                    .await;
                let refreshed = state
                    .sync_coordinator
                    .status()
                    .await
                    .map_err(|e| WebError::BadRequest(e.to_string()))?;
                return to_json(refreshed);
            } else {
                state.sync_coordinator.stop_p2p_listener().await;
            }
            to_json(status)
        }
        "pair_sync_server" => {
            #[derive(Deserialize)]
            struct Args {
                cmd: PairSyncServerCommand,
            }
            let p: Args = parse_args(args)?;
            let status = state
                .sync_coordinator
                .pair_http_server(p.cmd)
                .await
                .map_err(|e| WebError::BadRequest(e.to_string()))?;
            state.live_handle.notify_config_changed();
            to_json(status)
        }
        "sync_now" => {
            let report = state
                .sync_coordinator
                .sync_now()
                .await
                .map_err(|e| WebError::BadRequest(e.to_string()))?;
            if report.applied > 0 {
                let _ = state.events_tx.send(WebEvent::SyncDataChanged);
            }
            to_json(report)
        }
        "generate_p2p_pair_code" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                host_override: Option<String>,
            }
            let p: Args = parse_args(args)?;
            let tx = state.events_tx.clone();
            let info = state
                .sync_coordinator
                .generate_p2p_pair_code(
                    p.host_override,
                    Arc::new(move || {
                        let _ = tx.send(WebEvent::SyncDataChanged);
                    }),
                )
                .await
                .map_err(|e| WebError::BadRequest(e.to_string()))?;
            to_json(info)
        }
        "pair_p2p_peer" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                pair_uri: String,
            }
            let p: Args = parse_args(args)?;
            let status = state
                .sync_coordinator
                .pair_p2p_peer(&p.pair_uri)
                .await
                .map_err(|e| WebError::BadRequest(e.to_string()))?;
            if status.mode == SyncTransportKind::P2p {
                let tx = state.events_tx.clone();
                let _ = state
                    .sync_coordinator
                    .ensure_p2p_listener(
                        None,
                        true,
                        Arc::new(move || {
                            let _ = tx.send(WebEvent::SyncDataChanged);
                        }),
                    )
                    .await;
                let refreshed = state
                    .sync_coordinator
                    .status()
                    .await
                    .map_err(|e| WebError::BadRequest(e.to_string()))?;
                return to_json(refreshed);
            }
            to_json(status)
        }
        "remove_p2p_peer" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                peer_id: String,
            }
            let p: Args = parse_args(args)?;
            let status = state
                .sync_coordinator
                .remove_p2p_peer(parse_uuid(&p.peer_id)?)
                .await
                .map_err(|e| WebError::BadRequest(e.to_string()))?;
            to_json(status)
        }
        "discover_p2p_peers" => to_json(Vec::<DiscoveredLanPeer>::new()),
        "open_external_url" => to_json(Value::Null),
        "get_live_sync_status" => to_json(state.live_handle.status()),
        "resolve_live_sync_conflict" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                accept_remote: bool,
            }
            let p: Args = parse_args(args)?;
            if p.accept_remote {
                state.live_handle.accept_pending_remote().await;
            } else {
                state.live_handle.force_push_current().await;
            }
            to_json(Value::Null)
        }
        "check_for_updates" => to_json(AppUpdateInfoDto {
            current_version: env!("CARGO_PKG_VERSION").to_string(),
            available: false,
            latest_version: None,
            release_notes: None,
            published_at: None,
            release_url: state.config.releases_url.clone(),
            can_install_in_app: false,
            unsupported_reason: Some(
                "En modo web, las actualizaciones se gestionan mediante la imagen Docker de tu servidor. Descarga los instaladores nativos desde /downloads."
                    .to_string(),
            ),
        }),
        "install_available_update" => Err(WebError::BadRequest(
            "La instalación automática solo está disponible en la aplicación nativa de escritorio."
                .to_string(),
        )),
        other => Err(WebError::NotFound(format!(
            "Comando IPC desconocido: {other}"
        ))),
    }
}
