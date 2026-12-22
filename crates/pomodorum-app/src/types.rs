use pomodorum_domain::{
    format_mm_ss, BreakKind, CategoryId, DomainError, SessionId, TaskId, TimerState,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errores de la capa de aplicación.
#[derive(Debug, Error)]
pub enum AppError {
    #[error(transparent)]
    Domain(#[from] DomainError),
}

/// Resultado de la recuperación automática tras un cierre inesperado de la aplicación.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryReport {
    pub resumed_session_id: Option<SessionId>,
    pub finalized_expired_count: u32,
    pub abandoned_stale_count: u32,
}

/// Fase visible del temporizador para proyectar en UI y Tray.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimerPhase {
    Idle,
    Breathing,
    Focusing,
    Paused,
    FocusOverflow,
    Reflecting,
    OnBreak,
    BreakOverflow,
}

/// Snapshot completo del estado actual del temporizador emitido por el Event Bus.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimerSnapshot {
    pub phase: TimerPhase,
    pub session_id: Option<SessionId>,
    pub category_id: Option<CategoryId>,
    pub task_id: Option<TaskId>,
    pub intention: String,
    pub notes: String,
    pub remaining_ms: u64,
    pub overtime_ms: u64,
    pub planned_duration_ms: u64,
    #[serde(default)]
    pub breathing_duration_ms: Option<u64>,
    pub started_at_utc_ms: Option<i64>,
    pub formatted_remaining: String,
    pub suggested_break: Option<BreakKind>,
    pub active_break_kind: Option<BreakKind>,
    pub completed_focus_count: u32,
    #[serde(default)]
    pub paused_total_ms: u64,
    #[serde(default)]
    pub live_source_device: Option<String>,
}

impl TimerSnapshot {
    pub(crate) fn from_state(
        state: &TimerState,
        completed_focus_count: u32,
        started_at_utc_ms: Option<i64>,
        notes: &str,
        live_source_device: Option<String>,
    ) -> Self {
        match state {
            TimerState::Idle => Self {
                phase: TimerPhase::Idle,
                session_id: None,
                category_id: None,
                task_id: None,
                intention: String::new(),
                notes: String::new(),
                remaining_ms: 0,
                overtime_ms: 0,
                planned_duration_ms: 0,
                breathing_duration_ms: None,
                started_at_utc_ms: None,
                formatted_remaining: "00:00".to_string(),
                suggested_break: None,
                active_break_kind: None,
                completed_focus_count,
                paused_total_ms: 0,
                live_source_device: None,
            },
            TimerState::Breathing {
                session_id,
                category_id,
                task_id,
                intention,
                focus_duration_ms,
                breathing_duration_ms,
                remaining_ms,
                ..
            } => Self {
                phase: TimerPhase::Breathing,
                session_id: Some(*session_id),
                category_id: *category_id,
                task_id: *task_id,
                intention: intention.clone(),
                notes: notes.to_string(),
                remaining_ms: *remaining_ms,
                overtime_ms: 0,
                planned_duration_ms: *focus_duration_ms,
                breathing_duration_ms: Some(*breathing_duration_ms),
                started_at_utc_ms,
                formatted_remaining: format_mm_ss(*remaining_ms),
                suggested_break: None,
                active_break_kind: None,
                completed_focus_count,
                paused_total_ms: 0,
                live_source_device,
            },
            TimerState::Focusing {
                session_id,
                category_id,
                task_id,
                intention,
                planned_duration_ms,
                remaining_ms,
                paused_total_ms,
                ..
            } => Self {
                phase: TimerPhase::Focusing,
                session_id: Some(*session_id),
                category_id: *category_id,
                task_id: *task_id,
                intention: intention.clone(),
                notes: notes.to_string(),
                remaining_ms: *remaining_ms,
                overtime_ms: 0,
                planned_duration_ms: *planned_duration_ms,
                breathing_duration_ms: None,
                started_at_utc_ms,
                formatted_remaining: format_mm_ss(*remaining_ms),
                suggested_break: None,
                active_break_kind: None,
                completed_focus_count,
                paused_total_ms: *paused_total_ms,
                live_source_device,
            },
            TimerState::Paused {
                session_id,
                category_id,
                task_id,
                intention,
                planned_duration_ms,
                remaining_ms,
                paused_total_ms,
                ..
            } => Self {
                phase: TimerPhase::Paused,
                session_id: Some(*session_id),
                category_id: *category_id,
                task_id: *task_id,
                intention: intention.clone(),
                notes: notes.to_string(),
                remaining_ms: *remaining_ms,
                overtime_ms: 0,
                planned_duration_ms: *planned_duration_ms,
                breathing_duration_ms: None,
                started_at_utc_ms,
                formatted_remaining: format_mm_ss(*remaining_ms),
                suggested_break: None,
                active_break_kind: None,
                completed_focus_count,
                paused_total_ms: *paused_total_ms,
                live_source_device,
            },
            TimerState::FocusOverflow {
                session_id,
                category_id,
                task_id,
                intention,
                planned_duration_ms,
                overtime_ms,
                paused_total_ms,
                suggested_break,
                ..
            } => Self {
                phase: TimerPhase::FocusOverflow,
                session_id: Some(*session_id),
                category_id: *category_id,
                task_id: *task_id,
                intention: intention.clone(),
                notes: notes.to_string(),
                remaining_ms: 0,
                overtime_ms: *overtime_ms,
                planned_duration_ms: *planned_duration_ms,
                breathing_duration_ms: None,
                started_at_utc_ms,
                formatted_remaining: format_mm_ss(*overtime_ms),
                suggested_break: Some(*suggested_break),
                active_break_kind: None,
                completed_focus_count,
                paused_total_ms: *paused_total_ms,
                live_source_device,
            },
            TimerState::Reflecting {
                session_id,
                category_id,
                task_id,
                intention,
                actual_duration_ms,
                suggested_break,
            } => Self {
                phase: TimerPhase::Reflecting,
                session_id: Some(*session_id),
                category_id: *category_id,
                task_id: *task_id,
                intention: intention.clone(),
                notes: notes.to_string(),
                remaining_ms: 0,
                overtime_ms: 0,
                planned_duration_ms: *actual_duration_ms,
                breathing_duration_ms: None,
                started_at_utc_ms,
                formatted_remaining: "00:00".to_string(),
                suggested_break: Some(*suggested_break),
                active_break_kind: None,
                completed_focus_count,
                paused_total_ms: 0,
                live_source_device: None,
            },
            TimerState::OnBreak {
                session_id,
                kind,
                planned_duration_ms,
                remaining_ms,
                ..
            } => Self {
                phase: TimerPhase::OnBreak,
                session_id: Some(*session_id),
                category_id: None,
                task_id: None,
                intention: match kind {
                    BreakKind::Short => "Descanso corto".to_string(),
                    BreakKind::Long => "Descanso largo".to_string(),
                },
                notes: String::new(),
                remaining_ms: *remaining_ms,
                overtime_ms: 0,
                planned_duration_ms: *planned_duration_ms,
                breathing_duration_ms: None,
                started_at_utc_ms,
                formatted_remaining: format_mm_ss(*remaining_ms),
                suggested_break: None,
                active_break_kind: Some(*kind),
                completed_focus_count,
                paused_total_ms: 0,
                live_source_device,
            },
            TimerState::BreakOverflow {
                session_id,
                kind,
                planned_duration_ms,
                overtime_ms,
                ..
            } => Self {
                phase: TimerPhase::BreakOverflow,
                session_id: Some(*session_id),
                category_id: None,
                task_id: None,
                intention: match kind {
                    BreakKind::Short => "Descanso corto".to_string(),
                    BreakKind::Long => "Descanso largo".to_string(),
                },
                notes: String::new(),
                remaining_ms: 0,
                overtime_ms: *overtime_ms,
                planned_duration_ms: *planned_duration_ms,
                breathing_duration_ms: None,
                started_at_utc_ms,
                formatted_remaining: format_mm_ss(*overtime_ms),
                suggested_break: None,
                active_break_kind: Some(*kind),
                completed_focus_count,
                paused_total_ms: 0,
                live_source_device,
            },
        }
    }
}
