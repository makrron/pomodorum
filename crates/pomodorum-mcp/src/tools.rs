//! Registro de herramientas MCP, validación de parámetros y guardrails *human-in-the-loop*.

use jiff::civil::Date;
use jiff::tz::{AmbiguousOffset, TimeZone};
use jiff::Timestamp;
use pomodorum_app::{
    AppService, CaptureAgendaItemCommand, ExecutePlanImportCommand, ExportPlanCommand,
    PreviewPlanImportCommand, PromoteAgendaToTaskCommand, StartFocusCommand, TimerPhase,
};
use pomodorum_domain::{
    AgendaItemId, AgendaItemKind, CategoryId, ImportConflictPolicy, PlanImportId, TaskId,
    TaskPriority, TaskStatus,
};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::error::McpError;

/// Devuelve `true` si la herramienta modifica estado persistido o activo en la app.
pub fn is_mutating_tool(name: &str) -> bool {
    matches!(
        name,
        "capture_agenda_item"
            | "promote_agenda_item_to_task"
            | "snooze_agenda_item"
            | "dismiss_agenda_item"
            | "set_task_status"
            | "pin_task_for_date"
            | "update_active_notes"
            | "apply_plan_ppf"
            | "undo_plan_ppf"
            | "start_focus"
            | "pause_timer"
            | "resume_timer"
            | "finish_session"
            | "delete_task"
    )
}

/// Catálogo completo de herramientas MCP expuestas a los clientes de IA.
pub fn tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "get_daily_context",
            "description": "Obtiene el Time Budget real del día, eventos de Agenda, eventos externos cacheados, capturas pendientes, estado actual del temporizador y resumen de sesiones de hoy.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "date": {
                        "type": "string",
                        "description": "Fecha lógica YYYY-MM-DD (por defecto hoy en la zona horaria indicada)."
                    },
                    "timezone": {
                        "type": "string",
                        "description": "Zona horaria IANA, por ejemplo Europe/Madrid o UTC (por defecto UTC)."
                    }
                }
            }
        }),
        json!({
            "name": "list_tasks",
            "description": "Lista las tareas del To-Do List con sus estadísticas acumuladas (tiempo enfocado, sesiones), con filtros opcionales por estado o categoría.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "status": {
                        "type": "string",
                        "enum": ["todo", "in_progress", "done", "archived"]
                    },
                    "category_id": {
                        "type": "string",
                        "description": "UUID de la categoría a filtrar."
                    }
                }
            }
        }),
        json!({
            "name": "list_categories",
            "description": "Lista las categorías activas de Pomodorum con su ID, color hexadecimal y duración por defecto.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        }),
        json!({
            "name": "get_focus_analytics",
            "description": "Devuelve analítica de enfoque (total enfocado, tasa de completado, mejores horas, desglose por categoría y tarea) en una ventana de días.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "range": {
                        "type": "string",
                        "enum": ["today", "7d", "30d"],
                        "description": "Rango temporal predefinido (por defecto 7d)."
                    },
                    "timezone": {
                        "type": "string",
                        "description": "Zona horaria IANA (por defecto UTC)."
                    }
                }
            }
        }),
        json!({
            "name": "get_ppf_schema_guide",
            "description": "Devuelve la guía y prompt oficial del estándar abierto PPF v1 (pomodorum.plan/v1) lista para generar planes importables.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "date": {
                        "type": "string",
                        "description": "Fecha ancla YYYY-MM-DD opcional."
                    },
                    "timezone": {
                        "type": "string",
                        "description": "Zona horaria IANA opcional (por defecto UTC)."
                    }
                }
            }
        }),
        json!({
            "name": "list_recent_plan_imports",
            "description": "Lista los lotes recientes importados mediante PPF v1 (incluyendo su ID para poder revertir con undo_plan_ppf).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "limit": {
                        "type": "integer",
                        "minimum": 1,
                        "maximum": 50
                    }
                }
            }
        }),
        json!({
            "name": "capture_agenda_item",
            "description": "Captura un ítem en caliente en la bandeja de Agenda diaria (escritura reversible, no ensucia el To-Do principal).",
            "inputSchema": {
                "type": "object",
                "required": ["text"],
                "properties": {
                    "text": { "type": "string" },
                    "date": { "type": "string", "description": "YYYY-MM-DD (por defecto hoy)." },
                    "timezone": { "type": "string", "description": "Zona horaria IANA (por defecto UTC)." },
                    "kind": { "type": "string", "enum": ["task_draft", "event_draft", "note"] },
                    "notes": { "type": "string" }
                }
            }
        }),
        json!({
            "name": "preview_plan_ppf",
            "description": "Valida en seco (dry-run) un documento JSON PPF v1 frente al Time Budget y detecta conflictos o categorías faltantes sin modificar SQLite.",
            "inputSchema": {
                "type": "object",
                "required": ["ppf_json"],
                "properties": {
                    "ppf_json": { "type": "string" },
                    "anchor_date": { "type": "string" },
                    "policy": { "type": "string", "enum": ["skip", "update", "duplicate"] },
                    "timezone": { "type": "string" },
                    "create_missing_categories": { "type": "boolean" }
                }
            }
        }),
        json!({
            "name": "apply_plan_ppf",
            "description": "Importa atómicamente un documento PPF v1 validado registrando un lote en plan_imports + sync_outbox (reversible con undo_plan_ppf o desde la UI).",
            "inputSchema": {
                "type": "object",
                "required": ["ppf_json"],
                "properties": {
                    "ppf_json": { "type": "string" },
                    "anchor_date": { "type": "string" },
                    "policy": { "type": "string", "enum": ["skip", "update", "duplicate"] },
                    "timezone": { "type": "string" },
                    "create_missing_categories": { "type": "boolean" }
                }
            }
        }),
        json!({
            "name": "undo_plan_ppf",
            "description": "Revierte atómicamente (soft-delete + sync_outbox) las entidades creadas en un lote previo de importación PPF v1.",
            "inputSchema": {
                "type": "object",
                "required": ["import_id"],
                "properties": {
                    "import_id": { "type": "string", "description": "UUID del lote en plan_imports." }
                }
            }
        }),
        json!({
            "name": "start_focus",
            "description": "Inicia un bloque de enfoque en la app Pomodorum abierta. Requiere activar 'Permitir control del temporizador por MCP' en Ajustes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "intention": { "type": "string" },
                    "notes": { "type": "string" },
                    "category_id": { "type": "string" },
                    "task_id": { "type": "string" },
                    "duration_mins": { "type": "integer", "minimum": 1, "maximum": 180 },
                    "skip_breathing": { "type": "boolean" }
                }
            }
        }),
        json!({
            "name": "pause_timer",
            "description": "Pausa la sesión activa en la app Pomodorum abierta. Requiere activar 'Permitir control del temporizador por MCP' en Ajustes.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        }),
        json!({
            "name": "resume_timer",
            "description": "Reanuda una sesión pausada en la app Pomodorum abierta. Requiere activar 'Permitir control del temporizador por MCP' en Ajustes.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        }),
        json!({
            "name": "delete_task",
            "description": "Elimina (soft-delete) una tarea del To-Do List. Acción destructiva: requiere activar 'Permitir borrados destructivos por MCP' en Ajustes.",
            "inputSchema": {
                "type": "object",
                "required": ["task_id"],
                "properties": {
                    "task_id": { "type": "string" }
                }
            }
        }),
        json!({
            "name": "list_sessions",
            "description": "Lista sesiones registradas en un rango de fechas (con intención, notas, valoración, categoría y duración real).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "date_from": { "type": "string", "description": "YYYY-MM-DD (por defecto hoy)." },
                    "date_to": { "type": "string", "description": "YYYY-MM-DD inclusivo (por defecto date_from)." },
                    "timezone": { "type": "string", "description": "Zona horaria IANA (por defecto la del sistema)." },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 200 }
                }
            }
        }),
        json!({
            "name": "export_plan_ppf",
            "description": "Exporta las tareas, ítems de agenda y eventos del rango indicado al formato estándar PPF v1 (pomodorum.plan/v1).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": { "type": "string" },
                    "date_from": { "type": "string", "description": "YYYY-MM-DD (por defecto hoy)." },
                    "date_to": { "type": "string", "description": "YYYY-MM-DD inclusivo (por defecto date_from)." },
                    "timezone": { "type": "string" },
                    "include_tasks": { "type": "boolean" },
                    "include_agenda_items": { "type": "boolean" },
                    "include_events": { "type": "boolean" },
                    "relative_dates": { "type": "boolean" }
                }
            }
        }),
        json!({
            "name": "promote_agenda_item_to_task",
            "description": "Promueve un ítem capturado en caliente de la Agenda hacia el To-Do List estructurado en una transacción atómica.",
            "inputSchema": {
                "type": "object",
                "required": ["item_id"],
                "properties": {
                    "item_id": { "type": "string" },
                    "category_id": { "type": "string" },
                    "priority": { "type": "string", "enum": ["low", "medium", "high"] },
                    "estimated_mins": { "type": "integer", "minimum": 1, "maximum": 600 },
                    "pinned_for_date": { "type": "string", "description": "YYYY-MM-DD opcional para fijar como prioridad del día." }
                }
            }
        }),
        json!({
            "name": "snooze_agenda_item",
            "description": "Pospone un ítem capturado en caliente de la Agenda hacia otra fecha YYYY-MM-DD.",
            "inputSchema": {
                "type": "object",
                "required": ["item_id", "next_date"],
                "properties": {
                    "item_id": { "type": "string" },
                    "next_date": { "type": "string", "description": "Nueva fecha lógica YYYY-MM-DD." }
                }
            }
        }),
        json!({
            "name": "dismiss_agenda_item",
            "description": "Descarta un ítem capturado en caliente de la Agenda (estado reversible sin eliminar historial).",
            "inputSchema": {
                "type": "object",
                "required": ["item_id"],
                "properties": {
                    "item_id": { "type": "string" }
                }
            }
        }),
        json!({
            "name": "set_task_status",
            "description": "Cambia el estado de una tarea (todo, in_progress, done, archived).",
            "inputSchema": {
                "type": "object",
                "required": ["task_id", "status"],
                "properties": {
                    "task_id": { "type": "string" },
                    "status": { "type": "string", "enum": ["todo", "in_progress", "done", "archived"] }
                }
            }
        }),
        json!({
            "name": "pin_task_for_date",
            "description": "Fija o desfija una tarea como prioridad del día (YYYY-MM-DD o null para desfijar).",
            "inputSchema": {
                "type": "object",
                "required": ["task_id"],
                "properties": {
                    "task_id": { "type": "string" },
                    "date": { "type": ["string", "null"], "description": "YYYY-MM-DD o null para quitar de prioridades del día." }
                }
            }
        }),
        json!({
            "name": "finish_session",
            "description": "Finaliza o completa anticipadamente la sesión activa en la app Pomodorum abierta. Requiere activar 'Permitir control del temporizador por MCP' en Ajustes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "skip_reflection": { "type": "boolean" }
                }
            }
        }),
        json!({
            "name": "update_active_notes",
            "description": "Añade (o reemplaza) notas en la sesión de enfoque actualmente activa en la app abierta sin interrumpir el temporizador.",
            "inputSchema": {
                "type": "object",
                "required": ["notes"],
                "properties": {
                    "notes": { "type": "string" },
                    "append": { "type": "boolean", "description": "Si es true (por defecto), añade las notas al final en una nueva línea; si es false, reemplaza las notas actuales." }
                }
            }
        }),
    ]
}

/// Ejecuta una herramienta MCP aplicando los guardrails configurados en `Preferences`.
pub async fn execute_tool(
    service: &AppService,
    name: &str,
    args: Value,
    is_live_instance: bool,
) -> Result<Value, McpError> {
    let prefs = service.get_preferences().await?;
    if !prefs.mcp_enabled {
        return Err(McpError::Disabled);
    }

    match name {
        "get_daily_context" => exec_get_daily_context(service, args).await,
        "list_tasks" => exec_list_tasks(service, args).await,
        "list_sessions" => exec_list_sessions(service, args).await,
        "list_categories" => {
            let categories = service.list_categories().await?;
            Ok(json!({ "categories": categories }))
        }
        "get_focus_analytics" => exec_get_focus_analytics(service, args).await,
        "get_ppf_schema_guide" => exec_get_ppf_schema_guide(service, args).await,
        "export_plan_ppf" => exec_export_plan_ppf(service, args).await,
        "list_recent_plan_imports" => exec_list_recent_plan_imports(service, args).await,
        "capture_agenda_item" => exec_capture_agenda_item(service, args).await,
        "promote_agenda_item_to_task" => exec_promote_agenda_item_to_task(service, args).await,
        "snooze_agenda_item" => exec_snooze_agenda_item(service, args).await,
        "dismiss_agenda_item" => exec_dismiss_agenda_item(service, args).await,
        "set_task_status" => exec_set_task_status(service, args).await,
        "pin_task_for_date" => exec_pin_task_for_date(service, args).await,
        "update_active_notes" => {
            if !is_live_instance {
                return Err(McpError::LiveAppRequired);
            }
            exec_update_active_notes(service, args).await
        }
        "preview_plan_ppf" => exec_preview_plan_ppf(service, args).await,
        "apply_plan_ppf" => exec_apply_plan_ppf(service, args).await,
        "undo_plan_ppf" => exec_undo_plan_ppf(service, args).await,
        "start_focus" | "pause_timer" | "resume_timer" | "finish_session" => {
            if !prefs.mcp_allow_timer_control {
                return Err(McpError::PermissionDenied(
                    "El control directo del temporizador por MCP está desactivado en Ajustes"
                        .into(),
                ));
            }
            if !is_live_instance {
                return Err(McpError::LiveAppRequired);
            }
            match name {
                "start_focus" => exec_start_focus(service, args).await,
                "pause_timer" => Ok(json!({ "snapshot": service.pause().await? })),
                "resume_timer" => Ok(json!({ "snapshot": service.resume().await? })),
                "finish_session" => exec_finish_session(service, args).await,
                _ => Err(McpError::NotFound(name.to_string())),
            }
        }
        "delete_task" => {
            if !prefs.mcp_allow_destructive_actions {
                return Err(McpError::PermissionDenied(
                    "Los borrados destructivos por MCP están desactivados en Ajustes".into(),
                ));
            }
            exec_delete_task(service, args).await
        }
        _ => Err(McpError::NotFound(format!(
            "Herramienta desconocida: {name}"
        ))),
    }
}

async fn exec_get_daily_context(service: &AppService, args: Value) -> Result<Value, McpError> {
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Params {
        date: Option<String>,
        timezone: Option<String>,
    }

    let params: Params = parse_params(args)?;
    let (date_iso, day_start_ms, day_end_ms, tz_name) =
        resolve_day_window(params.date.as_deref(), params.timezone.as_deref())?;

    let time_budget = service
        .daily_time_budget(&date_iso, day_start_ms, day_end_ms)
        .await?;
    let agenda_items = service.list_agenda_items(&date_iso).await?;
    let agenda_events = service.list_agenda_events(day_start_ms, day_end_ms).await?;
    let external_events = service
        .list_external_events(day_start_ms, day_end_ms)
        .await?;
    let sessions = service.sessions_in_range(day_start_ms, day_end_ms).await?;
    let pinned_tasks = service
        .list_tasks()
        .await?
        .into_iter()
        .filter(|entry| {
            entry.task.pinned_for_date.as_deref() == Some(date_iso.as_str())
                && !matches!(entry.task.status, TaskStatus::Done | TaskStatus::Archived)
        })
        .collect::<Vec<_>>();
    let day_summary = service.summary_in_range(day_start_ms, day_end_ms).await?;
    let timer_snapshot = service.snapshot().await;

    Ok(json!({
        "date": date_iso,
        "timezone": tz_name,
        "time_budget": time_budget,
        "pinned_tasks": pinned_tasks,
        "agenda_items": agenda_items,
        "agenda_events": agenda_events,
        "external_events": external_events,
        "sessions": sessions,
        "day_summary": day_summary,
        "today_summary": day_summary,
        "timer_snapshot": timer_snapshot,
    }))
}

async fn exec_list_tasks(service: &AppService, args: Value) -> Result<Value, McpError> {
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Params {
        status: Option<TaskStatus>,
        category_id: Option<String>,
    }

    let params: Params = parse_params(args)?;
    let category_filter = match params.category_id.as_deref() {
        Some(raw) if !raw.trim().is_empty() => {
            let id = Uuid::parse_str(raw.trim())
                .map_err(|_| McpError::InvalidParams("category_id no es un UUID válido".into()))?;
            Some(CategoryId(id))
        }
        _ => None,
    };

    let tasks = service
        .list_tasks()
        .await?
        .into_iter()
        .filter(|entry| {
            let status_ok = params
                .status
                .is_none_or(|expected| entry.task.status == expected);
            let category_ok = category_filter.is_none_or(|cat| entry.task.category_id == Some(cat));
            status_ok && category_ok
        })
        .collect::<Vec<_>>();

    Ok(json!({ "tasks": tasks }))
}

async fn exec_get_focus_analytics(service: &AppService, args: Value) -> Result<Value, McpError> {
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Params {
        range: Option<String>,
        timezone: Option<String>,
    }

    let params: Params = parse_params(args)?;
    let range = params.range.as_deref().unwrap_or("7d");
    let (_, today_start_ms, day_end_ms, tz_name) =
        resolve_day_window(None, params.timezone.as_deref())?;

    let days_back = match range {
        "today" => 0_i64,
        "7d" => 6_i64,
        "30d" => 29_i64,
        other => {
            return Err(McpError::InvalidParams(format!(
                "range inválido '{other}', usa today | 7d | 30d"
            )));
        }
    };
    let start_ms = today_start_ms - days_back * 86_400_000;
    let report = service.analytics_report(start_ms, day_end_ms).await?;

    Ok(json!({
        "range": range,
        "timezone": tz_name,
        "start_utc_ms": start_ms,
        "end_utc_ms": day_end_ms,
        "report": report,
    }))
}

async fn exec_get_ppf_schema_guide(service: &AppService, args: Value) -> Result<Value, McpError> {
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Params {
        date: Option<String>,
        timezone: Option<String>,
    }

    let params: Params = parse_params(args)?;
    let (date_iso, _, _, tz_name) =
        resolve_day_window(params.date.as_deref(), params.timezone.as_deref())?;
    let prompt = service
        .get_ppf_ai_prompt(date_iso.clone(), tz_name.clone())
        .await?;

    Ok(json!({
        "schema": "pomodorum.plan/v1",
        "anchor_date": date_iso,
        "timezone": tz_name,
        "prompt": prompt,
    }))
}

async fn exec_list_recent_plan_imports(
    service: &AppService,
    args: Value,
) -> Result<Value, McpError> {
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Params {
        limit: Option<u32>,
    }

    let params: Params = parse_params(args)?;
    let limit = params.limit.unwrap_or(10).clamp(1, 50);
    let imports = service.list_plan_imports(limit).await?;
    Ok(json!({ "imports": imports }))
}

async fn exec_capture_agenda_item(service: &AppService, args: Value) -> Result<Value, McpError> {
    #[derive(Deserialize)]
    struct Params {
        text: String,
        #[serde(default)]
        date: Option<String>,
        #[serde(default)]
        timezone: Option<String>,
        #[serde(default)]
        kind: AgendaItemKind,
        #[serde(default)]
        notes: String,
    }

    let params: Params = parse_params(args)?;
    let (date_iso, _, _, _) =
        resolve_day_window(params.date.as_deref(), params.timezone.as_deref())?;

    let item = service
        .capture_agenda_item(CaptureAgendaItemCommand {
            agenda_date: date_iso,
            raw_text: params.text,
            notes: params.notes,
            kind: params.kind,
        })
        .await?;

    Ok(json!({ "item": item }))
}

async fn exec_preview_plan_ppf(service: &AppService, args: Value) -> Result<Value, McpError> {
    #[derive(Deserialize)]
    struct Params {
        ppf_json: String,
        #[serde(default)]
        anchor_date: Option<String>,
        #[serde(default)]
        policy: ImportConflictPolicy,
        #[serde(default)]
        timezone: Option<String>,
        #[serde(default = "default_true")]
        create_missing_categories: bool,
    }

    let params: Params = parse_params(args)?;
    let preview = service
        .preview_plan_import(PreviewPlanImportCommand {
            raw_json: params.ppf_json,
            anchor_date_override: params.anchor_date,
            conflict_policy: params.policy,
            default_timezone: params.timezone,
            excluded_task_indices: Vec::new(),
            excluded_event_indices: Vec::new(),
            create_missing_categories: params.create_missing_categories,
        })
        .await?;

    Ok(json!({ "preview": preview }))
}

async fn exec_apply_plan_ppf(service: &AppService, args: Value) -> Result<Value, McpError> {
    #[derive(Deserialize)]
    struct Params {
        ppf_json: String,
        #[serde(default)]
        anchor_date: Option<String>,
        #[serde(default)]
        policy: ImportConflictPolicy,
        #[serde(default)]
        timezone: Option<String>,
        #[serde(default = "default_true")]
        create_missing_categories: bool,
    }

    let params: Params = parse_params(args)?;
    let record = service
        .execute_plan_import(ExecutePlanImportCommand {
            raw_json: params.ppf_json,
            anchor_date_override: params.anchor_date,
            conflict_policy: params.policy,
            default_timezone: params.timezone,
            excluded_task_indices: Vec::new(),
            excluded_event_indices: Vec::new(),
            create_missing_categories: params.create_missing_categories,
        })
        .await?;

    Ok(json!({ "import_record": record }))
}

async fn exec_undo_plan_ppf(service: &AppService, args: Value) -> Result<Value, McpError> {
    #[derive(Deserialize)]
    struct Params {
        import_id: String,
    }

    let params: Params = parse_params(args)?;
    let uuid = Uuid::parse_str(params.import_id.trim())
        .map_err(|_| McpError::InvalidParams("import_id no es un UUID válido".into()))?;
    let record = service.undo_plan_import(PlanImportId(uuid)).await?;
    Ok(json!({ "reverted_import": record }))
}

async fn exec_start_focus(service: &AppService, args: Value) -> Result<Value, McpError> {
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Params {
        intention: String,
        notes: String,
        category_id: Option<String>,
        task_id: Option<String>,
        duration_mins: Option<u16>,
        skip_breathing: bool,
    }

    let params: Params = parse_params(args)?;
    let category_id = match params.category_id.as_deref() {
        Some(raw) if !raw.trim().is_empty() => {
            let uuid = Uuid::parse_str(raw.trim())
                .map_err(|_| McpError::InvalidParams("category_id no es un UUID válido".into()))?;
            Some(CategoryId(uuid))
        }
        _ => None,
    };
    let task_id = match params.task_id.as_deref() {
        Some(raw) if !raw.trim().is_empty() => {
            let uuid = Uuid::parse_str(raw.trim())
                .map_err(|_| McpError::InvalidParams("task_id no es un UUID válido".into()))?;
            Some(TaskId(uuid))
        }
        _ => None,
    };

    let snapshot = service
        .start_focus(StartFocusCommand {
            category_id,
            task_id,
            intention: params.intention,
            notes: params.notes,
            duration_mins_override: params.duration_mins,
            skip_breathing: params.skip_breathing,
        })
        .await?;

    Ok(json!({ "snapshot": snapshot }))
}

async fn exec_delete_task(service: &AppService, args: Value) -> Result<Value, McpError> {
    #[derive(Deserialize)]
    struct Params {
        task_id: String,
    }

    let params: Params = parse_params(args)?;
    let uuid = Uuid::parse_str(params.task_id.trim())
        .map_err(|_| McpError::InvalidParams("task_id no es un UUID válido".into()))?;
    service.delete_task(TaskId(uuid)).await?;
    Ok(json!({ "deleted_task_id": uuid.to_string() }))
}

async fn exec_list_sessions(service: &AppService, args: Value) -> Result<Value, McpError> {
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Params {
        date_from: Option<String>,
        date_to: Option<String>,
        timezone: Option<String>,
        limit: Option<usize>,
    }

    let params: Params = parse_params(args)?;
    let (from_iso, start_ms, default_end_ms, tz_name) =
        resolve_day_window(params.date_from.as_deref(), params.timezone.as_deref())?;
    let (to_iso, _, end_ms) = match params
        .date_to
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => {
            let (iso, _, end, _) = resolve_day_window(Some(raw), Some(&tz_name))?;
            (iso, start_ms, end)
        }
        None => (from_iso.clone(), start_ms, default_end_ms),
    };
    if end_ms < start_ms {
        return Err(McpError::InvalidParams(
            "date_to debe ser igual o posterior a date_from".into(),
        ));
    }

    let limit = params.limit.unwrap_or(50).clamp(1, 200);
    let mut sessions = service.sessions_in_range(start_ms, end_ms).await?;
    if sessions.len() > limit {
        sessions.truncate(limit);
    }

    Ok(json!({
        "date_from": from_iso,
        "date_to": to_iso,
        "timezone": tz_name,
        "sessions": sessions,
    }))
}

async fn exec_export_plan_ppf(service: &AppService, args: Value) -> Result<Value, McpError> {
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Params {
        title: Option<String>,
        date_from: Option<String>,
        date_to: Option<String>,
        timezone: Option<String>,
        include_tasks: Option<bool>,
        include_agenda_items: Option<bool>,
        include_events: Option<bool>,
        relative_dates: Option<bool>,
    }

    let params: Params = parse_params(args)?;
    let (from_iso, start_ms, default_end_ms, tz_name) =
        resolve_day_window(params.date_from.as_deref(), params.timezone.as_deref())?;
    let end_ms = match params
        .date_to
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => resolve_day_window(Some(raw), Some(&tz_name))?.2,
        None => default_end_ms,
    };
    if end_ms < start_ms {
        return Err(McpError::InvalidParams(
            "date_to debe ser igual o posterior a date_from".into(),
        ));
    }

    let title = params
        .title
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Plan Pomodorum ({from_iso})"));

    let ppf_json = service
        .export_plan_ppf(ExportPlanCommand {
            title,
            anchor_date: from_iso.clone(),
            start_ms,
            end_ms,
            timezone: tz_name.clone(),
            include_tasks: params.include_tasks.unwrap_or(true),
            include_agenda_items: params.include_agenda_items.unwrap_or(true),
            include_events: params.include_events.unwrap_or(true),
            relative_dates: params.relative_dates.unwrap_or(false),
        })
        .await?;

    Ok(json!({
        "anchor_date": from_iso,
        "timezone": tz_name,
        "ppf_json": ppf_json,
    }))
}

async fn exec_promote_agenda_item_to_task(
    service: &AppService,
    args: Value,
) -> Result<Value, McpError> {
    #[derive(Deserialize)]
    struct Params {
        item_id: String,
        #[serde(default)]
        category_id: Option<String>,
        #[serde(default)]
        priority: Option<TaskPriority>,
        #[serde(default)]
        estimated_mins: Option<u32>,
        #[serde(default)]
        pinned_for_date: Option<String>,
    }

    let params: Params = parse_params(args)?;
    let item_uuid = Uuid::parse_str(params.item_id.trim())
        .map_err(|_| McpError::InvalidParams("item_id no es un UUID válido".into()))?;
    let category_id = match params.category_id.as_deref() {
        Some(raw) if !raw.trim().is_empty() => {
            let uuid = Uuid::parse_str(raw.trim())
                .map_err(|_| McpError::InvalidParams("category_id no es un UUID válido".into()))?;
            Some(CategoryId(uuid))
        }
        _ => None,
    };

    let result = service
        .promote_agenda_item_to_task(PromoteAgendaToTaskCommand {
            item_id: AgendaItemId(item_uuid),
            category_id,
            priority: params.priority,
            estimated_mins: params.estimated_mins,
            due_at_ms: None,
            pinned_for_date: params.pinned_for_date,
            recurrence_rule: None,
        })
        .await?;

    Ok(json!({ "promotion": result }))
}

async fn exec_snooze_agenda_item(service: &AppService, args: Value) -> Result<Value, McpError> {
    #[derive(Deserialize)]
    struct Params {
        item_id: String,
        next_date: String,
    }

    let params: Params = parse_params(args)?;
    let uuid = Uuid::parse_str(params.item_id.trim())
        .map_err(|_| McpError::InvalidParams("item_id no es un UUID válido".into()))?;
    let item = service
        .snooze_agenda_item(AgendaItemId(uuid), params.next_date)
        .await?;
    Ok(json!({ "item": item }))
}

async fn exec_dismiss_agenda_item(service: &AppService, args: Value) -> Result<Value, McpError> {
    #[derive(Deserialize)]
    struct Params {
        item_id: String,
    }

    let params: Params = parse_params(args)?;
    let uuid = Uuid::parse_str(params.item_id.trim())
        .map_err(|_| McpError::InvalidParams("item_id no es un UUID válido".into()))?;
    let item = service.dismiss_agenda_item(AgendaItemId(uuid)).await?;
    Ok(json!({ "item": item }))
}

async fn exec_set_task_status(service: &AppService, args: Value) -> Result<Value, McpError> {
    #[derive(Deserialize)]
    struct Params {
        task_id: String,
        status: TaskStatus,
    }

    let params: Params = parse_params(args)?;
    let uuid = Uuid::parse_str(params.task_id.trim())
        .map_err(|_| McpError::InvalidParams("task_id no es un UUID válido".into()))?;
    let task = service.set_task_status(TaskId(uuid), params.status).await?;
    Ok(json!({ "task": task }))
}

async fn exec_pin_task_for_date(service: &AppService, args: Value) -> Result<Value, McpError> {
    #[derive(Deserialize)]
    struct Params {
        task_id: String,
        #[serde(default)]
        date: Option<String>,
    }

    let params: Params = parse_params(args)?;
    let uuid = Uuid::parse_str(params.task_id.trim())
        .map_err(|_| McpError::InvalidParams("task_id no es un UUID válido".into()))?;
    let task = service.pin_task_for_date(TaskId(uuid), params.date).await?;
    Ok(json!({ "task": task }))
}

async fn exec_finish_session(service: &AppService, args: Value) -> Result<Value, McpError> {
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Params {
        skip_reflection: bool,
    }

    let params: Params = parse_params(args)?;
    let snap = service.snapshot().await;
    let updated = match snap.phase {
        TimerPhase::Focusing | TimerPhase::Paused => service.complete_early().await?,
        TimerPhase::FocusOverflow => service.finish_session(params.skip_reflection).await?,
        _ => {
            return Err(McpError::InvalidParams(format!(
                "No hay ninguna sesión de enfoque activa para finalizar (fase actual: {:?})",
                snap.phase
            )));
        }
    };
    Ok(json!({ "snapshot": updated }))
}

async fn exec_update_active_notes(service: &AppService, args: Value) -> Result<Value, McpError> {
    #[derive(Deserialize)]
    struct Params {
        notes: String,
        #[serde(default = "default_true")]
        append: bool,
    }

    let params: Params = parse_params(args)?;
    let snap = service.snapshot().await;
    if matches!(snap.phase, TimerPhase::Idle | TimerPhase::Reflecting) {
        return Err(McpError::InvalidParams(
            "No hay una sesión activa para actualizar sus notas".into(),
        ));
    }

    let next_notes = if params.append && !snap.notes.trim().is_empty() {
        format!("{}\n{}", snap.notes.trim_end(), params.notes)
    } else {
        params.notes
    };

    let updated = service.update_active_notes(next_notes).await?;
    Ok(json!({ "snapshot": updated }))
}

fn parse_params<T: for<'de> Deserialize<'de>>(args: Value) -> Result<T, McpError> {
    let normalized = if args.is_null() { json!({}) } else { args };
    serde_json::from_value(normalized)
        .map_err(|err| McpError::InvalidParams(format!("esquema de argumentos inválido: {err}")))
}

fn default_true() -> bool {
    true
}

fn resolve_day_window(
    date_opt: Option<&str>,
    timezone_opt: Option<&str>,
) -> Result<(String, i64, i64, String), McpError> {
    let (tz_name, tz) = match timezone_opt.map(str::trim).filter(|s| !s.is_empty()) {
        Some(explicit) => {
            let parsed = TimeZone::get(explicit).map_err(|_| {
                McpError::InvalidParams(format!("zona horaria IANA desconocida: '{explicit}'"))
            })?;
            (explicit.to_string(), parsed)
        }
        None => {
            let sys = TimeZone::system();
            match sys.iana_name() {
                Some(name) => (name.to_string(), sys),
                None => ("UTC".to_string(), TimeZone::UTC),
            }
        }
    };

    let date: Date = match date_opt.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => raw.parse::<Date>().map_err(|_| {
            McpError::InvalidParams(format!(
                "fecha inválida '{raw}', formato esperado YYYY-MM-DD"
            ))
        })?,
        None => Timestamp::now().to_zoned_datetime(tz.clone()).date(),
    };

    let next_day = date
        .tomorrow()
        .map_err(|_| McpError::InvalidParams(format!("fecha fuera de rango: {date}")))?;
    let start_ms = local_midnight_ms(&tz, date)?;
    let end_ms = local_midnight_ms(&tz, next_day)?;
    Ok((date.to_string(), start_ms, end_ms, tz_name))
}

fn local_midnight_ms(tz: &TimeZone, date: Date) -> Result<i64, McpError> {
    let midnight = date.at(0, 0, 0, 0);
    let amb = tz.to_ambiguous_timestamp(midnight);
    if matches!(amb.offset(), AmbiguousOffset::Gap { .. }) {
        return Err(McpError::InvalidParams(format!(
            "medianoche inexistente por transición DST en {date}"
        )));
    }
    let ts = amb.earlier().map_err(|_| {
        McpError::InvalidParams(format!(
            "medianoche inexistente por transición DST en {date}"
        ))
    })?;
    Ok(ts.as_millisecond())
}
