use pomodorum_domain::{
    AgendaEvent, AgendaEventId, AgendaItem, AgendaItemId, AgendaItemKind, CalendarAccountId,
    CalendarProviderKind, CategoryId, FocusRating, ImportConflictPolicy, Mood, PlanTemplateId,
    RecurrenceRule, Session, SessionId, Task, TaskId, TaskPriority, TaskStatus, WebhookEventKind,
    WebhookFormat, WebhookId,
};
use serde::{Deserialize, Serialize};

/// Comando para iniciar una sesión de enfoque.
#[derive(Clone, Debug, Deserialize)]
pub struct StartFocusCommand {
    pub category_id: Option<CategoryId>,
    #[serde(default)]
    pub task_id: Option<TaskId>,
    pub intention: String,
    #[serde(default)]
    pub notes: String,
    pub duration_mins_override: Option<u16>,
    pub skip_breathing: bool,
}

/// Comando para editar una sesión registrada en el historial.
#[derive(Clone, Debug, Deserialize)]
pub struct UpdateSessionCommand {
    pub session_id: SessionId,
    pub category_id: Option<CategoryId>,
    #[serde(default)]
    pub task_id: Option<TaskId>,
    pub intention: String,
    pub notes: String,
    pub rating: Option<FocusRating>,
    #[serde(default)]
    pub started_at_ms: Option<i64>,
    #[serde(default)]
    pub ended_at_ms: Option<i64>,
    #[serde(default)]
    pub paused_duration_ms: Option<u64>,
}

/// Comando ligero para mover o redimensionar una sesión directamente en el timeline.
#[derive(Clone, Debug, Deserialize)]
pub struct RescheduleSessionCommand {
    pub session_id: SessionId,
    pub started_at_ms: i64,
    pub ended_at_ms: i64,
    #[serde(default)]
    pub paused_duration_ms: Option<u64>,
}

/// Comando para dividir una sesión finalizada en dos sesiones contiguas.
#[derive(Clone, Debug, Deserialize)]
pub struct SplitSessionCommand {
    pub session_id: SessionId,
    pub split_at_ms: i64,
}

/// Resultado de dividir una sesión.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SplitSessionResult {
    pub first: Session,
    pub second: Session,
}

/// Comando para fusionar dos sesiones finalizadas del mismo tipo.
#[derive(Clone, Debug, Deserialize)]
pub struct MergeSessionsCommand {
    pub primary_session_id: SessionId,
    pub secondary_session_id: SessionId,
}

/// Comando para duplicar una sesión finalizada en el timeline.
#[derive(Clone, Debug, Deserialize)]
pub struct DuplicateSessionCommand {
    pub session_id: SessionId,
    #[serde(default)]
    pub started_at_ms: Option<i64>,
}

/// Comando ligero para mover o redimensionar un evento local de Agenda en el timeline.
#[derive(Clone, Debug, Deserialize)]
pub struct RescheduleAgendaEventCommand {
    pub id: AgendaEventId,
    pub starts_at_ms: i64,
    pub ends_at_ms: i64,
}

/// Comando para crear o actualizar una tarea en la lista To-Do.
#[derive(Clone, Debug, Deserialize)]
pub struct SaveTaskCommand {
    pub id: Option<TaskId>,
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub category_id: Option<CategoryId>,
    pub status: Option<TaskStatus>,
    pub priority: Option<TaskPriority>,
    pub estimated_mins: Option<u32>,
    pub due_at_ms: Option<i64>,
    #[serde(default)]
    pub pinned_for_date: Option<String>,
    #[serde(default)]
    pub recurrence_rule: Option<RecurrenceRule>,
}

/// Comando para capturar en caliente un ítem en la Agenda diaria.
#[derive(Clone, Debug, Deserialize)]
pub struct CaptureAgendaItemCommand {
    pub agenda_date: String,
    pub raw_text: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub kind: AgendaItemKind,
}

/// Comando para editar un ítem capturado en la Agenda diaria.
#[derive(Clone, Debug, Deserialize)]
pub struct UpdateAgendaItemCommand {
    pub id: AgendaItemId,
    pub agenda_date: String,
    pub raw_text: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub kind: AgendaItemKind,
}

/// Comando para promover atómicamente un ítem de Agenda hacia el To-Do List (`Task`).
#[derive(Clone, Debug, Deserialize)]
pub struct PromoteAgendaToTaskCommand {
    pub item_id: AgendaItemId,
    pub category_id: Option<CategoryId>,
    pub priority: Option<TaskPriority>,
    pub estimated_mins: Option<u32>,
    pub due_at_ms: Option<i64>,
    #[serde(default)]
    pub pinned_for_date: Option<String>,
    #[serde(default)]
    pub recurrence_rule: Option<RecurrenceRule>,
}

fn default_true() -> bool {
    true
}

/// Comando para analizar (*dry-run*) una planificación `PPF v1` antes de importar.
#[derive(Clone, Debug, Deserialize)]
pub struct PreviewPlanImportCommand {
    pub raw_json: String,
    #[serde(default)]
    pub anchor_date_override: Option<String>,
    #[serde(default)]
    pub conflict_policy: ImportConflictPolicy,
    #[serde(default)]
    pub default_timezone: Option<String>,
    #[serde(default)]
    pub excluded_task_indices: Vec<usize>,
    #[serde(default)]
    pub excluded_event_indices: Vec<usize>,
    #[serde(default = "default_true")]
    pub create_missing_categories: bool,
}

/// Comando para ejecutar atómicamente la importación de una planificación `PPF v1`.
#[derive(Clone, Debug, Deserialize)]
pub struct ExecutePlanImportCommand {
    pub raw_json: String,
    #[serde(default)]
    pub anchor_date_override: Option<String>,
    #[serde(default)]
    pub conflict_policy: ImportConflictPolicy,
    #[serde(default)]
    pub default_timezone: Option<String>,
    #[serde(default)]
    pub excluded_task_indices: Vec<usize>,
    #[serde(default)]
    pub excluded_event_indices: Vec<usize>,
    #[serde(default = "default_true")]
    pub create_missing_categories: bool,
}

/// Comando para exportar el rango o las tareas actuales al estándar abierto `PPF v1`.
#[derive(Clone, Debug, Deserialize)]
pub struct ExportPlanCommand {
    pub title: String,
    pub anchor_date: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub timezone: String,
    #[serde(default = "default_true")]
    pub include_tasks: bool,
    #[serde(default = "default_true")]
    pub include_agenda_items: bool,
    #[serde(default = "default_true")]
    pub include_events: bool,
    #[serde(default)]
    pub relative_dates: bool,
}

/// Comando para guardar o actualizar una plantilla reutilizable `PPF v1`.
#[derive(Clone, Debug, Deserialize)]
pub struct SavePlanTemplateCommand {
    pub id: Option<PlanTemplateId>,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub ppf_json: String,
}

/// Comando para promover atómicamente un ítem de Agenda hacia un evento local (`AgendaEvent`).
#[derive(Clone, Debug, Deserialize)]
pub struct PromoteAgendaToEventCommand {
    pub item_id: AgendaItemId,
    pub title: Option<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub location: String,
    pub meeting_url: Option<String>,
    pub category_id: Option<CategoryId>,
    pub linked_task_id: Option<TaskId>,
    pub starts_at_ms: i64,
    pub ends_at_ms: i64,
    #[serde(default)]
    pub all_day: bool,
    pub color_hex: String,
    #[serde(default)]
    pub reminder_offsets_mins: Option<Vec<u16>>,
}

/// Comando para crear o editar un evento propio local de Agenda.
#[derive(Clone, Debug, Deserialize)]
pub struct SaveAgendaEventCommand {
    pub id: Option<AgendaEventId>,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub location: String,
    pub meeting_url: Option<String>,
    pub category_id: Option<CategoryId>,
    pub linked_task_id: Option<TaskId>,
    pub starts_at_ms: i64,
    pub ends_at_ms: i64,
    #[serde(default)]
    pub all_day: bool,
    pub color_hex: String,
    #[serde(default)]
    pub reminder_offsets_mins: Option<Vec<u16>>,
}

/// Resultado de promover un ítem de Agenda a Task o Event.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgendaTaskPromotionResult {
    pub item: AgendaItem,
    pub task: Task,
}

/// Resultado de promover un ítem de Agenda a AgendaEvent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgendaEventPromotionResult {
    pub item: AgendaItem,
    pub event: AgendaEvent,
}

/// Comando para crear o actualizar un webhook saliente.
#[derive(Clone, Debug, Deserialize)]
pub struct SaveWebhookCommand {
    pub id: Option<WebhookId>,
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub format: WebhookFormat,
    #[serde(default)]
    pub events: Vec<WebhookEventKind>,
    pub enabled: bool,
    pub secret: Option<String>,
}

/// Comando para crear o actualizar una cuenta/suscripción de calendario externo.
#[derive(Clone, Debug, Deserialize)]
pub struct SaveCalendarAccountCommand {
    pub id: Option<CalendarAccountId>,
    pub provider: CalendarProviderKind,
    pub display_name: String,
    pub endpoint_url: String,
    pub calendar_href: Option<String>,
    pub username: Option<String>,
    pub secret: Option<String>,
    pub color_hex: String,
    pub read_enabled: bool,
    pub write_target: bool,
}

/// Comando para guardar o saltar la reflexión post-sesión.
#[derive(Clone, Debug, Deserialize)]
pub struct SaveReflectionCommand {
    pub session_id: SessionId,
    pub focus_score: Option<u8>,
    pub mood: Option<Mood>,
    pub rating: Option<FocusRating>,
    pub notes: String,
    pub start_break: bool,
    #[serde(default)]
    pub complete_task: bool,
}

/// Comando para registrar manualmente una sesión pasada desde el calendario.
#[derive(Clone, Debug, Deserialize)]
pub struct LogManualSessionCommand {
    pub category_id: Option<CategoryId>,
    #[serde(default)]
    pub task_id: Option<TaskId>,
    pub intention: String,
    pub notes: String,
    pub started_at_ms: i64,
    pub duration_mins: u16,
    pub rating: Option<FocusRating>,
}
