use pomodorum_domain::{
    AgendaEvent, BoxFuture, DomainError, PlanImportBatch, PlanImportId, PlanImportRecord,
    PlanImportRepository, PlanImportSummary, PlanTemplate, PlanTemplateId, Task,
};
use pomodorum_sync_protocol::{SyncEntityType, SyncOpKind};
use serde_json::json;
use sqlx::{sqlite::SqliteRow, Row};

use super::agenda::{map_agenda_event_row, upsert_agenda_event_in_tx, upsert_agenda_item_in_tx};
use super::categories::upsert_category_in_tx;
use super::helpers::{parse_uuid, storage_err};
use super::tasks::{map_task_row, upsert_task_in_tx};
use crate::outbox::enqueue_outbox;
use crate::SqliteStorage;

fn map_plan_import_row(row: &SqliteRow) -> Result<PlanImportRecord, DomainError> {
    let id_raw: String = row.get("id");
    let summary_raw: String = row.get("summary_json");
    let summary: PlanImportSummary = serde_json::from_str(&summary_raw).map_err(storage_err)?;
    Ok(PlanImportRecord {
        id: PlanImportId(parse_uuid(&id_raw)?),
        plan_key: row.get("plan_key"),
        title: row.get("title"),
        anchor_date: row.get("anchor_date"),
        summary,
        imported_at_ms: row.get("imported_at_ms"),
        undone_at_ms: row.get("undone_at_ms"),
    })
}

fn map_plan_template_row(row: &SqliteRow) -> Result<PlanTemplate, DomainError> {
    let id_raw: String = row.get("id");
    Ok(PlanTemplate {
        id: PlanTemplateId(parse_uuid(&id_raw)?),
        name: row.get("name"),
        description: row.get("description"),
        ppf_json: row.get("ppf_json"),
        created_at_ms: row.get("created_at_ms"),
        updated_at_ms: row.get("updated_at_ms"),
        deleted_at_ms: row.get("deleted_at_ms"),
    })
}

impl PlanImportRepository for SqliteStorage {
    fn execute_import_batch(
        &self,
        batch: &PlanImportBatch,
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        let batch = batch.clone();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let summary_json = serde_json::to_string(&batch.record.summary).map_err(storage_err)?;

            sqlx::query(
                r#"
                INSERT INTO plan_imports (
                    id, plan_key, title, anchor_date, summary_json, imported_at_ms, undone_at_ms
                )
                VALUES (?, ?, ?, ?, ?, ?, ?)
                "#,
            )
            .bind(batch.record.id.0.to_string())
            .bind(&batch.record.plan_key)
            .bind(&batch.record.title)
            .bind(&batch.record.anchor_date)
            .bind(&summary_json)
            .bind(batch.record.imported_at_ms)
            .bind(batch.record.undone_at_ms)
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;

            let pi_id = batch.record.id.0.to_string();
            let pi_ts = batch
                .record
                .undone_at_ms
                .unwrap_or(batch.record.imported_at_ms);
            enqueue_outbox(
                &mut tx,
                SyncEntityType::PlanImport,
                &pi_id,
                SyncOpKind::Upsert,
                &json!({
                    "id": pi_id,
                    "plan_key": batch.record.plan_key,
                    "title": batch.record.title,
                    "anchor_date": batch.record.anchor_date,
                    "summary_json": summary_json,
                    "imported_at_ms": batch.record.imported_at_ms,
                    "undone_at_ms": batch.record.undone_at_ms,
                }),
                pi_ts,
            )
            .await?;

            for cat in &batch.categories {
                upsert_category_in_tx(&mut tx, cat).await?;
            }
            for task in &batch.tasks {
                upsert_task_in_tx(&mut tx, task).await?;
            }
            for item in &batch.agenda_items {
                upsert_agenda_item_in_tx(&mut tx, item).await?;
            }
            for event in &batch.events {
                upsert_agenda_event_in_tx(&mut tx, event).await?;
            }

            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn list_imports(
        &self,
        limit: u32,
    ) -> BoxFuture<'_, Result<Vec<PlanImportRecord>, DomainError>> {
        Box::pin(async move {
            let rows = sqlx::query(
                r#"
                SELECT id, plan_key, title, anchor_date, summary_json, imported_at_ms, undone_at_ms
                FROM plan_imports
                ORDER BY imported_at_ms DESC
                LIMIT ?
                "#,
            )
            .bind(i64::from(limit))
            .fetch_all(&self.pool)
            .await
            .map_err(storage_err)?;

            rows.iter().map(map_plan_import_row).collect()
        })
    }

    fn find_import_by_id(
        &self,
        id: PlanImportId,
    ) -> BoxFuture<'_, Result<Option<PlanImportRecord>, DomainError>> {
        Box::pin(async move {
            let row = sqlx::query(
                r#"
                SELECT id, plan_key, title, anchor_date, summary_json, imported_at_ms, undone_at_ms
                FROM plan_imports
                WHERE id = ?
                "#,
            )
            .bind(id.0.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(storage_err)?;

            row.as_ref().map(map_plan_import_row).transpose()
        })
    }

    fn undo_import_batch(
        &self,
        id: PlanImportId,
        undone_at_ms: i64,
    ) -> BoxFuture<'_, Result<PlanImportRecord, DomainError>> {
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let id_str = id.0.to_string();

            let row = sqlx::query(
                r#"
                SELECT id, plan_key, title, anchor_date, summary_json, imported_at_ms, undone_at_ms
                FROM plan_imports
                WHERE id = ?
                "#,
            )
            .bind(&id_str)
            .fetch_optional(&mut *tx)
            .await
            .map_err(storage_err)?
            .ok_or_else(|| DomainError::NotFound {
                entity: "plan_import",
                id: id_str.clone(),
            })?;

            let mut record = map_plan_import_row(&row)?;
            if record.undone_at_ms.is_some() {
                return Err(DomainError::PlanAlreadyUndone(id_str));
            }

            let task_rows = sqlx::query(
                "SELECT id FROM tasks WHERE source_plan_id = ? AND deleted_at_ms IS NULL",
            )
            .bind(&id_str)
            .fetch_all(&mut *tx)
            .await
            .map_err(storage_err)?;
            for trow in &task_rows {
                let tid: String = trow.get("id");
                sqlx::query("UPDATE tasks SET deleted_at_ms = ?, updated_at_ms = ? WHERE id = ?")
                    .bind(undone_at_ms)
                    .bind(undone_at_ms)
                    .bind(&tid)
                    .execute(&mut *tx)
                    .await
                    .map_err(storage_err)?;
                enqueue_outbox(
                    &mut tx,
                    SyncEntityType::Task,
                    &tid,
                    SyncOpKind::Delete,
                    &json!({ "id": tid, "deleted_at_ms": undone_at_ms }),
                    undone_at_ms,
                )
                .await?;
            }

            let item_rows = sqlx::query(
                "SELECT id FROM agenda_items WHERE source_plan_id = ? AND deleted_at_ms IS NULL",
            )
            .bind(&id_str)
            .fetch_all(&mut *tx)
            .await
            .map_err(storage_err)?;
            for irow in &item_rows {
                let iid: String = irow.get("id");
                sqlx::query(
                    "UPDATE agenda_items SET deleted_at_ms = ?, updated_at_ms = ? WHERE id = ?",
                )
                .bind(undone_at_ms)
                .bind(undone_at_ms)
                .bind(&iid)
                .execute(&mut *tx)
                .await
                .map_err(storage_err)?;
                enqueue_outbox(
                    &mut tx,
                    SyncEntityType::AgendaItem,
                    &iid,
                    SyncOpKind::Delete,
                    &json!({ "id": iid, "deleted_at_ms": undone_at_ms }),
                    undone_at_ms,
                )
                .await?;
            }

            let event_rows = sqlx::query(
                "SELECT id FROM agenda_events WHERE source_plan_id = ? AND deleted_at_ms IS NULL",
            )
            .bind(&id_str)
            .fetch_all(&mut *tx)
            .await
            .map_err(storage_err)?;
            for erow in &event_rows {
                let eid: String = erow.get("id");
                sqlx::query(
                    "UPDATE agenda_events SET deleted_at_ms = ?, updated_at_ms = ? WHERE id = ?",
                )
                .bind(undone_at_ms)
                .bind(undone_at_ms)
                .bind(&eid)
                .execute(&mut *tx)
                .await
                .map_err(storage_err)?;
                enqueue_outbox(
                    &mut tx,
                    SyncEntityType::AgendaEvent,
                    &eid,
                    SyncOpKind::Delete,
                    &json!({ "id": eid, "deleted_at_ms": undone_at_ms }),
                    undone_at_ms,
                )
                .await?;
            }

            sqlx::query("UPDATE plan_imports SET undone_at_ms = ? WHERE id = ?")
                .bind(undone_at_ms)
                .bind(&id_str)
                .execute(&mut *tx)
                .await
                .map_err(storage_err)?;

            record.undone_at_ms = Some(undone_at_ms);
            let summary_json = serde_json::to_string(&record.summary).map_err(storage_err)?;
            enqueue_outbox(
                &mut tx,
                SyncEntityType::PlanImport,
                &id_str,
                SyncOpKind::Upsert,
                &json!({
                    "id": id_str,
                    "plan_key": record.plan_key,
                    "title": record.title,
                    "anchor_date": record.anchor_date,
                    "summary_json": summary_json,
                    "imported_at_ms": record.imported_at_ms,
                    "undone_at_ms": record.undone_at_ms,
                }),
                undone_at_ms,
            )
            .await?;
            tx.commit().await.map_err(storage_err)?;
            Ok(record)
        })
    }

    fn find_task_by_external_key(
        &self,
        external_key: &str,
    ) -> BoxFuture<'_, Result<Option<Task>, DomainError>> {
        let external_key = external_key.to_string();
        Box::pin(async move {
            let row = sqlx::query(
                r#"
                SELECT id, title, description, category_id, status, priority,
                       estimated_mins, due_at_ms, pinned_for_date, recurrence_rule_json,
                       source_plan_id, external_key, sort_order, completed_at_ms,
                       created_at_ms, updated_at_ms, deleted_at_ms
                FROM tasks
                WHERE external_key = ? AND deleted_at_ms IS NULL
                ORDER BY updated_at_ms DESC
                LIMIT 1
                "#,
            )
            .bind(&external_key)
            .fetch_optional(&self.pool)
            .await
            .map_err(storage_err)?;

            row.as_ref().map(map_task_row).transpose()
        })
    }

    fn find_event_by_external_key(
        &self,
        external_key: &str,
    ) -> BoxFuture<'_, Result<Option<AgendaEvent>, DomainError>> {
        let external_key = external_key.to_string();
        Box::pin(async move {
            let row = sqlx::query(
                r#"
                SELECT id, title, description, location, meeting_url, category_id, linked_task_id,
                       starts_at_ms, ends_at_ms, all_day, color_hex, reminder_offsets_json,
                       source_plan_id, external_key, created_at_ms, updated_at_ms, deleted_at_ms
                FROM agenda_events
                WHERE external_key = ? AND deleted_at_ms IS NULL
                ORDER BY updated_at_ms DESC
                LIMIT 1
                "#,
            )
            .bind(&external_key)
            .fetch_optional(&self.pool)
            .await
            .map_err(storage_err)?;

            row.as_ref().map(map_agenda_event_row).transpose()
        })
    }

    fn list_templates(&self) -> BoxFuture<'_, Result<Vec<PlanTemplate>, DomainError>> {
        Box::pin(async move {
            let rows = sqlx::query(
                r#"
                SELECT id, name, description, ppf_json, created_at_ms, updated_at_ms, deleted_at_ms
                FROM plan_templates
                WHERE deleted_at_ms IS NULL
                ORDER BY updated_at_ms DESC, name ASC
                "#,
            )
            .fetch_all(&self.pool)
            .await
            .map_err(storage_err)?;

            rows.iter().map(map_plan_template_row).collect()
        })
    }

    fn find_template_by_id(
        &self,
        id: PlanTemplateId,
    ) -> BoxFuture<'_, Result<Option<PlanTemplate>, DomainError>> {
        Box::pin(async move {
            let row = sqlx::query(
                r#"
                SELECT id, name, description, ppf_json, created_at_ms, updated_at_ms, deleted_at_ms
                FROM plan_templates
                WHERE id = ? AND deleted_at_ms IS NULL
                "#,
            )
            .bind(id.0.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(storage_err)?;

            row.as_ref().map(map_plan_template_row).transpose()
        })
    }

    fn upsert_template(&self, template: &PlanTemplate) -> BoxFuture<'_, Result<(), DomainError>> {
        let template = template.clone();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let id_str = template.id.0.to_string();

            sqlx::query(
                r#"
                INSERT INTO plan_templates (
                    id, name, description, ppf_json, created_at_ms, updated_at_ms, deleted_at_ms
                )
                VALUES (?, ?, ?, ?, ?, ?, ?)
                ON CONFLICT(id) DO UPDATE SET
                    name = excluded.name,
                    description = excluded.description,
                    ppf_json = excluded.ppf_json,
                    updated_at_ms = excluded.updated_at_ms,
                    deleted_at_ms = excluded.deleted_at_ms
                "#,
            )
            .bind(&id_str)
            .bind(&template.name)
            .bind(&template.description)
            .bind(&template.ppf_json)
            .bind(template.created_at_ms)
            .bind(template.updated_at_ms)
            .bind(template.deleted_at_ms)
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;

            enqueue_outbox(
                &mut tx,
                SyncEntityType::PlanTemplate,
                &id_str,
                SyncOpKind::Upsert,
                &template,
                template.updated_at_ms,
            )
            .await?;

            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn soft_delete_template(
        &self,
        id: PlanTemplateId,
        deleted_at_ms: i64,
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let id_str = id.0.to_string();

            let result = sqlx::query(
                r#"
                UPDATE plan_templates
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
                    entity: "plan_template",
                    id: id_str,
                });
            }

            enqueue_outbox(
                &mut tx,
                SyncEntityType::PlanTemplate,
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
}
