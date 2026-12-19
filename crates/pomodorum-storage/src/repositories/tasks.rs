use pomodorum_domain::{
    BoxFuture, CategoryId, DomainError, PlanImportId, RecurrenceRule, Task, TaskId, TaskPriority,
    TaskRepository, TaskStatus, TaskWithStats,
};
use pomodorum_sync_protocol::{SyncEntityType, SyncOpKind};
use serde_json::json;
use sqlx::{sqlite::SqliteRow, Row, Sqlite, Transaction};

use super::helpers::{parse_uuid, storage_err};
use crate::outbox::enqueue_outbox;
use crate::SqliteStorage;

fn task_status_to_str(status: TaskStatus) -> &'static str {
    match status {
        TaskStatus::Todo => "todo",
        TaskStatus::InProgress => "in_progress",
        TaskStatus::Done => "done",
        TaskStatus::Archived => "archived",
    }
}

pub(super) fn str_to_task_status(raw: &str) -> Result<TaskStatus, DomainError> {
    match raw {
        "todo" => Ok(TaskStatus::Todo),
        "in_progress" => Ok(TaskStatus::InProgress),
        "done" => Ok(TaskStatus::Done),
        "archived" => Ok(TaskStatus::Archived),
        other => Err(DomainError::Storage(format!(
            "task status desconocido: {other}"
        ))),
    }
}

fn task_priority_to_str(priority: TaskPriority) -> &'static str {
    match priority {
        TaskPriority::Low => "low",
        TaskPriority::Medium => "medium",
        TaskPriority::High => "high",
    }
}

pub(super) fn str_to_task_priority(raw: &str) -> Result<TaskPriority, DomainError> {
    match raw {
        "low" => Ok(TaskPriority::Low),
        "medium" => Ok(TaskPriority::Medium),
        "high" => Ok(TaskPriority::High),
        other => Err(DomainError::Storage(format!(
            "task priority desconocida: {other}"
        ))),
    }
}

pub(super) fn map_task_row(row: &SqliteRow) -> Result<Task, DomainError> {
    let id_raw: String = row.get("id");
    let cat_raw: Option<String> = row.get("category_id");
    let status_raw: String = row.get("status");
    let priority_raw: String = row.get("priority");
    let est_raw: Option<i64> = row.get("estimated_mins");
    let recurrence_raw: Option<String> = row.get("recurrence_rule_json");
    let source_plan_raw: Option<String> = row.get("source_plan_id");

    let category_id = match cat_raw {
        Some(raw) => Some(CategoryId(parse_uuid(&raw)?)),
        None => None,
    };
    let estimated_mins = est_raw
        .map(u32::try_from)
        .transpose()
        .map_err(storage_err)?;
    let recurrence_rule = recurrence_raw
        .as_deref()
        .map(|s| serde_json::from_str::<RecurrenceRule>(s).map_err(storage_err))
        .transpose()?;
    let source_plan_id = source_plan_raw
        .as_deref()
        .map(parse_uuid)
        .transpose()?
        .map(PlanImportId);

    Ok(Task {
        id: TaskId(parse_uuid(&id_raw)?),
        title: row.get("title"),
        description: row.get("description"),
        category_id,
        status: str_to_task_status(&status_raw)?,
        priority: str_to_task_priority(&priority_raw)?,
        estimated_mins,
        due_at_ms: row.get("due_at_ms"),
        pinned_for_date: row.get("pinned_for_date"),
        recurrence_rule,
        source_plan_id,
        external_key: row.get("external_key"),
        sort_order: row.get("sort_order"),
        completed_at_ms: row.get("completed_at_ms"),
        created_at_ms: row.get("created_at_ms"),
        updated_at_ms: row.get("updated_at_ms"),
        deleted_at_ms: row.get("deleted_at_ms"),
    })
}

pub(super) async fn upsert_task_in_tx(
    tx: &mut Transaction<'_, Sqlite>,
    task: &Task,
) -> Result<(), DomainError> {
    let id_str = task.id.0.to_string();
    let recurrence_json = task
        .recurrence_rule
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(storage_err)?;

    sqlx::query(
        r#"
        INSERT INTO tasks (
            id, title, description, category_id, status, priority,
            estimated_mins, due_at_ms, pinned_for_date, recurrence_rule_json,
            source_plan_id, external_key, sort_order, completed_at_ms,
            created_at_ms, updated_at_ms, deleted_at_ms
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        ON CONFLICT(id) DO UPDATE SET
            title = excluded.title,
            description = excluded.description,
            category_id = excluded.category_id,
            status = excluded.status,
            priority = excluded.priority,
            estimated_mins = excluded.estimated_mins,
            due_at_ms = excluded.due_at_ms,
            pinned_for_date = excluded.pinned_for_date,
            recurrence_rule_json = excluded.recurrence_rule_json,
            source_plan_id = excluded.source_plan_id,
            external_key = excluded.external_key,
            sort_order = excluded.sort_order,
            completed_at_ms = excluded.completed_at_ms,
            updated_at_ms = excluded.updated_at_ms,
            deleted_at_ms = excluded.deleted_at_ms
        "#,
    )
    .bind(&id_str)
    .bind(&task.title)
    .bind(&task.description)
    .bind(task.category_id.map(|c| c.0.to_string()))
    .bind(task_status_to_str(task.status))
    .bind(task_priority_to_str(task.priority))
    .bind(task.estimated_mins.map(i64::from))
    .bind(task.due_at_ms)
    .bind(&task.pinned_for_date)
    .bind(&recurrence_json)
    .bind(task.source_plan_id.map(|p| p.0.to_string()))
    .bind(&task.external_key)
    .bind(task.sort_order)
    .bind(task.completed_at_ms)
    .bind(task.created_at_ms)
    .bind(task.updated_at_ms)
    .bind(task.deleted_at_ms)
    .execute(&mut **tx)
    .await
    .map_err(storage_err)?;

    enqueue_outbox(
        tx,
        SyncEntityType::Task,
        &id_str,
        SyncOpKind::Upsert,
        task,
        task.updated_at_ms,
    )
    .await
}

impl TaskRepository for SqliteStorage {
    fn list_all(&self) -> BoxFuture<'_, Result<Vec<Task>, DomainError>> {
        Box::pin(async move {
            let rows = sqlx::query(
                r#"
                SELECT id, title, description, category_id, status, priority,
                       estimated_mins, due_at_ms, pinned_for_date, recurrence_rule_json,
                       source_plan_id, external_key, sort_order, completed_at_ms,
                       created_at_ms, updated_at_ms, deleted_at_ms
                FROM tasks
                WHERE deleted_at_ms IS NULL
                ORDER BY CASE status
                    WHEN 'in_progress' THEN 0
                    WHEN 'todo' THEN 1
                    WHEN 'done' THEN 2
                    ELSE 3
                END, sort_order ASC, created_at_ms DESC
                "#,
            )
            .fetch_all(&self.pool)
            .await
            .map_err(storage_err)?;

            rows.iter().map(map_task_row).collect()
        })
    }

    fn list_with_stats(&self) -> BoxFuture<'_, Result<Vec<TaskWithStats>, DomainError>> {
        Box::pin(async move {
            let rows = sqlx::query(
                r#"
                SELECT t.id, t.title, t.description, t.category_id, t.status, t.priority,
                       t.estimated_mins, t.due_at_ms, t.pinned_for_date, t.recurrence_rule_json,
                       t.source_plan_id, t.external_key, t.sort_order, t.completed_at_ms,
                       t.created_at_ms, t.updated_at_ms, t.deleted_at_ms,
                       c.name AS category_name, c.color_hex AS category_color_hex,
                       COALESCE(SUM(CASE WHEN s.id IS NOT NULL THEN s.actual_duration_ms ELSE 0 END), 0) AS actual_focus_ms,
                       COUNT(s.id) AS session_count
                FROM tasks t
                LEFT JOIN categories c ON c.id = t.category_id
                LEFT JOIN sessions s
                    ON s.task_id = t.id
                    AND s.deleted_at_ms IS NULL
                    AND s.kind = 'focus'
                    AND s.status = 'completed'
                WHERE t.deleted_at_ms IS NULL
                GROUP BY t.id
                ORDER BY CASE t.status
                    WHEN 'in_progress' THEN 0
                    WHEN 'todo' THEN 1
                    WHEN 'done' THEN 2
                    ELSE 3
                END, t.sort_order ASC, t.created_at_ms DESC
                "#,
            )
            .fetch_all(&self.pool)
            .await
            .map_err(storage_err)?;

            let mut out = Vec::with_capacity(rows.len());
            for row in &rows {
                out.push(TaskWithStats {
                    task: map_task_row(row)?,
                    category_name: row.get("category_name"),
                    category_color_hex: row.get("category_color_hex"),
                    actual_focus_ms: u64::try_from(row.get::<i64, _>("actual_focus_ms"))
                        .map_err(storage_err)?,
                    session_count: u32::try_from(row.get::<i64, _>("session_count"))
                        .map_err(storage_err)?,
                });
            }
            Ok(out)
        })
    }

    fn find_by_id(&self, id: TaskId) -> BoxFuture<'_, Result<Option<Task>, DomainError>> {
        Box::pin(async move {
            let row = sqlx::query(
                r#"
                SELECT id, title, description, category_id, status, priority,
                       estimated_mins, due_at_ms, pinned_for_date, recurrence_rule_json,
                       source_plan_id, external_key, sort_order, completed_at_ms,
                       created_at_ms, updated_at_ms, deleted_at_ms
                FROM tasks
                WHERE id = ? AND deleted_at_ms IS NULL
                "#,
            )
            .bind(id.0.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(storage_err)?;

            row.as_ref().map(map_task_row).transpose()
        })
    }

    fn upsert(&self, task: &Task) -> BoxFuture<'_, Result<(), DomainError>> {
        let task = task.clone();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            upsert_task_in_tx(&mut tx, &task).await?;
            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn complete_with_next_occurrence(
        &self,
        completed: &Task,
        next_occurrence: &Task,
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        let completed = completed.clone();
        let next_occurrence = next_occurrence.clone();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            upsert_task_in_tx(&mut tx, &completed).await?;
            upsert_task_in_tx(&mut tx, &next_occurrence).await?;
            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn soft_delete(
        &self,
        id: TaskId,
        deleted_at_ms: i64,
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let id_str = id.0.to_string();

            let result = sqlx::query(
                r#"
                UPDATE tasks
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
                    entity: "task",
                    id: id_str,
                });
            }

            enqueue_outbox(
                &mut tx,
                SyncEntityType::Task,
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
