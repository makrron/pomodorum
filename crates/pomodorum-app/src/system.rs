use std::sync::Arc;

use pomodorum_domain::*;

use crate::types::*;
use crate::AppService;

impl AppService {
    /// Limpia bloqueos/DND residuales al arrancar y recupera o cierra sesiones que quedaron activas tras un cierre inesperado.
    pub async fn recover_after_crash(&self) -> Result<RecoveryReport, AppError> {
        let _ = self.platform.set_blocking(false);
        let _ = self.platform.set_dnd(false);
        self.app_block_notify_cooldowns.lock().await.clear();
        *self.last_block_sound_ms.lock().await = 0;

        let active = self.sessions.list_active_sessions().await?;
        if active.is_empty() {
            let _ = self.platform.update_tray("Pomodorum", false);
            return Ok(RecoveryReport::default());
        }

        let mut report = RecoveryReport::default();
        let now_utc = self.clock.now_utc_ms();
        let now_mono = self.clock.now_monotonic_ms();

        for (idx, session) in active.into_iter().enumerate() {
            let elapsed_ms = u64::try_from((now_utc - session.started_at_ms).max(0)).unwrap_or(0);

            if idx == 0 && session.kind == SessionKind::Focus {
                if elapsed_ms < session.planned_duration_ms {
                    let remaining_ms = session
                        .planned_duration_ms
                        .saturating_sub(elapsed_ms)
                        .max(1_000);
                    let snapshot = {
                        let mut guard = self.runtime.lock().await;
                        guard.timer = TimerState::Paused {
                            session_id: session.id,
                            category_id: session.category_id,
                            task_id: session.task_id,
                            intention: session.intention.clone(),
                            planned_duration_ms: session.planned_duration_ms,
                            remaining_ms,
                            paused_total_ms: session.paused_duration_ms,
                            paused_at_ms: now_mono,
                        };
                        guard.started_at_utc_ms = Some(session.started_at_ms);
                        guard.active_notes = session.notes.clone();
                        TimerSnapshot::from_state(
                            &guard.timer,
                            guard.completed_focus_count,
                            guard.started_at_utc_ms,
                            &guard.active_notes,
                            guard.live_source_device.clone(),
                        )
                    };
                    let _ = self.events_tx.send(snapshot);
                    let _ = self
                        .platform
                        .update_tray(&format!("⏸ {}", format_mm_ss(remaining_ms)), true);
                    report.resumed_session_id = Some(session.id);
                    continue;
                }

                let planned_i64 = i64::try_from(session.planned_duration_ms).unwrap_or(0);
                let event = DomainEvent::SessionCompleted {
                    occurred_at_ms: now_utc,
                    actual_duration_ms: session.planned_duration_ms,
                };
                self.sessions
                    .finish_session(
                        session.id,
                        SessionStatus::Completed,
                        session.planned_duration_ms,
                        session.paused_duration_ms,
                        session.started_at_ms + planned_i64,
                        &event,
                    )
                    .await?;
                self.enqueue_session_export_if_enabled(session.id, false)
                    .await;
                report.finalized_expired_count += 1;
                continue;
            }

            let actual_elapsed = elapsed_ms.min(session.planned_duration_ms);
            let event = DomainEvent::SessionAbandoned {
                occurred_at_ms: now_utc,
                actual_duration_ms: actual_elapsed,
            };
            self.sessions
                .finish_session(
                    session.id,
                    SessionStatus::Abandoned,
                    actual_elapsed,
                    session.paused_duration_ms,
                    now_utc,
                    &event,
                )
                .await?;
            report.abandoned_stale_count += 1;
        }

        if report.resumed_session_id.is_none() {
            let _ = self.platform.update_tray("Pomodorum", false);
        }

        if report.resumed_session_id.is_some()
            || report.finalized_expired_count > 0
            || report.abandoned_stale_count > 0
        {
            let mut guard = self.last_recovery.lock().await;
            *guard = Some(report.clone());
        }

        Ok(report)
    }

    pub async fn take_recovery_report(&self) -> Option<RecoveryReport> {
        let mut guard = self.last_recovery.lock().await;
        guard.take()
    }

    pub fn send_test_notification(&self) -> Result<(), AppError> {
        self.platform.notify(
            "Pomodorum",
            "Notificaciones nativas activas y listas para tus sesiones.",
        )?;
        Ok(())
    }

    pub(crate) fn use_native_audio(&self, prefs: &Preferences) -> bool {
        prefs.native_audio_enabled || self.platform.capabilities().prefer_native_audio
    }

    pub async fn sync_native_audio_preferences(&self) -> Result<(), AppError> {
        let prefs = self.preferences.load().await?;
        let is_focusing = {
            let guard = self.runtime.lock().await;
            matches!(guard.timer, TimerState::Focusing { .. })
        };
        self.platform.set_native_audio(
            self.use_native_audio(&prefs) && prefs.sound_enabled,
            prefs.sound_volume,
            prefs.background_sound,
            is_focusing,
        )?;
        Ok(())
    }

    pub async fn play_sound_cue(&self, cue: SoundCue) -> Result<(), AppError> {
        let platform = Arc::clone(&self.platform);
        tokio::task::spawn_blocking(move || platform.play_sound(cue))
            .await
            .map_err(|e| DomainError::Platform(e.to_string()))??;
        Ok(())
    }

    pub async fn preview_background_sound(&self, sound: BackgroundSound) -> Result<(), AppError> {
        let prefs = self.preferences.load().await?;
        let is_focusing = {
            let guard = self.runtime.lock().await;
            matches!(guard.timer, TimerState::Focusing { .. })
        };
        if sound == BackgroundSound::None {
            self.platform.set_native_audio(
                self.use_native_audio(&prefs) && prefs.sound_enabled,
                prefs.sound_volume,
                prefs.background_sound,
                is_focusing,
            )?;
        } else {
            self.platform
                .set_native_audio(true, prefs.sound_volume, sound, true)?;
        }
        Ok(())
    }

    pub fn platform_capabilities(&self) -> PlatformCapabilities {
        self.platform.capabilities()
    }
}
