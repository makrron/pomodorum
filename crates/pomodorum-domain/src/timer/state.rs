use serde::{Deserialize, Serialize};

use crate::model::{BreakKind, CategoryId, IdleResolution, SessionId, TaskId, UiLanguage};

pub(super) const MIN_ADJUSTED_DURATION_MS: u64 = 60_000;
pub(super) const MAX_ADJUSTED_DURATION_MS: u64 = 180 * 60_000;

/// Avisos sonoros disparados por transiciones del ciclo Pomodoro.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundCue {
    SessionStart,
    SessionComplete,
    BreakComplete,
    DistractionBlocked,
}

/// Estado completo de la máquina de estados del temporizador.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimerState {
    Idle,
    Breathing {
        session_id: SessionId,
        category_id: Option<CategoryId>,
        task_id: Option<TaskId>,
        intention: String,
        focus_duration_ms: u64,
        breathing_duration_ms: u64,
        started_at_ms: u64,
        remaining_ms: u64,
        last_tick_ms: u64,
    },
    Focusing {
        session_id: SessionId,
        category_id: Option<CategoryId>,
        task_id: Option<TaskId>,
        intention: String,
        planned_duration_ms: u64,
        remaining_ms: u64,
        paused_total_ms: u64,
        last_tick_ms: u64,
    },
    Paused {
        session_id: SessionId,
        category_id: Option<CategoryId>,
        task_id: Option<TaskId>,
        intention: String,
        planned_duration_ms: u64,
        remaining_ms: u64,
        paused_total_ms: u64,
        paused_at_ms: u64,
    },
    FocusOverflow {
        session_id: SessionId,
        category_id: Option<CategoryId>,
        task_id: Option<TaskId>,
        intention: String,
        planned_duration_ms: u64,
        overtime_ms: u64,
        paused_total_ms: u64,
        last_tick_ms: u64,
        suggested_break: BreakKind,
    },
    Reflecting {
        session_id: SessionId,
        category_id: Option<CategoryId>,
        task_id: Option<TaskId>,
        intention: String,
        actual_duration_ms: u64,
        suggested_break: BreakKind,
    },
    OnBreak {
        session_id: SessionId,
        kind: BreakKind,
        planned_duration_ms: u64,
        remaining_ms: u64,
        last_tick_ms: u64,
    },
    BreakOverflow {
        session_id: SessionId,
        kind: BreakKind,
        planned_duration_ms: u64,
        overtime_ms: u64,
        last_tick_ms: u64,
    },
}

impl TimerState {
    pub(super) fn name(&self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Breathing { .. } => "breathing",
            Self::Focusing { .. } => "focusing",
            Self::Paused { .. } => "paused",
            Self::FocusOverflow { .. } => "focus_overflow",
            Self::Reflecting { .. } => "reflecting",
            Self::OnBreak { .. } => "on_break",
            Self::BreakOverflow { .. } => "break_overflow",
        }
    }
}

/// Fase de sesión en vivo recibida desde otro dispositivo.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RemoteLivePhase {
    Idle,
    Breathing,
    Focusing,
    Paused,
    FocusOverflow,
    OnBreak,
    BreakOverflow,
}

/// Instantánea pura de sesión en vivo derivada de la respuesta del servidor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteLiveSnapshot {
    pub revision: i64,
    pub session_id: Option<SessionId>,
    pub phase: RemoteLivePhase,
    pub break_kind: Option<BreakKind>,
    pub planned_duration_ms: u64,
    pub breathing_duration_ms: Option<u64>,
    pub remaining_ms: u64,
    pub overtime_ms: u64,
    pub paused_total_ms: u64,
    pub category_id: Option<CategoryId>,
    pub task_id: Option<TaskId>,
    pub intention: String,
    pub owner_device_id: String,
    pub owner_device_name: String,
    pub force_override: bool,
}

/// Entradas válidas hacia la máquina de estados.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimerInput {
    StartFocus {
        session_id: SessionId,
        category_id: Option<CategoryId>,
        task_id: Option<TaskId>,
        intention: String,
        duration_ms: u64,
        breathing_ms: Option<u64>,
    },
    StartBreak {
        session_id: SessionId,
        kind: BreakKind,
        duration_ms: u64,
    },
    SkipBreathing,
    Tick,
    Pause,
    Resume,
    Extend {
        extra_ms: u64,
    },
    AdjustDuration {
        delta_ms: i64,
    },
    ResolveIdle {
        idle_ms: u64,
        resolution: IdleResolution,
    },
    UpdateActiveDetails {
        category_id: Option<CategoryId>,
        task_id: Option<TaskId>,
        intention: String,
    },
    CompleteEarly,
    Abandon,
    FinishOverflow {
        start_break: Option<(SessionId, BreakKind, u64)>,
        go_to_reflection: bool,
    },
    FinishReflection {
        start_break: Option<(SessionId, BreakKind, u64)>,
    },
    SkipBreak,
    FinishBreak,
    SyncFromRemote(RemoteLiveSnapshot),
}

/// Contexto temporal y de ciclo inyectado en cada transición.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct TimerContext {
    pub now_monotonic_ms: u64,
    pub now_utc_ms: i64,
    pub completed_focus_count: u32,
    pub sessions_before_long_break: u8,
    pub overflow_enabled: bool,
    pub auto_start_break: bool,
    pub ask_for_reflection: bool,
    pub language: UiLanguage,
}
