use crate::error::DomainError;
use crate::events::DomainEvent;
use crate::model::{IdleResolution, SessionStatus, UiLanguage};

use super::effects::{
    begin_break_effects, begin_focus_effects, clamp_duration_delta, format_mm_ss, suggest_break,
    TimerEffect,
};
use super::remote::apply_sync_from_remote;
use super::state::{SoundCue, TimerContext, TimerInput, TimerState, MIN_ADJUSTED_DURATION_MS};

fn tray_paused_label(lang: UiLanguage, remaining_ms: u64) -> String {
    let prefix = match lang {
        UiLanguage::En => "Paused",
        UiLanguage::Es => "Pausa",
    };
    format!("{prefix} {}", format_mm_ss(remaining_ms))
}

fn tray_reflect_label(lang: UiLanguage) -> String {
    match lang {
        UiLanguage::En => "Reflect".to_string(),
        UiLanguage::Es => "Reflexiona".to_string(),
    }
}

fn focus_completed_notification(lang: UiLanguage, intention: &str, overflow: bool) -> TimerEffect {
    match lang {
        UiLanguage::En => TimerEffect::Notify {
            title: "Session completed".to_string(),
            body: if intention.is_empty() {
                if overflow {
                    "Time is up. You can keep going in overflow or take a break.".to_string()
                } else {
                    "Take a moment to reflect.".to_string()
                }
            } else {
                format!("Completed: {intention}")
            },
        },
        UiLanguage::Es => TimerEffect::Notify {
            title: "Sesión completada".to_string(),
            body: if intention.is_empty() {
                if overflow {
                    "Tiempo cumplido. Puedes continuar en overflow o tomar un descanso.".to_string()
                } else {
                    "Tómate un momento para reflexionar.".to_string()
                }
            } else {
                format!("Completaste: {intention}")
            },
        },
    }
}

fn break_completed_notification(lang: UiLanguage) -> TimerEffect {
    match lang {
        UiLanguage::En => TimerEffect::Notify {
            title: "Break finished".to_string(),
            body: "Ready for your next focus block.".to_string(),
        },
        UiLanguage::Es => TimerEffect::Notify {
            title: "Descanso finalizado".to_string(),
            body: "Listo para tu siguiente bloque de enfoque.".to_string(),
        },
    }
}

fn signed_duration_delta(previous_ms: u64, next_ms: u64) -> i64 {
    next_ms
        .cast_signed()
        .saturating_sub(previous_ms.cast_signed())
}

/// Función pura de transición de la máquina de estados del temporizador.
pub fn transition(
    state: TimerState,
    input: TimerInput,
    ctx: TimerContext,
) -> Result<(TimerState, Vec<TimerEffect>), DomainError> {
    if let TimerInput::SyncFromRemote(remote) = input {
        return Ok(apply_sync_from_remote(state, remote, ctx));
    }
    match (state, input) {
        (
            TimerState::Focusing {
                session_id,
                category_id,
                task_id,
                intention,
                planned_duration_ms,
                remaining_ms,
                paused_total_ms,
                last_tick_ms,
            },
            TimerInput::ResolveIdle {
                idle_ms,
                resolution,
            },
        ) => match resolution {
            IdleResolution::KeepAsFocus => Ok((
                TimerState::Focusing {
                    session_id,
                    category_id,
                    task_id,
                    intention,
                    planned_duration_ms,
                    remaining_ms,
                    paused_total_ms,
                    last_tick_ms,
                },
                Vec::new(),
            )),
            IdleResolution::DeductAsPause => {
                let elapsed_focus = planned_duration_ms.saturating_sub(remaining_ms);
                let deduct = idle_ms.min(elapsed_focus);
                let next_remaining = remaining_ms.saturating_add(deduct);
                let next_paused = paused_total_ms.saturating_add(deduct);
                Ok((
                    TimerState::Focusing {
                        session_id,
                        category_id,
                        task_id,
                        intention,
                        planned_duration_ms,
                        remaining_ms: next_remaining,
                        paused_total_ms: next_paused,
                        last_tick_ms,
                    },
                    vec![TimerEffect::UpdateTray {
                        label: format_mm_ss(next_remaining),
                        active: true,
                    }],
                ))
            }
            IdleResolution::DiscardIdleTime => {
                let elapsed_focus = planned_duration_ms.saturating_sub(remaining_ms);
                let min_planned = remaining_ms.max(MIN_ADJUSTED_DURATION_MS);
                let trim = idle_ms
                    .min(elapsed_focus)
                    .min(planned_duration_ms.saturating_sub(min_planned));
                let next_planned = planned_duration_ms.saturating_sub(trim);
                let next_paused = paused_total_ms.saturating_add(trim);
                Ok((
                    TimerState::Focusing {
                        session_id,
                        category_id,
                        task_id,
                        intention,
                        planned_duration_ms: next_planned,
                        remaining_ms,
                        paused_total_ms: next_paused,
                        last_tick_ms,
                    },
                    vec![
                        TimerEffect::PersistSessionExtended {
                            session_id,
                            new_planned_duration_ms: next_planned,
                            delta_ms: signed_duration_delta(planned_duration_ms, next_planned),
                        },
                        TimerEffect::UpdateTray {
                            label: format_mm_ss(remaining_ms),
                            active: true,
                        },
                    ],
                ))
            }
        },

        (
            TimerState::Paused {
                session_id,
                category_id,
                task_id,
                intention,
                planned_duration_ms,
                remaining_ms,
                paused_total_ms,
                paused_at_ms,
            },
            TimerInput::ResolveIdle {
                idle_ms,
                resolution,
            },
        ) => match resolution {
            IdleResolution::KeepAsFocus => Ok((
                TimerState::Paused {
                    session_id,
                    category_id,
                    task_id,
                    intention,
                    planned_duration_ms,
                    remaining_ms,
                    paused_total_ms,
                    paused_at_ms,
                },
                Vec::new(),
            )),
            IdleResolution::DeductAsPause => {
                let elapsed_focus = planned_duration_ms.saturating_sub(remaining_ms);
                let deduct = idle_ms.min(elapsed_focus);
                let next_remaining = remaining_ms.saturating_add(deduct);
                let next_paused = paused_total_ms.saturating_add(deduct);
                Ok((
                    TimerState::Paused {
                        session_id,
                        category_id,
                        task_id,
                        intention,
                        planned_duration_ms,
                        remaining_ms: next_remaining,
                        paused_total_ms: next_paused,
                        paused_at_ms,
                    },
                    vec![TimerEffect::UpdateTray {
                        label: tray_paused_label(ctx.language, next_remaining),
                        active: false,
                    }],
                ))
            }
            IdleResolution::DiscardIdleTime => {
                let elapsed_focus = planned_duration_ms.saturating_sub(remaining_ms);
                let min_planned = remaining_ms.max(MIN_ADJUSTED_DURATION_MS);
                let trim = idle_ms
                    .min(elapsed_focus)
                    .min(planned_duration_ms.saturating_sub(min_planned));
                let next_planned = planned_duration_ms.saturating_sub(trim);
                let next_paused = paused_total_ms.saturating_add(trim);
                Ok((
                    TimerState::Paused {
                        session_id,
                        category_id,
                        task_id,
                        intention,
                        planned_duration_ms: next_planned,
                        remaining_ms,
                        paused_total_ms: next_paused,
                        paused_at_ms,
                    },
                    vec![
                        TimerEffect::PersistSessionExtended {
                            session_id,
                            new_planned_duration_ms: next_planned,
                            delta_ms: signed_duration_delta(planned_duration_ms, next_planned),
                        },
                        TimerEffect::UpdateTray {
                            label: tray_paused_label(ctx.language, remaining_ms),
                            active: false,
                        },
                    ],
                ))
            }
        },

        (
            TimerState::FocusOverflow {
                session_id,
                category_id,
                task_id,
                intention,
                planned_duration_ms,
                overtime_ms,
                paused_total_ms,
                last_tick_ms,
                suggested_break,
            },
            TimerInput::ResolveIdle {
                idle_ms,
                resolution,
            },
        ) => match resolution {
            IdleResolution::KeepAsFocus => Ok((
                TimerState::FocusOverflow {
                    session_id,
                    category_id,
                    task_id,
                    intention,
                    planned_duration_ms,
                    overtime_ms,
                    paused_total_ms,
                    last_tick_ms,
                    suggested_break,
                },
                Vec::new(),
            )),
            IdleResolution::DeductAsPause => {
                let from_overtime = idle_ms.min(overtime_ms);
                let rem_idle = idle_ms.saturating_sub(from_overtime);
                let next_overtime = overtime_ms.saturating_sub(from_overtime);
                if rem_idle == 0 {
                    let next_paused = paused_total_ms.saturating_add(from_overtime);
                    Ok((
                        TimerState::FocusOverflow {
                            session_id,
                            category_id,
                            task_id,
                            intention,
                            planned_duration_ms,
                            overtime_ms: next_overtime,
                            paused_total_ms: next_paused,
                            last_tick_ms,
                            suggested_break,
                        },
                        vec![TimerEffect::UpdateTray {
                            label: format!("+{}", format_mm_ss(next_overtime)),
                            active: true,
                        }],
                    ))
                } else {
                    let deduct_planned = rem_idle.min(planned_duration_ms);
                    let next_paused = paused_total_ms
                        .saturating_add(from_overtime)
                        .saturating_add(deduct_planned);
                    Ok((
                        TimerState::Focusing {
                            session_id,
                            category_id,
                            task_id,
                            intention,
                            planned_duration_ms,
                            remaining_ms: deduct_planned,
                            paused_total_ms: next_paused,
                            last_tick_ms,
                        },
                        vec![TimerEffect::UpdateTray {
                            label: format_mm_ss(deduct_planned),
                            active: true,
                        }],
                    ))
                }
            }
            IdleResolution::DiscardIdleTime => {
                let from_overtime = idle_ms.min(overtime_ms);
                let rem_idle = idle_ms.saturating_sub(from_overtime);
                let next_overtime = overtime_ms.saturating_sub(from_overtime);
                let trim =
                    rem_idle.min(planned_duration_ms.saturating_sub(MIN_ADJUSTED_DURATION_MS));
                let next_planned = planned_duration_ms.saturating_sub(trim);
                let next_paused = paused_total_ms
                    .saturating_add(from_overtime)
                    .saturating_add(trim);
                Ok((
                    TimerState::FocusOverflow {
                        session_id,
                        category_id,
                        task_id,
                        intention,
                        planned_duration_ms: next_planned,
                        overtime_ms: next_overtime,
                        paused_total_ms: next_paused,
                        last_tick_ms,
                        suggested_break,
                    },
                    vec![
                        TimerEffect::PersistSessionExtended {
                            session_id,
                            new_planned_duration_ms: next_planned,
                            delta_ms: signed_duration_delta(planned_duration_ms, next_planned),
                        },
                        TimerEffect::UpdateTray {
                            label: format!("+{}", format_mm_ss(next_overtime)),
                            active: true,
                        },
                    ],
                ))
            }
        },

        (
            TimerState::Idle,
            TimerInput::StartFocus {
                session_id,
                category_id,
                task_id,
                intention,
                duration_ms,
                breathing_ms,
            },
        ) => {
            if duration_ms == 0 {
                return Err(DomainError::InvalidDuration { mins: 0 });
            }
            let intention = intention.trim().to_string();
            if let Some(b_ms) = breathing_ms.filter(|&ms| ms > 0) {
                Ok((
                    TimerState::Breathing {
                        session_id,
                        category_id,
                        task_id,
                        intention,
                        focus_duration_ms: duration_ms,
                        breathing_duration_ms: b_ms,
                        started_at_ms: ctx.now_monotonic_ms,
                        remaining_ms: b_ms,
                        last_tick_ms: ctx.now_monotonic_ms,
                    },
                    vec![TimerEffect::UpdateTray {
                        label: "Respira...".to_string(),
                        active: true,
                    }],
                ))
            } else {
                Ok(begin_focus_effects(
                    session_id,
                    category_id,
                    task_id,
                    intention,
                    duration_ms,
                    ctx,
                ))
            }
        }

        (
            TimerState::Idle,
            TimerInput::StartBreak {
                session_id,
                kind,
                duration_ms,
            },
        ) => {
            if duration_ms == 0 {
                return Err(DomainError::InvalidDuration { mins: 0 });
            }
            Ok(begin_break_effects(session_id, kind, duration_ms, ctx))
        }

        (
            TimerState::Breathing {
                session_id,
                category_id,
                task_id,
                intention,
                focus_duration_ms,
                ..
            },
            TimerInput::SkipBreathing,
        ) => Ok(begin_focus_effects(
            session_id,
            category_id,
            task_id,
            intention,
            focus_duration_ms,
            ctx,
        )),

        (
            TimerState::Breathing {
                session_id,
                category_id,
                task_id,
                intention,
                focus_duration_ms,
                breathing_duration_ms,
                started_at_ms,
                remaining_ms,
                last_tick_ms,
            },
            TimerInput::Tick,
        ) => {
            let elapsed = ctx.now_monotonic_ms.saturating_sub(last_tick_ms);
            let next_remaining = remaining_ms.saturating_sub(elapsed);
            if next_remaining == 0 {
                Ok(begin_focus_effects(
                    session_id,
                    category_id,
                    task_id,
                    intention,
                    focus_duration_ms,
                    ctx,
                ))
            } else {
                Ok((
                    TimerState::Breathing {
                        session_id,
                        category_id,
                        task_id,
                        intention,
                        focus_duration_ms,
                        breathing_duration_ms,
                        started_at_ms,
                        remaining_ms: next_remaining,
                        last_tick_ms: ctx.now_monotonic_ms,
                    },
                    Vec::new(),
                ))
            }
        }

        (TimerState::Breathing { .. }, TimerInput::Abandon) => Ok((
            TimerState::Idle,
            vec![TimerEffect::UpdateTray {
                label: String::new(),
                active: false,
            }],
        )),

        (
            TimerState::Focusing {
                session_id,
                category_id,
                task_id,
                intention,
                planned_duration_ms,
                remaining_ms,
                paused_total_ms,
                last_tick_ms,
            },
            TimerInput::Tick,
        ) => {
            let elapsed = ctx.now_monotonic_ms.saturating_sub(last_tick_ms);
            if elapsed < remaining_ms {
                let next_remaining = remaining_ms.saturating_sub(elapsed);
                return Ok((
                    TimerState::Focusing {
                        session_id,
                        category_id,
                        task_id,
                        intention,
                        planned_duration_ms,
                        remaining_ms: next_remaining,
                        paused_total_ms,
                        last_tick_ms: ctx.now_monotonic_ms,
                    },
                    vec![TimerEffect::UpdateTray {
                        label: format_mm_ss(next_remaining),
                        active: true,
                    }],
                ));
            }

            let overtime_ms = elapsed.saturating_sub(remaining_ms);
            let suggested_break = suggest_break(
                ctx.completed_focus_count.saturating_add(1),
                ctx.sessions_before_long_break,
            );

            if ctx.overflow_enabled && !ctx.auto_start_break {
                let effects = vec![
                    TimerEffect::SetBlocker { enabled: false },
                    TimerEffect::SetDnd { enabled: false },
                    TimerEffect::UpdateTray {
                        label: format!("+{}", format_mm_ss(overtime_ms)),
                        active: true,
                    },
                    TimerEffect::PlaySound(SoundCue::SessionComplete),
                    focus_completed_notification(ctx.language, &intention, true),
                ];
                return Ok((
                    TimerState::FocusOverflow {
                        session_id,
                        category_id,
                        task_id,
                        intention,
                        planned_duration_ms,
                        overtime_ms,
                        paused_total_ms,
                        last_tick_ms: ctx.now_monotonic_ms,
                        suggested_break,
                    },
                    effects,
                ));
            }

            let actual_duration_ms = planned_duration_ms;
            let effects = vec![
                TimerEffect::PersistSessionFinished {
                    session_id,
                    status: SessionStatus::Completed,
                    actual_duration_ms,
                    paused_duration_ms: paused_total_ms,
                    ended_at_ms: ctx.now_utc_ms,
                    event: DomainEvent::SessionCompleted {
                        occurred_at_ms: ctx.now_utc_ms,
                        actual_duration_ms,
                    },
                },
                TimerEffect::SetBlocker { enabled: false },
                TimerEffect::SetDnd { enabled: false },
                TimerEffect::UpdateTray {
                    label: if ctx.ask_for_reflection {
                        tray_reflect_label(ctx.language)
                    } else {
                        String::new()
                    },
                    active: false,
                },
                TimerEffect::PlaySound(SoundCue::SessionComplete),
                focus_completed_notification(ctx.language, &intention, false),
            ];

            if ctx.ask_for_reflection {
                Ok((
                    TimerState::Reflecting {
                        session_id,
                        category_id,
                        task_id,
                        intention,
                        actual_duration_ms,
                        suggested_break,
                    },
                    effects,
                ))
            } else {
                Ok((TimerState::Idle, effects))
            }
        }

        (
            TimerState::FocusOverflow {
                session_id,
                category_id,
                task_id,
                intention,
                planned_duration_ms,
                overtime_ms,
                paused_total_ms,
                last_tick_ms,
                suggested_break,
            },
            TimerInput::Tick,
        ) => {
            let elapsed = ctx.now_monotonic_ms.saturating_sub(last_tick_ms);
            let next_overtime = overtime_ms.saturating_add(elapsed);
            Ok((
                TimerState::FocusOverflow {
                    session_id,
                    category_id,
                    task_id,
                    intention,
                    planned_duration_ms,
                    overtime_ms: next_overtime,
                    paused_total_ms,
                    last_tick_ms: ctx.now_monotonic_ms,
                    suggested_break,
                },
                vec![TimerEffect::UpdateTray {
                    label: format!("+{}", format_mm_ss(next_overtime)),
                    active: true,
                }],
            ))
        }

        (
            TimerState::FocusOverflow {
                session_id,
                category_id,
                task_id,
                intention,
                planned_duration_ms,
                overtime_ms,
                paused_total_ms,
                last_tick_ms,
                suggested_break,
            },
            TimerInput::FinishOverflow {
                start_break,
                go_to_reflection,
            },
        ) => {
            let elapsed = ctx.now_monotonic_ms.saturating_sub(last_tick_ms);
            let total_overtime = overtime_ms.saturating_add(elapsed);
            let actual_duration_ms = planned_duration_ms.saturating_add(total_overtime);
            let mut effects = vec![TimerEffect::PersistSessionFinished {
                session_id,
                status: SessionStatus::Completed,
                actual_duration_ms,
                paused_duration_ms: paused_total_ms,
                ended_at_ms: ctx.now_utc_ms,
                event: DomainEvent::SessionCompleted {
                    occurred_at_ms: ctx.now_utc_ms,
                    actual_duration_ms,
                },
            }];

            if let Some((break_id, kind, duration_ms)) = start_break {
                let (break_state, mut break_effects) =
                    begin_break_effects(break_id, kind, duration_ms, ctx);
                effects.append(&mut break_effects);
                return Ok((break_state, effects));
            }

            if go_to_reflection {
                effects.push(TimerEffect::UpdateTray {
                    label: tray_reflect_label(ctx.language),
                    active: false,
                });
                Ok((
                    TimerState::Reflecting {
                        session_id,
                        category_id,
                        task_id,
                        intention,
                        actual_duration_ms,
                        suggested_break,
                    },
                    effects,
                ))
            } else {
                effects.push(TimerEffect::UpdateTray {
                    label: String::new(),
                    active: false,
                });
                Ok((TimerState::Idle, effects))
            }
        }

        (
            TimerState::FocusOverflow {
                session_id,
                planned_duration_ms,
                overtime_ms,
                paused_total_ms,
                last_tick_ms,
                ..
            },
            TimerInput::Abandon,
        ) => {
            let elapsed = ctx.now_monotonic_ms.saturating_sub(last_tick_ms);
            let actual_duration_ms =
                planned_duration_ms.saturating_add(overtime_ms.saturating_add(elapsed));
            let effects = vec![
                TimerEffect::PersistSessionFinished {
                    session_id,
                    status: SessionStatus::Abandoned,
                    actual_duration_ms,
                    paused_duration_ms: paused_total_ms,
                    ended_at_ms: ctx.now_utc_ms,
                    event: DomainEvent::SessionAbandoned {
                        occurred_at_ms: ctx.now_utc_ms,
                        actual_duration_ms,
                    },
                },
                TimerEffect::UpdateTray {
                    label: String::new(),
                    active: false,
                },
            ];
            Ok((TimerState::Idle, effects))
        }

        (
            TimerState::Focusing {
                session_id,
                category_id,
                task_id,
                intention,
                planned_duration_ms,
                remaining_ms,
                paused_total_ms,
                last_tick_ms,
            },
            TimerInput::Pause,
        ) => {
            let elapsed = ctx.now_monotonic_ms.saturating_sub(last_tick_ms);
            let next_remaining = remaining_ms.saturating_sub(elapsed);
            let effects = vec![
                TimerEffect::PersistEvent {
                    session_id,
                    event: DomainEvent::SessionPaused {
                        occurred_at_ms: ctx.now_utc_ms,
                        remaining_ms: next_remaining,
                    },
                },
                TimerEffect::SetBlocker { enabled: false },
                TimerEffect::SetDnd { enabled: false },
                TimerEffect::UpdateTray {
                    label: tray_paused_label(ctx.language, next_remaining),
                    active: false,
                },
            ];
            Ok((
                TimerState::Paused {
                    session_id,
                    category_id,
                    task_id,
                    intention,
                    planned_duration_ms,
                    remaining_ms: next_remaining,
                    paused_total_ms,
                    paused_at_ms: ctx.now_monotonic_ms,
                },
                effects,
            ))
        }

        (
            TimerState::Paused {
                session_id,
                category_id,
                task_id,
                intention,
                planned_duration_ms,
                remaining_ms,
                paused_total_ms,
                paused_at_ms,
            },
            TimerInput::Resume,
        ) => {
            let paused_delta_ms = ctx.now_monotonic_ms.saturating_sub(paused_at_ms);
            let total_paused = paused_total_ms.saturating_add(paused_delta_ms);
            let effects = vec![
                TimerEffect::PersistEvent {
                    session_id,
                    event: DomainEvent::SessionResumed {
                        occurred_at_ms: ctx.now_utc_ms,
                        paused_delta_ms,
                    },
                },
                TimerEffect::SetBlocker { enabled: true },
                TimerEffect::SetDnd { enabled: true },
                TimerEffect::UpdateTray {
                    label: format_mm_ss(remaining_ms),
                    active: true,
                },
            ];
            Ok((
                TimerState::Focusing {
                    session_id,
                    category_id,
                    task_id,
                    intention,
                    planned_duration_ms,
                    remaining_ms,
                    paused_total_ms: total_paused,
                    last_tick_ms: ctx.now_monotonic_ms,
                },
                effects,
            ))
        }

        (
            TimerState::Focusing {
                session_id,
                category_id,
                task_id,
                intention,
                planned_duration_ms,
                remaining_ms,
                paused_total_ms,
                last_tick_ms,
            },
            TimerInput::Extend { extra_ms },
        ) => {
            let (new_planned, new_remaining) =
                clamp_duration_delta(planned_duration_ms, remaining_ms, extra_ms.cast_signed());
            let effects = vec![
                TimerEffect::PersistSessionExtended {
                    session_id,
                    new_planned_duration_ms: new_planned,
                    delta_ms: signed_duration_delta(planned_duration_ms, new_planned),
                },
                TimerEffect::UpdateTray {
                    label: format_mm_ss(new_remaining),
                    active: true,
                },
            ];
            Ok((
                TimerState::Focusing {
                    session_id,
                    category_id,
                    task_id,
                    intention,
                    planned_duration_ms: new_planned,
                    remaining_ms: new_remaining,
                    paused_total_ms,
                    last_tick_ms,
                },
                effects,
            ))
        }

        (
            TimerState::Focusing {
                session_id,
                category_id,
                task_id,
                intention,
                planned_duration_ms,
                remaining_ms,
                paused_total_ms,
                last_tick_ms,
            },
            TimerInput::AdjustDuration { delta_ms },
        ) => {
            let (new_planned, new_remaining) =
                clamp_duration_delta(planned_duration_ms, remaining_ms, delta_ms);
            let effects = vec![
                TimerEffect::PersistSessionExtended {
                    session_id,
                    new_planned_duration_ms: new_planned,
                    delta_ms: signed_duration_delta(planned_duration_ms, new_planned),
                },
                TimerEffect::UpdateTray {
                    label: format_mm_ss(new_remaining),
                    active: true,
                },
            ];
            Ok((
                TimerState::Focusing {
                    session_id,
                    category_id,
                    task_id,
                    intention,
                    planned_duration_ms: new_planned,
                    remaining_ms: new_remaining,
                    paused_total_ms,
                    last_tick_ms,
                },
                effects,
            ))
        }

        (
            TimerState::Paused {
                session_id,
                category_id,
                task_id,
                intention,
                planned_duration_ms,
                remaining_ms,
                paused_total_ms,
                paused_at_ms,
            },
            TimerInput::AdjustDuration { delta_ms },
        ) => {
            let (new_planned, new_remaining) =
                clamp_duration_delta(planned_duration_ms, remaining_ms, delta_ms);
            let effects = vec![
                TimerEffect::PersistSessionExtended {
                    session_id,
                    new_planned_duration_ms: new_planned,
                    delta_ms: signed_duration_delta(planned_duration_ms, new_planned),
                },
                TimerEffect::UpdateTray {
                    label: tray_paused_label(ctx.language, new_remaining),
                    active: false,
                },
            ];
            Ok((
                TimerState::Paused {
                    session_id,
                    category_id,
                    task_id,
                    intention,
                    planned_duration_ms: new_planned,
                    remaining_ms: new_remaining,
                    paused_total_ms,
                    paused_at_ms,
                },
                effects,
            ))
        }

        (
            TimerState::OnBreak {
                session_id,
                kind,
                planned_duration_ms,
                remaining_ms,
                last_tick_ms,
            },
            TimerInput::AdjustDuration { delta_ms },
        ) => {
            let (new_planned, new_remaining) =
                clamp_duration_delta(planned_duration_ms, remaining_ms, delta_ms);
            Ok((
                TimerState::OnBreak {
                    session_id,
                    kind,
                    planned_duration_ms: new_planned,
                    remaining_ms: new_remaining,
                    last_tick_ms,
                },
                vec![TimerEffect::UpdateTray {
                    label: format_mm_ss(new_remaining),
                    active: true,
                }],
            ))
        }

        (
            TimerState::Breathing {
                session_id,
                focus_duration_ms,
                breathing_duration_ms,
                started_at_ms,
                remaining_ms,
                last_tick_ms,
                ..
            },
            TimerInput::UpdateActiveDetails {
                category_id,
                task_id,
                intention,
            },
        ) => {
            let intention = intention.trim().to_string();
            Ok((
                TimerState::Breathing {
                    session_id,
                    category_id,
                    task_id,
                    intention,
                    focus_duration_ms,
                    breathing_duration_ms,
                    started_at_ms,
                    remaining_ms,
                    last_tick_ms,
                },
                Vec::new(),
            ))
        }

        (
            TimerState::Focusing {
                session_id,
                planned_duration_ms,
                remaining_ms,
                paused_total_ms,
                last_tick_ms,
                ..
            },
            TimerInput::UpdateActiveDetails {
                category_id,
                task_id,
                intention,
            },
        ) => {
            let intention = intention.trim().to_string();
            Ok((
                TimerState::Focusing {
                    session_id,
                    category_id,
                    task_id,
                    intention: intention.clone(),
                    planned_duration_ms,
                    remaining_ms,
                    paused_total_ms,
                    last_tick_ms,
                },
                vec![TimerEffect::PersistSessionDetails {
                    session_id,
                    category_id,
                    task_id,
                    intention,
                    updated_at_ms: ctx.now_utc_ms,
                }],
            ))
        }

        (
            TimerState::Paused {
                session_id,
                planned_duration_ms,
                remaining_ms,
                paused_total_ms,
                paused_at_ms,
                ..
            },
            TimerInput::UpdateActiveDetails {
                category_id,
                task_id,
                intention,
            },
        ) => {
            let intention = intention.trim().to_string();
            Ok((
                TimerState::Paused {
                    session_id,
                    category_id,
                    task_id,
                    intention: intention.clone(),
                    planned_duration_ms,
                    remaining_ms,
                    paused_total_ms,
                    paused_at_ms,
                },
                vec![TimerEffect::PersistSessionDetails {
                    session_id,
                    category_id,
                    task_id,
                    intention,
                    updated_at_ms: ctx.now_utc_ms,
                }],
            ))
        }

        (
            TimerState::FocusOverflow {
                session_id,
                planned_duration_ms,
                overtime_ms,
                paused_total_ms,
                last_tick_ms,
                suggested_break,
                ..
            },
            TimerInput::UpdateActiveDetails {
                category_id,
                task_id,
                intention,
            },
        ) => {
            let intention = intention.trim().to_string();
            Ok((
                TimerState::FocusOverflow {
                    session_id,
                    category_id,
                    task_id,
                    intention: intention.clone(),
                    planned_duration_ms,
                    overtime_ms,
                    paused_total_ms,
                    last_tick_ms,
                    suggested_break,
                },
                vec![TimerEffect::PersistSessionDetails {
                    session_id,
                    category_id,
                    task_id,
                    intention,
                    updated_at_ms: ctx.now_utc_ms,
                }],
            ))
        }

        (
            TimerState::Focusing {
                session_id,
                category_id,
                task_id,
                intention,
                planned_duration_ms,
                remaining_ms,
                paused_total_ms,
                last_tick_ms,
            },
            TimerInput::CompleteEarly,
        ) => {
            let elapsed = ctx.now_monotonic_ms.saturating_sub(last_tick_ms);
            let final_remaining = remaining_ms.saturating_sub(elapsed);
            let actual_duration_ms = planned_duration_ms.saturating_sub(final_remaining);
            let suggested_break = suggest_break(
                ctx.completed_focus_count.saturating_add(1),
                ctx.sessions_before_long_break,
            );
            let effects = vec![
                TimerEffect::PersistSessionFinished {
                    session_id,
                    status: SessionStatus::Completed,
                    actual_duration_ms,
                    paused_duration_ms: paused_total_ms,
                    ended_at_ms: ctx.now_utc_ms,
                    event: DomainEvent::SessionCompleted {
                        occurred_at_ms: ctx.now_utc_ms,
                        actual_duration_ms,
                    },
                },
                TimerEffect::SetBlocker { enabled: false },
                TimerEffect::SetDnd { enabled: false },
                TimerEffect::UpdateTray {
                    label: tray_reflect_label(ctx.language),
                    active: false,
                },
                TimerEffect::PlaySound(SoundCue::SessionComplete),
            ];
            if ctx.ask_for_reflection {
                Ok((
                    TimerState::Reflecting {
                        session_id,
                        category_id,
                        task_id,
                        intention,
                        actual_duration_ms,
                        suggested_break,
                    },
                    effects,
                ))
            } else {
                Ok((TimerState::Idle, effects))
            }
        }

        (
            TimerState::Paused {
                session_id,
                category_id,
                task_id,
                intention,
                planned_duration_ms,
                remaining_ms,
                paused_total_ms,
                paused_at_ms,
            },
            TimerInput::CompleteEarly,
        ) => {
            let paused_delta = ctx.now_monotonic_ms.saturating_sub(paused_at_ms);
            let total_paused = paused_total_ms.saturating_add(paused_delta);
            let actual_duration_ms = planned_duration_ms.saturating_sub(remaining_ms);
            let suggested_break = suggest_break(
                ctx.completed_focus_count.saturating_add(1),
                ctx.sessions_before_long_break,
            );
            let effects = vec![
                TimerEffect::PersistSessionFinished {
                    session_id,
                    status: SessionStatus::Completed,
                    actual_duration_ms,
                    paused_duration_ms: total_paused,
                    ended_at_ms: ctx.now_utc_ms,
                    event: DomainEvent::SessionCompleted {
                        occurred_at_ms: ctx.now_utc_ms,
                        actual_duration_ms,
                    },
                },
                TimerEffect::SetBlocker { enabled: false },
                TimerEffect::SetDnd { enabled: false },
                TimerEffect::UpdateTray {
                    label: tray_reflect_label(ctx.language),
                    active: false,
                },
                TimerEffect::PlaySound(SoundCue::SessionComplete),
            ];
            if ctx.ask_for_reflection {
                Ok((
                    TimerState::Reflecting {
                        session_id,
                        category_id,
                        task_id,
                        intention,
                        actual_duration_ms,
                        suggested_break,
                    },
                    effects,
                ))
            } else {
                Ok((TimerState::Idle, effects))
            }
        }

        (
            TimerState::Focusing {
                session_id,
                planned_duration_ms,
                remaining_ms,
                paused_total_ms,
                last_tick_ms,
                ..
            },
            TimerInput::Abandon,
        ) => {
            let elapsed = ctx.now_monotonic_ms.saturating_sub(last_tick_ms);
            let final_remaining = remaining_ms.saturating_sub(elapsed);
            let actual_duration_ms = planned_duration_ms.saturating_sub(final_remaining);
            let effects = vec![
                TimerEffect::PersistSessionFinished {
                    session_id,
                    status: SessionStatus::Abandoned,
                    actual_duration_ms,
                    paused_duration_ms: paused_total_ms,
                    ended_at_ms: ctx.now_utc_ms,
                    event: DomainEvent::SessionAbandoned {
                        occurred_at_ms: ctx.now_utc_ms,
                        actual_duration_ms,
                    },
                },
                TimerEffect::SetBlocker { enabled: false },
                TimerEffect::SetDnd { enabled: false },
                TimerEffect::UpdateTray {
                    label: String::new(),
                    active: false,
                },
            ];
            Ok((TimerState::Idle, effects))
        }

        (
            TimerState::Paused {
                session_id,
                planned_duration_ms,
                remaining_ms,
                paused_total_ms,
                paused_at_ms,
                ..
            },
            TimerInput::Abandon,
        ) => {
            let paused_delta = ctx.now_monotonic_ms.saturating_sub(paused_at_ms);
            let total_paused = paused_total_ms.saturating_add(paused_delta);
            let actual_duration_ms = planned_duration_ms.saturating_sub(remaining_ms);
            let effects = vec![
                TimerEffect::PersistSessionFinished {
                    session_id,
                    status: SessionStatus::Abandoned,
                    actual_duration_ms,
                    paused_duration_ms: total_paused,
                    ended_at_ms: ctx.now_utc_ms,
                    event: DomainEvent::SessionAbandoned {
                        occurred_at_ms: ctx.now_utc_ms,
                        actual_duration_ms,
                    },
                },
                TimerEffect::SetBlocker { enabled: false },
                TimerEffect::SetDnd { enabled: false },
                TimerEffect::UpdateTray {
                    label: String::new(),
                    active: false,
                },
            ];
            Ok((TimerState::Idle, effects))
        }

        (
            TimerState::Reflecting { .. },
            TimerInput::FinishReflection {
                start_break: Some((break_session_id, kind, duration_ms)),
            },
        ) => Ok(begin_break_effects(
            break_session_id,
            kind,
            duration_ms,
            ctx,
        )),

        (TimerState::Reflecting { .. }, TimerInput::FinishReflection { start_break: None }) => {
            Ok((
                TimerState::Idle,
                vec![TimerEffect::UpdateTray {
                    label: String::new(),
                    active: false,
                }],
            ))
        }

        (
            TimerState::OnBreak {
                session_id,
                kind,
                planned_duration_ms,
                remaining_ms,
                last_tick_ms,
            },
            TimerInput::Tick,
        ) => {
            let elapsed = ctx.now_monotonic_ms.saturating_sub(last_tick_ms);
            if elapsed < remaining_ms {
                let next_remaining = remaining_ms.saturating_sub(elapsed);
                return Ok((
                    TimerState::OnBreak {
                        session_id,
                        kind,
                        planned_duration_ms,
                        remaining_ms: next_remaining,
                        last_tick_ms: ctx.now_monotonic_ms,
                    },
                    vec![TimerEffect::UpdateTray {
                        label: format_mm_ss(next_remaining),
                        active: true,
                    }],
                ));
            }

            let overtime_ms = elapsed.saturating_sub(remaining_ms);
            if ctx.overflow_enabled {
                let effects = vec![
                    TimerEffect::UpdateTray {
                        label: format!("+{}", format_mm_ss(overtime_ms)),
                        active: true,
                    },
                    TimerEffect::PlaySound(SoundCue::BreakComplete),
                    break_completed_notification(ctx.language),
                ];
                return Ok((
                    TimerState::BreakOverflow {
                        session_id,
                        kind,
                        planned_duration_ms,
                        overtime_ms,
                        last_tick_ms: ctx.now_monotonic_ms,
                    },
                    effects,
                ));
            }

            let effects = vec![
                TimerEffect::PersistSessionFinished {
                    session_id,
                    status: SessionStatus::Completed,
                    actual_duration_ms: planned_duration_ms,
                    paused_duration_ms: 0,
                    ended_at_ms: ctx.now_utc_ms,
                    event: DomainEvent::BreakCompleted {
                        occurred_at_ms: ctx.now_utc_ms,
                    },
                },
                TimerEffect::UpdateTray {
                    label: String::new(),
                    active: false,
                },
                TimerEffect::PlaySound(SoundCue::BreakComplete),
                break_completed_notification(ctx.language),
            ];
            Ok((TimerState::Idle, effects))
        }

        (
            TimerState::BreakOverflow {
                session_id,
                kind,
                planned_duration_ms,
                overtime_ms,
                last_tick_ms,
            },
            TimerInput::Tick,
        ) => {
            let elapsed = ctx.now_monotonic_ms.saturating_sub(last_tick_ms);
            let next_overtime = overtime_ms.saturating_add(elapsed);
            Ok((
                TimerState::BreakOverflow {
                    session_id,
                    kind,
                    planned_duration_ms,
                    overtime_ms: next_overtime,
                    last_tick_ms: ctx.now_monotonic_ms,
                },
                vec![TimerEffect::UpdateTray {
                    label: format!("+{}", format_mm_ss(next_overtime)),
                    active: true,
                }],
            ))
        }

        (
            TimerState::BreakOverflow {
                session_id,
                planned_duration_ms,
                overtime_ms,
                last_tick_ms,
                ..
            },
            TimerInput::FinishBreak | TimerInput::SkipBreak | TimerInput::Abandon,
        ) => {
            let elapsed = ctx.now_monotonic_ms.saturating_sub(last_tick_ms);
            let actual = planned_duration_ms.saturating_add(overtime_ms.saturating_add(elapsed));
            let effects = vec![
                TimerEffect::PersistSessionFinished {
                    session_id,
                    status: SessionStatus::Completed,
                    actual_duration_ms: actual,
                    paused_duration_ms: 0,
                    ended_at_ms: ctx.now_utc_ms,
                    event: DomainEvent::BreakCompleted {
                        occurred_at_ms: ctx.now_utc_ms,
                    },
                },
                TimerEffect::UpdateTray {
                    label: String::new(),
                    active: false,
                },
            ];
            Ok((TimerState::Idle, effects))
        }

        (
            TimerState::OnBreak {
                session_id,
                planned_duration_ms,
                remaining_ms,
                last_tick_ms,
                ..
            },
            TimerInput::SkipBreak | TimerInput::FinishBreak | TimerInput::Abandon,
        ) => {
            let elapsed = ctx.now_monotonic_ms.saturating_sub(last_tick_ms);
            let final_remaining = remaining_ms.saturating_sub(elapsed);
            let actual = planned_duration_ms.saturating_sub(final_remaining);
            let effects = vec![
                TimerEffect::PersistSessionFinished {
                    session_id,
                    status: SessionStatus::Completed,
                    actual_duration_ms: actual,
                    paused_duration_ms: 0,
                    ended_at_ms: ctx.now_utc_ms,
                    event: DomainEvent::BreakSkipped {
                        occurred_at_ms: ctx.now_utc_ms,
                    },
                },
                TimerEffect::UpdateTray {
                    label: String::new(),
                    active: false,
                },
            ];
            Ok((TimerState::Idle, effects))
        }

        (state, input) => {
            let action = match input {
                TimerInput::StartFocus { .. } => "start_focus",
                TimerInput::StartBreak { .. } => "start_break",
                TimerInput::SkipBreathing => "skip_breathing",
                TimerInput::Tick => "tick",
                TimerInput::Pause => "pause",
                TimerInput::Resume => "resume",
                TimerInput::Extend { .. } => "extend",
                TimerInput::AdjustDuration { .. } => "adjust_duration",
                TimerInput::ResolveIdle { .. } => "resolve_idle",
                TimerInput::UpdateActiveDetails { .. } => "update_active_details",
                TimerInput::CompleteEarly => "complete_early",
                TimerInput::Abandon => "abandon",
                TimerInput::FinishOverflow { .. } => "finish_overflow",
                TimerInput::FinishReflection { .. } => "finish_reflection",
                TimerInput::SkipBreak => "skip_break",
                TimerInput::FinishBreak => "finish_break",
                TimerInput::SyncFromRemote(_) => "sync_from_remote",
            };
            Err(DomainError::InvalidTransition {
                from: state.name(),
                action,
            })
        }
    }
}
