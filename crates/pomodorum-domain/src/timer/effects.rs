use crate::events::DomainEvent;
use crate::model::{
    BreakKind, CategoryId, Session, SessionId, SessionKind, SessionStatus, TaskId, UiLanguage,
};

use super::state::{
    RemoteLiveSnapshot, SoundCue, TimerContext, TimerState, MAX_ADJUSTED_DURATION_MS,
    MIN_ADJUSTED_DURATION_MS,
};

/// Efectos secundarios descritos como datos puros para ser ejecutados por `pomodorum-app`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimerEffect {
    PersistSessionStarted(Session),
    PersistSessionFinished {
        session_id: SessionId,
        status: SessionStatus,
        actual_duration_ms: u64,
        paused_duration_ms: u64,
        ended_at_ms: i64,
        event: DomainEvent,
    },
    PersistSessionExtended {
        session_id: SessionId,
        new_planned_duration_ms: u64,
        delta_ms: i64,
    },
    PersistSessionDetails {
        session_id: SessionId,
        category_id: Option<CategoryId>,
        task_id: Option<TaskId>,
        intention: String,
        updated_at_ms: i64,
    },
    PersistEvent {
        session_id: SessionId,
        event: DomainEvent,
    },
    SetBlocker {
        enabled: bool,
    },
    SetDnd {
        enabled: bool,
    },
    UpdateTray {
        label: String,
        active: bool,
    },
    Notify {
        title: String,
        body: String,
    },
    PlaySound(SoundCue),
    LiveSyncConflict {
        local_session_id: SessionId,
        remote: RemoteLiveSnapshot,
    },
}

/// Formatea milisegundos restantes a `MM:SS` redondeando segundos hacia arriba mientras `> 0`.
pub fn format_mm_ss(remaining_ms: u64) -> String {
    let total_secs = if remaining_ms == 0 {
        0
    } else {
        remaining_ms.div_ceil(1000)
    };
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins:02}:{secs:02}")
}

pub(super) fn suggest_break(
    completed_focus_count: u32,
    sessions_before_long_break: u8,
) -> BreakKind {
    let cycle = u32::from(sessions_before_long_break.max(1));
    if completed_focus_count > 0 && completed_focus_count.is_multiple_of(cycle) {
        BreakKind::Long
    } else {
        BreakKind::Short
    }
}

pub(super) fn clamp_duration_delta(
    current_planned: u64,
    current_remaining: u64,
    delta_ms: i64,
) -> (u64, u64) {
    if delta_ms >= 0 {
        let add = delta_ms.cast_unsigned();
        let next_planned = current_planned
            .saturating_add(add)
            .min(MAX_ADJUSTED_DURATION_MS);
        let applied = next_planned.saturating_sub(current_planned);
        let next_remaining = current_remaining.saturating_add(applied);
        (next_planned, next_remaining)
    } else {
        let sub = delta_ms.unsigned_abs();
        let next_remaining = current_remaining
            .saturating_sub(sub)
            .max(MIN_ADJUSTED_DURATION_MS);
        let reduced = current_remaining.saturating_sub(next_remaining);
        let next_planned = current_planned
            .saturating_sub(reduced)
            .max(MIN_ADJUSTED_DURATION_MS);
        (next_planned, next_remaining)
    }
}

pub(super) fn begin_focus_effects(
    session_id: SessionId,
    category_id: Option<CategoryId>,
    task_id: Option<TaskId>,
    intention: String,
    duration_ms: u64,
    ctx: TimerContext,
) -> (TimerState, Vec<TimerEffect>) {
    let session = Session {
        id: session_id,
        kind: SessionKind::Focus,
        category_id,
        task_id,
        intention: intention.clone(),
        notes: String::new(),
        focus_rating: None,
        planned_duration_ms: duration_ms,
        actual_duration_ms: 0,
        paused_duration_ms: 0,
        status: SessionStatus::Active,
        started_at_ms: ctx.now_utc_ms,
        ended_at_ms: None,
        updated_at_ms: ctx.now_utc_ms,
        deleted_at_ms: None,
    };

    let state = TimerState::Focusing {
        session_id,
        category_id,
        task_id,
        intention,
        planned_duration_ms: duration_ms,
        remaining_ms: duration_ms,
        paused_total_ms: 0,
        last_tick_ms: ctx.now_monotonic_ms,
    };

    let effects = vec![
        TimerEffect::PersistSessionStarted(session),
        TimerEffect::SetBlocker { enabled: true },
        TimerEffect::SetDnd { enabled: true },
        TimerEffect::UpdateTray {
            label: format_mm_ss(duration_ms),
            active: true,
        },
        TimerEffect::PlaySound(SoundCue::SessionStart),
    ];

    (state, effects)
}

pub(super) fn begin_break_effects(
    session_id: SessionId,
    kind: BreakKind,
    duration_ms: u64,
    ctx: TimerContext,
) -> (TimerState, Vec<TimerEffect>) {
    let session_kind = match kind {
        BreakKind::Short => SessionKind::ShortBreak,
        BreakKind::Long => SessionKind::LongBreak,
    };
    let break_session = Session {
        id: session_id,
        kind: session_kind,
        category_id: None,
        task_id: None,
        intention: match (ctx.language, kind) {
            (UiLanguage::En, BreakKind::Short) => "Short break".to_string(),
            (UiLanguage::En, BreakKind::Long) => "Long break".to_string(),
            (UiLanguage::Es, BreakKind::Short) => "Descanso corto".to_string(),
            (UiLanguage::Es, BreakKind::Long) => "Descanso largo".to_string(),
        },
        notes: String::new(),
        focus_rating: None,
        planned_duration_ms: duration_ms,
        actual_duration_ms: 0,
        paused_duration_ms: 0,
        status: SessionStatus::Active,
        started_at_ms: ctx.now_utc_ms,
        ended_at_ms: None,
        updated_at_ms: ctx.now_utc_ms,
        deleted_at_ms: None,
    };
    let effects = vec![
        TimerEffect::PersistSessionStarted(break_session),
        TimerEffect::UpdateTray {
            label: format_mm_ss(duration_ms),
            active: true,
        },
    ];
    let state = TimerState::OnBreak {
        session_id,
        kind,
        planned_duration_ms: duration_ms,
        remaining_ms: duration_ms,
        last_tick_ms: ctx.now_monotonic_ms,
    };
    (state, effects)
}
