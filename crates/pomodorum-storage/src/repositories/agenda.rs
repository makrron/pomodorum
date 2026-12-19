use pomodorum_domain::{
    AgendaEvent, AgendaEventId, AgendaItem, AgendaItemId, AgendaItemKind, AgendaRepository,
    AgendaTriageStatus, BoxFuture, CategoryId, DomainError, EventReminderDelivery,
    EventReminderSource, PlanImportId, Task, TaskId,
};
use pomodorum_sync_protocol::{SyncEntityType, SyncOpKind};
use serde_json::json;
use sqlx::{sqlite::SqliteRow, Row, Sqlite, Transaction};

use super::helpers::{parse_uuid, storage_err};
use super::tasks::upsert_task_in_tx;
use crate::outbox::enqueue_outbox;
use crate::SqliteStorage;

fn agenda_kind_to_str(kind: AgendaItemKind) -> &'static str {
    match kind {
        AgendaItemKind::TaskDraft => "task_draft",
        AgendaItemKind::EventDraft => "event_draft",
        AgendaItemKind::Note => "note",
    }
}

fn str_to_agenda_kind(raw: &str) -> Result<AgendaItemKind, DomainError> {
    match raw {
        "task_draft" => Ok(AgendaItemKind::TaskDraft),
        "event_draft" => Ok(AgendaItemKind::EventDraft),
        "note" => Ok(AgendaItemKind::Note),
        other => Err(DomainError::Storage(format!(
            "kind de agenda_item desconocido: {other}"
        ))),
    }
}

fn triage_status_to_str(status: AgendaTriageStatus) -> &'static str {
    match status {
        AgendaTriageStatus::Pending => "pending",
        AgendaTriageStatus::PromotedToTask => "promoted_to_task",
        AgendaTriageStatus::PromotedToEvent => "promoted_to_event",
        AgendaTriageStatus::Snoozed => "snoozed",
        AgendaTriageStatus::Dismissed => "dismissed",
    }
}

fn str_to_triage_status(raw: &str) -> Result<AgendaTriageStatus, DomainError> {
    match raw {
        "pending" => Ok(AgendaTriageStatus::Pending),
        "promoted_to_task" => Ok(AgendaTriageStatus::PromotedToTask),
        "promoted_to_event" => Ok(AgendaTriageStatus::PromotedToEvent),
        "snoozed" => Ok(AgendaTriageStatus::Snoozed),
        "dismissed" => Ok(AgendaTriageStatus::Dismissed),
        other => Err(DomainError::Storage(format!(
            "triage_status desconocido: {other}"
        ))),
    }
}

fn reminder_source_to_str(source: EventReminderSource) -> &'static str {
    match source {
        EventReminderSource::Agenda => "agenda",
        EventReminderSource::External => "external",
    }
}

fn str_to_reminder_source(raw: &str) -> Result<EventReminderSource, DomainError> {
    match raw {
        "agenda" => Ok(EventReminderSource::Agenda),
        "external" => Ok(EventReminderSource::External),
        other => Err(DomainError::Storage(format!(
            "event_source desconocido: {other}"
        ))),
    }
}

fn map_agenda_item_row(row: &SqliteRow) -> Result<AgendaItem, DomainError> {
    let id_raw: String = row.get("id");
    let kind_raw: String = row.get("kind");
    let status_raw: String = row.get("triage_status");
    let task_raw: Option<String> = row.get("promoted_task_id");
    let event_raw: Option<String> = row.get("promoted_event_id");
    let source_plan_raw: Option<String> = row.get("source_plan_id");

    Ok(AgendaItem {
        id: AgendaItemId(parse_uuid(&id_raw)?),
        agenda_date: row.get("agenda_date"),
        raw_text: row.get("raw_text"),
        notes: row.get("notes"),
        kind: str_to_agenda_kind(&kind_raw)?,
        triage_status: str_to_triage_status(&status_raw)?,
        promoted_task_id: task_raw.as_deref().map(parse_uuid).transpose()?.map(TaskId),
        promoted_event_id: event_raw
            .as_deref()
            .map(parse_uuid)
            .transpose()?
            .map(AgendaEventId),
        source_plan_id: source_plan_raw
            .as_deref()
            .map(parse_uuid)
            .transpose()?
            .map(PlanImportId),
        external_key: row.get("external_key"),
        captured_at_ms: row.get("captured_at_ms"),
        updated_at_ms: row.get("updated_at_ms"),
        deleted_at_ms: row.get("deleted_at_ms"),
    })
}

pub(super) fn map_agenda_event_row(row: &SqliteRow) -> Result<AgendaEvent, DomainError> {
    let id_raw: String = row.get("id");
    let cat_raw: Option<String> = row.get("category_id");
    let task_raw: Option<String> = row.get("linked_task_id");
    let all_day_int: i64 = row.get("all_day");
    let offsets_raw: Option<String> = row.get("reminder_offsets_json");
    let source_plan_raw: Option<String> = row.get("source_plan_id");
    let reminder_offsets_mins = offsets_raw
        .as_deref()
        .map(|s| serde_json::from_str::<Vec<u16>>(s).map_err(storage_err))
        .transpose()?;

    Ok(AgendaEvent {
        id: AgendaEventId(parse_uuid(&id_raw)?),
        title: row.get("title"),
        description: row.get("description"),
        location: row.get("location"),
        meeting_url: row.get("meeting_url"),
        category_id: cat_raw
            .as_deref()
            .map(parse_uuid)
            .transpose()?
            .map(CategoryId),
        linked_task_id: task_raw.as_deref().map(parse_uuid).transpose()?.map(TaskId),
        starts_at_ms: row.get("starts_at_ms"),
        ends_at_ms: row.get("ends_at_ms"),
        all_day: all_day_int != 0,
        color_hex: row.get("color_hex"),
        reminder_offsets_mins,
        source_plan_id: source_plan_raw
            .as_deref()
            .map(parse_uuid)
            .transpose()?
            .map(PlanImportId),
        external_key: row.get("external_key"),
        created_at_ms: row.get("created_at_ms"),
        updated_at_ms: row.get("updated_at_ms"),
        deleted_at_ms: row.get("deleted_at_ms"),
    })
}

fn map_reminder_delivery_row(row: &SqliteRow) -> Result<EventReminderDelivery, DomainError> {
    let source_raw: String = row.get("event_source");
    let offset_raw: i64 = row.get("offset_mins");
    Ok(EventReminderDelivery {
        event_source: str_to_reminder_source(&source_raw)?,
        event_key: row.get("event_key"),
        offset_mins: u16::try_from(offset_raw).map_err(storage_err)?,
        scheduled_for_ms: row.get("scheduled_for_ms"),
        delivered_at_ms: row.get("delivered_at_ms"),
        snoozed_until_ms: row.get("snoozed_until_ms"),
        dismissed_at_ms: row.get("dismissed_at_ms"),
    })
}

pub(super) async fn upsert_agenda_item_in_tx(
    tx: &mut Transaction<'_, Sqlite>,
    item: &AgendaItem,
) -> Result<(), DomainError> {
    let id_str = item.id.0.to_string();

    sqlx::query(
        r#"
        INSERT INTO agenda_items (
            id, agenda_date, raw_text, notes, kind, triage_status,
            promoted_task_id, promoted_event_id, source_plan_id, external_key,
            captured_at_ms, updated_at_ms, deleted_at_ms
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        ON CONFLICT(id) DO UPDATE SET
            agenda_date = excluded.agenda_date,
            raw_text = excluded.raw_text,
            notes = excluded.notes,
            kind = excluded.kind,
            triage_status = excluded.triage_status,
            promoted_task_id = excluded.promoted_task_id,
            promoted_event_id = excluded.promoted_event_id,
            source_plan_id = excluded.source_plan_id,
            external_key = excluded.external_key,
            updated_at_ms = excluded.updated_at_ms,
            deleted_at_ms = excluded.deleted_at_ms
        "#,
    )
    .bind(&id_str)
    .bind(&item.agenda_date)
    .bind(&item.raw_text)
    .bind(&item.notes)
    .bind(agenda_kind_to_str(item.kind))
    .bind(triage_status_to_str(item.triage_status))
    .bind(item.promoted_task_id.map(|t| t.0.to_string()))
    .bind(item.promoted_event_id.map(|e| e.0.to_string()))
    .bind(item.source_plan_id.map(|p| p.0.to_string()))
    .bind(&item.external_key)
    .bind(item.captured_at_ms)
    .bind(item.updated_at_ms)
    .bind(item.deleted_at_ms)
    .execute(&mut **tx)
    .await
    .map_err(storage_err)?;

    enqueue_outbox(
        tx,
        SyncEntityType::AgendaItem,
        &id_str,
        SyncOpKind::Upsert,
        item,
        item.updated_at_ms,
    )
    .await
}

pub(super) async fn upsert_agenda_event_in_tx(
    tx: &mut Transaction<'_, Sqlite>,
    event: &AgendaEvent,
) -> Result<(), DomainError> {
    let id_str = event.id.0.to_string();
    let offsets_json = event
        .reminder_offsets_mins
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(storage_err)?;

    sqlx::query(
        r#"
        INSERT INTO agenda_events (
            id, title, description, location, meeting_url, category_id, linked_task_id,
            starts_at_ms, ends_at_ms, all_day, color_hex, reminder_offsets_json,
            source_plan_id, external_key, created_at_ms, updated_at_ms, deleted_at_ms
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        ON CONFLICT(id) DO UPDATE SET
            title = excluded.title,
            description = excluded.description,
            location = excluded.location,
            meeting_url = excluded.meeting_url,
            category_id = excluded.category_id,
            linked_task_id = excluded.linked_task_id,
            starts_at_ms = excluded.starts_at_ms,
            ends_at_ms = excluded.ends_at_ms,
            all_day = excluded.all_day,
            color_hex = excluded.color_hex,
            reminder_offsets_json = excluded.reminder_offsets_json,
            source_plan_id = excluded.source_plan_id,
            external_key = excluded.external_key,
            updated_at_ms = excluded.updated_at_ms,
            deleted_at_ms = excluded.deleted_at_ms
        "#,
    )
    .bind(&id_str)
    .bind(&event.title)
    .bind(&event.description)
    .bind(&event.location)
    .bind(&event.meeting_url)
    .bind(event.category_id.map(|c| c.0.to_string()))
    .bind(event.linked_task_id.map(|t| t.0.to_string()))
    .bind(event.starts_at_ms)
    .bind(event.ends_at_ms)
    .bind(i64::from(event.all_day))
    .bind(&event.color_hex)
    .bind(&offsets_json)
    .bind(event.source_plan_id.map(|p| p.0.to_string()))
    .bind(&event.external_key)
    .bind(event.created_at_ms)
    .bind(event.updated_at_ms)
    .bind(event.deleted_at_ms)
    .execute(&mut **tx)
    .await
    .map_err(storage_err)?;

    enqueue_outbox(
        tx,
        SyncEntityType::AgendaEvent,
        &id_str,
        SyncOpKind::Upsert,
        event,
        event.updated_at_ms,
    )
    .await?;

    // Si el evento se reprogramó a otro horario, invalidar avisos previos para permitir nuevas alertas
    sqlx::query(
        r#"
        DELETE FROM event_reminder_deliveries
        WHERE event_source = 'agenda'
          AND event_key = ?
          AND scheduled_for_ms != ?
        "#,
    )
    .bind(&id_str)
    .bind(event.starts_at_ms)
    .execute(&mut **tx)
    .await
    .map_err(storage_err)?;

    Ok(())
}

impl AgendaRepository for SqliteStorage {
    fn list_items_for_date_with_carryover(
        &self,
        agenda_date: &str,
    ) -> BoxFuture<'_, Result<Vec<AgendaItem>, DomainError>> {
        let agenda_date = agenda_date.to_string();
        Box::pin(async move {
            let rows = sqlx::query(
                r#"
                SELECT id, agenda_date, raw_text, notes, kind, triage_status,
                       promoted_task_id, promoted_event_id, source_plan_id, external_key,
                       captured_at_ms, updated_at_ms, deleted_at_ms
                FROM agenda_items
                WHERE deleted_at_ms IS NULL
                  AND (agenda_date = ? OR (agenda_date < ? AND triage_status = 'pending'))
                ORDER BY CASE WHEN triage_status = 'pending' THEN 0 ELSE 1 END,
                         agenda_date ASC,
                         captured_at_ms ASC
                "#,
            )
            .bind(&agenda_date)
            .bind(&agenda_date)
            .fetch_all(&self.pool)
            .await
            .map_err(storage_err)?;

            rows.iter().map(map_agenda_item_row).collect()
        })
    }

    fn find_item_by_id(
        &self,
        id: AgendaItemId,
    ) -> BoxFuture<'_, Result<Option<AgendaItem>, DomainError>> {
        Box::pin(async move {
            let row = sqlx::query(
                r#"
                SELECT id, agenda_date, raw_text, notes, kind, triage_status,
                       promoted_task_id, promoted_event_id, source_plan_id, external_key,
                       captured_at_ms, updated_at_ms, deleted_at_ms
                FROM agenda_items
                WHERE id = ? AND deleted_at_ms IS NULL
                "#,
            )
            .bind(id.0.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(storage_err)?;

            row.as_ref().map(map_agenda_item_row).transpose()
        })
    }

    fn upsert_item(&self, item: &AgendaItem) -> BoxFuture<'_, Result<(), DomainError>> {
        let item = item.clone();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            upsert_agenda_item_in_tx(&mut tx, &item).await?;
            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn soft_delete_item(
        &self,
        id: AgendaItemId,
        deleted_at_ms: i64,
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let id_str = id.0.to_string();

            let result = sqlx::query(
                r#"
                UPDATE agenda_items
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
                    entity: "agenda_item",
                    id: id_str,
                });
            }

            enqueue_outbox(
                &mut tx,
                SyncEntityType::AgendaItem,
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

    fn promote_item_to_task(
        &self,
        item: &AgendaItem,
        task: &Task,
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        let item = item.clone();
        let task = task.clone();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            upsert_task_in_tx(&mut tx, &task).await?;
            upsert_agenda_item_in_tx(&mut tx, &item).await?;
            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn promote_item_to_event(
        &self,
        item: &AgendaItem,
        event: &AgendaEvent,
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        let item = item.clone();
        let event = event.clone();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            upsert_agenda_event_in_tx(&mut tx, &event).await?;
            upsert_agenda_item_in_tx(&mut tx, &item).await?;
            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn list_events_in_range(
        &self,
        start_ms: i64,
        end_ms: i64,
    ) -> BoxFuture<'_, Result<Vec<AgendaEvent>, DomainError>> {
        Box::pin(async move {
            let rows = sqlx::query(
                r#"
                SELECT id, title, description, location, meeting_url, category_id, linked_task_id,
                       starts_at_ms, ends_at_ms, all_day, color_hex, reminder_offsets_json,
                       source_plan_id, external_key, created_at_ms, updated_at_ms, deleted_at_ms
                FROM agenda_events
                WHERE deleted_at_ms IS NULL
                  AND ends_at_ms > ?
                  AND starts_at_ms < ?
                ORDER BY all_day DESC, starts_at_ms ASC
                "#,
            )
            .bind(start_ms)
            .bind(end_ms)
            .fetch_all(&self.pool)
            .await
            .map_err(storage_err)?;

            rows.iter().map(map_agenda_event_row).collect()
        })
    }

    fn find_event_by_id(
        &self,
        id: AgendaEventId,
    ) -> BoxFuture<'_, Result<Option<AgendaEvent>, DomainError>> {
        Box::pin(async move {
            let row = sqlx::query(
                r#"
                SELECT id, title, description, location, meeting_url, category_id, linked_task_id,
                       starts_at_ms, ends_at_ms, all_day, color_hex, reminder_offsets_json,
                       source_plan_id, external_key, created_at_ms, updated_at_ms, deleted_at_ms
                FROM agenda_events
                WHERE id = ? AND deleted_at_ms IS NULL
                "#,
            )
            .bind(id.0.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(storage_err)?;

            row.as_ref().map(map_agenda_event_row).transpose()
        })
    }

    fn upsert_event(&self, event: &AgendaEvent) -> BoxFuture<'_, Result<(), DomainError>> {
        let event = event.clone();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            upsert_agenda_event_in_tx(&mut tx, &event).await?;
            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn soft_delete_event(
        &self,
        id: AgendaEventId,
        deleted_at_ms: i64,
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let id_str = id.0.to_string();

            let result = sqlx::query(
                r#"
                UPDATE agenda_events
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
                    entity: "agenda_event",
                    id: id_str,
                });
            }

            enqueue_outbox(
                &mut tx,
                SyncEntityType::AgendaEvent,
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

    fn restore_event(
        &self,
        id: AgendaEventId,
        restored_at_ms: i64,
    ) -> BoxFuture<'_, Result<AgendaEvent, DomainError>> {
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let id_str = id.0.to_string();

            let result = sqlx::query(
                r#"
                UPDATE agenda_events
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
                    entity: "agenda_event",
                    id: id_str,
                });
            }

            let row = sqlx::query(
                r#"
                SELECT id, title, description, location, meeting_url, category_id, linked_task_id,
                       starts_at_ms, ends_at_ms, all_day, color_hex, reminder_offsets_json,
                       source_plan_id, external_key, created_at_ms, updated_at_ms, deleted_at_ms
                FROM agenda_events
                WHERE id = ?
                "#,
            )
            .bind(&id_str)
            .fetch_one(&mut *tx)
            .await
            .map_err(storage_err)?;

            let restored = map_agenda_event_row(&row)?;

            enqueue_outbox(
                &mut tx,
                SyncEntityType::AgendaEvent,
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

    fn find_reminder_delivery(
        &self,
        source: EventReminderSource,
        event_key: &str,
        offset_mins: u16,
        scheduled_for_ms: i64,
    ) -> BoxFuture<'_, Result<Option<EventReminderDelivery>, DomainError>> {
        let event_key = event_key.to_string();
        Box::pin(async move {
            let row = sqlx::query(
                r#"
                SELECT event_source, event_key, offset_mins, scheduled_for_ms,
                       delivered_at_ms, snoozed_until_ms, dismissed_at_ms
                FROM event_reminder_deliveries
                WHERE event_source = ?
                  AND event_key = ?
                  AND offset_mins = ?
                  AND scheduled_for_ms = ?
                "#,
            )
            .bind(reminder_source_to_str(source))
            .bind(&event_key)
            .bind(i64::from(offset_mins))
            .bind(scheduled_for_ms)
            .fetch_optional(&self.pool)
            .await
            .map_err(storage_err)?;

            row.as_ref().map(map_reminder_delivery_row).transpose()
        })
    }

    fn upsert_reminder_delivery(
        &self,
        delivery: &EventReminderDelivery,
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        let delivery = delivery.clone();
        Box::pin(async move {
            sqlx::query(
                r#"
                INSERT INTO event_reminder_deliveries (
                    event_source, event_key, offset_mins, scheduled_for_ms,
                    delivered_at_ms, snoozed_until_ms, dismissed_at_ms
                )
                VALUES (?, ?, ?, ?, ?, ?, ?)
                ON CONFLICT(event_source, event_key, offset_mins, scheduled_for_ms) DO UPDATE SET
                    delivered_at_ms = excluded.delivered_at_ms,
                    snoozed_until_ms = excluded.snoozed_until_ms,
                    dismissed_at_ms = excluded.dismissed_at_ms
                "#,
            )
            .bind(reminder_source_to_str(delivery.event_source))
            .bind(&delivery.event_key)
            .bind(i64::from(delivery.offset_mins))
            .bind(delivery.scheduled_for_ms)
            .bind(delivery.delivered_at_ms)
            .bind(delivery.snoozed_until_ms)
            .bind(delivery.dismissed_at_ms)
            .execute(&self.pool)
            .await
            .map_err(storage_err)?;
            Ok(())
        })
    }
}
