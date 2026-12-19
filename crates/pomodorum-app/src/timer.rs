use pomodorum_domain::*;

use crate::commands::*;
use crate::types::*;
use crate::AppService;

impl AppService {
    /// Aplica una instantánea remota de Live Session Sync sin generar eco saliente.
    pub async fn apply_remote_live_snapshot(
        &self,
        snapshot: RemoteLiveSnapshot,
        apply_blocker: bool,
        mute_remote_audio: bool,
    ) -> Result<TimerSnapshot, AppError> {
        let prefs = self.preferences.load().await?;
        let mut prefs_for_remote = prefs.clone();
        if !apply_blocker {
            prefs_for_remote.blocker_enabled = false;
            prefs_for_remote.dnd_enabled = false;
        }
        if mute_remote_audio {
            prefs_for_remote.sound_enabled = false;
        }
        self.apply_transition_internal(
            TimerInput::SyncFromRemote(snapshot),
            &prefs_for_remote,
            true,
            true,
        )
        .await
    }

    /// Devuelve el evento de inactividad pendiente de resolver por el usuario, si existe.
    pub async fn get_pending_idle(&self) -> Option<IdleDetectedEvent> {
        self.idle_tracker.lock().await.pending_event.clone()
    }

    /// Evalúa la inactividad del sistema operativo durante `Focusing`/`FocusOverflow` y emite aviso al regresar.
    pub async fn check_idle(&self) -> Result<Option<IdleDetectedEvent>, AppError> {
        let prefs = self.preferences.load().await?;
        let active_session_id = {
            let guard = self.runtime.lock().await;
            match guard.timer {
                TimerState::Focusing { session_id, .. }
                | TimerState::FocusOverflow { session_id, .. } => Some(session_id),
                _ => None,
            }
        };

        let mut tracker = self.idle_tracker.lock().await;
        if !prefs.idle_detection_enabled {
            tracker.peak_idle_ms = 0;
            tracker.pending_event = None;
            return Ok(None);
        }

        let Some(session_id) = active_session_id else {
            tracker.active_session_id = None;
            tracker.peak_idle_ms = 0;
            tracker.pending_event = None;
            return Ok(None);
        };

        if tracker.active_session_id != Some(session_id) {
            tracker.active_session_id = Some(session_id);
            tracker.peak_idle_ms = 0;
            tracker.pending_event = None;
        }

        let Some(idle_ms) = self.platform.idle_duration_ms() else {
            return Ok(None);
        };

        let threshold_ms = u64::from(prefs.idle_threshold_mins.max(1)) * 60_000;
        if idle_ms >= threshold_ms {
            tracker.peak_idle_ms = tracker.peak_idle_ms.max(idle_ms);
            return Ok(None);
        }

        if tracker.peak_idle_ms >= threshold_ms {
            let ev = IdleDetectedEvent {
                session_id,
                idle_ms: tracker.peak_idle_ms,
                detected_at_ms: self.clock.now_utc_ms(),
            };
            tracker.peak_idle_ms = 0;
            tracker.pending_event = Some(ev.clone());
            let _ = self.idle_tx.send(ev.clone());
            return Ok(Some(ev));
        }

        Ok(None)
    }

    /// Aplica la decisión del usuario sobre el intervalo de inactividad detectado.
    pub async fn resolve_idle(
        &self,
        idle_ms: u64,
        resolution: IdleResolution,
    ) -> Result<TimerSnapshot, AppError> {
        {
            let mut tracker = self.idle_tracker.lock().await;
            tracker.pending_event = None;
            tracker.peak_idle_ms = 0;
        }
        let prefs = self.preferences.load().await?;
        self.apply_transition(
            TimerInput::ResolveIdle {
                idle_ms,
                resolution,
            },
            &prefs,
        )
        .await
    }

    /// Devuelve el snapshot actual del temporizador.
    pub async fn snapshot(&self) -> TimerSnapshot {
        let guard = self.runtime.lock().await;
        TimerSnapshot::from_state(
            &guard.timer,
            guard.completed_focus_count,
            guard.started_at_utc_ms,
            &guard.active_notes,
            guard.live_source_device.clone(),
        )
    }

    /// Inicia una nueva sesión de enfoque (con o sin respiración previa según preferencias).
    pub async fn start_focus(&self, cmd: StartFocusCommand) -> Result<TimerSnapshot, AppError> {
        let prefs = self.preferences.load().await?;
        let mut effective_category_id = cmd.category_id;
        let mut effective_intention = cmd.intention;

        if let (Some(tid), Some(tasks_repo)) = (cmd.task_id, &self.tasks) {
            if let Some(mut task) = tasks_repo.find_by_id(tid).await? {
                if effective_intention.trim().is_empty() {
                    effective_intention = task.title.clone();
                }
                if effective_category_id.is_none() {
                    effective_category_id = task.category_id;
                }
                if task.status == TaskStatus::Todo {
                    task.status = TaskStatus::InProgress;
                    task.updated_at_ms = self.clock.now_utc_ms();
                    tasks_repo.upsert(&task).await?;
                }
            }
        }

        let duration_mins = match cmd.duration_mins_override {
            Some(mins) => {
                validate_duration_mins(mins)?;
                mins
            }
            None => match effective_category_id {
                Some(cat_id) => self
                    .categories
                    .find_by_id(cat_id)
                    .await?
                    .map(|c| c.default_duration_mins)
                    .unwrap_or(prefs.focus_duration_mins),
                None => prefs.focus_duration_mins,
            },
        };

        let breathing_ms = if !cmd.skip_breathing && prefs.breathing_enabled {
            Some(u64::from(prefs.breathing_duration_secs) * 1000)
        } else {
            None
        };

        let input = TimerInput::StartFocus {
            session_id: self.ids.next_session_id(),
            category_id: effective_category_id,
            task_id: cmd.task_id,
            intention: effective_intention,
            duration_ms: u64::from(duration_mins) * 60_000,
            breathing_ms,
        };

        let prev_notes = {
            let mut guard = self.runtime.lock().await;
            let prev = std::mem::take(&mut guard.active_notes);
            if matches!(guard.timer, TimerState::Idle) {
                guard.active_notes = cmd.notes.trim().to_string();
            } else {
                guard.active_notes = prev.clone();
            }
            prev
        };

        match self.apply_transition(input, &prefs).await {
            Ok(snap) => Ok(snap),
            Err(err) => {
                let mut guard = self.runtime.lock().await;
                guard.active_notes = prev_notes;
                Err(err)
            }
        }
    }

    /// Inicia un descanso directamente desde `Idle` (giro antihorario del dial).
    pub async fn start_break(&self, duration_mins: Option<u16>) -> Result<TimerSnapshot, AppError> {
        let prefs = self.preferences.load().await?;
        let mins = match duration_mins {
            Some(m) => {
                validate_duration_mins(m)?;
                m
            }
            None => prefs.short_break_mins,
        };
        let kind = if mins >= prefs.long_break_mins {
            BreakKind::Long
        } else {
            BreakKind::Short
        };
        self.apply_transition(
            TimerInput::StartBreak {
                session_id: self.ids.next_session_id(),
                kind,
                duration_ms: u64::from(mins) * 60_000,
            },
            &prefs,
        )
        .await
    }

    pub async fn skip_breathing(&self) -> Result<TimerSnapshot, AppError> {
        let prefs = self.preferences.load().await?;
        self.apply_transition(TimerInput::SkipBreathing, &prefs)
            .await
    }

    pub async fn tick(&self) -> Result<Option<TimerSnapshot>, AppError> {
        let should_tick = {
            let guard = self.runtime.lock().await;
            matches!(
                guard.timer,
                TimerState::Breathing { .. }
                    | TimerState::Focusing { .. }
                    | TimerState::FocusOverflow { .. }
                    | TimerState::OnBreak { .. }
                    | TimerState::BreakOverflow { .. }
            )
        };
        if !should_tick {
            return Ok(None);
        }
        let prefs = self.preferences.load().await?;
        let before = self.snapshot().await;
        let after = self
            .apply_transition_internal(TimerInput::Tick, &prefs, false, false)
            .await?;
        if before.phase != after.phase || before.formatted_remaining != after.formatted_remaining {
            let _ = self.events_tx.send(after.clone());
            Ok(Some(after))
        } else {
            Ok(None)
        }
    }

    pub async fn pause(&self) -> Result<TimerSnapshot, AppError> {
        let prefs = self.preferences.load().await?;
        self.apply_transition(TimerInput::Pause, &prefs).await
    }

    pub async fn resume(&self) -> Result<TimerSnapshot, AppError> {
        let prefs = self.preferences.load().await?;
        self.apply_transition(TimerInput::Resume, &prefs).await
    }

    pub async fn extend(&self, extra_mins: u16) -> Result<TimerSnapshot, AppError> {
        validate_duration_mins(extra_mins)?;
        let prefs = self.preferences.load().await?;
        self.apply_transition(
            TimerInput::Extend {
                extra_ms: u64::from(extra_mins) * 60_000,
            },
            &prefs,
        )
        .await
    }

    pub async fn adjust_duration(&self, delta_mins: i16) -> Result<TimerSnapshot, AppError> {
        let prefs = self.preferences.load().await?;
        let delta_ms = i64::from(delta_mins) * 60_000;
        self.apply_transition(TimerInput::AdjustDuration { delta_ms }, &prefs)
            .await
    }

    /// Actualiza las notas de la sesión activa en curso / overflow / reflexión.
    pub async fn update_active_notes(&self, notes: String) -> Result<TimerSnapshot, AppError> {
        let (session_id, snapshot) = {
            let mut guard = self.runtime.lock().await;
            guard.active_notes = notes.clone();
            let sid = match &guard.timer {
                TimerState::Focusing { session_id, .. }
                | TimerState::Paused { session_id, .. }
                | TimerState::FocusOverflow { session_id, .. }
                | TimerState::Reflecting { session_id, .. } => Some(*session_id),
                _ => None,
            };
            let snap = TimerSnapshot::from_state(
                &guard.timer,
                guard.completed_focus_count,
                guard.started_at_utc_ms,
                &guard.active_notes,
                guard.live_source_device.clone(),
            );
            (sid, snap)
        };
        if let Some(sid) = session_id {
            self.sessions
                .update_notes(sid, &notes, self.clock.now_utc_ms())
                .await?;
        }
        let _ = self.events_tx.send(snapshot.clone());
        Ok(snapshot)
    }

    /// Actualiza intención, categoría y/o tarea vinculada de la sesión en curso.
    pub async fn update_active_details(
        &self,
        category_id: Option<CategoryId>,
        task_id: Option<TaskId>,
        intention: String,
    ) -> Result<TimerSnapshot, AppError> {
        let prefs = self.preferences.load().await?;
        self.apply_transition(
            TimerInput::UpdateActiveDetails {
                category_id,
                task_id,
                intention,
            },
            &prefs,
        )
        .await
    }

    pub async fn complete_early(&self) -> Result<TimerSnapshot, AppError> {
        let prefs = self.preferences.load().await?;
        self.apply_transition(TimerInput::CompleteEarly, &prefs)
            .await
    }

    pub async fn abandon(&self) -> Result<TimerSnapshot, AppError> {
        let prefs = self.preferences.load().await?;
        self.apply_transition(TimerInput::Abandon, &prefs).await
    }

    /// Sale de `FocusOverflow` iniciando el descanso sugerido.
    pub async fn take_break_from_overflow(&self) -> Result<TimerSnapshot, AppError> {
        let prefs = self.preferences.load().await?;
        let suggested = {
            let guard = self.runtime.lock().await;
            match &guard.timer {
                TimerState::FocusOverflow {
                    suggested_break, ..
                } => *suggested_break,
                _ => BreakKind::Short,
            }
        };
        let mins = match suggested {
            BreakKind::Short => prefs.short_break_mins,
            BreakKind::Long => prefs.long_break_mins,
        };
        self.apply_transition(
            TimerInput::FinishOverflow {
                start_break: Some((
                    self.ids.next_session_id(),
                    suggested,
                    u64::from(mins) * 60_000,
                )),
                go_to_reflection: false,
            },
            &prefs,
        )
        .await
    }

    /// Finaliza una sesión en `FocusOverflow`, `OnBreak` o `BreakOverflow`.
    pub async fn finish_session(&self, skip_reflection: bool) -> Result<TimerSnapshot, AppError> {
        let prefs = self.preferences.load().await?;
        let phase = self.snapshot().await.phase;
        let input = match phase {
            TimerPhase::FocusOverflow => TimerInput::FinishOverflow {
                start_break: None,
                go_to_reflection: !skip_reflection && prefs.ask_for_reflection,
            },
            TimerPhase::OnBreak | TimerPhase::BreakOverflow => TimerInput::FinishBreak,
            _ => TimerInput::CompleteEarly,
        };
        self.apply_transition(input, &prefs).await
    }

    pub async fn save_reflection(
        &self,
        cmd: SaveReflectionCommand,
    ) -> Result<TimerSnapshot, AppError> {
        let now_utc = self.clock.now_utc_ms();
        let prefs = self.preferences.load().await?;

        let effective_mood = cmd.mood.or_else(|| {
            cmd.rating.map(|r| match r {
                FocusRating::Focused => Mood::Focused,
                FocusRating::Neutral => Mood::Neutral,
                FocusRating::Distracted => Mood::Distracted,
            })
        });
        let effective_score = cmd.focus_score.or_else(|| {
            cmd.rating.map(|r| match r {
                FocusRating::Focused => 5,
                FocusRating::Neutral => 3,
                FocusRating::Distracted => 1,
            })
        });

        if let (Some(score), Some(mood)) = (effective_score, effective_mood) {
            let reflection = Reflection::new(
                self.ids.next_reflection_id(),
                cmd.session_id,
                score,
                mood,
                cmd.notes,
                now_utc,
            )?;
            self.sessions
                .save_reflection(&reflection, cmd.rating)
                .await?;
            self.sessions
                .append_event(
                    cmd.session_id,
                    &DomainEvent::ReflectionSaved {
                        occurred_at_ms: now_utc,
                        reflection_id: reflection.id,
                        focus_score: score,
                    },
                )
                .await?;
        }

        let start_break = if cmd.start_break {
            let suggested = {
                let guard = self.runtime.lock().await;
                match &guard.timer {
                    TimerState::Reflecting {
                        suggested_break, ..
                    } => *suggested_break,
                    _ => BreakKind::Short,
                }
            };
            let mins = match suggested {
                BreakKind::Short => prefs.short_break_mins,
                BreakKind::Long => prefs.long_break_mins,
            };
            Some((
                self.ids.next_session_id(),
                suggested,
                u64::from(mins) * 60_000,
            ))
        } else {
            None
        };

        let after = self
            .apply_transition(TimerInput::FinishReflection { start_break }, &prefs)
            .await?;

        if cmd.complete_task {
            if let Ok(Some(session)) = self.sessions.find_by_id(cmd.session_id).await {
                if let Some(tid) = session.task_id {
                    if self.tasks.is_some() {
                        let _ = self.set_task_status(tid, TaskStatus::Done).await?;
                    }
                }
            }
        }

        self.enqueue_session_export_if_enabled(cmd.session_id, false)
            .await;
        let _ = self.flush_pending_calendar_exports().await;
        Ok(after)
    }

    pub async fn skip_break(&self) -> Result<TimerSnapshot, AppError> {
        let prefs = self.preferences.load().await?;
        self.apply_transition(TimerInput::SkipBreak, &prefs).await
    }

    pub(crate) async fn active_timer_session_id(&self) -> Option<SessionId> {
        let rt = self.runtime.lock().await;
        match &rt.timer {
            TimerState::Breathing { session_id, .. }
            | TimerState::Focusing { session_id, .. }
            | TimerState::Paused { session_id, .. }
            | TimerState::FocusOverflow { session_id, .. }
            | TimerState::OnBreak { session_id, .. }
            | TimerState::BreakOverflow { session_id, .. } => Some(*session_id),
            TimerState::Idle | TimerState::Reflecting { .. } => None,
        }
    }

    pub(crate) async fn apply_transition(
        &self,
        input: TimerInput,
        prefs: &Preferences,
    ) -> Result<TimerSnapshot, AppError> {
        self.apply_transition_internal(input, prefs, true, false)
            .await
    }

    async fn apply_transition_internal(
        &self,
        input: TimerInput,
        prefs: &Preferences,
        broadcast_always: bool,
        is_remote: bool,
    ) -> Result<TimerSnapshot, AppError> {
        let is_tick = matches!(input, TimerInput::Tick);
        let is_local_start = matches!(
            input,
            TimerInput::StartFocus { .. } | TimerInput::StartBreak { .. }
        );
        let remote_source = match &input {
            TimerInput::SyncFromRemote(r) if r.phase != pomodorum_domain::RemoteLivePhase::Idle => {
                Some(r.owner_device_name.clone())
            }
            _ => None,
        };

        let (effects, snapshot, active_notes_snapshot, phase_changed, has_conflict) = {
            let mut guard = self.runtime.lock().await;
            let ctx = TimerContext {
                now_monotonic_ms: self.clock.now_monotonic_ms(),
                now_utc_ms: self.clock.now_utc_ms(),
                completed_focus_count: guard.completed_focus_count,
                sessions_before_long_break: prefs.sessions_before_long_break,
                overflow_enabled: prefs.overflow_enabled,
                auto_start_break: prefs.auto_start_break,
                ask_for_reflection: prefs.ask_for_reflection,
            };
            let current = std::mem::replace(&mut guard.timer, TimerState::Idle);
            let before_disc = std::mem::discriminant(&current);
            let (next_state, effects) = match transition(current.clone(), input, ctx) {
                Ok(res) => res,
                Err(err) => {
                    guard.timer = current;
                    return Err(err.into());
                }
            };
            let phase_changed = before_disc != std::mem::discriminant(&next_state);
            let has_conflict = effects
                .iter()
                .any(|e| matches!(e, TimerEffect::LiveSyncConflict { .. }));

            let became_focus = !matches!(current, TimerState::Focusing { .. })
                && matches!(next_state, TimerState::Focusing { .. });
            let became_break = !matches!(current, TimerState::OnBreak { .. })
                && matches!(next_state, TimerState::OnBreak { .. });

            if !has_conflict {
                if became_focus || became_break {
                    guard.started_at_utc_ms = Some(ctx.now_utc_ms);
                }
                if became_break || matches!(next_state, TimerState::Idle) {
                    guard.active_notes.clear();
                }
                if matches!(next_state, TimerState::Idle) {
                    guard.started_at_utc_ms = None;
                }
                if is_remote {
                    guard.live_source_device = remote_source;
                } else if is_local_start
                    || matches!(next_state, TimerState::Idle | TimerState::Reflecting { .. })
                {
                    guard.live_source_device = None;
                }
            }

            let finished_focus = !matches!(
                current,
                TimerState::FocusOverflow { .. } | TimerState::Reflecting { .. }
            ) && matches!(
                next_state,
                TimerState::FocusOverflow { .. } | TimerState::Reflecting { .. }
            );
            if finished_focus && !is_remote {
                guard.completed_focus_count = guard.completed_focus_count.saturating_add(1);
            }

            guard.timer = next_state;
            let active_notes_snapshot = guard.active_notes.clone();
            let snapshot = TimerSnapshot::from_state(
                &guard.timer,
                guard.completed_focus_count,
                guard.started_at_utc_ms,
                &guard.active_notes,
                guard.live_source_device.clone(),
            );
            (
                effects,
                snapshot,
                active_notes_snapshot,
                phase_changed,
                has_conflict,
            )
        };

        self.execute_effects(effects, prefs, &active_notes_snapshot)
            .await?;

        if !has_conflict {
            let is_focusing = snapshot.phase == TimerPhase::Focusing;
            let _ = self.platform.set_native_audio(
                self.use_native_audio(prefs) && prefs.sound_enabled,
                prefs.sound_volume,
                prefs.background_sound,
                is_focusing,
            );
            if broadcast_always {
                let _ = self.events_tx.send(snapshot.clone());
            }
            if !is_remote && (!is_tick || phase_changed) {
                let outgoing = if snapshot.phase == TimerPhase::Reflecting {
                    TimerSnapshot::from_state(
                        &TimerState::Idle,
                        snapshot.completed_focus_count,
                        None,
                        "",
                        None,
                    )
                } else {
                    snapshot.clone()
                };
                let _ = self.live_outgoing_tx.send(outgoing);
            }
        }
        Ok(snapshot)
    }

    async fn ensure_remote_session_persisted(&self, session_id: SessionId) -> Result<(), AppError> {
        if self.sessions.find_by_id(session_id).await?.is_some() {
            return Ok(());
        }
        let (kind, category_id, task_id, intention, planned_duration_ms, started_at_ms, notes) = {
            let guard = self.runtime.lock().await;
            let started = guard
                .started_at_utc_ms
                .unwrap_or_else(|| self.clock.now_utc_ms());
            match &guard.timer {
                TimerState::Focusing {
                    category_id,
                    task_id,
                    intention,
                    planned_duration_ms,
                    ..
                }
                | TimerState::Paused {
                    category_id,
                    task_id,
                    intention,
                    planned_duration_ms,
                    ..
                }
                | TimerState::FocusOverflow {
                    category_id,
                    task_id,
                    intention,
                    planned_duration_ms,
                    ..
                } => (
                    SessionKind::Focus,
                    *category_id,
                    *task_id,
                    intention.clone(),
                    *planned_duration_ms,
                    started,
                    guard.active_notes.clone(),
                ),
                TimerState::Reflecting {
                    category_id,
                    task_id,
                    intention,
                    actual_duration_ms,
                    ..
                } => (
                    SessionKind::Focus,
                    *category_id,
                    *task_id,
                    intention.clone(),
                    (*actual_duration_ms).max(1),
                    started,
                    guard.active_notes.clone(),
                ),
                TimerState::OnBreak {
                    kind,
                    planned_duration_ms,
                    ..
                }
                | TimerState::BreakOverflow {
                    kind,
                    planned_duration_ms,
                    ..
                } => (
                    match kind {
                        BreakKind::Short => SessionKind::ShortBreak,
                        BreakKind::Long => SessionKind::LongBreak,
                    },
                    None,
                    None,
                    String::new(),
                    *planned_duration_ms,
                    started,
                    String::new(),
                ),
                TimerState::Breathing {
                    category_id,
                    task_id,
                    intention,
                    focus_duration_ms,
                    ..
                } => (
                    SessionKind::Focus,
                    *category_id,
                    *task_id,
                    intention.clone(),
                    *focus_duration_ms,
                    started,
                    guard.active_notes.clone(),
                ),
                TimerState::Idle => (
                    SessionKind::Focus,
                    None,
                    None,
                    String::new(),
                    1_500_000,
                    started,
                    String::new(),
                ),
            }
        };
        let now = self.clock.now_utc_ms();
        let session = Session {
            id: session_id,
            kind,
            category_id,
            task_id,
            intention,
            notes,
            focus_rating: None,
            planned_duration_ms,
            actual_duration_ms: 0,
            paused_duration_ms: 0,
            status: SessionStatus::Active,
            started_at_ms,
            ended_at_ms: None,
            updated_at_ms: now,
            deleted_at_ms: None,
        };
        let initial_event = match kind {
            SessionKind::Focus => DomainEvent::SessionStarted {
                occurred_at_ms: started_at_ms,
                planned_duration_ms,
            },
            SessionKind::ShortBreak => DomainEvent::BreakStarted {
                occurred_at_ms: started_at_ms,
                kind: BreakKind::Short,
                planned_duration_ms,
            },
            SessionKind::LongBreak => DomainEvent::BreakStarted {
                occurred_at_ms: started_at_ms,
                kind: BreakKind::Long,
                planned_duration_ms,
            },
        };
        self.sessions
            .create_session(&session, &initial_event)
            .await?;
        Ok(())
    }

    async fn execute_effects(
        &self,
        effects: Vec<TimerEffect>,
        prefs: &Preferences,
        active_notes: &str,
    ) -> Result<(), AppError> {
        for effect in effects {
            match effect {
                TimerEffect::PersistSessionStarted(mut session) => {
                    if session.kind == SessionKind::Focus
                        && session.notes.is_empty()
                        && !active_notes.is_empty()
                    {
                        session.notes = active_notes.to_string();
                    }
                    let initial_event = match session.kind {
                        SessionKind::Focus => DomainEvent::SessionStarted {
                            occurred_at_ms: session.started_at_ms,
                            planned_duration_ms: session.planned_duration_ms,
                        },
                        SessionKind::ShortBreak => DomainEvent::BreakStarted {
                            occurred_at_ms: session.started_at_ms,
                            kind: BreakKind::Short,
                            planned_duration_ms: session.planned_duration_ms,
                        },
                        SessionKind::LongBreak => DomainEvent::BreakStarted {
                            occurred_at_ms: session.started_at_ms,
                            kind: BreakKind::Long,
                            planned_duration_ms: session.planned_duration_ms,
                        },
                    };
                    self.sessions
                        .create_session(&session, &initial_event)
                        .await?;

                    let hook_event = match session.kind {
                        SessionKind::Focus => WebhookEventKind::SessionStarted,
                        SessionKind::ShortBreak | SessionKind::LongBreak => {
                            WebhookEventKind::BreakStarted
                        }
                    };
                    let category_name = match session.category_id {
                        Some(cid) => self
                            .categories
                            .find_by_id(cid)
                            .await
                            .ok()
                            .flatten()
                            .map(|c| c.name),
                        None => None,
                    };
                    let task_title = match (session.task_id, &self.tasks) {
                        (Some(tid), Some(repo)) => {
                            repo.find_by_id(tid).await.ok().flatten().map(|t| t.title)
                        }
                        _ => None,
                    };
                    self.dispatch_webhooks(WebhookPayload {
                        event: hook_event,
                        occurred_at_ms: session.started_at_ms,
                        session_id: Some(session.id),
                        intention: session.intention.clone(),
                        category_name,
                        task_title,
                        planned_duration_ms: session.planned_duration_ms,
                        actual_duration_ms: 0,
                        focus_rating: None,
                    })
                    .await;
                }
                TimerEffect::PersistSessionFinished {
                    session_id,
                    status,
                    actual_duration_ms,
                    paused_duration_ms,
                    ended_at_ms,
                } => {
                    let event = match status {
                        SessionStatus::Completed => DomainEvent::SessionCompleted {
                            occurred_at_ms: ended_at_ms,
                            actual_duration_ms,
                        },
                        SessionStatus::Abandoned => DomainEvent::SessionAbandoned {
                            occurred_at_ms: ended_at_ms,
                            actual_duration_ms,
                        },
                        SessionStatus::Active => continue,
                    };
                    self.ensure_remote_session_persisted(session_id).await?;
                    self.sessions
                        .finish_session(
                            session_id,
                            status,
                            actual_duration_ms,
                            paused_duration_ms,
                            ended_at_ms,
                            &event,
                        )
                        .await?;
                    if status == SessionStatus::Completed {
                        self.enqueue_session_export_if_enabled(session_id, false)
                            .await;
                        let _ = self.flush_pending_calendar_exports().await;
                    }
                    if let Ok(Some(session)) = self.sessions.find_by_id(session_id).await {
                        let hook_event = match (session.kind, status) {
                            (SessionKind::Focus, SessionStatus::Completed) => {
                                Some(WebhookEventKind::SessionCompleted)
                            }
                            (SessionKind::Focus, SessionStatus::Abandoned) => {
                                Some(WebhookEventKind::SessionAbandoned)
                            }
                            (SessionKind::ShortBreak | SessionKind::LongBreak, _) => {
                                Some(WebhookEventKind::BreakCompleted)
                            }
                            _ => None,
                        };
                        if let Some(ev) = hook_event {
                            let category_name = match session.category_id {
                                Some(cid) => self
                                    .categories
                                    .find_by_id(cid)
                                    .await
                                    .ok()
                                    .flatten()
                                    .map(|c| c.name),
                                None => None,
                            };
                            let task_title = match (session.task_id, &self.tasks) {
                                (Some(tid), Some(repo)) => {
                                    repo.find_by_id(tid).await.ok().flatten().map(|t| t.title)
                                }
                                _ => None,
                            };
                            self.dispatch_webhooks(WebhookPayload {
                                event: ev,
                                occurred_at_ms: ended_at_ms,
                                session_id: Some(session_id),
                                intention: session.intention,
                                category_name,
                                task_title,
                                planned_duration_ms: session.planned_duration_ms,
                                actual_duration_ms,
                                focus_rating: session.focus_rating,
                            })
                            .await;
                        }
                    }
                }
                TimerEffect::PersistSessionExtended {
                    session_id,
                    new_planned_duration_ms,
                } => {
                    self.ensure_remote_session_persisted(session_id).await?;
                    let now = self.clock.now_utc_ms();
                    self.sessions
                        .extend_session(
                            session_id,
                            new_planned_duration_ms,
                            now,
                            &DomainEvent::SessionExtended {
                                occurred_at_ms: now,
                                extra_ms: 0,
                            },
                        )
                        .await?;
                }
                TimerEffect::PersistSessionDetails {
                    session_id,
                    category_id,
                    task_id,
                    intention,
                    updated_at_ms,
                } => {
                    self.ensure_remote_session_persisted(session_id).await?;
                    self.sessions
                        .update_details(session_id, category_id, task_id, &intention, updated_at_ms)
                        .await?;
                    let is_focusing = {
                        let guard = self.runtime.lock().await;
                        matches!(guard.timer, TimerState::Focusing { .. })
                    };
                    if is_focusing && prefs.blocker_enabled {
                        self.platform.set_blocker_context(category_id);
                        if let Err(err) = self.platform.set_blocking(true) {
                            tracing::warn!(?err, "error al actualizar contexto del bloqueador");
                        }
                        let _ = self.enforce_active_app_blocks().await;
                    }
                }
                TimerEffect::PersistEvent { session_id, event } => {
                    self.sessions.append_event(session_id, &event).await?;
                }
                TimerEffect::SetBlocker { enabled } => {
                    if !enabled {
                        if let Err(err) = self.platform.set_blocking(false) {
                            tracing::warn!(?err, "error al desactivar distraction blocker");
                        }
                        self.platform.set_blocker_context(None);
                        self.app_block_notify_cooldowns.lock().await.clear();
                        *self.last_block_sound_ms.lock().await = 0;
                    } else if prefs.blocker_enabled {
                        let active_category_id = {
                            let guard = self.runtime.lock().await;
                            match &guard.timer {
                                TimerState::Focusing { category_id, .. } => *category_id,
                                _ => None,
                            }
                        };
                        self.platform.set_blocker_context(active_category_id);
                        self.sync_platform_block_rules().await;
                        if let Err(err) = self.platform.set_blocking(true) {
                            tracing::warn!(?err, "error al activar distraction blocker");
                        }
                        let _ = self.enforce_active_app_blocks().await;
                    }
                }
                TimerEffect::SetDnd { enabled } => {
                    if !enabled {
                        if let Err(err) = self.platform.set_dnd(false) {
                            tracing::warn!(?err, "error al desactivar DND");
                        }
                    } else if prefs.dnd_enabled {
                        if let Err(err) = self.platform.set_dnd(true) {
                            tracing::warn!(?err, "error al activar DND");
                        }
                    }
                }
                TimerEffect::UpdateTray { label, active } => {
                    if let Err(err) = self.platform.update_tray(&label, active) {
                        tracing::warn!(?err, "error al actualizar tray");
                    }
                }
                TimerEffect::Notify { title, body } => {
                    if let Err(err) = self.platform.notify(&title, &body) {
                        tracing::warn!(?err, "error al emitir notificación");
                    }
                }
                TimerEffect::PlaySound(cue) => {
                    if prefs.sound_enabled && self.use_native_audio(prefs) {
                        if let Err(err) = self.platform.play_sound(cue) {
                            tracing::warn!(?err, "error al reproducir sonido");
                        }
                    }
                }
                TimerEffect::LiveSyncConflict { remote, .. } => {
                    let _ = self.live_conflict_tx.send(remote);
                }
            }
        }
        Ok(())
    }
}
