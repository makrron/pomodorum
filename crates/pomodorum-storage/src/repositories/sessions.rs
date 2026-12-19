use pomodorum_domain::{
    BoxFuture, CategoryId, DomainError, DomainEvent, FocusRating, IntentionSuggestion, Reflection,
    Session, SessionHistoryItem, SessionId, SessionKind, SessionRepository, SessionStatus, TaskId,
};
use pomodorum_sync_protocol::{SyncEntityType, SyncOpKind};
use serde_json::json;
use sqlx::{sqlite::SqliteRow, Row, Sqlite, Transaction};
use uuid::Uuid;

use super::helpers::{parse_uuid, storage_err};
use crate::outbox::enqueue_outbox;
use crate::SqliteStorage;

fn kind_to_str(kind: SessionKind) -> &'static str {
    match kind {
        SessionKind::Focus => "focus",
        SessionKind::ShortBreak => "short_break",
        SessionKind::LongBreak => "long_break",
    }
}

fn str_to_kind(raw: &str) -> Result<SessionKind, DomainError> {
    match raw {
        "focus" => Ok(SessionKind::Focus),
        "short_break" => Ok(SessionKind::ShortBreak),
        "long_break" => Ok(SessionKind::LongBreak),
        other => Err(DomainError::Storage(format!(
            "kind de sesión desconocido: {other}"
        ))),
    }
}

fn status_to_str(status: SessionStatus) -> &'static str {
    match status {
        SessionStatus::Active => "active",
        SessionStatus::Completed => "completed",
        SessionStatus::Abandoned => "abandoned",
    }
}

fn str_to_status(raw: &str) -> Result<SessionStatus, DomainError> {
    match raw {
        "active" => Ok(SessionStatus::Active),
        "completed" => Ok(SessionStatus::Completed),
        "abandoned" => Ok(SessionStatus::Abandoned),
        other => Err(DomainError::Storage(format!(
            "status de sesión desconocido: {other}"
        ))),
    }
}

fn rating_to_str(rating: FocusRating) -> &'static str {
    match rating {
        FocusRating::Focused => "focused",
        FocusRating::Neutral => "neutral",
        FocusRating::Distracted => "distracted",
    }
}

fn str_to_rating(raw: Option<String>) -> Option<FocusRating> {
    match raw.as_deref() {
        Some("focused") => Some(FocusRating::Focused),
        Some("neutral") => Some(FocusRating::Neutral),
        Some("distracted") => Some(FocusRating::Distracted),
        _ => None,
    }
}

fn map_session_row(row: &SqliteRow) -> Result<Session, DomainError> {
    let id_raw: String = row.get("id");
    let kind_raw: String = row.get("kind");
    let status_raw: String = row.get("status");
    let cat_raw: Option<String> = row.get("category_id");
    let task_raw: Option<String> = row.get("task_id");
    let rating_raw: Option<String> = row.get("focus_rating");

    let category_id = match cat_raw {
        Some(raw) => Some(CategoryId(parse_uuid(&raw)?)),
        None => None,
    };
    let task_id = match task_raw {
        Some(raw) => Some(TaskId(parse_uuid(&raw)?)),
        None => None,
    };

    Ok(Session {
        id: SessionId(parse_uuid(&id_raw)?),
        kind: str_to_kind(&kind_raw)?,
        category_id,
        task_id,
        intention: row.get("intention"),
        notes: row.get("notes"),
        focus_rating: str_to_rating(rating_raw),
        planned_duration_ms: u64::try_from(row.get::<i64, _>("planned_duration_ms"))
            .map_err(storage_err)?,
        actual_duration_ms: u64::try_from(row.get::<i64, _>("actual_duration_ms"))
            .map_err(storage_err)?,
        paused_duration_ms: u64::try_from(row.get::<i64, _>("paused_duration_ms"))
            .map_err(storage_err)?,
        status: str_to_status(&status_raw)?,
        started_at_ms: row.get("started_at_ms"),
        ended_at_ms: row.get("ended_at_ms"),
        updated_at_ms: row.get("updated_at_ms"),
        deleted_at_ms: row.get("deleted_at_ms"),
    })
}

async fn insert_session_event(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    session_id: SessionId,
    event: &DomainEvent,
) -> Result<(), DomainError> {
    let event_id = Uuid::now_v7().to_string();
    let payload_json = serde_json::to_string(event).map_err(storage_err)?;
    let kind = event.kind_name();
    let occurred_at_ms = event.occurred_at_ms();

    sqlx::query(
        r#"
        INSERT INTO session_events (id, session_id, kind, occurred_at_ms, payload_json)
        VALUES (?, ?, ?, ?, ?)
        "#,
    )
    .bind(&event_id)
    .bind(session_id.0.to_string())
    .bind(kind)
    .bind(occurred_at_ms)
    .bind(&payload_json)
    .execute(&mut **tx)
    .await
    .map_err(storage_err)?;

    enqueue_outbox(
        tx,
        SyncEntityType::SessionEvent,
        &event_id,
        SyncOpKind::Upsert,
        &json!({
            "id": event_id,
            "session_id": session_id.0,
            "kind": kind,
            "occurred_at_ms": occurred_at_ms,
            "payload": event,
        }),
        occurred_at_ms,
    )
    .await
}

async fn fetch_session_in_tx(
    tx: &mut Transaction<'_, Sqlite>,
    id_str: &str,
) -> Result<Session, DomainError> {
    let row = sqlx::query(
        r#"
        SELECT id, kind, category_id, task_id, intention, notes, focus_rating,
               planned_duration_ms, actual_duration_ms, paused_duration_ms, status,
               started_at_ms, ended_at_ms, updated_at_ms, deleted_at_ms
        FROM sessions
        WHERE id = ?
        "#,
    )
    .bind(id_str)
    .fetch_one(&mut **tx)
    .await
    .map_err(storage_err)?;
    map_session_row(&row)
}

impl SessionRepository for SqliteStorage {
    fn create_session(
        &self,
        session: &Session,
        initial_event: &DomainEvent,
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        let session = session.clone();
        let initial_event = initial_event.clone();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let id_str = session.id.0.to_string();

            sqlx::query(
                r#"
                INSERT INTO sessions (
                    id, kind, category_id, task_id, intention, notes, focus_rating,
                    planned_duration_ms, actual_duration_ms, paused_duration_ms, status,
                    started_at_ms, ended_at_ms, updated_at_ms, deleted_at_ms
                )
                VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                "#,
            )
            .bind(&id_str)
            .bind(kind_to_str(session.kind))
            .bind(session.category_id.map(|c| c.0.to_string()))
            .bind(session.task_id.map(|t| t.0.to_string()))
            .bind(&session.intention)
            .bind(&session.notes)
            .bind(session.focus_rating.map(rating_to_str))
            .bind(i64::try_from(session.planned_duration_ms).map_err(storage_err)?)
            .bind(i64::try_from(session.actual_duration_ms).map_err(storage_err)?)
            .bind(i64::try_from(session.paused_duration_ms).map_err(storage_err)?)
            .bind(status_to_str(session.status))
            .bind(session.started_at_ms)
            .bind(session.ended_at_ms)
            .bind(session.updated_at_ms)
            .bind(session.deleted_at_ms)
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;

            enqueue_outbox(
                &mut tx,
                SyncEntityType::Session,
                &id_str,
                SyncOpKind::Upsert,
                &session,
                session.updated_at_ms,
            )
            .await?;

            insert_session_event(&mut tx, session.id, &initial_event).await?;

            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn create_completed_manual(&self, session: &Session) -> BoxFuture<'_, Result<(), DomainError>> {
        let session = session.clone();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let id_str = session.id.0.to_string();

            sqlx::query(
                r#"
                INSERT INTO sessions (
                    id, kind, category_id, task_id, intention, notes, focus_rating,
                    planned_duration_ms, actual_duration_ms, paused_duration_ms, status,
                    started_at_ms, ended_at_ms, updated_at_ms, deleted_at_ms
                )
                VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                "#,
            )
            .bind(&id_str)
            .bind(kind_to_str(session.kind))
            .bind(session.category_id.map(|c| c.0.to_string()))
            .bind(session.task_id.map(|t| t.0.to_string()))
            .bind(&session.intention)
            .bind(&session.notes)
            .bind(session.focus_rating.map(rating_to_str))
            .bind(i64::try_from(session.planned_duration_ms).map_err(storage_err)?)
            .bind(i64::try_from(session.actual_duration_ms).map_err(storage_err)?)
            .bind(i64::try_from(session.paused_duration_ms).map_err(storage_err)?)
            .bind(status_to_str(session.status))
            .bind(session.started_at_ms)
            .bind(session.ended_at_ms)
            .bind(session.updated_at_ms)
            .bind(session.deleted_at_ms)
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;

            enqueue_outbox(
                &mut tx,
                SyncEntityType::Session,
                &id_str,
                SyncOpKind::Upsert,
                &session,
                session.updated_at_ms,
            )
            .await?;

            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn finish_session(
        &self,
        session_id: SessionId,
        status: SessionStatus,
        actual_duration_ms: u64,
        paused_duration_ms: u64,
        ended_at_ms: i64,
        event: &DomainEvent,
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        let event = event.clone();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let id_str = session_id.0.to_string();

            sqlx::query(
                r#"
                UPDATE sessions
                SET status = ?, actual_duration_ms = ?, paused_duration_ms = ?,
                    ended_at_ms = ?, updated_at_ms = ?
                WHERE id = ?
                "#,
            )
            .bind(status_to_str(status))
            .bind(i64::try_from(actual_duration_ms).map_err(storage_err)?)
            .bind(i64::try_from(paused_duration_ms).map_err(storage_err)?)
            .bind(ended_at_ms)
            .bind(ended_at_ms)
            .bind(&id_str)
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;

            let session = fetch_session_in_tx(&mut tx, &id_str).await?;
            enqueue_outbox(
                &mut tx,
                SyncEntityType::Session,
                &id_str,
                SyncOpKind::Upsert,
                &session,
                ended_at_ms,
            )
            .await?;

            insert_session_event(&mut tx, session_id, &event).await?;

            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn extend_session(
        &self,
        session_id: SessionId,
        new_planned_duration_ms: u64,
        updated_at_ms: i64,
        event: &DomainEvent,
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        let event = event.clone();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let id_str = session_id.0.to_string();

            sqlx::query(
                r#"
                UPDATE sessions
                SET planned_duration_ms = ?, updated_at_ms = ?
                WHERE id = ?
                "#,
            )
            .bind(i64::try_from(new_planned_duration_ms).map_err(storage_err)?)
            .bind(updated_at_ms)
            .bind(&id_str)
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;

            let session = fetch_session_in_tx(&mut tx, &id_str).await?;
            enqueue_outbox(
                &mut tx,
                SyncEntityType::Session,
                &id_str,
                SyncOpKind::Upsert,
                &session,
                updated_at_ms,
            )
            .await?;

            insert_session_event(&mut tx, session_id, &event).await?;

            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn update_notes(
        &self,
        session_id: SessionId,
        notes: &str,
        updated_at_ms: i64,
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        let notes = notes.to_string();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let id_str = session_id.0.to_string();

            sqlx::query(
                r#"
                UPDATE sessions
                SET notes = ?, updated_at_ms = ?
                WHERE id = ?
                "#,
            )
            .bind(&notes)
            .bind(updated_at_ms)
            .bind(&id_str)
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;

            let session = fetch_session_in_tx(&mut tx, &id_str).await?;
            enqueue_outbox(
                &mut tx,
                SyncEntityType::Session,
                &id_str,
                SyncOpKind::Upsert,
                &session,
                updated_at_ms,
            )
            .await?;

            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn update_details(
        &self,
        session_id: SessionId,
        category_id: Option<CategoryId>,
        task_id: Option<TaskId>,
        intention: &str,
        updated_at_ms: i64,
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        let intention = intention.to_string();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let id_str = session_id.0.to_string();

            sqlx::query(
                r#"
                UPDATE sessions
                SET category_id = ?, task_id = ?, intention = ?, updated_at_ms = ?
                WHERE id = ?
                "#,
            )
            .bind(category_id.map(|c| c.0.to_string()))
            .bind(task_id.map(|t| t.0.to_string()))
            .bind(&intention)
            .bind(updated_at_ms)
            .bind(&id_str)
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;

            let session = fetch_session_in_tx(&mut tx, &id_str).await?;
            enqueue_outbox(
                &mut tx,
                SyncEntityType::Session,
                &id_str,
                SyncOpKind::Upsert,
                &session,
                updated_at_ms,
            )
            .await?;

            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn update_session(
        &self,
        session_id: SessionId,
        category_id: Option<CategoryId>,
        task_id: Option<TaskId>,
        intention: &str,
        notes: &str,
        focus_rating: Option<FocusRating>,
        updated_at_ms: i64,
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        let intention = intention.to_string();
        let notes = notes.to_string();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let id_str = session_id.0.to_string();
            let rating_str = focus_rating.map(rating_to_str);

            let result = sqlx::query(
                r#"
                UPDATE sessions
                SET category_id = ?, task_id = ?, intention = ?, notes = ?, focus_rating = ?, updated_at_ms = ?
                WHERE id = ? AND deleted_at_ms IS NULL
                "#,
            )
            .bind(category_id.map(|c| c.0.to_string()))
            .bind(task_id.map(|t| t.0.to_string()))
            .bind(&intention)
            .bind(&notes)
            .bind(rating_str)
            .bind(updated_at_ms)
            .bind(&id_str)
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;

            if result.rows_affected() == 0 {
                return Err(DomainError::NotFound {
                    entity: "session",
                    id: id_str,
                });
            }

            let session = fetch_session_in_tx(&mut tx, &id_str).await?;
            enqueue_outbox(
                &mut tx,
                SyncEntityType::Session,
                &id_str,
                SyncOpKind::Upsert,
                &session,
                updated_at_ms,
            )
            .await?;

            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn update_session_timing(&self, session: &Session) -> BoxFuture<'_, Result<(), DomainError>> {
        let session = session.clone();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let id_str = session.id.0.to_string();

            let result = sqlx::query(
                r#"
                UPDATE sessions
                SET started_at_ms = ?, ended_at_ms = ?, actual_duration_ms = ?,
                    paused_duration_ms = ?, updated_at_ms = ?
                WHERE id = ? AND deleted_at_ms IS NULL
                "#,
            )
            .bind(session.started_at_ms)
            .bind(session.ended_at_ms)
            .bind(session.actual_duration_ms as i64)
            .bind(session.paused_duration_ms as i64)
            .bind(session.updated_at_ms)
            .bind(&id_str)
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;

            if result.rows_affected() == 0 {
                return Err(DomainError::NotFound {
                    entity: "session",
                    id: id_str,
                });
            }

            enqueue_outbox(
                &mut tx,
                SyncEntityType::Session,
                &id_str,
                SyncOpKind::Upsert,
                &session,
                session.updated_at_ms,
            )
            .await?;

            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn restore_session(
        &self,
        session_id: SessionId,
        restored_at_ms: i64,
    ) -> BoxFuture<'_, Result<Session, DomainError>> {
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let id_str = session_id.0.to_string();

            let result = sqlx::query(
                r#"
                UPDATE sessions
                SET deleted_at_ms = NULL, updated_at_ms = ?
                WHERE id = ? AND deleted_at_ms IS NOT NULL
                "#,
            )
            .bind(restored_at_ms)
            .bind(&id_str)
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;

            if result.rows_affected() == 0 {
                return Err(DomainError::NotFound {
                    entity: "session",
                    id: id_str,
                });
            }

            let row = sqlx::query(
                r#"
                SELECT id, kind, category_id, task_id, intention, notes, focus_rating,
                       planned_duration_ms, actual_duration_ms, paused_duration_ms, status,
                       started_at_ms, ended_at_ms, updated_at_ms, deleted_at_ms
                FROM sessions
                WHERE id = ?
                "#,
            )
            .bind(&id_str)
            .fetch_one(&mut *tx)
            .await
            .map_err(storage_err)?;

            let restored = map_session_row(&row)?;

            enqueue_outbox(
                &mut tx,
                SyncEntityType::Session,
                &id_str,
                SyncOpKind::Upsert,
                &restored,
                restored_at_ms,
            )
            .await?;

            tx.commit().await.map_err(storage_err)?;
            Ok(restored)
        })
    }

    fn split_session_tx(
        &self,
        first_updated: &Session,
        second_created: &Session,
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        let first = first_updated.clone();
        let second = second_created.clone();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let first_id = first.id.0.to_string();
            let second_id = second.id.0.to_string();

            let res = sqlx::query(
                r#"
                UPDATE sessions
                SET started_at_ms = ?, ended_at_ms = ?, planned_duration_ms = ?,
                    actual_duration_ms = ?, paused_duration_ms = ?, updated_at_ms = ?
                WHERE id = ? AND deleted_at_ms IS NULL
                "#,
            )
            .bind(first.started_at_ms)
            .bind(first.ended_at_ms)
            .bind(i64::try_from(first.planned_duration_ms).map_err(storage_err)?)
            .bind(i64::try_from(first.actual_duration_ms).map_err(storage_err)?)
            .bind(i64::try_from(first.paused_duration_ms).map_err(storage_err)?)
            .bind(first.updated_at_ms)
            .bind(&first_id)
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;

            if res.rows_affected() == 0 {
                return Err(DomainError::NotFound {
                    entity: "session",
                    id: first_id,
                });
            }

            sqlx::query(
                r#"
                INSERT INTO sessions (
                    id, kind, category_id, task_id, intention, notes, focus_rating,
                    planned_duration_ms, actual_duration_ms, paused_duration_ms, status,
                    started_at_ms, ended_at_ms, updated_at_ms, deleted_at_ms
                )
                VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                "#,
            )
            .bind(&second_id)
            .bind(kind_to_str(second.kind))
            .bind(second.category_id.map(|c| c.0.to_string()))
            .bind(second.task_id.map(|t| t.0.to_string()))
            .bind(&second.intention)
            .bind(&second.notes)
            .bind(second.focus_rating.map(rating_to_str))
            .bind(i64::try_from(second.planned_duration_ms).map_err(storage_err)?)
            .bind(i64::try_from(second.actual_duration_ms).map_err(storage_err)?)
            .bind(i64::try_from(second.paused_duration_ms).map_err(storage_err)?)
            .bind(status_to_str(second.status))
            .bind(second.started_at_ms)
            .bind(second.ended_at_ms)
            .bind(second.updated_at_ms)
            .bind(second.deleted_at_ms)
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;

            enqueue_outbox(
                &mut tx,
                SyncEntityType::Session,
                &first_id,
                SyncOpKind::Upsert,
                &first,
                first.updated_at_ms,
            )
            .await?;

            enqueue_outbox(
                &mut tx,
                SyncEntityType::Session,
                &second_id,
                SyncOpKind::Upsert,
                &second,
                second.updated_at_ms,
            )
            .await?;

            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn merge_sessions_tx(
        &self,
        merged_primary: &Session,
        secondary_id: SessionId,
        deleted_at_ms: i64,
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        let primary = merged_primary.clone();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let primary_id = primary.id.0.to_string();
            let sec_id = secondary_id.0.to_string();

            let res_primary = sqlx::query(
                r#"
                UPDATE sessions
                SET category_id = ?, task_id = ?, intention = ?, notes = ?, focus_rating = ?,
                    planned_duration_ms = ?, actual_duration_ms = ?, paused_duration_ms = ?,
                    started_at_ms = ?, ended_at_ms = ?, updated_at_ms = ?
                WHERE id = ? AND deleted_at_ms IS NULL
                "#,
            )
            .bind(primary.category_id.map(|c| c.0.to_string()))
            .bind(primary.task_id.map(|t| t.0.to_string()))
            .bind(&primary.intention)
            .bind(&primary.notes)
            .bind(primary.focus_rating.map(rating_to_str))
            .bind(i64::try_from(primary.planned_duration_ms).map_err(storage_err)?)
            .bind(i64::try_from(primary.actual_duration_ms).map_err(storage_err)?)
            .bind(i64::try_from(primary.paused_duration_ms).map_err(storage_err)?)
            .bind(primary.started_at_ms)
            .bind(primary.ended_at_ms)
            .bind(primary.updated_at_ms)
            .bind(&primary_id)
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;

            if res_primary.rows_affected() == 0 {
                return Err(DomainError::NotFound {
                    entity: "session",
                    id: primary_id,
                });
            }

            let res_sec = sqlx::query(
                r#"
                UPDATE sessions
                SET deleted_at_ms = ?, updated_at_ms = ?
                WHERE id = ? AND deleted_at_ms IS NULL
                "#,
            )
            .bind(deleted_at_ms)
            .bind(deleted_at_ms)
            .bind(&sec_id)
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;

            if res_sec.rows_affected() == 0 {
                return Err(DomainError::NotFound {
                    entity: "session",
                    id: sec_id,
                });
            }

            enqueue_outbox(
                &mut tx,
                SyncEntityType::Session,
                &primary_id,
                SyncOpKind::Upsert,
                &primary,
                primary.updated_at_ms,
            )
            .await?;

            enqueue_outbox(
                &mut tx,
                SyncEntityType::Session,
                &sec_id,
                SyncOpKind::Delete,
                &json!({ "id": sec_id, "deleted_at_ms": deleted_at_ms }),
                deleted_at_ms,
            )
            .await?;

            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn soft_delete(
        &self,
        session_id: SessionId,
        deleted_at_ms: i64,
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let id_str = session_id.0.to_string();

            let result = sqlx::query(
                r#"
                UPDATE sessions
                SET deleted_at_ms = ?, updated_at_ms = ?
                WHERE id = ? AND deleted_at_ms IS NULL
                "#,
            )
            .bind(deleted_at_ms)
            .bind(deleted_at_ms)
            .bind(&id_str)
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;

            if result.rows_affected() == 0 {
                return Err(DomainError::NotFound {
                    entity: "session",
                    id: id_str,
                });
            }

            enqueue_outbox(
                &mut tx,
                SyncEntityType::Session,
                &id_str,
                SyncOpKind::Delete,
                &json!({ "id": id_str, "deleted_at_ms": deleted_at_ms }),
                deleted_at_ms,
            )
            .await?;

            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn append_event(
        &self,
        session_id: SessionId,
        event: &DomainEvent,
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        let event = event.clone();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            insert_session_event(&mut tx, session_id, &event).await?;
            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn save_reflection(
        &self,
        reflection: &Reflection,
        rating: Option<FocusRating>,
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        let reflection = reflection.clone();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let id_str = reflection.id.0.to_string();
            let sess_id_str = reflection.session_id.0.to_string();
            let mood_json = serde_json::to_string(&reflection.mood).map_err(storage_err)?;
            let mood_str = mood_json.trim_matches('"');
            let rating_val = rating.unwrap_or_else(|| FocusRating::from(reflection.mood));

            sqlx::query(
                r#"
                INSERT INTO reflections (
                    id, session_id, focus_score, mood, notes,
                    created_at_ms, updated_at_ms, deleted_at_ms
                )
                VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                ON CONFLICT(session_id) DO UPDATE SET
                    focus_score = excluded.focus_score,
                    mood = excluded.mood,
                    notes = excluded.notes,
                    updated_at_ms = excluded.updated_at_ms,
                    deleted_at_ms = excluded.deleted_at_ms
                "#,
            )
            .bind(&id_str)
            .bind(&sess_id_str)
            .bind(i64::from(reflection.focus_score))
            .bind(mood_str)
            .bind(&reflection.notes)
            .bind(reflection.created_at_ms)
            .bind(reflection.updated_at_ms)
            .bind(reflection.deleted_at_ms)
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;

            sqlx::query(
                r#"
                UPDATE sessions
                SET focus_rating = ?,
                    notes = CASE WHEN ? != '' THEN ? ELSE notes END,
                    updated_at_ms = ?
                WHERE id = ?
                "#,
            )
            .bind(rating_to_str(rating_val))
            .bind(&reflection.notes)
            .bind(&reflection.notes)
            .bind(reflection.updated_at_ms)
            .bind(&sess_id_str)
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;

            enqueue_outbox(
                &mut tx,
                SyncEntityType::Reflection,
                &id_str,
                SyncOpKind::Upsert,
                &reflection,
                reflection.updated_at_ms,
            )
            .await?;

            let updated_session = fetch_session_in_tx(&mut tx, &sess_id_str).await?;
            enqueue_outbox(
                &mut tx,
                SyncEntityType::Session,
                &sess_id_str,
                SyncOpKind::Upsert,
                &updated_session,
                reflection.updated_at_ms,
            )
            .await?;

            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn list_recent(&self, limit: u32) -> BoxFuture<'_, Result<Vec<Session>, DomainError>> {
        Box::pin(async move {
            let rows = sqlx::query(
                r#"
                SELECT id, kind, category_id, task_id, intention, notes, focus_rating,
                       planned_duration_ms, actual_duration_ms, paused_duration_ms, status,
                       started_at_ms, ended_at_ms, updated_at_ms, deleted_at_ms
                FROM sessions
                WHERE deleted_at_ms IS NULL
                ORDER BY started_at_ms DESC
                LIMIT ?
                "#,
            )
            .bind(i64::from(limit))
            .fetch_all(&self.pool)
            .await
            .map_err(storage_err)?;

            rows.iter().map(map_session_row).collect()
        })
    }

    fn list_active_sessions(&self) -> BoxFuture<'_, Result<Vec<Session>, DomainError>> {
        Box::pin(async move {
            let rows = sqlx::query(
                r#"
                SELECT id, kind, category_id, task_id, intention, notes, focus_rating,
                       planned_duration_ms, actual_duration_ms, paused_duration_ms, status,
                       started_at_ms, ended_at_ms, updated_at_ms, deleted_at_ms
                FROM sessions
                WHERE status = 'active' AND deleted_at_ms IS NULL
                ORDER BY started_at_ms DESC
                "#,
            )
            .fetch_all(&self.pool)
            .await
            .map_err(storage_err)?;

            rows.iter().map(map_session_row).collect()
        })
    }

    fn find_by_id(&self, id: SessionId) -> BoxFuture<'_, Result<Option<Session>, DomainError>> {
        Box::pin(async move {
            let row = sqlx::query(
                r#"
                SELECT id, kind, category_id, task_id, intention, notes, focus_rating,
                       planned_duration_ms, actual_duration_ms, paused_duration_ms, status,
                       started_at_ms, ended_at_ms, updated_at_ms, deleted_at_ms
                FROM sessions
                WHERE id = ?
                "#,
            )
            .bind(id.0.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(storage_err)?;

            row.as_ref().map(map_session_row).transpose()
        })
    }

    fn list_in_range(
        &self,
        start_utc_ms: i64,
        end_utc_ms: i64,
    ) -> BoxFuture<'_, Result<Vec<SessionHistoryItem>, DomainError>> {
        Box::pin(async move {
            let rows = sqlx::query(
                r#"
                SELECT s.id, s.kind, s.category_id, s.task_id, s.intention, s.notes, s.focus_rating,
                       s.planned_duration_ms, s.actual_duration_ms, s.paused_duration_ms, s.status,
                       s.started_at_ms, s.ended_at_ms, s.updated_at_ms, s.deleted_at_ms,
                       c.name AS category_name, c.color_hex AS category_color_hex,
                       t.title AS task_title
                FROM sessions s
                LEFT JOIN categories c ON c.id = s.category_id
                LEFT JOIN tasks t ON t.id = s.task_id
                WHERE s.deleted_at_ms IS NULL
                  AND s.started_at_ms >= ?
                  AND s.started_at_ms < ?
                ORDER BY s.started_at_ms DESC
                "#,
            )
            .bind(start_utc_ms)
            .bind(end_utc_ms)
            .fetch_all(&self.pool)
            .await
            .map_err(storage_err)?;

            let mut out = Vec::with_capacity(rows.len());
            for row in &rows {
                out.push(SessionHistoryItem {
                    session: map_session_row(row)?,
                    category_name: row.get("category_name"),
                    category_color_hex: row.get("category_color_hex"),
                    task_title: row.get("task_title"),
                });
            }
            Ok(out)
        })
    }

    fn recent_intentions(
        &self,
        limit: u32,
    ) -> BoxFuture<'_, Result<Vec<IntentionSuggestion>, DomainError>> {
        Box::pin(async move {
            let rows = sqlx::query(
                r#"
                SELECT intention, category_id, MAX(started_at_ms) AS last_used_at_ms
                FROM sessions
                WHERE deleted_at_ms IS NULL
                  AND kind = 'focus'
                  AND TRIM(intention) != ''
                GROUP BY intention, category_id
                ORDER BY last_used_at_ms DESC
                LIMIT ?
                "#,
            )
            .bind(i64::from(limit))
            .fetch_all(&self.pool)
            .await
            .map_err(storage_err)?;

            let mut suggestions = Vec::with_capacity(rows.len());
            for row in rows {
                let cat_raw: Option<String> = row.get("category_id");
                let category_id = match cat_raw {
                    Some(raw) => Some(CategoryId(parse_uuid(&raw)?)),
                    None => None,
                };
                suggestions.push(IntentionSuggestion {
                    intention: row.get("intention"),
                    category_id,
                    last_used_at_ms: row.get("last_used_at_ms"),
                });
            }
            Ok(suggestions)
        })
    }
}
