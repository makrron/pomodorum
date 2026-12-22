use crate::model::{BreakKind, SessionId};

use super::effects::{format_mm_ss, suggest_break, TimerEffect};
use super::state::{RemoteLivePhase, RemoteLiveSnapshot, TimerContext, TimerState};

fn active_session_id(state: &TimerState) -> Option<SessionId> {
    match state {
        TimerState::Breathing { session_id, .. }
        | TimerState::Focusing { session_id, .. }
        | TimerState::Paused { session_id, .. }
        | TimerState::FocusOverflow { session_id, .. }
        | TimerState::OnBreak { session_id, .. }
        | TimerState::BreakOverflow { session_id, .. } => Some(*session_id),
        TimerState::Idle | TimerState::Reflecting { .. } => None,
    }
}

pub(super) fn apply_sync_from_remote(
    state: TimerState,
    remote: RemoteLiveSnapshot,
    ctx: TimerContext,
) -> (TimerState, Vec<TimerEffect>) {
    if remote.phase == RemoteLivePhase::Idle && matches!(state, TimerState::Reflecting { .. }) {
        return (state, Vec::new());
    }

    if let Some(local_sid) = active_session_id(&state) {
        if remote.phase != RemoteLivePhase::Idle
            && remote.session_id != Some(local_sid)
            && !remote.force_override
        {
            return (
                state,
                vec![TimerEffect::LiveSyncConflict {
                    local_session_id: local_sid,
                    remote,
                }],
            );
        }
    }

    let sid = remote.session_id.unwrap_or(SessionId(uuid::Uuid::nil()));
    let next_state = match remote.phase {
        RemoteLivePhase::Idle => TimerState::Idle,
        RemoteLivePhase::Breathing => TimerState::Breathing {
            session_id: sid,
            category_id: remote.category_id,
            task_id: remote.task_id,
            intention: remote.intention,
            focus_duration_ms: remote.planned_duration_ms.max(1),
            breathing_duration_ms: remote
                .breathing_duration_ms
                .unwrap_or(remote.remaining_ms)
                .max(remote.remaining_ms)
                .max(1),
            started_at_ms: ctx.now_monotonic_ms,
            remaining_ms: remote.remaining_ms,
            last_tick_ms: ctx.now_monotonic_ms,
        },
        RemoteLivePhase::Focusing => TimerState::Focusing {
            session_id: sid,
            category_id: remote.category_id,
            task_id: remote.task_id,
            intention: remote.intention,
            planned_duration_ms: remote.planned_duration_ms.max(1),
            remaining_ms: remote.remaining_ms,
            paused_total_ms: remote.paused_total_ms,
            last_tick_ms: ctx.now_monotonic_ms,
        },
        RemoteLivePhase::Paused => TimerState::Paused {
            session_id: sid,
            category_id: remote.category_id,
            task_id: remote.task_id,
            intention: remote.intention,
            planned_duration_ms: remote.planned_duration_ms.max(1),
            remaining_ms: remote.remaining_ms,
            paused_total_ms: remote.paused_total_ms,
            paused_at_ms: ctx.now_monotonic_ms,
        },
        RemoteLivePhase::FocusOverflow => TimerState::FocusOverflow {
            session_id: sid,
            category_id: remote.category_id,
            task_id: remote.task_id,
            intention: remote.intention,
            planned_duration_ms: remote.planned_duration_ms.max(1),
            overtime_ms: remote.overtime_ms,
            paused_total_ms: remote.paused_total_ms,
            last_tick_ms: ctx.now_monotonic_ms,
            suggested_break: suggest_break(
                ctx.completed_focus_count,
                ctx.sessions_before_long_break,
            ),
        },
        RemoteLivePhase::OnBreak => TimerState::OnBreak {
            session_id: sid,
            kind: remote.break_kind.unwrap_or(BreakKind::Short),
            planned_duration_ms: remote.planned_duration_ms.max(1),
            remaining_ms: remote.remaining_ms,
            last_tick_ms: ctx.now_monotonic_ms,
        },
        RemoteLivePhase::BreakOverflow => TimerState::BreakOverflow {
            session_id: sid,
            kind: remote.break_kind.unwrap_or(BreakKind::Short),
            planned_duration_ms: remote.planned_duration_ms.max(1),
            overtime_ms: remote.overtime_ms,
            last_tick_ms: ctx.now_monotonic_ms,
        },
    };

    let effects = match &next_state {
        TimerState::Idle => vec![
            TimerEffect::SetBlocker { enabled: false },
            TimerEffect::SetDnd { enabled: false },
            TimerEffect::UpdateTray {
                label: "Idle".to_string(),
                active: false,
            },
        ],
        TimerState::Focusing { remaining_ms, .. } => vec![
            TimerEffect::SetBlocker { enabled: true },
            TimerEffect::SetDnd { enabled: true },
            TimerEffect::UpdateTray {
                label: format_mm_ss(*remaining_ms),
                active: true,
            },
        ],
        TimerState::Paused { remaining_ms, .. } => vec![
            TimerEffect::SetBlocker { enabled: false },
            TimerEffect::SetDnd { enabled: false },
            TimerEffect::UpdateTray {
                label: format_mm_ss(*remaining_ms),
                active: true,
            },
        ],
        TimerState::FocusOverflow { overtime_ms, .. } => vec![
            TimerEffect::SetBlocker { enabled: true },
            TimerEffect::SetDnd { enabled: true },
            TimerEffect::UpdateTray {
                label: format!("+{}", format_mm_ss(*overtime_ms)),
                active: true,
            },
        ],
        TimerState::OnBreak { remaining_ms, .. } => vec![
            TimerEffect::SetBlocker { enabled: false },
            TimerEffect::SetDnd { enabled: false },
            TimerEffect::UpdateTray {
                label: format_mm_ss(*remaining_ms),
                active: true,
            },
        ],
        TimerState::BreakOverflow { overtime_ms, .. } => vec![
            TimerEffect::SetBlocker { enabled: false },
            TimerEffect::SetDnd { enabled: false },
            TimerEffect::UpdateTray {
                label: format!("+{}", format_mm_ss(*overtime_ms)),
                active: true,
            },
        ],
        TimerState::Breathing { remaining_ms, .. } => vec![
            TimerEffect::SetBlocker { enabled: false },
            TimerEffect::SetDnd { enabled: false },
            TimerEffect::UpdateTray {
                label: format_mm_ss(*remaining_ms),
                active: true,
            },
        ],
        TimerState::Reflecting { .. } => Vec::new(),
    };

    (next_state, effects)
}
