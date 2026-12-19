use pomodorum_domain::{BoxFuture, Category, CategoryId, CategoryRepository, DomainError};
use pomodorum_sync_protocol::{SyncEntityType, SyncOpKind};
use serde_json::json;
use sqlx::{sqlite::SqliteRow, Row, Sqlite, Transaction};

use super::helpers::{parse_uuid, storage_err};
use crate::outbox::enqueue_outbox;
use crate::SqliteStorage;

fn map_category_row(row: &SqliteRow) -> Result<Category, DomainError> {
    let id_raw: String = row.get("id");
    Ok(Category {
        id: CategoryId(parse_uuid(&id_raw)?),
        name: row.get("name"),
        color_hex: row.get("color_hex"),
        default_duration_mins: u16::try_from(row.get::<i64, _>("default_duration_mins"))
            .map_err(storage_err)?,
        sort_order: row.get("sort_order"),
        created_at_ms: row.get("created_at_ms"),
        updated_at_ms: row.get("updated_at_ms"),
        deleted_at_ms: row.get("deleted_at_ms"),
    })
}

pub(super) async fn upsert_category_in_tx(
    tx: &mut Transaction<'_, Sqlite>,
    category: &Category,
) -> Result<(), DomainError> {
    let id_str = category.id.0.to_string();

    sqlx::query(
        r#"
        INSERT INTO categories (
            id, name, color_hex, default_duration_mins, sort_order,
            created_at_ms, updated_at_ms, deleted_at_ms
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?)
        ON CONFLICT(id) DO UPDATE SET
            name = excluded.name,
            color_hex = excluded.color_hex,
            default_duration_mins = excluded.default_duration_mins,
            sort_order = excluded.sort_order,
            updated_at_ms = excluded.updated_at_ms,
            deleted_at_ms = excluded.deleted_at_ms
        "#,
    )
    .bind(&id_str)
    .bind(&category.name)
    .bind(&category.color_hex)
    .bind(i64::from(category.default_duration_mins))
    .bind(category.sort_order)
    .bind(category.created_at_ms)
    .bind(category.updated_at_ms)
    .bind(category.deleted_at_ms)
    .execute(&mut **tx)
    .await
    .map_err(storage_err)?;

    enqueue_outbox(
        tx,
        SyncEntityType::Category,
        &id_str,
        SyncOpKind::Upsert,
        category,
        category.updated_at_ms,
    )
    .await
}

impl CategoryRepository for SqliteStorage {
    fn list_active(&self) -> BoxFuture<'_, Result<Vec<Category>, DomainError>> {
        Box::pin(async move {
            let rows = sqlx::query(
                r#"
                SELECT id, name, color_hex, default_duration_mins, sort_order,
                       created_at_ms, updated_at_ms, deleted_at_ms
                FROM categories
                WHERE deleted_at_ms IS NULL
                ORDER BY sort_order ASC, created_at_ms ASC
                "#,
            )
            .fetch_all(&self.pool)
            .await
            .map_err(storage_err)?;

            rows.iter().map(map_category_row).collect()
        })
    }

    fn find_by_id(&self, id: CategoryId) -> BoxFuture<'_, Result<Option<Category>, DomainError>> {
        Box::pin(async move {
            let row = sqlx::query(
                r#"
                SELECT id, name, color_hex, default_duration_mins, sort_order,
                       created_at_ms, updated_at_ms, deleted_at_ms
                FROM categories
                WHERE id = ? AND deleted_at_ms IS NULL
                "#,
            )
            .bind(id.0.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(storage_err)?;

            row.as_ref().map(map_category_row).transpose()
        })
    }

    fn upsert(&self, category: &Category) -> BoxFuture<'_, Result<(), DomainError>> {
        let category = category.clone();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            upsert_category_in_tx(&mut tx, &category).await?;
            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn soft_delete(
        &self,
        id: CategoryId,
        deleted_at_ms: i64,
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let id_str = id.0.to_string();

            let result = sqlx::query(
                r#"
                UPDATE categories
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
                    entity: "category",
                    id: id_str,
                });
            }

            enqueue_outbox(
                &mut tx,
                SyncEntityType::Category,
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
