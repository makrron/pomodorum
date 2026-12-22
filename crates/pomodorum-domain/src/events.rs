//! Eventos de dominio e historial inmutable de sesiones.

use serde::{Deserialize, Serialize};

use crate::model::{BreakKind, EventId, ReflectionId, SessionId};

/// Eventos de dominio emitidos por las transiciones del temporizador y casos de uso.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DomainEvent {
    SessionStarted {
        occurred_at_ms: i64,
        planned_duration_ms: u64,
    },
    SessionPaused {
        occurred_at_ms: i64,
        remaining_ms: u64,
    },
    SessionResumed {
        occurred_at_ms: i64,
        paused_delta_ms: u64,
    },
    SessionExtended {
        occurred_at_ms: i64,
        #[serde(default, alias = "extra_ms")]
        delta_ms: i64,
    },
    SessionCompleted {
        occurred_at_ms: i64,
        actual_duration_ms: u64,
    },
    SessionAbandoned {
        occurred_at_ms: i64,
        actual_duration_ms: u64,
    },
    BreakStarted {
        occurred_at_ms: i64,
        kind: BreakKind,
        planned_duration_ms: u64,
    },
    BreakCompleted {
        occurred_at_ms: i64,
    },
    BreakSkipped {
        occurred_at_ms: i64,
    },
    ReflectionSaved {
        occurred_at_ms: i64,
        reflection_id: ReflectionId,
        focus_score: u8,
    },
}

impl DomainEvent {
    /// Nombre estable del tipo de evento para almacenamiento y auditoría.
    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::SessionStarted { .. } => "session_started",
            Self::SessionPaused { .. } => "session_paused",
            Self::SessionResumed { .. } => "session_resumed",
            Self::SessionExtended { .. } => "session_extended",
            Self::SessionCompleted { .. } => "session_completed",
            Self::SessionAbandoned { .. } => "session_abandoned",
            Self::BreakStarted { .. } => "break_started",
            Self::BreakCompleted { .. } => "break_completed",
            Self::BreakSkipped { .. } => "break_skipped",
            Self::ReflectionSaved { .. } => "reflection_saved",
        }
    }

    /// Marca temporal UTC en milisegundos en la que ocurrió el evento.
    pub fn occurred_at_ms(&self) -> i64 {
        match self {
            Self::SessionStarted { occurred_at_ms, .. }
            | Self::SessionPaused { occurred_at_ms, .. }
            | Self::SessionResumed { occurred_at_ms, .. }
            | Self::SessionExtended { occurred_at_ms, .. }
            | Self::SessionCompleted { occurred_at_ms, .. }
            | Self::SessionAbandoned { occurred_at_ms, .. }
            | Self::BreakStarted { occurred_at_ms, .. }
            | Self::BreakCompleted { occurred_at_ms, .. }
            | Self::BreakSkipped { occurred_at_ms, .. }
            | Self::ReflectionSaved { occurred_at_ms, .. } => *occurred_at_ms,
        }
    }
}

/// Registro persistente en la tabla `session_events`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionEventRecord {
    pub id: EventId,
    pub session_id: SessionId,
    pub kind: String,
    pub occurred_at_ms: i64,
    pub payload_json: String,
}
