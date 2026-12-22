//! Estándar abierto de importación y exportación de planificaciones (`PPF v1` / `pomodorum.plan/v1`).
//!
//! Este módulo es 100% puro (cero I/O, cero acceso al reloj o sistema de archivos):
//! parsea, normaliza y valida documentos JSON estructurados para ser generados
//! por herramientas propias, plantillas o asistentes de IA.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::model::{
    validate_agenda_date, validate_duration_mins, validate_hex_color, validate_recurrence_rule,
    RecurrenceRule, TaskPriority, TimeBudgetSummary, UiLanguage,
};

/// Identificador canónico de esquema de la versión 1 del formato de planificación.
pub const PPF_V1_SCHEMA: &str = "pomodorum.plan/v1";

fn default_ppf_cat_duration() -> u16 {
    25
}

fn default_true() -> bool {
    true
}

/// Metadatos de una planificación `PPF v1`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PpfMeta {
    pub title: String,
    pub description: String,
    pub timezone: Option<String>,
    pub anchor_date: Option<String>,
}

/// Categoría declarada dentro de un plan `PPF v1`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PpfCategory {
    pub name: String,
    pub color_hex: String,
    #[serde(default = "default_ppf_cat_duration")]
    pub default_duration_mins: u16,
}

/// Destino dentro de Pomodorum para una tarea importada.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PpfTaskDestination {
    #[default]
    Todo,
    AgendaInbox,
}

/// Fecha límite relativa al `anchor_date` del plan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PpfRelativeDue {
    pub day_offset: i32,
    #[serde(default)]
    pub time: Option<String>,
}

/// Representación flexible de recurrencia en `PPF v1` (string corto o regla estructurada).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PpfRecurrence {
    Short(String),
    Rule(RecurrenceRule),
}

impl PpfRecurrence {
    /// Convierte la representación `PPF v1` en `Option<RecurrenceRule>` validada.
    pub fn to_rule(&self) -> Result<Option<RecurrenceRule>, String> {
        match self {
            Self::Short(raw) => match raw.trim().to_ascii_lowercase().as_str() {
                "" | "none" => Ok(None),
                "daily" => Ok(Some(RecurrenceRule::Daily)),
                "weekdays" => Ok(Some(RecurrenceRule::Weekdays)),
                other => Err(format!(
                    "recurrencia '{other}' inválida; usa 'none', 'daily', 'weekdays' o {{ \"kind\": \"weekly\", \"days\": [1,3,5] }}"
                )),
            },
            Self::Rule(rule) => validate_recurrence_rule(rule)
                .map(Some)
                .map_err(|e| e.to_string()),
        }
    }
}

/// Tarea declarada en un plan `PPF v1`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PpfTask {
    #[serde(default)]
    pub external_key: Option<String>,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub priority: TaskPriority,
    #[serde(default)]
    pub estimated_mins: Option<u32>,
    #[serde(default)]
    pub estimated_sessions: Option<u32>,
    #[serde(default)]
    pub due_at: Option<String>,
    #[serde(default)]
    pub due_relative: Option<PpfRelativeDue>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub recurrence: Option<PpfRecurrence>,
    #[serde(default)]
    pub destination: PpfTaskDestination,
}

/// Horario relativo al `anchor_date` para un evento en `PPF v1`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PpfRelativeEventTime {
    pub day_offset: i32,
    #[serde(default)]
    pub start_time: Option<String>,
    #[serde(default)]
    pub duration_mins: Option<u32>,
}

/// Destino objetivo de un evento importado en `PPF v1`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PpfEventTarget {
    #[default]
    Agenda,
    ExternalCalendar,
}

/// Evento temporal declarado en un plan `PPF v1`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PpfEvent {
    #[serde(default)]
    pub external_key: Option<String>,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub meeting_url: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub starts_at: Option<String>,
    #[serde(default)]
    pub ends_at: Option<String>,
    #[serde(default)]
    pub relative: Option<PpfRelativeEventTime>,
    #[serde(default)]
    pub all_day: bool,
    #[serde(default)]
    pub reminders_mins: Option<Vec<u16>>,
    #[serde(default)]
    pub linked_task_key: Option<String>,
    #[serde(default)]
    pub color_hex: Option<String>,
    #[serde(default)]
    pub target: PpfEventTarget,
}

/// Documento raíz completo del estándar abierto `pomodorum.plan/v1`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PpfDocument {
    pub schema: String,
    #[serde(default)]
    pub plan_id: Option<String>,
    #[serde(default)]
    pub meta: PpfMeta,
    #[serde(default)]
    pub categories: Vec<PpfCategory>,
    #[serde(default)]
    pub tasks: Vec<PpfTask>,
    #[serde(default)]
    pub events: Vec<PpfEvent>,
}

/// Severidad de un diagnóstico de validación `PPF v1`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PpfIssueSeverity {
    Error,
    Warning,
}

/// Diagnóstico estructurado con ruta exacta del campo en el documento `PPF v1`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PpfValidationIssue {
    pub path: String,
    pub message: String,
    pub severity: PpfIssueSeverity,
}

/// Acción que se ejecutará sobre un elemento en la importación.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PpfItemAction {
    Create,
    Update,
    Skip,
    Duplicate,
}

/// Categoría proyectada en la vista previa *dry-run*.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PpfPreviewCategory {
    pub name: String,
    pub color_hex: String,
    pub default_duration_mins: u16,
    pub action: PpfItemAction,
}

/// Tarea proyectada en la vista previa *dry-run*.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PpfPreviewTask {
    pub index: usize,
    pub external_key: Option<String>,
    pub title: String,
    pub category_name: Option<String>,
    pub priority: TaskPriority,
    pub estimated_mins: Option<u32>,
    pub target_date: Option<String>,
    pub destination: PpfTaskDestination,
    pub recurrence_rule: Option<RecurrenceRule>,
    pub action: PpfItemAction,
}

/// Evento proyectado en la vista previa *dry-run*.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PpfPreviewEvent {
    pub index: usize,
    pub external_key: Option<String>,
    pub title: String,
    pub category_name: Option<String>,
    pub starts_at_ms: i64,
    pub ends_at_ms: i64,
    pub all_day: bool,
    pub date_iso: String,
    pub linked_task_key: Option<String>,
    pub action: PpfItemAction,
}

/// Impacto comparativo del *Time Budget* para una fecha afectada por el plan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PpfDayBudgetPreview {
    pub agenda_date: String,
    pub before: TimeBudgetSummary,
    pub after: TimeBudgetSummary,
}

/// Resultado completo del análisis *dry-run* antes de confirmar la importación.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PpfPreview {
    pub valid: bool,
    pub plan_id: Option<String>,
    pub title: String,
    pub description: String,
    pub resolved_anchor_date: String,
    pub resolved_timezone: String,
    #[serde(default = "default_true")]
    pub can_import: bool,
    pub issues: Vec<PpfValidationIssue>,
    pub categories: Vec<PpfPreviewCategory>,
    pub tasks: Vec<PpfPreviewTask>,
    pub events: Vec<PpfPreviewEvent>,
    pub day_budgets: Vec<PpfDayBudgetPreview>,
    pub total_estimated_task_mins: u32,
    pub total_event_mins: u32,
}

/// Elimina bloques de código Markdown (```` ```json ... ``` ````) si una IA envolvió la salida.
pub fn strip_markdown_json_fence(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(after_open) = trimmed.strip_prefix("```") {
        if let Some(newline_pos) = after_open.find('\n') {
            let body = &after_open[newline_pos + 1..];
            if let Some(end_fence) = body.rfind("```") {
                return body[..end_fence].trim();
            }
            return body.trim();
        }
    }
    trimmed
}

/// Valida una hora en formato `HH:MM` (24 horas, `00..=23` y `00..=59`).
pub fn validate_hhmm(raw: &str) -> Result<(u32, u32), String> {
    let trimmed = raw.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() != 5
        || bytes[2] != b':'
        || !bytes[0..2].iter().all(u8::is_ascii_digit)
        || !bytes[3..5].iter().all(u8::is_ascii_digit)
    {
        return Err(format!("hora '{raw}' inválida; se espera formato HH:MM"));
    }
    let hour: u32 = trimmed[0..2]
        .parse()
        .map_err(|_| format!("hora '{raw}' inválida"))?;
    let min: u32 = trimmed[3..5]
        .parse()
        .map_err(|_| format!("hora '{raw}' inválida"))?;
    if hour > 23 || min > 59 {
        return Err(format!("hora '{raw}' fuera de rango (00:00..23:59)"));
    }
    Ok((hour, min))
}

fn push_issue(
    issues: &mut Vec<PpfValidationIssue>,
    path: impl Into<String>,
    message: impl Into<String>,
    severity: PpfIssueSeverity,
) {
    issues.push(PpfValidationIssue {
        path: path.into(),
        message: message.into(),
        severity,
    });
}

/// Parsea y valida un documento `PPF v1` (`pomodorum.plan/v1`) devolviendo errores y avisos por ruta.
pub fn parse_and_validate_ppf_v1(
    raw_json: &str,
) -> Result<(PpfDocument, Vec<PpfValidationIssue>), Vec<PpfValidationIssue>> {
    let clean = strip_markdown_json_fence(raw_json);
    if clean.is_empty() {
        return Err(vec![PpfValidationIssue {
            path: "$".to_string(),
            message: "el contenido JSON está vacío".to_string(),
            severity: PpfIssueSeverity::Error,
        }]);
    }

    let mut doc: PpfDocument = match serde_json::from_str(clean) {
        Ok(d) => d,
        Err(err) => {
            return Err(vec![PpfValidationIssue {
                path: "$".to_string(),
                message: format!("JSON inválido: {err}"),
                severity: PpfIssueSeverity::Error,
            }]);
        }
    };

    let mut issues = Vec::new();

    if doc.schema.trim() != PPF_V1_SCHEMA {
        push_issue(
            &mut issues,
            "schema",
            format!(
                "se esperaba '{PPF_V1_SCHEMA}', se recibió '{}'",
                doc.schema.trim()
            ),
            PpfIssueSeverity::Error,
        );
    }

    doc.plan_id = doc
        .plan_id
        .take()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    doc.meta.title = doc.meta.title.trim().to_string();
    doc.meta.description = doc.meta.description.trim().to_string();
    doc.meta.timezone = doc
        .meta
        .timezone
        .take()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    if let Some(raw_anchor) = doc.meta.anchor_date.take() {
        match validate_agenda_date(&raw_anchor) {
            Ok(valid) => doc.meta.anchor_date = Some(valid),
            Err(err) => push_issue(
                &mut issues,
                "meta.anchor_date",
                err.to_string(),
                PpfIssueSeverity::Error,
            ),
        }
    }

    let mut declared_categories: HashMap<String, String> = HashMap::new();
    for (idx, cat) in doc.categories.iter_mut().enumerate() {
        cat.name = cat.name.trim().to_string();
        cat.color_hex = cat.color_hex.trim().to_string();
        if cat.name.is_empty() {
            push_issue(
                &mut issues,
                format!("categories[{idx}].name"),
                "el nombre de categoría no puede estar vacío",
                PpfIssueSeverity::Error,
            );
        } else {
            let key = cat.name.to_ascii_lowercase();
            if let std::collections::hash_map::Entry::Vacant(e) = declared_categories.entry(key) {
                e.insert(cat.name.clone());
            } else {
                push_issue(
                    &mut issues,
                    format!("categories[{idx}].name"),
                    format!("categoría duplicada '{}'", cat.name),
                    PpfIssueSeverity::Warning,
                );
            }
        }
        if let Err(err) = validate_hex_color(&cat.color_hex) {
            push_issue(
                &mut issues,
                format!("categories[{idx}].color_hex"),
                err.to_string(),
                PpfIssueSeverity::Error,
            );
        }
        if let Err(err) = validate_duration_mins(cat.default_duration_mins) {
            push_issue(
                &mut issues,
                format!("categories[{idx}].default_duration_mins"),
                err.to_string(),
                PpfIssueSeverity::Error,
            );
        }
    }

    let mut task_keys = HashSet::new();
    for (idx, task) in doc.tasks.iter_mut().enumerate() {
        task.title = task.title.trim().to_string();
        task.description = task.description.trim().to_string();
        task.external_key = task
            .external_key
            .take()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        task.category = task
            .category
            .take()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        if task.title.is_empty() {
            push_issue(
                &mut issues,
                format!("tasks[{idx}].title"),
                "el título de la tarea no puede estar vacío",
                PpfIssueSeverity::Error,
            );
        }

        if let Some(key) = &task.external_key {
            if !task_keys.insert(key.clone()) {
                push_issue(
                    &mut issues,
                    format!("tasks[{idx}].external_key"),
                    format!("external_key '{key}' repetido dentro del mismo plan"),
                    PpfIssueSeverity::Warning,
                );
            }
        }

        if let Some(cat_name) = &task.category {
            if !declared_categories.contains_key(&cat_name.to_ascii_lowercase()) {
                push_issue(
                    &mut issues,
                    format!("tasks[{idx}].category"),
                    format!(
                        "la categoría '{cat_name}' no figura en categories[]; se buscará en el workspace o se creará si activas la opción"
                    ),
                    PpfIssueSeverity::Warning,
                );
            }
        }

        if let Some(mins) = task.estimated_mins {
            if mins == 0 {
                push_issue(
                    &mut issues,
                    format!("tasks[{idx}].estimated_mins"),
                    "estimated_mins debe ser mayor que 0",
                    PpfIssueSeverity::Error,
                );
            }
        }
        if let Some(sessions) = task.estimated_sessions {
            if sessions == 0 {
                push_issue(
                    &mut issues,
                    format!("tasks[{idx}].estimated_sessions"),
                    "estimated_sessions debe ser mayor que 0",
                    PpfIssueSeverity::Error,
                );
            }
        }

        if task.due_at.is_some() && task.due_relative.is_some() {
            push_issue(
                &mut issues,
                format!("tasks[{idx}]"),
                "indica due_at y due_relative a la vez; due_at tendrá prioridad",
                PpfIssueSeverity::Warning,
            );
        }

        if let Some(rel) = &task.due_relative {
            if let Some(time) = &rel.time {
                if let Err(msg) = validate_hhmm(time) {
                    push_issue(
                        &mut issues,
                        format!("tasks[{idx}].due_relative.time"),
                        msg,
                        PpfIssueSeverity::Error,
                    );
                }
            }
        }

        if let Some(rec) = &task.recurrence {
            if let Err(msg) = rec.to_rule() {
                push_issue(
                    &mut issues,
                    format!("tasks[{idx}].recurrence"),
                    msg,
                    PpfIssueSeverity::Error,
                );
            }
        }
    }

    let mut event_keys = HashSet::new();
    for (idx, ev) in doc.events.iter_mut().enumerate() {
        ev.title = ev.title.trim().to_string();
        ev.description = ev.description.trim().to_string();
        ev.location = ev.location.trim().to_string();
        ev.external_key = ev
            .external_key
            .take()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        ev.category = ev
            .category
            .take()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        ev.meeting_url = ev
            .meeting_url
            .take()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        ev.linked_task_key = ev
            .linked_task_key
            .take()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        if ev.title.is_empty() {
            push_issue(
                &mut issues,
                format!("events[{idx}].title"),
                "el título del evento no puede estar vacío",
                PpfIssueSeverity::Error,
            );
        }

        if let Some(key) = &ev.external_key {
            if !event_keys.insert(key.clone()) {
                push_issue(
                    &mut issues,
                    format!("events[{idx}].external_key"),
                    format!("external_key '{key}' repetido dentro del mismo plan"),
                    PpfIssueSeverity::Warning,
                );
            }
        }

        if let Some(color) = ev.color_hex.take() {
            let trimmed = color.trim().to_string();
            if !trimmed.is_empty() {
                if let Err(err) = validate_hex_color(&trimmed) {
                    push_issue(
                        &mut issues,
                        format!("events[{idx}].color_hex"),
                        err.to_string(),
                        PpfIssueSeverity::Error,
                    );
                } else {
                    ev.color_hex = Some(trimmed);
                }
            }
        }

        if let Some(cat_name) = &ev.category {
            if !declared_categories.contains_key(&cat_name.to_ascii_lowercase()) {
                push_issue(
                    &mut issues,
                    format!("events[{idx}].category"),
                    format!(
                        "la categoría '{cat_name}' no figura en categories[]; se buscará en el workspace"
                    ),
                    PpfIssueSeverity::Warning,
                );
            }
        }

        if let Some(linked_key) = &ev.linked_task_key {
            if !task_keys.contains(linked_key) {
                push_issue(
                    &mut issues,
                    format!("events[{idx}].linked_task_key"),
                    format!(
                        "linked_task_key '{linked_key}' no está en tasks[] del plan (se intentará enlazar con tareas existentes si existen)"
                    ),
                    PpfIssueSeverity::Warning,
                );
            }
        }

        if ev.target == PpfEventTarget::ExternalCalendar {
            push_issue(
                &mut issues,
                format!("events[{idx}].target"),
                "target 'external_calendar' no está soportado directamente en PPF v1; se importará como evento local en Agenda",
                PpfIssueSeverity::Warning,
            );
        }

        let has_absolute = ev.starts_at.is_some() || ev.ends_at.is_some();
        let has_relative = ev.relative.is_some();

        if has_absolute && has_relative {
            push_issue(
                &mut issues,
                format!("events[{idx}]"),
                "indica horario absoluto (starts_at/ends_at) O relativo (relative), no ambos",
                PpfIssueSeverity::Error,
            );
        } else if has_absolute {
            if ev.starts_at.is_none() {
                push_issue(
                    &mut issues,
                    format!("events[{idx}].starts_at"),
                    "falta starts_at",
                    PpfIssueSeverity::Error,
                );
            }
            if ev.ends_at.is_none() && !ev.all_day {
                push_issue(
                    &mut issues,
                    format!("events[{idx}].ends_at"),
                    "falta ends_at (o marca all_day: true)",
                    PpfIssueSeverity::Error,
                );
            }
        } else if let Some(rel) = &ev.relative {
            if let Some(start_time) = &rel.start_time {
                if let Err(msg) = validate_hhmm(start_time) {
                    push_issue(
                        &mut issues,
                        format!("events[{idx}].relative.start_time"),
                        msg,
                        PpfIssueSeverity::Error,
                    );
                }
            } else if !ev.all_day {
                push_issue(
                    &mut issues,
                    format!("events[{idx}].relative.start_time"),
                    "falta relative.start_time (HH:MM) o all_day: true",
                    PpfIssueSeverity::Error,
                );
            }
            if !ev.all_day && rel.duration_mins.unwrap_or(0) == 0 {
                push_issue(
                    &mut issues,
                    format!("events[{idx}].relative.duration_mins"),
                    "relative.duration_mins debe ser mayor que 0",
                    PpfIssueSeverity::Error,
                );
            }
        } else {
            push_issue(
                &mut issues,
                format!("events[{idx}]"),
                "el evento necesita starts_at/ends_at o relative",
                PpfIssueSeverity::Error,
            );
        }
    }

    let has_errors = issues.iter().any(|i| i.severity == PpfIssueSeverity::Error);
    if has_errors {
        Err(issues)
    } else {
        Ok((doc, issues))
    }
}

/// JSON Schema Draft 2020-12 oficial de `pomodorum.plan/v1` para compartir con IAs o validadores.
pub fn ppf_v1_json_schema() -> serde_json::Value {
    let categories_schema = json!({
        "type": "array",
        "items": {
            "type": "object",
            "required": ["name", "color_hex"],
            "properties": {
                "name": { "type": "string" },
                "color_hex": { "type": "string", "pattern": "^#[0-9A-Fa-f]{6}$" },
                "default_duration_mins": { "type": "integer", "minimum": 1, "maximum": 180 }
            }
        }
    });
    let recurrence_schema = json!({
        "oneOf": [
            { "enum": ["none", "daily", "weekdays"] },
            {
                "type": "object",
                "required": ["kind", "days"],
                "properties": {
                    "kind": { "const": "weekly" },
                    "days": {
                        "type": "array",
                        "items": { "type": "integer", "minimum": 1, "maximum": 7 }
                    }
                }
            }
        ]
    });
    let tasks_schema = json!({
        "type": "array",
        "items": {
            "type": "object",
            "required": ["title"],
            "properties": {
                "external_key": { "type": "string" },
                "title": { "type": "string" },
                "description": { "type": "string" },
                "category": { "type": "string" },
                "priority": { "enum": ["low", "medium", "high"] },
                "estimated_mins": { "type": "integer", "minimum": 1 },
                "estimated_sessions": { "type": "integer", "minimum": 1 },
                "due_at": { "type": "string" },
                "due_relative": {
                    "type": "object",
                    "required": ["day_offset"],
                    "properties": {
                        "day_offset": { "type": "integer" },
                        "time": { "type": "string", "pattern": "^\\d{2}:\\d{2}$" }
                    }
                },
                "pinned": { "type": "boolean" },
                "recurrence": recurrence_schema,
                "destination": { "enum": ["todo", "agenda_inbox"] }
            }
        }
    });
    let events_schema = json!({
        "type": "array",
        "items": {
            "type": "object",
            "required": ["title"],
            "properties": {
                "external_key": { "type": "string" },
                "title": { "type": "string" },
                "description": { "type": "string" },
                "location": { "type": "string" },
                "meeting_url": { "type": "string" },
                "category": { "type": "string" },
                "starts_at": { "type": "string" },
                "ends_at": { "type": "string" },
                "relative": {
                    "type": "object",
                    "required": ["day_offset"],
                    "properties": {
                        "day_offset": { "type": "integer" },
                        "start_time": { "type": "string", "pattern": "^\\d{2}:\\d{2}$" },
                        "duration_mins": { "type": "integer", "minimum": 1 }
                    }
                },
                "all_day": { "type": "boolean" },
                "reminders_mins": { "type": "array", "items": { "type": "integer", "minimum": 0 } },
                "linked_task_key": { "type": "string" },
                "color_hex": { "type": "string", "pattern": "^#[0-9A-Fa-f]{6}$" },
                "target": { "enum": ["agenda", "external_calendar"] }
            }
        }
    });
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "https://pomodorum.local/schemas/pomodorum.plan.v1.json",
        "title": "Pomodorum Plan Format (PPF v1)",
        "type": "object",
        "required": ["schema"],
        "properties": {
            "schema": { "const": PPF_V1_SCHEMA },
            "plan_id": { "type": "string" },
            "meta": {
                "type": "object",
                "properties": {
                    "title": { "type": "string" },
                    "description": { "type": "string" },
                    "timezone": { "type": "string" },
                    "anchor_date": { "type": "string", "pattern": "^\\d{4}-\\d{2}-\\d{2}$" }
                }
            },
            "categories": categories_schema,
            "tasks": tasks_schema,
            "events": events_schema
        }
    })
}

/// Genera un prompt listo para pegar en ChatGPT/Claude/Gemini y obtener un JSON `PPF v1` válido.
pub fn ppf_v1_ai_prompt_template(language: UiLanguage, today_iso: &str, timezone: &str) -> String {
    let example = json!({
        "schema": PPF_V1_SCHEMA,
        "plan_id": "plan-ejemplo",
        "meta": {
            "title": "Planificación semanal enfocada",
            "description": "Bloques de Deep Work y reuniones clave",
            "timezone": timezone,
            "anchor_date": today_iso
        },
        "categories": [
            { "name": "Deep Work", "color_hex": "#3B82F6", "default_duration_mins": 50 },
            { "name": "Gestión", "color_hex": "#F59E0B", "default_duration_mins": 25 }
        ],
        "tasks": [
            {
                "external_key": "task-1",
                "title": "Bloque principal del proyecto",
                "description": "Subtareas y criterio de cierre",
                "category": "Deep Work",
                "priority": "high",
                "estimated_mins": 100,
                "due_relative": { "day_offset": 0, "time": "18:00" },
                "pinned": true,
                "recurrence": "none",
                "destination": "todo"
            }
        ],
        "events": [
            {
                "external_key": "evt-1",
                "title": "Revisión / bloque reservado",
                "category": "Deep Work",
                "relative": { "day_offset": 0, "start_time": "09:30", "duration_mins": 60 },
                "all_day": false,
                "reminders_mins": [15, 5],
                "linked_task_key": "task-1",
                "target": "agenda"
            }
        ]
    });
    let pretty_example = serde_json::to_string_pretty(&example).unwrap_or_default();

    match language {
        UiLanguage::Es => format!(
            "Eres un planificador de enfoque profundo para Pomodorum.\n\
Devuelve ÚNICAMENTE un JSON válido que siga exactamente el estándar `pomodorum.plan/v1` (sin texto extra fuera del JSON).\n\n\
Reglas del formato:\n\
- \"schema\": debe ser exactamente \"pomodorum.plan/v1\".\n\
- \"meta.anchor_date\": fecha YYYY-MM-DD (hoy es {today_iso}) y \"meta.timezone\": \"{timezone}\".\n\
- \"categories[]\": name, color_hex (#RRGGBB), default_duration_mins (1..180).\n\
- \"tasks[]\": external_key único en el plan, title, description, category, \
priority (low|medium|high), estimated_mins (>0) o estimated_sessions (>0), \
due_relative ({{day_offset, time HH:MM}}) o due_at (ISO 8601), pinned (bool), \
recurrence (\"none\"|\"daily\"|\"weekdays\" o {{\"kind\":\"weekly\",\"days\":[1..7]}}), \
destination (\"todo\"|\"agenda_inbox\").\n\
- \"events[]\": external_key único, title, category, \
relative ({{day_offset, start_time HH:MM, duration_mins}}) o starts_at/ends_at ISO 8601, \
all_day (bool), reminders_mins ([15, 5]), \
linked_task_key (opcional, referencia un external_key de tasks[]), target (\"agenda\").\n\n\
Ejemplo válido de referencia:\n\
```json\n{pretty_example}\n```\n\n\
Mi objetivo / plan que quiero estructurar es:\n[ESCRIBE AQUÍ TUS OBJETIVOS, TAREAS Y HORARIOS]"
        ),
        UiLanguage::En => format!(
            "You are a deep-focus planner for Pomodorum.\n\
Return ONLY a valid JSON document matching `pomodorum.plan/v1` strictly (no extra prose outside JSON).\n\n\
Format rules:\n\
- \"schema\": must be exactly \"pomodorum.plan/v1\".\n\
- \"meta.anchor_date\": YYYY-MM-DD date (today is {today_iso}) and \"meta.timezone\": \"{timezone}\".\n\
- \"categories[]\": name, color_hex (#RRGGBB), default_duration_mins (1..180).\n\
- \"tasks[]\": unique external_key within the plan, title, description, category, \
priority (low|medium|high), estimated_mins (>0) or estimated_sessions (>0), \
due_relative ({{day_offset, time HH:MM}}) or due_at (ISO 8601), pinned (bool), \
recurrence (\"none\"|\"daily\"|\"weekdays\" or {{\"kind\":\"weekly\",\"days\":[1..7]}}), \
destination (\"todo\"|\"agenda_inbox\").\n\
- \"events[]\": unique external_key, title, category, \
relative ({{day_offset, start_time HH:MM, duration_mins}}) or ISO 8601 starts_at/ends_at, \
all_day (bool), reminders_mins ([15, 5]), \
linked_task_key (optional, references a tasks[] external_key), target (\"agenda\").\n\n\
Valid reference example:\n\
```json\n{pretty_example}\n```\n\n\
My goals, tasks, and schedule to structure:\n[WRITE YOUR GOALS, TASKS, AND SCHEDULE HERE]"
        ),
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn parses_valid_ppf_document_with_markdown_fence() {
        let raw = r##"```json
        {
          "schema": "pomodorum.plan/v1",
          "plan_id": "sprint-50",
          "meta": {
            "title": "Sprint 50",
            "timezone": "Europe/Madrid",
            "anchor_date": "2026-12-14"
          },
          "categories": [
            { "name": "Deep Work", "color_hex": "#3B82F6", "default_duration_mins": 50 }
          ],
          "tasks": [
            {
              "external_key": "t-1",
              "title": "Refactor OAuth2",
              "category": "Deep Work",
              "priority": "high",
              "estimated_sessions": 3,
              "due_relative": { "day_offset": 1, "time": "18:00" },
              "recurrence": "weekdays",
              "destination": "todo"
            }
          ],
          "events": [
            {
              "external_key": "e-1",
              "title": "Focus block",
              "category": "Deep Work",
              "relative": { "day_offset": 0, "start_time": "09:30", "duration_mins": 90 },
              "linked_task_key": "t-1",
              "reminders_mins": [15, 5]
            }
          ]
        }
        ```"##;

        let (doc, warnings) = parse_and_validate_ppf_v1(raw).expect("debe parsear plan válido");
        assert!(warnings.is_empty());
        assert_eq!(doc.plan_id.as_deref(), Some("sprint-50"));
        assert_eq!(doc.tasks.len(), 1);
        assert_eq!(
            doc.tasks[0].recurrence.as_ref().unwrap().to_rule().unwrap(),
            Some(RecurrenceRule::Weekdays)
        );
        assert_eq!(doc.events.len(), 1);
    }

    #[test]
    fn reports_exact_paths_for_schema_and_field_errors() {
        let raw = r#"{
          "schema": "wrong/v0",
          "meta": { "anchor_date": "2026-02-30" },
          "categories": [{ "name": "", "color_hex": "blue", "default_duration_mins": 240 }],
          "tasks": [{ "title": "   ", "estimated_mins": 0, "due_relative": { "day_offset": 0, "time": "25:99" } }],
          "events": [{ "title": "Meet", "relative": { "day_offset": 0, "start_time": "09:00", "duration_mins": 0 } }]
        }"#;

        let issues = parse_and_validate_ppf_v1(raw).expect_err("debe devolver errores");
        let paths: Vec<&str> = issues.iter().map(|i| i.path.as_str()).collect();
        assert!(paths.contains(&"schema"));
        assert!(paths.contains(&"meta.anchor_date"));
        assert!(paths.contains(&"categories[0].name"));
        assert!(paths.contains(&"categories[0].color_hex"));
        assert!(paths.contains(&"categories[0].default_duration_mins"));
        assert!(paths.contains(&"tasks[0].title"));
        assert!(paths.contains(&"tasks[0].estimated_mins"));
        assert!(paths.contains(&"tasks[0].due_relative.time"));
        assert!(paths.contains(&"events[0].relative.duration_mins"));
    }

    #[test]
    fn emits_warnings_for_due_precedence_and_external_calendar_target() {
        let raw = r#"{
          "schema": "pomodorum.plan/v1",
          "tasks": [
            {
              "title": "Revisar entrega",
              "due_at": "2026-12-14T18:00:00Z",
              "due_relative": { "day_offset": 1 }
            }
          ],
          "events": [
            {
              "title": "Sync externa",
              "relative": { "day_offset": 0, "start_time": "10:00", "duration_mins": 30 },
              "target": "external_calendar"
            }
          ]
        }"#;

        let (_, issues) = parse_and_validate_ppf_v1(raw).expect("debe parsear con avisos");
        assert!(issues
            .iter()
            .any(|i| i.severity == PpfIssueSeverity::Warning && i.path == "tasks[0]"));
        assert!(issues
            .iter()
            .any(|i| i.severity == PpfIssueSeverity::Warning && i.path == "events[0].target"));
    }

    #[test]
    fn ai_prompt_and_schema_are_well_formed() {
        let schema = ppf_v1_json_schema();
        assert_eq!(schema["properties"]["schema"]["const"], PPF_V1_SCHEMA);
        let prompt = ppf_v1_ai_prompt_template(UiLanguage::Es, "2026-12-14", "Europe/Madrid");
        assert!(prompt.contains("pomodorum.plan/v1"));
        assert!(prompt.contains("2026-12-14"));
    }

    proptest! {
        #[test]
        fn hhmm_validation_accepts_all_valid_clock_minutes(h in 0u32..24, m in 0u32..60) {
            let formatted = format!("{h:02}:{m:02}");
            let parsed = validate_hhmm(&formatted).expect("hora válida");
            prop_assert_eq!(parsed, (h, m));
        }
    }
}
