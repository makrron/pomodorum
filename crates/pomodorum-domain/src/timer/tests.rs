use proptest::prelude::*;
use uuid::Uuid;

use super::*;
use crate::error::DomainError;
use crate::model::{BreakKind, IdleResolution, SessionId, SessionStatus, TaskId, UiLanguage};

fn sid(n: u128) -> SessionId {
    SessionId(Uuid::from_u128(n))
}

fn ctx(mono: u64, utc: i64, completed: u32) -> TimerContext {
    TimerContext {
        now_monotonic_ms: mono,
        now_utc_ms: utc,
        completed_focus_count: completed,
        sessions_before_long_break: 4,
        overflow_enabled: false,
        auto_start_break: false,
        ask_for_reflection: true,
        language: UiLanguage::Es,
    }
}

fn ctx_overflow(mono: u64, utc: i64, completed: u32) -> TimerContext {
    TimerContext {
        overflow_enabled: true,
        ..ctx(mono, utc, completed)
    }
}

#[test]
fn full_lifecycle_with_breathing_pause_extend_and_break() {
    let s1 = sid(1);
    let b1 = sid(2);

    let (state, effects) = transition(
        TimerState::Idle,
        TimerInput::StartFocus {
            session_id: s1,
            category_id: None,
            task_id: None,
            intention: "  Escribir FSM  ".into(),
            duration_ms: 25 * 60_000,
            breathing_ms: Some(10_000),
        },
        ctx(1000, 10_000, 3),
    )
    .unwrap();

    assert!(matches!(
        state,
        TimerState::Breathing {
            remaining_ms: 10_000,
            ..
        }
    ));
    assert_eq!(effects.len(), 1);

    let (state, effects) =
        transition(state, TimerInput::SkipBreathing, ctx(3000, 12_000, 3)).unwrap();
    assert!(matches!(
        state,
        TimerState::Focusing {
            remaining_ms: 1_500_000,
            ..
        }
    ));
    assert!(effects
        .iter()
        .any(|e| matches!(e, TimerEffect::SetBlocker { enabled: true })));

    let (state, _) = transition(state, TimerInput::Tick, ctx(63_000, 72_000, 3)).unwrap();
    let (state, effects) = transition(state, TimerInput::Pause, ctx(63_000, 72_000, 3)).unwrap();
    assert!(matches!(
        state,
        TimerState::Paused {
            remaining_ms: 1_440_000,
            ..
        }
    ));
    assert!(effects
        .iter()
        .any(|e| matches!(e, TimerEffect::SetBlocker { enabled: false })));

    // Espera 5 minutos en pausa: no descuenta tiempo de foco.
    let (state, _) = transition(state, TimerInput::Resume, ctx(363_000, 372_000, 3)).unwrap();
    assert!(matches!(
        state,
        TimerState::Focusing {
            remaining_ms: 1_440_000,
            paused_total_ms: 300_000,
            ..
        }
    ));

    let (state, _) = transition(
        state,
        TimerInput::Extend {
            extra_ms: 5 * 60_000,
        },
        ctx(363_000, 372_000, 3),
    )
    .unwrap();
    assert!(matches!(
        state,
        TimerState::Focusing {
            remaining_ms: 1_740_000,
            planned_duration_ms: 1_800_000,
            ..
        }
    ));

    // Termina por tick; como completed era 3, el siguiente sugerido es LongBreak (4.ª sesión).
    let (state, _) = transition(
        state,
        TimerInput::Tick,
        ctx(363_000 + 1_740_000, 2_112_000, 3),
    )
    .unwrap();
    assert!(matches!(
        state,
        TimerState::Reflecting {
            suggested_break: BreakKind::Long,
            actual_duration_ms: 1_800_000,
            ..
        }
    ));

    let (state, _) = transition(
        state,
        TimerInput::FinishReflection {
            start_break: Some((b1, BreakKind::Long, 15 * 60_000)),
        },
        ctx(2_104_000, 2_113_000, 4),
    )
    .unwrap();
    assert!(matches!(
        state,
        TimerState::OnBreak {
            kind: BreakKind::Long,
            ..
        }
    ));

    let (state, _) =
        transition(state, TimerInput::SkipBreak, ctx(2_164_000, 2_173_000, 4)).unwrap();
    assert_eq!(state, TimerState::Idle);
}

#[test]
fn overflow_focus_and_break_and_adjust_duration() {
    let s1 = sid(20);
    let b1 = sid(21);

    let (state, _) = transition(
        TimerState::Idle,
        TimerInput::StartFocus {
            session_id: s1,
            category_id: None,
            task_id: None,
            intention: "Overflow test".into(),
            duration_ms: 120_000,
            breathing_ms: None,
        },
        ctx_overflow(0, 1000, 0),
    )
    .unwrap();

    // Ajustar -5 min con clamp mínimo de 60_000 ms
    let (state, _) = transition(
        state,
        TimerInput::AdjustDuration { delta_ms: -300_000 },
        ctx_overflow(0, 1000, 0),
    )
    .unwrap();
    assert!(matches!(
        state,
        TimerState::Focusing {
            remaining_ms: 60_000,
            planned_duration_ms: 60_000,
            ..
        }
    ));

    // Tick pasa 70s -> entra en FocusOverflow con 10s de overtime
    let (state, _) = transition(state, TimerInput::Tick, ctx_overflow(70_000, 71_000, 0)).unwrap();
    assert!(matches!(
        state,
        TimerState::FocusOverflow {
            overtime_ms: 10_000,
            ..
        }
    ));

    // Otro tick de 5s -> overtime 15s
    let (state, _) = transition(state, TimerInput::Tick, ctx_overflow(75_000, 76_000, 0)).unwrap();
    assert!(matches!(
        state,
        TimerState::FocusOverflow {
            overtime_ms: 15_000,
            ..
        }
    ));

    // Termina overflow pasando directo a descanso
    let (state, effects) = transition(
        state,
        TimerInput::FinishOverflow {
            start_break: Some((b1, BreakKind::Short, 60_000)),
            go_to_reflection: false,
        },
        ctx_overflow(80_000, 81_000, 1),
    )
    .unwrap();
    assert!(matches!(state, TimerState::OnBreak { .. }));
    assert!(effects.iter().any(|e| matches!(
        e,
        TimerEffect::PersistSessionFinished {
            actual_duration_ms: 80_000,
            status: SessionStatus::Completed,
            ..
        }
    )));

    // Break entra en BreakOverflow
    let (state, _) =
        transition(state, TimerInput::Tick, ctx_overflow(150_000, 151_000, 1)).unwrap();
    assert!(matches!(
        state,
        TimerState::BreakOverflow {
            overtime_ms: 10_000,
            ..
        }
    ));

    let (state, _) = transition(
        state,
        TimerInput::FinishBreak,
        ctx_overflow(155_000, 156_000, 1),
    )
    .unwrap();
    assert_eq!(state, TimerState::Idle);
}

#[test]
fn start_break_directly_from_idle() {
    let (state, _) = transition(
        TimerState::Idle,
        TimerInput::StartBreak {
            session_id: sid(30),
            kind: BreakKind::Short,
            duration_ms: 300_000,
        },
        ctx(0, 1000, 0),
    )
    .unwrap();
    assert!(matches!(
        state,
        TimerState::OnBreak {
            remaining_ms: 300_000,
            ..
        }
    ));
}

#[test]
fn abandon_and_complete_early_transitions() {
    let s1 = sid(10);
    let (state, _) = transition(
        TimerState::Idle,
        TimerInput::StartFocus {
            session_id: s1,
            category_id: None,
            task_id: None,
            intention: "Test".into(),
            duration_ms: 600_000,
            breathing_ms: None,
        },
        ctx(0, 1000, 0),
    )
    .unwrap();

    let (abandoned, effects) =
        transition(state.clone(), TimerInput::Abandon, ctx(120_000, 121_000, 0)).unwrap();
    assert_eq!(abandoned, TimerState::Idle);
    assert!(effects.iter().any(|e| matches!(
        e,
        TimerEffect::PersistSessionFinished {
            status: SessionStatus::Abandoned,
            actual_duration_ms: 120_000,
            ..
        }
    )));

    let (reflecting, effects) =
        transition(state, TimerInput::CompleteEarly, ctx(180_000, 181_000, 0)).unwrap();
    assert!(matches!(
        reflecting,
        TimerState::Reflecting {
            actual_duration_ms: 180_000,
            ..
        }
    ));
    assert!(effects.iter().any(|e| matches!(
        e,
        TimerEffect::PersistSessionFinished {
            status: SessionStatus::Completed,
            actual_duration_ms: 180_000,
            ..
        }
    )));
}

#[test]
fn invalid_transitions_return_error() {
    let err = transition(TimerState::Idle, TimerInput::Pause, ctx(0, 0, 0)).unwrap_err();
    assert_eq!(
        err,
        DomainError::InvalidTransition {
            from: "idle",
            action: "pause"
        }
    );

    let err = transition(
        TimerState::Idle,
        TimerInput::StartFocus {
            session_id: sid(1),
            category_id: None,
            task_id: None,
            intention: String::new(),
            duration_ms: 0,
            breathing_ms: None,
        },
        ctx(0, 0, 0),
    )
    .unwrap_err();
    assert_eq!(err, DomainError::InvalidDuration { mins: 0 });
}

#[test]
fn task_validation_and_fsm_task_id_propagation() {
    use crate::model::{Task, TaskPriority};

    let tid = TaskId(Uuid::from_u128(500));
    let empty = Task::new(
        tid,
        "   ",
        "",
        None,
        TaskPriority::Medium,
        Some(25),
        None,
        0,
        1000,
    );
    assert_eq!(empty.unwrap_err(), DomainError::EmptyTaskTitle);

    let task = Task::new(
        tid,
        "  Diseñar API  ",
        "Endpoints REST",
        None,
        TaskPriority::High,
        Some(50),
        None,
        0,
        1000,
    )
    .unwrap();
    assert_eq!(task.title, "Diseñar API");
    assert_eq!(task.estimated_mins, Some(50));

    let tid2 = TaskId(Uuid::from_u128(501));
    let (state, _) = transition(
        TimerState::Idle,
        TimerInput::StartFocus {
            session_id: sid(40),
            category_id: None,
            task_id: Some(tid),
            intention: "Diseñar API".into(),
            duration_ms: 300_000,
            breathing_ms: None,
        },
        ctx(0, 1000, 0),
    )
    .unwrap();
    assert!(matches!(
        state,
        TimerState::Focusing {
            task_id: Some(t),
            ..
        } if t == tid
    ));

    let (state, effects) = transition(
        state,
        TimerInput::UpdateActiveDetails {
            category_id: None,
            task_id: Some(tid2),
            intention: "Diseñar API v2".into(),
        },
        ctx(10_000, 11_000, 0),
    )
    .unwrap();
    assert!(effects.iter().any(|e| matches!(
        e,
        TimerEffect::PersistSessionDetails {
            task_id: Some(t),
            ..
        } if *t == tid2
    )));

    let (reflecting, _) =
        transition(state, TimerInput::CompleteEarly, ctx(60_000, 61_000, 0)).unwrap();
    assert!(matches!(
        reflecting,
        TimerState::Reflecting {
            task_id: Some(t),
            ..
        } if t == tid2
    ));
}

#[test]
fn resolve_idle_handles_keep_deduct_and_discard_in_focusing_and_overflow() {
    let s1 = sid(55);
    let (focusing, _) = transition(
        TimerState::Idle,
        TimerInput::StartFocus {
            session_id: s1,
            category_id: None,
            task_id: None,
            intention: "Escribir specs".into(),
            duration_ms: 25 * 60_000,
            breathing_ms: None,
        },
        ctx(0, 1_000, 0),
    )
    .unwrap();
    // Avanzar 10 min (quedan 15 min)
    let (focusing, _) =
        transition(focusing, TimerInput::Tick, ctx(10 * 60_000, 601_000, 0)).unwrap();

    // 1. KeepAsFocus no altera tiempos
    let (kept, effects) = transition(
        focusing.clone(),
        TimerInput::ResolveIdle {
            idle_ms: 5 * 60_000,
            resolution: IdleResolution::KeepAsFocus,
        },
        ctx(10 * 60_000, 601_000, 0),
    )
    .unwrap();
    assert!(effects.is_empty());
    assert_eq!(kept, focusing);

    // 2. DeductAsPause devuelve 5 min a remaining_ms y suma 5 min a paused_total_ms
    let (deducted, _) = transition(
        focusing.clone(),
        TimerInput::ResolveIdle {
            idle_ms: 5 * 60_000,
            resolution: IdleResolution::DeductAsPause,
        },
        ctx(10 * 60_000, 601_000, 0),
    )
    .unwrap();
    assert!(matches!(
        deducted,
        TimerState::Focusing {
            remaining_ms: 1_200_000,
            paused_total_ms: 300_000,
            ..
        }
    ));

    // 3. DiscardIdleTime recorta planned_duration_ms en 5 min manteniendo remaining_ms
    let (discarded, effects) = transition(
        focusing,
        TimerInput::ResolveIdle {
            idle_ms: 5 * 60_000,
            resolution: IdleResolution::DiscardIdleTime,
        },
        ctx(10 * 60_000, 601_000, 0),
    )
    .unwrap();
    assert!(matches!(
        discarded,
        TimerState::Focusing {
            planned_duration_ms: 1_200_000,
            remaining_ms: 900_000,
            paused_total_ms: 300_000,
            ..
        }
    ));
    assert!(effects.iter().any(|e| matches!(
        e,
        TimerEffect::PersistSessionExtended {
            new_planned_duration_ms: 1_200_000,
            ..
        }
    )));

    // 4. FocusOverflow -> DeductAsPause superando overtime vuelve a Focusing
    let overflow = TimerState::FocusOverflow {
        session_id: s1,
        category_id: None,
        task_id: None,
        intention: "Overflow".into(),
        planned_duration_ms: 25 * 60_000,
        overtime_ms: 2 * 60_000,
        paused_total_ms: 0,
        last_tick_ms: 27 * 60_000,
        suggested_break: BreakKind::Short,
    };
    let (back_to_focus, _) = transition(
        overflow,
        TimerInput::ResolveIdle {
            idle_ms: 5 * 60_000,
            resolution: IdleResolution::DeductAsPause,
        },
        ctx_overflow(27 * 60_000, 27 * 60_000, 0),
    )
    .unwrap();
    assert!(matches!(
        back_to_focus,
        TimerState::Focusing {
            remaining_ms: 180_000,
            paused_total_ms: 300_000,
            ..
        }
    ));
}

proptest! {
    #[test]
    fn pause_and_resume_never_changes_remaining_ms(
        duration_ms in 60_000u64..=10_800_000u64,
        focus_elapsed in 0u64..=59_000u64,
        pause_elapsed in 0u64..=3_600_000u64,
    ) {
        let (state, _) = transition(
            TimerState::Idle,
            TimerInput::StartFocus {
                session_id: sid(99),
                category_id: None,
                task_id: None,
                intention: "prop".into(),
                duration_ms,
                breathing_ms: None,
            },
            ctx(100, 1000, 0),
        ).unwrap();

        let (paused, _) = transition(
            state,
            TimerInput::Pause,
            ctx(100 + focus_elapsed, 1000 + focus_elapsed as i64, 0),
        ).unwrap();

        let expected_remaining = duration_ms.saturating_sub(focus_elapsed);
        let (resumed, _) = transition(
            paused,
            TimerInput::Resume,
            ctx(100 + focus_elapsed + pause_elapsed, 1000 + (focus_elapsed + pause_elapsed) as i64, 0),
        ).unwrap();

        match resumed {
            TimerState::Focusing { remaining_ms, paused_total_ms, .. } => {
                prop_assert_eq!(remaining_ms, expected_remaining);
                prop_assert_eq!(paused_total_ms, pause_elapsed);
            }
            other => prop_assert!(false, "estado inesperado: {other:?}"),
        }
    }

    #[test]
    fn arbitrary_ticks_keep_actual_le_planned_when_overflow_disabled(
        duration_ms in 10_000u64..=3_600_000u64,
        tick1 in 0u64..=5_000_000u64,
    ) {
        let (state, _) = transition(
            TimerState::Idle,
            TimerInput::StartFocus {
                session_id: sid(100),
                category_id: None,
                task_id: None,
                intention: String::new(),
                duration_ms,
                breathing_ms: None,
            },
            ctx(0, 0, 0),
        ).unwrap();

        let (next, _) = transition(state, TimerInput::Tick, ctx(tick1, tick1 as i64, 0)).unwrap();
        match next {
            TimerState::Focusing { remaining_ms, planned_duration_ms, .. } => {
                prop_assert!(remaining_ms <= planned_duration_ms);
            }
            TimerState::Reflecting { actual_duration_ms, .. } => {
                prop_assert!(actual_duration_ms <= duration_ms);
            }
            other => prop_assert!(false, "estado inesperado: {other:?}"),
        }
    }
}

fn remote_snapshot(
    session_id: SessionId,
    phase: RemoteLivePhase,
    force_override: bool,
) -> RemoteLiveSnapshot {
    RemoteLiveSnapshot {
        revision: 5,
        session_id: Some(session_id),
        phase,
        break_kind: Some(BreakKind::Short),
        planned_duration_ms: 1_500_000,
        breathing_duration_ms: if phase == RemoteLivePhase::Breathing {
            Some(12_000)
        } else {
            None
        },
        remaining_ms: 900_000,
        overtime_ms: 45_000,
        paused_total_ms: 12_000,
        category_id: None,
        task_id: None,
        intention: "Estudiar Rust".to_string(),
        owner_device_id: "dev-a".to_string(),
        owner_device_name: "PC Casa".to_string(),
        force_override,
    }
}

#[test]
fn remote_breathing_preserves_full_focus_duration_when_breathing_finishes() {
    let s1 = sid(9);
    let mut snap = remote_snapshot(s1, RemoteLivePhase::Breathing, false);
    snap.planned_duration_ms = 25 * 60_000;
    snap.breathing_duration_ms = Some(12_000);
    snap.remaining_ms = 12_000;

    let (breathing, _) = transition(
        TimerState::Idle,
        TimerInput::SyncFromRemote(snap),
        ctx(1_000, 10_000, 0),
    )
    .unwrap();
    assert!(matches!(
        breathing,
        TimerState::Breathing {
            focus_duration_ms: 1_500_000,
            breathing_duration_ms: 12_000,
            remaining_ms: 12_000,
            ..
        }
    ));

    let (focusing, _) = transition(breathing, TimerInput::Tick, ctx(13_000, 22_000, 0)).unwrap();
    assert!(matches!(
        focusing,
        TimerState::Focusing {
            planned_duration_ms: 1_500_000,
            remaining_ms: 1_500_000,
            ..
        }
    ));
}

#[test]
fn sync_from_remote_applies_phases_without_persistence_or_sound() {
    let s1 = sid(1);
    for (phase, expected_blocker) in [
        (RemoteLivePhase::Focusing, true),
        (RemoteLivePhase::Paused, false),
        (RemoteLivePhase::FocusOverflow, true),
        (RemoteLivePhase::OnBreak, false),
        (RemoteLivePhase::BreakOverflow, false),
        (RemoteLivePhase::Idle, false),
    ] {
        let (next, effects) = transition(
            TimerState::Idle,
            TimerInput::SyncFromRemote(remote_snapshot(s1, phase, false)),
            ctx(4_200, 100_000, 0),
        )
        .unwrap();

        assert!(effects.iter().all(|e| !matches!(
            e,
            TimerEffect::PersistSessionStarted(_)
                | TimerEffect::PersistSessionFinished { .. }
                | TimerEffect::PersistEvent { .. }
                | TimerEffect::PlaySound(_)
                | TimerEffect::Notify { .. }
        )));
        assert!(effects.contains(&TimerEffect::SetBlocker {
            enabled: expected_blocker
        }));
        if phase == RemoteLivePhase::Idle {
            assert!(matches!(next, TimerState::Idle));
        }
    }
}

#[test]
fn sync_from_remote_detects_conflict_and_supports_force_override() {
    let s1 = sid(1);
    let s2 = sid(2);
    let (local, _) = transition(
        TimerState::Idle,
        TimerInput::StartFocus {
            session_id: s1,
            category_id: None,
            task_id: None,
            intention: "Local".to_string(),
            duration_ms: 1_500_000,
            breathing_ms: None,
        },
        ctx(100, 1_000, 0),
    )
    .unwrap();

    let (kept, effects) = transition(
        local.clone(),
        TimerInput::SyncFromRemote(remote_snapshot(s2, RemoteLivePhase::Focusing, false)),
        ctx(200, 2_000, 0),
    )
    .unwrap();
    assert_eq!(kept, local);
    assert!(matches!(
        effects.as_slice(),
        [TimerEffect::LiveSyncConflict { local_session_id, .. }] if *local_session_id == s1
    ));

    let (overridden, _) = transition(
        local,
        TimerInput::SyncFromRemote(remote_snapshot(s2, RemoteLivePhase::Focusing, true)),
        ctx(200, 2_000, 0),
    )
    .unwrap();
    assert!(matches!(
        overridden,
        TimerState::Focusing { session_id, .. } if session_id == s2
    ));
}

#[test]
fn sync_from_remote_idle_does_not_abort_local_reflecting() {
    let s1 = sid(1);
    let reflecting = TimerState::Reflecting {
        session_id: s1,
        category_id: None,
        task_id: None,
        intention: "Reflexion".to_string(),
        actual_duration_ms: 600_000,
        suggested_break: BreakKind::Short,
    };
    let (next, effects) = transition(
        reflecting.clone(),
        TimerInput::SyncFromRemote(remote_snapshot(s1, RemoteLivePhase::Idle, false)),
        ctx(500, 5_000, 1),
    )
    .unwrap();
    assert_eq!(next, reflecting);
    assert!(effects.is_empty());
}

#[test]
fn emits_english_notifications_tray_and_break_labels_when_language_is_en() {
    let s1 = sid(88);
    let b1 = sid(89);
    let en_ctx = |mono, utc, completed| TimerContext {
        language: UiLanguage::En,
        ..ctx(mono, utc, completed)
    };

    let (focusing, _) = transition(
        TimerState::Idle,
        TimerInput::StartFocus {
            session_id: s1,
            category_id: None,
            task_id: None,
            intention: "Write report".into(),
            duration_ms: 60_000,
            breathing_ms: None,
        },
        en_ctx(0, 1_000, 0),
    )
    .unwrap();

    let (paused, pause_effects) =
        transition(focusing, TimerInput::Pause, en_ctx(10_000, 11_000, 0)).unwrap();
    assert!(pause_effects.iter().any(|e| matches!(
        e,
        TimerEffect::UpdateTray { label, .. } if label.starts_with("Paused ")
    )));

    let (resumed, _) = transition(paused, TimerInput::Resume, en_ctx(20_000, 21_000, 0)).unwrap();
    let (_, complete_effects) =
        transition(resumed, TimerInput::Tick, en_ctx(80_000, 81_000, 0)).unwrap();
    assert!(complete_effects.iter().any(|e| matches!(
        e,
        TimerEffect::Notify { title, body }
            if title == "Session completed" && body == "Completed: Write report"
    )));
    assert!(complete_effects.iter().any(|e| matches!(
        e,
        TimerEffect::UpdateTray { label, .. } if label == "Reflect"
    )));

    let (on_break, break_effects) = transition(
        TimerState::Idle,
        TimerInput::StartBreak {
            session_id: b1,
            kind: BreakKind::Short,
            duration_ms: 300_000,
        },
        en_ctx(90_000, 91_000, 1),
    )
    .unwrap();
    assert!(break_effects.iter().any(|e| matches!(
        e,
        TimerEffect::PersistSessionStarted(sess) if sess.intention == "Short break"
    )));

    let (_, break_done_effects) =
        transition(on_break, TimerInput::Tick, en_ctx(400_000, 401_000, 1)).unwrap();
    assert!(break_done_effects.iter().any(|e| matches!(
        e,
        TimerEffect::Notify { title, body }
            if title == "Break finished" && body == "Ready for your next focus block."
    )));
}
