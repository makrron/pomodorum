//! Entidades y value objects de Pomodorum.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::DomainError;

/// Identificador único de sesión (UUIDv7).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SessionId(pub Uuid);

/// Identificador único de categoría (UUIDv7).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CategoryId(pub Uuid);

/// Identificador único de reflexión (UUIDv7).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ReflectionId(pub Uuid);

/// Identificador único de evento de sesión (UUIDv7).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EventId(pub Uuid);

/// Identificador único de regla de bloqueo (UUIDv7).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BlockRuleId(pub Uuid);

/// Identificador único de cuenta o suscripción de calendario (UUIDv7).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CalendarAccountId(pub Uuid);

/// Identificador único de evento externo cacheado (UUIDv7).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ExternalEventId(pub Uuid);

/// Identificador único de tarea (UUIDv7).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TaskId(pub Uuid);

/// Identificador único de ítem en la Agenda diaria (UUIDv7).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AgendaItemId(pub Uuid);

/// Identificador único de evento propio de Agenda (UUIDv7).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AgendaEventId(pub Uuid);

/// Identificador único de un lote de importación PPF v1 (UUIDv7).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PlanImportId(pub Uuid);

/// Identificador único de una plantilla de planificación guardada (UUIDv7).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PlanTemplateId(pub Uuid);

/// Regla de recurrencia simple para tareas repetitivas.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RecurrenceRule {
    Daily,
    Weekdays,
    /// Días ISO de la semana (`1 = Lunes .. 7 = Domingo`).
    Weekly {
        days: Vec<u8>,
    },
}

/// Normaliza y valida una regla de recurrencia.
pub fn validate_recurrence_rule(rule: &RecurrenceRule) -> Result<RecurrenceRule, DomainError> {
    match rule {
        RecurrenceRule::Daily => Ok(RecurrenceRule::Daily),
        RecurrenceRule::Weekdays => Ok(RecurrenceRule::Weekdays),
        RecurrenceRule::Weekly { days } => {
            let mut normalized = Vec::with_capacity(days.len());
            for &day in days {
                if !(1..=7).contains(&day) {
                    return Err(DomainError::InvalidRecurrenceRule(format!(
                        "día semanal fuera de rango 1..=7: {day}"
                    )));
                }
                if !normalized.contains(&day) {
                    normalized.push(day);
                }
            }
            if normalized.is_empty() {
                return Err(DomainError::InvalidRecurrenceRule(
                    "la recurrencia semanal requiere al menos un día (1..=7)".to_string(),
                ));
            }
            normalized.sort_unstable();
            Ok(RecurrenceRule::Weekly { days: normalized })
        }
    }
}

/// Estado de ciclo de vida de una tarea.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    #[default]
    Todo,
    InProgress,
    Done,
    Archived,
}

/// Prioridad de una tarea.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TaskPriority {
    Low,
    #[default]
    Medium,
    High,
}

/// Tarea gestionada en la lista To-Do y vinculable a sesiones de enfoque.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub id: TaskId,
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub category_id: Option<CategoryId>,
    #[serde(default)]
    pub status: TaskStatus,
    #[serde(default)]
    pub priority: TaskPriority,
    pub estimated_mins: Option<u32>,
    pub due_at_ms: Option<i64>,
    #[serde(default)]
    pub pinned_for_date: Option<String>,
    #[serde(default)]
    pub recurrence_rule: Option<RecurrenceRule>,
    #[serde(default)]
    pub source_plan_id: Option<PlanImportId>,
    #[serde(default)]
    pub external_key: Option<String>,
    pub sort_order: i32,
    pub completed_at_ms: Option<i64>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub deleted_at_ms: Option<i64>,
}

impl Task {
    /// Crea y valida una nueva tarea.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: TaskId,
        title: impl Into<String>,
        description: impl Into<String>,
        category_id: Option<CategoryId>,
        priority: TaskPriority,
        estimated_mins: Option<u32>,
        due_at_ms: Option<i64>,
        sort_order: i32,
        now_utc_ms: i64,
    ) -> Result<Self, DomainError> {
        let title = title.into().trim().to_string();
        if title.is_empty() {
            return Err(DomainError::EmptyTaskTitle);
        }
        Ok(Self {
            id,
            title,
            description: description.into().trim().to_string(),
            category_id,
            status: TaskStatus::Todo,
            priority,
            estimated_mins: estimated_mins.filter(|&m| m > 0),
            due_at_ms,
            pinned_for_date: None,
            recurrence_rule: None,
            source_plan_id: None,
            external_key: None,
            sort_order,
            completed_at_ms: None,
            created_at_ms: now_utc_ms,
            updated_at_ms: now_utc_ms,
            deleted_at_ms: None,
        })
    }
}

/// Proveedor de calendario soportado.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CalendarProviderKind {
    IcsFeed,
    CalDav,
    SystemNative,
    Google,
    Microsoft,
}

/// Estado de exportación de una sesión hacia un calendario externo.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CalendarExportStatus {
    Pending,
    Synced,
    DeletePending,
    Failed,
}

fn default_true() -> bool {
    true
}

/// Subcalendario descubierto dentro de una cuenta CalDAV (p. ej. iCloud/Nextcloud).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarSubcalendar {
    pub href: String,
    pub display_name: String,
    pub color_hex: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

/// Cuenta o suscripción de calendario configurada por el usuario.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarAccount {
    pub id: CalendarAccountId,
    pub provider: CalendarProviderKind,
    pub display_name: String,
    pub endpoint_url: String,
    pub calendar_href: Option<String>,
    pub username: Option<String>,
    pub color_hex: String,
    pub read_enabled: bool,
    pub write_target: bool,
    #[serde(default)]
    pub subcalendars: Vec<CalendarSubcalendar>,
    pub sync_cursor: Option<String>,
    pub last_synced_at_ms: Option<i64>,
    pub last_error: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub deleted_at_ms: Option<i64>,
}

/// Evento de calendario externo cacheado localmente en SQLite.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalCalendarEvent {
    pub id: ExternalEventId,
    pub account_id: CalendarAccountId,
    pub external_uid: String,
    pub title: String,
    pub description: String,
    pub location: String,
    pub meeting_url: Option<String>,
    pub starts_at_ms: i64,
    pub ends_at_ms: i64,
    pub all_day: bool,
    pub color_hex: String,
    pub calendar_name: String,
    pub is_pomodorum_export: bool,
    pub updated_at_ms: i64,
}

/// Registro de exportación idempotente de una sesión hacia un calendario externo.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionCalendarExport {
    pub session_id: SessionId,
    pub account_id: CalendarAccountId,
    pub external_uid: String,
    pub external_etag: Option<String>,
    pub status: CalendarExportStatus,
    pub last_error: Option<String>,
    pub updated_at_ms: i64,
}

/// Resultado agregado de una sincronización de calendarios.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarSyncSummary {
    pub synced_accounts: u32,
    pub imported_events: u32,
    pub exported_sessions: u32,
    pub errors: Vec<String>,
}

/// Calendario nativo descubierto en el sistema operativo actual.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemCalendarInfo {
    pub id: String,
    pub name: String,
    pub color_hex: String,
    pub writable: bool,
    pub source_hint: String,
}

/// Tipo de bloque temporal.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionKind {
    Focus,
    ShortBreak,
    LongBreak,
}

/// Estado persistido de una sesión.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    Active,
    Completed,
    Abandoned,
}

/// Tipo de descanso sugerido tras un bloque de enfoque.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BreakKind {
    Short,
    Long,
}

/// Valoración de foco estilo Session (`Focused ↑`, `Neutral →`, `Distracted ↓`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FocusRating {
    Focused,
    Neutral,
    Distracted,
}

/// Estado de ánimo reportado en la reflexión post-sesión.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mood {
    Energized,
    Focused,
    Neutral,
    Tired,
    Distracted,
}

impl From<Mood> for FocusRating {
    fn from(mood: Mood) -> Self {
        match mood {
            Mood::Energized | Mood::Focused => Self::Focused,
            Mood::Neutral | Mood::Tired => Self::Neutral,
            Mood::Distracted => Self::Distracted,
        }
    }
}

/// Sonido ambiental de fondo configurable durante el enfoque.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundSound {
    #[default]
    None,
    Ticking,
    BrownNoise,
    Rain,
}

/// Tipo de regla de bloqueo de distracciones.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockRuleType {
    Website,
    App,
}

/// Regla de bloqueo de sitios web o aplicaciones.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockRule {
    pub id: BlockRuleId,
    pub rule_type: BlockRuleType,
    pub pattern: String,
    pub enabled: bool,
    #[serde(default)]
    pub category_id: Option<CategoryId>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub deleted_at_ms: Option<i64>,
}

/// Idioma de la interfaz de usuario.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum UiLanguage {
    #[default]
    Es,
    En,
}

/// Preferencia visual de tema.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

/// Categoría con código de color y duración sugerida.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Category {
    pub id: CategoryId,
    pub name: String,
    pub color_hex: String,
    pub default_duration_mins: u16,
    pub sort_order: i32,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub deleted_at_ms: Option<i64>,
}

impl Category {
    /// Crea y valida una nueva categoría.
    pub fn new(
        id: CategoryId,
        name: impl Into<String>,
        color_hex: impl Into<String>,
        default_duration_mins: u16,
        sort_order: i32,
        now_utc_ms: i64,
    ) -> Result<Self, DomainError> {
        let name = name.into().trim().to_string();
        if name.is_empty() {
            return Err(DomainError::EmptyCategoryName);
        }
        let color_hex = color_hex.into().trim().to_string();
        validate_hex_color(&color_hex)?;
        validate_duration_mins(default_duration_mins)?;

        Ok(Self {
            id,
            name,
            color_hex,
            default_duration_mins,
            sort_order,
            created_at_ms: now_utc_ms,
            updated_at_ms: now_utc_ms,
            deleted_at_ms: None,
        })
    }

    /// Actualiza los atributos editables validando invariantes.
    pub fn update(
        &mut self,
        name: impl Into<String>,
        color_hex: impl Into<String>,
        default_duration_mins: u16,
        now_utc_ms: i64,
    ) -> Result<(), DomainError> {
        let name = name.into().trim().to_string();
        if name.is_empty() {
            return Err(DomainError::EmptyCategoryName);
        }
        let color_hex = color_hex.into().trim().to_string();
        validate_hex_color(&color_hex)?;
        validate_duration_mins(default_duration_mins)?;

        self.name = name;
        self.color_hex = color_hex;
        self.default_duration_mins = default_duration_mins;
        self.updated_at_ms = now_utc_ms;
        Ok(())
    }
}

/// Valida una duración en minutos (`1..=180`).
pub fn validate_duration_mins(mins: u16) -> Result<(), DomainError> {
    if (1..=180).contains(&mins) {
        Ok(())
    } else {
        Err(DomainError::InvalidDuration { mins })
    }
}

/// Valida un color hexadecimal en formato `#RRGGBB`.
pub fn validate_hex_color(hex: &str) -> Result<(), DomainError> {
    let bytes = hex.as_bytes();
    if bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(|b| b.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err(DomainError::InvalidHexColor(hex.to_string()))
    }
}

/// Bloque de enfoque o descanso registrado en el historial.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub id: SessionId,
    pub kind: SessionKind,
    pub category_id: Option<CategoryId>,
    #[serde(default)]
    pub task_id: Option<TaskId>,
    pub intention: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub focus_rating: Option<FocusRating>,
    pub planned_duration_ms: u64,
    pub actual_duration_ms: u64,
    pub paused_duration_ms: u64,
    pub status: SessionStatus,
    pub started_at_ms: i64,
    pub ended_at_ms: Option<i64>,
    pub updated_at_ms: i64,
    pub deleted_at_ms: Option<i64>,
}

/// Reflexión registrada al finalizar una sesión de enfoque.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reflection {
    pub id: ReflectionId,
    pub session_id: SessionId,
    pub focus_score: u8,
    pub mood: Mood,
    pub notes: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub deleted_at_ms: Option<i64>,
}

impl Reflection {
    /// Crea y valida una reflexión (`focus_score` en `1..=5`).
    pub fn new(
        id: ReflectionId,
        session_id: SessionId,
        focus_score: u8,
        mood: Mood,
        notes: impl Into<String>,
        now_utc_ms: i64,
    ) -> Result<Self, DomainError> {
        if !(1..=5).contains(&focus_score) {
            return Err(DomainError::InvalidFocusScore(focus_score));
        }
        Ok(Self {
            id,
            session_id,
            focus_score,
            mood,
            notes: notes.into().trim().to_string(),
            created_at_ms: now_utc_ms,
            updated_at_ms: now_utc_ms,
            deleted_at_ms: None,
        })
    }
}

/// Preferencias globales del usuario.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub focus_duration_mins: u16,
    pub short_break_mins: u16,
    pub long_break_mins: u16,
    pub sessions_before_long_break: u8,
    pub daily_goal_sessions: u8,
    pub snap_interval_mins: u8,
    pub breathing_enabled: bool,
    pub breathing_duration_secs: u16,
    pub overflow_enabled: bool,
    pub auto_start_break: bool,
    pub ask_for_reflection: bool,
    pub ending_soon_enabled: bool,
    pub ending_soon_mins: u8,
    pub presence_interval_mins: u8,
    pub sound_enabled: bool,
    pub sound_volume: u8,
    pub background_sound: BackgroundSound,
    pub theme: ThemeMode,
    pub language: UiLanguage,
    pub calendar_auto_export_focus: bool,
    pub calendar_export_include_notes: bool,
    pub calendar_export_include_breaks: bool,
    pub calendar_refresh_interval_mins: u16,
    pub blocker_enabled: bool,
    pub dnd_enabled: bool,
    pub native_audio_enabled: bool,
    pub event_reminders_enabled: bool,
    pub default_event_reminder_mins: Vec<u16>,
    pub event_reminders_during_focus: EventReminderFocusPolicy,
    pub workday_duration_mins: u16,
    pub idle_detection_enabled: bool,
    pub idle_threshold_mins: u8,
    pub backup_retention_days: u8,
    pub mcp_enabled: bool,
    pub mcp_allow_timer_control: bool,
    pub mcp_allow_destructive_actions: bool,
    pub updated_at_ms: i64,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            focus_duration_mins: 25,
            short_break_mins: 5,
            long_break_mins: 15,
            sessions_before_long_break: 4,
            daily_goal_sessions: 8,
            snap_interval_mins: 5,
            breathing_enabled: true,
            breathing_duration_secs: 12,
            overflow_enabled: true,
            auto_start_break: false,
            ask_for_reflection: true,
            ending_soon_enabled: true,
            ending_soon_mins: 2,
            presence_interval_mins: 10,
            sound_enabled: true,
            sound_volume: 70,
            background_sound: BackgroundSound::None,
            theme: ThemeMode::Dark,
            language: UiLanguage::Es,
            calendar_auto_export_focus: false,
            calendar_export_include_notes: true,
            calendar_export_include_breaks: false,
            calendar_refresh_interval_mins: 10,
            blocker_enabled: false,
            dnd_enabled: false,
            native_audio_enabled: false,
            event_reminders_enabled: true,
            default_event_reminder_mins: vec![15, 5],
            event_reminders_during_focus: EventReminderFocusPolicy::BannerOnly,
            workday_duration_mins: 480,
            idle_detection_enabled: true,
            idle_threshold_mins: 5,
            backup_retention_days: 14,
            mcp_enabled: true,
            mcp_allow_timer_control: false,
            mcp_allow_destructive_actions: false,
            updated_at_ms: 0,
        }
    }
}

/// Resumen agregado del día actual para mostrar en la vista principal y barra semanal.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TodaySummary {
    pub completed_focus_sessions: u32,
    pub total_focus_ms: u64,
    pub abandoned_sessions: u32,
    pub focused_count: u32,
    pub neutral_count: u32,
    pub distracted_count: u32,
}

/// Sugerencia de intención reciente para autocompletado estilo Session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntentionSuggestion {
    pub intention: String,
    pub category_id: Option<CategoryId>,
    pub last_used_at_ms: i64,
}

/// Cubo diario para el gráfico de barras de analítica.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayBucket {
    pub day_start_utc_ms: i64,
    pub focus_ms: u64,
    pub break_ms: u64,
    pub session_count: u32,
}

/// Desglose de tiempo por categoría en analítica.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CategoryBreakdown {
    pub category_id: Option<CategoryId>,
    pub category_name: String,
    pub color_hex: String,
    pub focus_ms: u64,
    pub session_count: u32,
}

/// Ítem enriquecido del historial para Timeline, Recent Notes y Analytics.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionHistoryItem {
    pub session: Session,
    pub category_name: Option<String>,
    pub category_color_hex: Option<String>,
    #[serde(default)]
    pub task_title: Option<String>,
}

/// Tarea enriquecida con categoría y tiempo acumulado de enfoque.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskWithStats {
    pub task: Task,
    pub category_name: Option<String>,
    pub category_color_hex: Option<String>,
    pub actual_focus_ms: u64,
    pub session_count: u32,
}

/// Desglose de tiempo acumulado por tarea en analítica.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskTimeStats {
    pub task_id: TaskId,
    pub title: String,
    pub status: TaskStatus,
    pub priority: TaskPriority,
    pub category_id: Option<CategoryId>,
    pub category_name: Option<String>,
    pub category_color_hex: Option<String>,
    pub estimated_mins: Option<u32>,
    pub actual_focus_ms: u64,
    pub session_count: u32,
    pub completed_at_ms: Option<i64>,
}

/// Reporte completo de analítica para un rango de fechas.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalyticsReport {
    pub total_focus_ms: u64,
    pub total_break_ms: u64,
    pub completed_focus_sessions: u32,
    pub avg_focus_per_day_ms: u64,
    pub most_focused_slot: Option<String>,
    pub focused_count: u32,
    pub neutral_count: u32,
    pub distracted_count: u32,
    pub daily_buckets: Vec<DayBucket>,
    pub category_breakdown: Vec<CategoryBreakdown>,
    #[serde(default)]
    pub task_breakdown: Vec<TaskTimeStats>,
    pub sessions: Vec<SessionHistoryItem>,
}

/// Capacidades reales soportadas por la plataforma actual.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformCapabilities {
    pub tray_text: bool,
    pub floating_mini_timer: bool,
    pub global_shortcuts: bool,
    pub web_blocker: bool,
    pub app_blocker: bool,
    pub system_dnd: bool,
    pub native_notifications: bool,
    pub haptics: bool,
    pub system_calendar_read: bool,
    pub system_calendar_write: bool,
    #[serde(default)]
    pub idle_detection: bool,
    #[serde(default)]
    pub prefer_native_audio: bool,
    #[serde(default)]
    pub url_scheme: bool,
}

/// Decisión del usuario al regresar de un período de inactividad durante `Focusing`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdleResolution {
    KeepAsFocus,
    DeductAsPause,
    DiscardIdleTime,
}

/// Evento emitido cuando el usuario regresa tras superar el umbral de inactividad.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdleDetectedEvent {
    pub session_id: SessionId,
    pub idle_ms: u64,
    pub detected_at_ms: i64,
}

/// Metadatos de un archivo de respaldo SQLite local.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupInfo {
    pub filename: String,
    pub path: String,
    pub size_bytes: u64,
    pub created_at_ms: i64,
}

/// Resultado de restaurar la base de datos desde una copia verificada.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupRestoreReport {
    pub restored_from: String,
    pub safety_backup_path: Option<String>,
    pub integrity_ok: bool,
}

/// Estado operativo del bloqueador de distracciones, DND y audio nativo.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockerStatus {
    pub active: bool,
    pub hosts_writable: bool,
    pub dnd_available: bool,
    pub native_audio_available: bool,
    pub blocked_websites_count: u32,
    pub blocked_apps_count: u32,
    pub last_error: Option<String>,
    #[serde(default)]
    pub active_category_id: Option<CategoryId>,
    #[serde(default)]
    pub watcher_active: bool,
}

/// Identificador único de endpoint webhook saliente (UUIDv7).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WebhookId(pub Uuid);

/// Formato del cuerpo JSON enviado al webhook.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WebhookFormat {
    #[default]
    GenericJson,
    Slack,
    Discord,
    HomeAssistant,
}

/// Evento del ciclo Pomodoro que puede disparar un webhook.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebhookEventKind {
    SessionStarted,
    SessionCompleted,
    SessionAbandoned,
    BreakStarted,
    BreakCompleted,
}

/// Configuración persistida de un webhook saliente.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebhookEndpoint {
    pub id: WebhookId,
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub format: WebhookFormat,
    #[serde(default)]
    pub events: Vec<WebhookEventKind>,
    pub enabled: bool,
    pub last_status_code: Option<u16>,
    pub last_error: Option<String>,
    pub last_triggered_at_ms: Option<i64>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub deleted_at_ms: Option<i64>,
}

/// Payload normalizado emitido por Pomodorum hacia `WebhookDispatcher`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebhookPayload {
    pub event: WebhookEventKind,
    pub occurred_at_ms: i64,
    pub session_id: Option<SessionId>,
    pub intention: String,
    pub category_name: Option<String>,
    pub task_title: Option<String>,
    pub planned_duration_ms: u64,
    pub actual_duration_ms: u64,
    pub focus_rating: Option<FocusRating>,
}

/// Resultado de entrega HTTP de un webhook.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebhookDeliveryResult {
    pub status_code: Option<u16>,
    pub ok: bool,
    pub error: Option<String>,
}

fn is_local_or_lan_host(host: &str) -> bool {
    let lower = host.trim().to_ascii_lowercase();
    if lower == "localhost" || lower == "127.0.0.1" || lower == "::1" || lower.ends_with(".local") {
        return true;
    }
    if lower.starts_with("192.168.") || lower.starts_with("10.") {
        return true;
    }
    if let Some(rest) = lower.strip_prefix("172.") {
        if let Some(second_octet) = rest.split('.').next().and_then(|s| s.parse::<u8>().ok()) {
            return (16..=31).contains(&second_octet);
        }
    }
    false
}

/// Valida y normaliza una URL de webhook (`https://` o `http://` solo en red local/LAN).
pub fn validate_webhook_url(raw: &str) -> Result<String, DomainError> {
    let trimmed = raw.trim();
    let (is_http, rest) = if let Some(after) = trimmed.strip_prefix("https://") {
        (false, after)
    } else if let Some(after) = trimmed.strip_prefix("http://") {
        (true, after)
    } else {
        return Err(DomainError::InvalidWebhookUrl(raw.to_string()));
    };

    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = if authority.starts_with('[') {
        authority
            .split(']')
            .next()
            .unwrap_or("")
            .trim_start_matches('[')
    } else {
        authority.split(':').next().unwrap_or("")
    };

    if host.trim().is_empty() || host.chars().any(char::is_whitespace) {
        return Err(DomainError::InvalidWebhookUrl(raw.to_string()));
    }
    if is_http && !is_local_or_lan_host(host) {
        return Err(DomainError::InvalidWebhookUrl(raw.to_string()));
    }
    Ok(trimmed.to_string())
}

/// Tipo de captura rápida en la Agenda diaria.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AgendaItemKind {
    #[default]
    TaskDraft,
    EventDraft,
    Note,
}

/// Estado de triaje de un ítem capturado en la Agenda diaria.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AgendaTriageStatus {
    #[default]
    Pending,
    PromotedToTask,
    PromotedToEvent,
    Snoozed,
    Dismissed,
}

/// Ítem capturado en caliente en la Agenda diaria para su posterior triaje.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgendaItem {
    pub id: AgendaItemId,
    pub agenda_date: String,
    pub raw_text: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub kind: AgendaItemKind,
    #[serde(default)]
    pub triage_status: AgendaTriageStatus,
    pub promoted_task_id: Option<TaskId>,
    pub promoted_event_id: Option<AgendaEventId>,
    #[serde(default)]
    pub source_plan_id: Option<PlanImportId>,
    #[serde(default)]
    pub external_key: Option<String>,
    pub captured_at_ms: i64,
    pub updated_at_ms: i64,
    pub deleted_at_ms: Option<i64>,
}

impl AgendaItem {
    /// Crea y valida un ítem de captura rápida para una fecha lógica `YYYY-MM-DD`.
    pub fn new(
        id: AgendaItemId,
        agenda_date: impl Into<String>,
        raw_text: impl Into<String>,
        notes: impl Into<String>,
        kind: AgendaItemKind,
        now_utc_ms: i64,
    ) -> Result<Self, DomainError> {
        let raw_date = agenda_date.into();
        let agenda_date = validate_agenda_date(&raw_date)?;
        let raw_text = raw_text.into().trim().to_string();
        if raw_text.is_empty() {
            return Err(DomainError::EmptyAgendaItemText);
        }
        Ok(Self {
            id,
            agenda_date,
            raw_text,
            notes: notes.into().trim().to_string(),
            kind,
            triage_status: AgendaTriageStatus::Pending,
            promoted_task_id: None,
            promoted_event_id: None,
            source_plan_id: None,
            external_key: None,
            captured_at_ms: now_utc_ms,
            updated_at_ms: now_utc_ms,
            deleted_at_ms: None,
        })
    }
}

/// Evento propio local de Pomodorum integrado en la Agenda y el Timeline 24h.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgendaEvent {
    pub id: AgendaEventId,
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
    #[serde(default)]
    pub source_plan_id: Option<PlanImportId>,
    #[serde(default)]
    pub external_key: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub deleted_at_ms: Option<i64>,
}

impl AgendaEvent {
    /// Crea y valida un evento local de Agenda (`ends_at_ms > starts_at_ms`).
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: AgendaEventId,
        title: impl Into<String>,
        description: impl Into<String>,
        location: impl Into<String>,
        meeting_url: Option<String>,
        category_id: Option<CategoryId>,
        linked_task_id: Option<TaskId>,
        starts_at_ms: i64,
        ends_at_ms: i64,
        all_day: bool,
        color_hex: impl Into<String>,
        reminder_offsets_mins: Option<Vec<u16>>,
        now_utc_ms: i64,
    ) -> Result<Self, DomainError> {
        let title = title.into().trim().to_string();
        if title.is_empty() {
            return Err(DomainError::EmptyAgendaEventTitle);
        }
        if ends_at_ms <= starts_at_ms {
            return Err(DomainError::InvalidEventRange {
                starts_at_ms,
                ends_at_ms,
            });
        }
        let color_hex = color_hex.into().trim().to_string();
        validate_hex_color(&color_hex)?;
        let meeting_url = meeting_url
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty());

        Ok(Self {
            id,
            title,
            description: description.into().trim().to_string(),
            location: location.into().trim().to_string(),
            meeting_url,
            category_id,
            linked_task_id,
            starts_at_ms,
            ends_at_ms,
            all_day,
            color_hex,
            reminder_offsets_mins,
            source_plan_id: None,
            external_key: None,
            created_at_ms: now_utc_ms,
            updated_at_ms: now_utc_ms,
            deleted_at_ms: None,
        })
    }
}

/// Origen de un recordatorio de evento próximo.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventReminderSource {
    Agenda,
    External,
}

/// Política de entrega de avisos de eventos mientras el usuario está en `Focusing`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EventReminderFocusPolicy {
    #[default]
    BannerOnly,
    OsNotification,
    Muted,
}

/// Registro persistente de entrega idempotente de un aviso de evento.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventReminderDelivery {
    pub event_source: EventReminderSource,
    pub event_key: String,
    pub offset_mins: u16,
    pub scheduled_for_ms: i64,
    pub delivered_at_ms: i64,
    pub snoozed_until_ms: Option<i64>,
    pub dismissed_at_ms: Option<i64>,
}

/// Notificación reactiva emitida al frontend cuando un evento está próximo.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpcomingEventReminder {
    pub event_source: EventReminderSource,
    pub event_key: String,
    pub title: String,
    pub location: String,
    pub meeting_url: Option<String>,
    pub category_id: Option<CategoryId>,
    pub linked_task_id: Option<TaskId>,
    pub starts_at_ms: i64,
    pub ends_at_ms: i64,
    pub offset_mins: u16,
    pub minutes_until_start: i64,
    pub color_hex: String,
    pub silent_during_focus: bool,
}

/// Presupuesto de tiempo real disponible para enfocar en una fecha concreta.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeBudgetSummary {
    pub agenda_date: String,
    pub workday_mins: u32,
    pub scheduled_events_mins: u32,
    pub available_focus_mins: u32,
    pub planned_tasks_mins: u32,
    pub overload_mins: u32,
    pub pinned_task_count: u32,
}

/// Valida y normaliza una fecha lógica en formato `YYYY-MM-DD`.
pub fn validate_agenda_date(raw: &str) -> Result<String, DomainError> {
    let trimmed = raw.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !bytes[0..4].iter().all(u8::is_ascii_digit)
        || !bytes[5..7].iter().all(u8::is_ascii_digit)
        || !bytes[8..10].iter().all(u8::is_ascii_digit)
    {
        return Err(DomainError::InvalidAgendaDate(raw.to_string()));
    }

    let year: u32 = trimmed[0..4]
        .parse()
        .map_err(|_| DomainError::InvalidAgendaDate(raw.to_string()))?;
    let month: u32 = trimmed[5..7]
        .parse()
        .map_err(|_| DomainError::InvalidAgendaDate(raw.to_string()))?;
    let day: u32 = trimmed[8..10]
        .parse()
        .map_err(|_| DomainError::InvalidAgendaDate(raw.to_string()))?;

    let is_leap = (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400);
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap => 29,
        2 => 28,
        _ => return Err(DomainError::InvalidAgendaDate(raw.to_string())),
    };

    if day == 0 || day > max_day {
        return Err(DomainError::InvalidAgendaDate(raw.to_string()));
    }

    Ok(trimmed.to_string())
}

/// Convierte una fecha gregoriana `YYYY-MM-DD` en días desde `1970-01-01` (algoritmo civil de Hinnant).
pub fn iso_date_to_days(iso: &str) -> Result<i64, DomainError> {
    let valid = validate_agenda_date(iso)?;
    let y: i64 = valid[0..4]
        .parse()
        .map_err(|_| DomainError::InvalidAgendaDate(iso.to_string()))?;
    let m: i64 = valid[5..7]
        .parse()
        .map_err(|_| DomainError::InvalidAgendaDate(iso.to_string()))?;
    let d: i64 = valid[8..10]
        .parse()
        .map_err(|_| DomainError::InvalidAgendaDate(iso.to_string()))?;

    let y_adj = if m <= 2 { y - 1 } else { y };
    let era = y_adj.div_euclid(400);
    let yoe = y_adj.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Ok(era * 146_097 + doe - 719_468)
}

/// Convierte días desde `1970-01-01` a fecha gregoriana `YYYY-MM-DD`.
pub fn days_to_iso_date(days_since_epoch: i64) -> String {
    let z = days_since_epoch + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}")
}

/// Devuelve el día de la semana ISO (`1 = Lunes .. 7 = Domingo`) para días desde `1970-01-01`.
pub fn iso_weekday_from_days(days_since_epoch: i64) -> u8 {
    // 1970-01-01 fue jueves (ISO 4 -> índice 0-based = 3).
    let zero_based = (days_since_epoch + 3).rem_euclid(7);
    u8::try_from(zero_based + 1).unwrap_or(1)
}

/// Desplaza una fecha `YYYY-MM-DD` un número de días (positivo, cero o negativo).
pub fn shift_iso_date(base_iso: &str, day_offset: i32) -> Result<String, DomainError> {
    let base_days = iso_date_to_days(base_iso)?;
    Ok(days_to_iso_date(base_days + i64::from(day_offset)))
}

/// Calcula la próxima fecha `YYYY-MM-DD` tras completar una ocurrencia recurrente.
pub fn next_recurrence_date(
    current_iso: &str,
    rule: &RecurrenceRule,
) -> Result<String, DomainError> {
    let normalized = validate_recurrence_rule(rule)?;
    let base_days = iso_date_to_days(current_iso)?;
    match normalized {
        RecurrenceRule::Daily => Ok(days_to_iso_date(base_days + 1)),
        RecurrenceRule::Weekdays => {
            for delta in 1..=7 {
                let candidate = base_days + delta;
                if iso_weekday_from_days(candidate) <= 5 {
                    return Ok(days_to_iso_date(candidate));
                }
            }
            Ok(days_to_iso_date(base_days + 1))
        }
        RecurrenceRule::Weekly { days } => {
            for delta in 1..=7 {
                let candidate = base_days + delta;
                let wd = iso_weekday_from_days(candidate);
                if days.contains(&wd) {
                    return Ok(days_to_iso_date(candidate));
                }
            }
            Ok(days_to_iso_date(base_days + 7))
        }
    }
}

/// Política de resolución ante claves `external_key` duplicadas al importar un plan `PPF v1`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ImportConflictPolicy {
    #[default]
    Skip,
    Update,
    Duplicate,
}

/// Resumen cuantitativo de un lote de importación ejecutado.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanImportSummary {
    pub categories_created: u32,
    pub tasks_created: u32,
    pub tasks_updated: u32,
    pub agenda_items_created: u32,
    pub events_created: u32,
    pub events_updated: u32,
    pub skipped_count: u32,
}

/// Registro histórico de un lote importado (permite auditoría y deshacer atómico).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanImportRecord {
    pub id: PlanImportId,
    pub plan_key: Option<String>,
    pub title: String,
    pub anchor_date: Option<String>,
    pub summary: PlanImportSummary,
    pub imported_at_ms: i64,
    pub undone_at_ms: Option<i64>,
}

/// Plantilla de planificación `PPF v1` guardada para reutilizar en 1 clic.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanTemplate {
    pub id: PlanTemplateId,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub ppf_json: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub deleted_at_ms: Option<i64>,
}

impl PlanTemplate {
    pub fn new(
        id: PlanTemplateId,
        name: impl Into<String>,
        description: impl Into<String>,
        ppf_json: impl Into<String>,
        now_utc_ms: i64,
    ) -> Result<Self, DomainError> {
        let name = name.into().trim().to_string();
        if name.is_empty() {
            return Err(DomainError::EmptyTemplateName);
        }
        Ok(Self {
            id,
            name,
            description: description.into().trim().to_string(),
            ppf_json: ppf_json.into(),
            created_at_ms: now_utc_ms,
            updated_at_ms: now_utc_ms,
            deleted_at_ms: None,
        })
    }
}

/// Lote completo a persistir en una única transacción SQLite al importar un plan `PPF v1`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanImportBatch {
    pub record: PlanImportRecord,
    pub categories: Vec<Category>,
    pub tasks: Vec<Task>,
    pub agenda_items: Vec<AgendaItem>,
    pub events: Vec<AgendaEvent>,
}

/// Calcula el presupuesto de tiempo libre del día fusionando intervalos de eventos solapados.
pub fn compute_time_budget(
    agenda_date: String,
    day_start_ms: i64,
    day_end_ms: i64,
    workday_mins: u16,
    event_intervals_ms: &[(i64, i64)],
    tasks: &[Task],
) -> TimeBudgetSummary {
    let mut clipped: Vec<(i64, i64)> = event_intervals_ms
        .iter()
        .filter_map(|&(start, end)| {
            let s = start.max(day_start_ms);
            let e = end.min(day_end_ms);
            (e > s).then_some((s, e))
        })
        .collect();
    clipped.sort_by_key(|&(start, _)| start);

    let mut merged_ms: i64 = 0;
    let mut current: Option<(i64, i64)> = None;
    for (s, e) in clipped {
        match current {
            Some((cs, ce)) if s <= ce => {
                current = Some((cs, ce.max(e)));
            }
            Some((cs, ce)) => {
                merged_ms += ce - cs;
                current = Some((s, e));
            }
            None => {
                current = Some((s, e));
            }
        }
    }
    if let Some((cs, ce)) = current {
        merged_ms += ce - cs;
    }

    let workday_u32 = u32::from(workday_mins);
    let scheduled_events_mins = u32::try_from(merged_ms / 60_000).unwrap_or(u32::MAX);
    let available_focus_mins = workday_u32.saturating_sub(scheduled_events_mins);

    let mut planned_tasks_mins: u32 = 0;
    let mut pinned_task_count: u32 = 0;
    for task in tasks {
        if task.deleted_at_ms.is_some()
            || !matches!(task.status, TaskStatus::Todo | TaskStatus::InProgress)
        {
            continue;
        }
        let is_pinned = task.pinned_for_date.as_deref() == Some(agenda_date.as_str());
        let is_due_today = task
            .due_at_ms
            .is_some_and(|due| due >= day_start_ms && due < day_end_ms);
        if is_pinned {
            pinned_task_count += 1;
        }
        if is_pinned || is_due_today {
            planned_tasks_mins =
                planned_tasks_mins.saturating_add(task.estimated_mins.unwrap_or(0));
        }
    }

    let overload_mins = planned_tasks_mins.saturating_sub(available_focus_mins);
    TimeBudgetSummary {
        agenda_date,
        workday_mins: workday_u32,
        scheduled_events_mins,
        available_focus_mins,
        planned_tasks_mins,
        overload_mins,
        pinned_task_count,
    }
}

/// Duración mínima editable de una sesión (1 minuto).
pub const MIN_SESSION_EDIT_DURATION_MS: u64 = 60_000;
/// Duración máxima editable de una sesión (12 horas).
pub const MAX_SESSION_EDIT_DURATION_MS: u64 = 43_200_000;

/// Nuevo rango horario propuesto para reprogramar o redimensionar una sesión.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTimePatch {
    pub started_at_ms: i64,
    pub ended_at_ms: i64,
    #[serde(default)]
    pub paused_duration_ms: Option<u64>,
}

/// Reprograma o redimensiona una sesión finalizada garantizando invariantes de duración y pausas.
pub fn reschedule_session(
    session: &Session,
    patch: SessionTimePatch,
    now_utc_ms: i64,
) -> Result<Session, DomainError> {
    if session.status == SessionStatus::Active {
        return Err(DomainError::CannotEditActiveSession);
    }
    if patch.ended_at_ms <= patch.started_at_ms {
        return Err(DomainError::InvalidSessionTimeRange {
            started_at_ms: patch.started_at_ms,
            ended_at_ms: patch.ended_at_ms,
        });
    }
    let span_ms = patch.ended_at_ms.saturating_sub(patch.started_at_ms) as u64;
    if !(MIN_SESSION_EDIT_DURATION_MS..=MAX_SESSION_EDIT_DURATION_MS).contains(&span_ms) {
        return Err(DomainError::SessionDurationOutOfBounds {
            duration_ms: span_ms,
        });
    }

    let target_paused = patch
        .paused_duration_ms
        .unwrap_or(session.paused_duration_ms);
    let (actual_duration_ms, paused_duration_ms) =
        if span_ms >= target_paused + MIN_SESSION_EDIT_DURATION_MS {
            (span_ms - target_paused, target_paused)
        } else {
            (
                MIN_SESSION_EDIT_DURATION_MS,
                span_ms - MIN_SESSION_EDIT_DURATION_MS,
            )
        };

    let mut updated = session.clone();
    updated.started_at_ms = patch.started_at_ms;
    updated.ended_at_ms = Some(patch.ended_at_ms);
    updated.actual_duration_ms = actual_duration_ms;
    updated.paused_duration_ms = paused_duration_ms;
    updated.updated_at_ms = now_utc_ms;
    Ok(updated)
}

/// Duplica una sesión finalizada en un nuevo instante de inicio conservando su duración neta.
pub fn duplicate_session(
    session: &Session,
    new_id: SessionId,
    started_at_ms: i64,
    now_utc_ms: i64,
) -> Result<Session, DomainError> {
    if session.status == SessionStatus::Active {
        return Err(DomainError::CannotEditActiveSession);
    }
    let dur_ms = if session.actual_duration_ms > 0 {
        session.actual_duration_ms
    } else {
        session.planned_duration_ms
    }
    .clamp(MIN_SESSION_EDIT_DURATION_MS, MAX_SESSION_EDIT_DURATION_MS);

    Ok(Session {
        id: new_id,
        kind: session.kind,
        category_id: session.category_id,
        task_id: session.task_id,
        intention: session.intention.clone(),
        notes: session.notes.clone(),
        focus_rating: session.focus_rating,
        planned_duration_ms: dur_ms,
        actual_duration_ms: dur_ms,
        paused_duration_ms: 0,
        status: SessionStatus::Completed,
        started_at_ms,
        ended_at_ms: Some(started_at_ms + dur_ms as i64),
        updated_at_ms: now_utc_ms,
        deleted_at_ms: None,
    })
}

/// Divide una sesión finalizada en dos sesiones contiguas conservando la suma exacta del tiempo enfocado.
pub fn split_session(
    session: &Session,
    second_id: SessionId,
    split_at_ms: i64,
    now_utc_ms: i64,
) -> Result<(Session, Session), DomainError> {
    if session.status == SessionStatus::Active {
        return Err(DomainError::CannotEditActiveSession);
    }
    let ended_at_ms = session.ended_at_ms.unwrap_or_else(|| {
        session.started_at_ms + (session.actual_duration_ms + session.paused_duration_ms) as i64
    });
    if session.deleted_at_ms.is_some()
        || split_at_ms - session.started_at_ms < MIN_SESSION_EDIT_DURATION_MS as i64
        || ended_at_ms - split_at_ms < MIN_SESSION_EDIT_DURATION_MS as i64
    {
        return Err(DomainError::InvalidSplitPoint {
            split_at_ms,
            started_at_ms: session.started_at_ms,
            ended_at_ms,
        });
    }

    let first_span_ms = (split_at_ms - session.started_at_ms) as u64;
    let second_span_ms = (ended_at_ms - split_at_ms) as u64;
    let total_span_ms = first_span_ms + second_span_ms;
    let total_actual = session.actual_duration_ms.min(total_span_ms);

    let mut first_actual =
        ((u128::from(total_actual) * u128::from(first_span_ms)) / u128::from(total_span_ms)) as u64;

    if total_actual >= 2 * MIN_SESSION_EDIT_DURATION_MS {
        let min_first = total_actual
            .saturating_sub(second_span_ms)
            .max(MIN_SESSION_EDIT_DURATION_MS);
        let max_first =
            first_span_ms.min(total_actual.saturating_sub(MIN_SESSION_EDIT_DURATION_MS));
        first_actual = first_actual.clamp(min_first, max_first);
    } else {
        let min_first = total_actual.saturating_sub(second_span_ms);
        let max_first = first_span_ms.min(total_actual);
        first_actual = first_actual.clamp(min_first, max_first);
    }
    let second_actual = total_actual.saturating_sub(first_actual);

    let first_paused = first_span_ms.saturating_sub(first_actual);
    let second_paused = second_span_ms.saturating_sub(second_actual);

    let mut first = session.clone();
    first.planned_duration_ms = first_actual;
    first.actual_duration_ms = first_actual;
    first.paused_duration_ms = first_paused;
    first.ended_at_ms = Some(split_at_ms);
    first.updated_at_ms = now_utc_ms;

    let second = Session {
        id: second_id,
        kind: session.kind,
        category_id: session.category_id,
        task_id: session.task_id,
        intention: session.intention.clone(),
        notes: session.notes.clone(),
        focus_rating: session.focus_rating,
        planned_duration_ms: second_actual,
        actual_duration_ms: second_actual,
        paused_duration_ms: second_paused,
        status: session.status,
        started_at_ms: split_at_ms,
        ended_at_ms: Some(ended_at_ms),
        updated_at_ms: now_utc_ms,
        deleted_at_ms: None,
    };

    Ok((first, second))
}

/// Fusiona dos sesiones finalizadas del mismo tipo en un solo bloque continuo.
pub fn merge_sessions(
    primary: &Session,
    secondary: &Session,
    now_utc_ms: i64,
) -> Result<Session, DomainError> {
    if primary.status == SessionStatus::Active || secondary.status == SessionStatus::Active {
        return Err(DomainError::CannotEditActiveSession);
    }
    if primary.id == secondary.id
        || primary.deleted_at_ms.is_some()
        || secondary.deleted_at_ms.is_some()
        || primary.kind != secondary.kind
    {
        return Err(DomainError::IncompatibleMergeSessions);
    }

    let primary_end = primary.ended_at_ms.unwrap_or_else(|| {
        primary.started_at_ms + (primary.actual_duration_ms + primary.paused_duration_ms) as i64
    });
    let secondary_end = secondary.ended_at_ms.unwrap_or_else(|| {
        secondary.started_at_ms
            + (secondary.actual_duration_ms + secondary.paused_duration_ms) as i64
    });
    let started_at_ms = primary.started_at_ms.min(secondary.started_at_ms);
    let ended_at_ms = primary_end.max(secondary_end);
    if ended_at_ms <= started_at_ms {
        return Err(DomainError::InvalidSessionTimeRange {
            started_at_ms,
            ended_at_ms,
        });
    }
    let span_ms = (ended_at_ms - started_at_ms) as u64;
    if !(MIN_SESSION_EDIT_DURATION_MS..=MAX_SESSION_EDIT_DURATION_MS).contains(&span_ms) {
        return Err(DomainError::SessionDurationOutOfBounds {
            duration_ms: span_ms,
        });
    }

    let actual_duration_ms = primary
        .actual_duration_ms
        .saturating_add(secondary.actual_duration_ms)
        .min(span_ms)
        .max(MIN_SESSION_EDIT_DURATION_MS);
    let paused_duration_ms = span_ms.saturating_sub(actual_duration_ms);

    let p_notes = primary.notes.trim();
    let s_notes = secondary.notes.trim();
    let notes = match (p_notes.is_empty(), s_notes.is_empty()) {
        (true, true) => String::new(),
        (false, true) => p_notes.to_string(),
        (true, false) => s_notes.to_string(),
        (false, false) => {
            if p_notes == s_notes {
                p_notes.to_string()
            } else {
                format!("{p_notes}\n---\n{s_notes}")
            }
        }
    };

    let intention = if primary.intention.trim().is_empty() {
        secondary.intention.clone()
    } else {
        primary.intention.clone()
    };

    Ok(Session {
        id: primary.id,
        kind: primary.kind,
        category_id: primary.category_id.or(secondary.category_id),
        task_id: primary.task_id.or(secondary.task_id),
        intention,
        notes,
        focus_rating: primary.focus_rating.or(secondary.focus_rating),
        planned_duration_ms: actual_duration_ms,
        actual_duration_ms,
        paused_duration_ms,
        status: primary.status,
        started_at_ms,
        ended_at_ms: Some(ended_at_ms),
        updated_at_ms: now_utc_ms,
        deleted_at_ms: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_agenda_dates_including_leap_years() {
        assert_eq!(validate_agenda_date(" 2024-02-29 ").unwrap(), "2024-02-29");
        assert!(validate_agenda_date("2025-02-29").is_err());
        assert!(validate_agenda_date("2026-13-01").is_err());
        assert!(validate_agenda_date("2026-12-14-extra").is_err());
    }

    #[test]
    fn validates_agenda_item_and_event_invariants() {
        let item_id = AgendaItemId(Uuid::nil());
        assert!(matches!(
            AgendaItem::new(
                item_id,
                "2026-12-14",
                "   ",
                "",
                AgendaItemKind::TaskDraft,
                1000
            ),
            Err(DomainError::EmptyAgendaItemText)
        ));

        let ev_id = AgendaEventId(Uuid::nil());
        assert!(matches!(
            AgendaEvent::new(
                ev_id, "Daily", "", "", None, None, None, 5000, 5000, false, "#3B82F6", None, 1000
            ),
            Err(DomainError::InvalidEventRange { .. })
        ));
    }

    #[test]
    fn computes_time_budget_merging_overlapping_events() {
        let day_start = 0_i64;
        let day_end = 86_400_000_i64;
        let hour = 3_600_000_i64;
        // Reunión A: 09:00-11:00 (2h), Reunión B solapada: 10:00-12:00 (total unido = 3h)
        let intervals = [(9 * hour, 11 * hour), (10 * hour, 12 * hour)];

        let mut t1 = Task::new(
            TaskId(Uuid::nil()),
            "Deep task",
            "",
            None,
            TaskPriority::High,
            Some(240),
            None,
            0,
            1000,
        )
        .unwrap();
        t1.pinned_for_date = Some("2026-12-14".to_string());

        let t2 = Task::new(
            TaskId(Uuid::from_u128(2)),
            "Due today task",
            "",
            None,
            TaskPriority::Medium,
            Some(120),
            Some(18 * hour),
            1,
            1000,
        )
        .unwrap();

        let summary = compute_time_budget(
            "2026-12-14".to_string(),
            day_start,
            day_end,
            480,
            &intervals,
            &[t1, t2],
        );
        assert_eq!(summary.scheduled_events_mins, 180);
        assert_eq!(summary.available_focus_mins, 300);
        assert_eq!(summary.planned_tasks_mins, 360);
        assert_eq!(summary.overload_mins, 60);
        assert_eq!(summary.pinned_task_count, 1);
    }

    #[test]
    fn computes_gregorian_shifts_and_recurrence_dates() {
        assert_eq!(shift_iso_date("2024-02-28", 1).unwrap(), "2024-02-29");
        assert_eq!(shift_iso_date("2024-02-29", 1).unwrap(), "2024-03-01");
        assert_eq!(shift_iso_date("2026-01-01", -1).unwrap(), "2025-12-31");

        // 2026-12-18 es viernes -> siguiente weekday es lunes 2026-12-21
        assert_eq!(
            next_recurrence_date("2026-12-18", &RecurrenceRule::Weekdays).unwrap(),
            "2026-12-21"
        );
        // 2026-12-14 es lunes (1) -> weekly [1, 3, 5] salta al miércoles 2026-12-16
        assert_eq!(
            next_recurrence_date(
                "2026-12-14",
                &RecurrenceRule::Weekly {
                    days: vec![5, 1, 3, 3]
                }
            )
            .unwrap(),
            "2026-12-16"
        );
        assert!(validate_recurrence_rule(&RecurrenceRule::Weekly { days: vec![] }).is_err());
        assert!(validate_recurrence_rule(&RecurrenceRule::Weekly { days: vec![8] }).is_err());
    }

    fn sample_completed_session(paused_duration_ms: u64) -> Session {
        let start = 1_700_000_000_000_i64;
        let span = 1_500_000_i64 + paused_duration_ms as i64;
        Session {
            id: SessionId(Uuid::from_u128(99)),
            kind: SessionKind::Focus,
            category_id: None,
            task_id: None,
            intention: "Deep work".to_string(),
            notes: String::new(),
            focus_rating: Some(FocusRating::Focused),
            planned_duration_ms: 1_500_000,
            actual_duration_ms: 1_500_000,
            paused_duration_ms,
            status: SessionStatus::Completed,
            started_at_ms: start,
            ended_at_ms: Some(start + span),
            updated_at_ms: start + span,
            deleted_at_ms: None,
        }
    }

    #[test]
    fn reschedules_and_resizes_session_preserving_invariants() {
        let session = sample_completed_session(120_000); // 25m focus + 2m pause = 27m span
        let moved = reschedule_session(
            &session,
            SessionTimePatch {
                started_at_ms: session.started_at_ms + 900_000,
                ended_at_ms: session.ended_at_ms.unwrap() + 1_200_000, // +5m span => 32m
                paused_duration_ms: None,
            },
            2_000_000_000_000,
        )
        .unwrap();
        assert_eq!(moved.paused_duration_ms, 120_000);
        assert_eq!(moved.actual_duration_ms, 1_800_000); // 30m focus
        assert_eq!(moved.updated_at_ms, 2_000_000_000_000);

        // Si se acorta por debajo de paused + 1m, acota paused_duration_ms manteniendo 1m mínimo neto
        let shrunk = reschedule_session(
            &session,
            SessionTimePatch {
                started_at_ms: session.started_at_ms,
                ended_at_ms: session.started_at_ms + 90_000, // 1.5m span
                paused_duration_ms: None,
            },
            2_000_000_000_100,
        )
        .unwrap();
        assert_eq!(shrunk.actual_duration_ms, 60_000);
        assert_eq!(shrunk.paused_duration_ms, 30_000);
    }

    #[test]
    fn rejects_invalid_session_reschedule_cases() {
        let mut active = sample_completed_session(0);
        active.status = SessionStatus::Active;
        assert_eq!(
            reschedule_session(
                &active,
                SessionTimePatch {
                    started_at_ms: active.started_at_ms,
                    ended_at_ms: active.started_at_ms + 1_500_000,
                    paused_duration_ms: None,
                },
                1000,
            ),
            Err(DomainError::CannotEditActiveSession)
        );

        let completed = sample_completed_session(0);
        assert!(matches!(
            reschedule_session(
                &completed,
                SessionTimePatch {
                    started_at_ms: 2000,
                    ended_at_ms: 1000,
                    paused_duration_ms: None,
                },
                1000,
            ),
            Err(DomainError::InvalidSessionTimeRange { .. })
        ));
        assert!(matches!(
            reschedule_session(
                &completed,
                SessionTimePatch {
                    started_at_ms: 1000,
                    ended_at_ms: 31_000, // 30s < 1m
                    paused_duration_ms: None,
                },
                1000,
            ),
            Err(DomainError::SessionDurationOutOfBounds { .. })
        ));
        assert!(matches!(
            reschedule_session(
                &completed,
                SessionTimePatch {
                    started_at_ms: 1000,
                    ended_at_ms: 1000 + MAX_SESSION_EDIT_DURATION_MS as i64 + 60_000,
                    paused_duration_ms: None,
                },
                1000,
            ),
            Err(DomainError::SessionDurationOutOfBounds { .. })
        ));
    }

    #[test]
    fn duplicates_completed_session_without_pauses_and_rejects_active() {
        let completed = sample_completed_session(120_000);
        let new_id = SessionId(Uuid::from_u128(100));
        let dup =
            duplicate_session(&completed, new_id, 2_000_000_000_000, 2_000_000_000_500).unwrap();
        assert_eq!(dup.id, new_id);
        assert_eq!(dup.status, SessionStatus::Completed);
        assert_eq!(dup.paused_duration_ms, 0);
        assert_eq!(dup.actual_duration_ms, 1_500_000);
        assert_eq!(dup.ended_at_ms, Some(2_000_001_500_000));

        let mut active = sample_completed_session(0);
        active.status = SessionStatus::Active;
        assert_eq!(
            duplicate_session(&active, new_id, 2_000_000_000_000, 2_000_000_000_500),
            Err(DomainError::CannotEditActiveSession)
        );
    }

    #[test]
    fn splits_and_merges_sessions_preserving_duration_and_rejecting_invalid() {
        let orig = sample_completed_session(120_000); // 25m focus + 2m pause = 27m span
        let split_at = orig.started_at_ms + 900_000; // +15m
        let second_id = SessionId(Uuid::from_u128(101));
        let (first, second) = split_session(&orig, second_id, split_at, 2_000_000_001_000).unwrap();

        assert_eq!(first.id, orig.id);
        assert_eq!(second.id, second_id);
        assert_eq!(first.ended_at_ms, Some(split_at));
        assert_eq!(second.started_at_ms, split_at);
        assert_eq!(
            first.actual_duration_ms + second.actual_duration_ms,
            orig.actual_duration_ms
        );
        assert!(first.actual_duration_ms >= MIN_SESSION_EDIT_DURATION_MS);
        assert!(second.actual_duration_ms >= MIN_SESSION_EDIT_DURATION_MS);

        // Punto de corte < 1m del inicio falla
        assert!(matches!(
            split_session(&orig, second_id, orig.started_at_ms + 30_000, 1000),
            Err(DomainError::InvalidSplitPoint { .. })
        ));

        // Fusionar ambas mitades de vuelta
        let mut first_with_note = first.clone();
        first_with_note.notes = "Primera parte".to_string();
        let mut second_with_note = second.clone();
        second_with_note.notes = "Segunda parte".to_string();

        let merged =
            merge_sessions(&first_with_note, &second_with_note, 2_000_000_002_000).unwrap();
        assert_eq!(merged.id, orig.id);
        assert_eq!(merged.started_at_ms, orig.started_at_ms);
        assert_eq!(merged.ended_at_ms, orig.ended_at_ms);
        assert_eq!(merged.actual_duration_ms, orig.actual_duration_ms);
        assert_eq!(merged.notes, "Primera parte\n---\nSegunda parte");

        // Rechaza tipos incompatibles
        let mut break_session = second.clone();
        break_session.kind = SessionKind::ShortBreak;
        assert_eq!(
            merge_sessions(&first, &break_session, 1000),
            Err(DomainError::IncompatibleMergeSessions)
        );

        // Restaurar pausa original tras Split con paused_duration_ms explícito
        let restored_from_split = reschedule_session(
            &first,
            SessionTimePatch {
                started_at_ms: orig.started_at_ms,
                ended_at_ms: orig.ended_at_ms.unwrap(),
                paused_duration_ms: Some(120_000),
            },
            2_000_000_003_000,
        )
        .unwrap();
        assert_eq!(
            restored_from_split.actual_duration_ms,
            orig.actual_duration_ms
        );
        assert_eq!(restored_from_split.paused_duration_ms, 120_000);

        // Merge con hueco de 15m y Undo restaurando paused_duration_ms: Some(0)
        let primary = sample_completed_session(0); // 25m sin pausas
        let mut later = sample_completed_session(0);
        later.id = SessionId(Uuid::from_u128(102));
        later.started_at_ms = primary.ended_at_ms.unwrap() + 900_000;
        later.ended_at_ms = Some(later.started_at_ms + 1_500_000);
        let merged_gap = merge_sessions(&primary, &later, 2_000_000_004_000).unwrap();
        assert_eq!(merged_gap.paused_duration_ms, 900_000);

        let undone_primary = reschedule_session(
            &merged_gap,
            SessionTimePatch {
                started_at_ms: primary.started_at_ms,
                ended_at_ms: primary.ended_at_ms.unwrap(),
                paused_duration_ms: Some(0),
            },
            2_000_000_005_000,
        )
        .unwrap();
        assert_eq!(
            undone_primary.actual_duration_ms,
            primary.actual_duration_ms
        );
        assert_eq!(undone_primary.paused_duration_ms, 0);
    }
}
