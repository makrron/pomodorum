use pomodorum_domain::*;

use crate::commands::*;
use crate::types::*;
use crate::AppService;

impl AppService {
    pub async fn log_manual_session(
        &self,
        cmd: LogManualSessionCommand,
    ) -> Result<Session, AppError> {
        validate_duration_mins(cmd.duration_mins)?;
        let duration_ms = u64::from(cmd.duration_mins) * 60_000;
        let ended_at_ms = cmd.started_at_ms + i64::try_from(duration_ms).unwrap_or(0);
        let session = Session {
            id: self.ids.next_session_id(),
            kind: SessionKind::Focus,
            category_id: cmd.category_id,
            task_id: cmd.task_id,
            intention: cmd.intention.trim().to_string(),
            notes: cmd.notes.trim().to_string(),
            focus_rating: cmd.rating,
            planned_duration_ms: duration_ms,
            actual_duration_ms: duration_ms,
            paused_duration_ms: 0,
            status: SessionStatus::Completed,
            started_at_ms: cmd.started_at_ms,
            ended_at_ms: Some(ended_at_ms),
            updated_at_ms: self.clock.now_utc_ms(),
            deleted_at_ms: None,
        };
        self.sessions.create_completed_manual(&session).await?;
        self.enqueue_session_export_if_enabled(session.id, false)
            .await;
        let _ = self.flush_pending_calendar_exports().await;
        Ok(session)
    }

    pub async fn update_session(&self, cmd: UpdateSessionCommand) -> Result<(), AppError> {
        let now = self.clock.now_utc_ms();

        if cmd.started_at_ms.is_some()
            || cmd.ended_at_ms.is_some()
            || cmd.paused_duration_ms.is_some()
        {
            if self.active_timer_session_id().await == Some(cmd.session_id) {
                return Err(DomainError::CannotEditActiveSession.into());
            }
            let prev = self
                .sessions
                .find_by_id(cmd.session_id)
                .await?
                .ok_or_else(|| DomainError::NotFound {
                    entity: "session",
                    id: cmd.session_id.0.to_string(),
                })?;
            let current_span = prev
                .ended_at_ms
                .map(|end| end.saturating_sub(prev.started_at_ms))
                .unwrap_or_else(|| (prev.actual_duration_ms + prev.paused_duration_ms) as i64);
            let started_at_ms = cmd.started_at_ms.unwrap_or_else(|| {
                cmd.ended_at_ms.unwrap_or(prev.ended_at_ms.unwrap_or(now)) - current_span
            });
            let ended_at_ms = cmd
                .ended_at_ms
                .unwrap_or_else(|| started_at_ms + current_span);

            let rescheduled = reschedule_session(
                &prev,
                SessionTimePatch {
                    started_at_ms,
                    ended_at_ms,
                    paused_duration_ms: cmd.paused_duration_ms,
                },
                now,
            )?;
            self.sessions.update_session_timing(&rescheduled).await?;
        }

        self.sessions
            .update_session(
                cmd.session_id,
                cmd.category_id,
                cmd.task_id,
                cmd.intention.trim(),
                cmd.notes.trim(),
                cmd.rating,
                now,
            )
            .await?;
        self.enqueue_session_export_if_enabled(cmd.session_id, false)
            .await;
        let _ = self.flush_pending_calendar_exports().await;
        Ok(())
    }

    /// Reprograma o redimensiona una sesión finalizada validando invariantes en dominio.
    pub async fn reschedule_session(
        &self,
        cmd: RescheduleSessionCommand,
    ) -> Result<Session, AppError> {
        if self.active_timer_session_id().await == Some(cmd.session_id) {
            return Err(DomainError::CannotEditActiveSession.into());
        }
        let prev = self
            .sessions
            .find_by_id(cmd.session_id)
            .await?
            .ok_or_else(|| DomainError::NotFound {
                entity: "session",
                id: cmd.session_id.0.to_string(),
            })?;
        let now = self.clock.now_utc_ms();
        let updated = reschedule_session(
            &prev,
            SessionTimePatch {
                started_at_ms: cmd.started_at_ms,
                ended_at_ms: cmd.ended_at_ms,
                paused_duration_ms: cmd.paused_duration_ms,
            },
            now,
        )?;
        self.sessions.update_session_timing(&updated).await?;
        self.enqueue_session_export_if_enabled(cmd.session_id, false)
            .await;
        let _ = self.flush_pending_calendar_exports().await;
        Ok(updated)
    }

    /// Restaura una sesión eliminada previamente (soporte a Undo tras borrado en timeline).
    pub async fn restore_session(&self, session_id: SessionId) -> Result<Session, AppError> {
        let now = self.clock.now_utc_ms();
        let restored = self.sessions.restore_session(session_id, now).await?;
        self.enqueue_session_export_if_enabled(session_id, false)
            .await;
        let _ = self.flush_pending_calendar_exports().await;
        Ok(restored)
    }

    /// Duplica una sesión finalizada en el hueco indicado (o justo a continuación).
    pub async fn duplicate_session(
        &self,
        cmd: DuplicateSessionCommand,
    ) -> Result<Session, AppError> {
        if self.active_timer_session_id().await == Some(cmd.session_id) {
            return Err(DomainError::CannotEditActiveSession.into());
        }
        let prev = self
            .sessions
            .find_by_id(cmd.session_id)
            .await?
            .ok_or_else(|| DomainError::NotFound {
                entity: "session",
                id: cmd.session_id.0.to_string(),
            })?;
        let target_start_ms = cmd.started_at_ms.unwrap_or_else(|| {
            prev.ended_at_ms
                .unwrap_or_else(|| prev.started_at_ms + prev.actual_duration_ms as i64)
        });
        let now = self.clock.now_utc_ms();
        let dup = duplicate_session(&prev, self.ids.next_session_id(), target_start_ms, now)?;
        self.sessions.create_completed_manual(&dup).await?;
        self.enqueue_session_export_if_enabled(dup.id, false).await;
        let _ = self.flush_pending_calendar_exports().await;
        Ok(dup)
    }

    /// Divide una sesión finalizada en dos bloques contiguos atómicamente.
    pub async fn split_session(
        &self,
        cmd: SplitSessionCommand,
    ) -> Result<SplitSessionResult, AppError> {
        if self.active_timer_session_id().await == Some(cmd.session_id) {
            return Err(DomainError::CannotEditActiveSession.into());
        }
        let prev = self
            .sessions
            .find_by_id(cmd.session_id)
            .await?
            .ok_or_else(|| DomainError::NotFound {
                entity: "session",
                id: cmd.session_id.0.to_string(),
            })?;
        let now = self.clock.now_utc_ms();
        let second_id = self.ids.next_session_id();
        let (first, second) = split_session(&prev, second_id, cmd.split_at_ms, now)?;
        self.sessions.split_session_tx(&first, &second).await?;
        self.enqueue_session_export_if_enabled(first.id, false)
            .await;
        self.enqueue_session_export_if_enabled(second.id, false)
            .await;
        let _ = self.flush_pending_calendar_exports().await;
        Ok(SplitSessionResult { first, second })
    }

    /// Fusiona dos sesiones finalizadas del mismo tipo y elimina la exportación de la secundaria.
    pub async fn merge_sessions(&self, cmd: MergeSessionsCommand) -> Result<Session, AppError> {
        let active_id = self.active_timer_session_id().await;
        if active_id == Some(cmd.primary_session_id) || active_id == Some(cmd.secondary_session_id)
        {
            return Err(DomainError::CannotEditActiveSession.into());
        }
        let primary = self
            .sessions
            .find_by_id(cmd.primary_session_id)
            .await?
            .ok_or_else(|| DomainError::NotFound {
                entity: "session",
                id: cmd.primary_session_id.0.to_string(),
            })?;
        let secondary = self
            .sessions
            .find_by_id(cmd.secondary_session_id)
            .await?
            .ok_or_else(|| DomainError::NotFound {
                entity: "session",
                id: cmd.secondary_session_id.0.to_string(),
            })?;
        let now = self.clock.now_utc_ms();
        let merged = merge_sessions(&primary, &secondary, now)?;
        self.sessions
            .merge_sessions_tx(&merged, secondary.id, now)
            .await?;
        self.enqueue_session_export_if_enabled(merged.id, false)
            .await;
        self.enqueue_session_export_if_enabled(secondary.id, true)
            .await;
        let _ = self.flush_pending_calendar_exports().await;
        Ok(merged)
    }

    pub async fn delete_session(&self, session_id: SessionId) -> Result<(), AppError> {
        let now = self.clock.now_utc_ms();
        self.sessions.soft_delete(session_id, now).await?;
        self.enqueue_session_export_if_enabled(session_id, true)
            .await;
        let _ = self.flush_pending_calendar_exports().await;
        Ok(())
    }

    pub async fn today_summary(&self) -> Result<TodaySummary, AppError> {
        let now = self.clock.now_utc_ms();
        let day_ms: i64 = 86_400_000;
        let start_of_day = now - now.rem_euclid(day_ms);
        let end_of_day = start_of_day + day_ms;
        self.summary_in_range(start_of_day, end_of_day).await
    }

    /// Devuelve el resumen agregado de sesiones en el rango UTC indicado.
    pub async fn summary_in_range(
        &self,
        start_utc_ms: i64,
        end_utc_ms: i64,
    ) -> Result<TodaySummary, AppError> {
        Ok(self
            .analytics
            .summary_in_range(start_utc_ms, end_utc_ms)
            .await?)
    }

    pub async fn recent_sessions(&self, limit: u32) -> Result<Vec<Session>, AppError> {
        Ok(self.sessions.list_recent(limit).await?)
    }

    pub async fn sessions_in_range(
        &self,
        start_utc_ms: i64,
        end_utc_ms: i64,
    ) -> Result<Vec<SessionHistoryItem>, AppError> {
        Ok(self
            .sessions
            .list_in_range(start_utc_ms, end_utc_ms)
            .await?)
    }

    pub async fn recent_intentions(
        &self,
        limit: u32,
    ) -> Result<Vec<IntentionSuggestion>, AppError> {
        Ok(self.sessions.recent_intentions(limit).await?)
    }

    pub async fn analytics_report(
        &self,
        start_utc_ms: i64,
        end_utc_ms: i64,
    ) -> Result<AnalyticsReport, AppError> {
        Ok(self
            .analytics
            .analytics_report(start_utc_ms, end_utc_ms)
            .await?)
    }
}
