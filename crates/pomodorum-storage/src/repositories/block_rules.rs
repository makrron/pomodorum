use pomodorum_domain::{
    BlockRule, BlockRuleId, BlockRuleRepository, BlockRuleType, BoxFuture, CategoryId, DomainError,
};
use pomodorum_sync_protocol::{SyncEntityType, SyncOpKind};
use serde_json::json;
use sqlx::{sqlite::SqliteRow, Row};

use super::helpers::{parse_uuid, storage_err};
use crate::outbox::enqueue_outbox;
use crate::SqliteStorage;

fn rule_type_to_str(rt: BlockRuleType) -> &'static str {
    match rt {
        BlockRuleType::Website => "website",
        BlockRuleType::App => "app",
    }
}

fn str_to_rule_type(raw: &str) -> Result<BlockRuleType, DomainError> {
    match raw {
        "website" => Ok(BlockRuleType::Website),
        "app" => Ok(BlockRuleType::App),
        other => Err(DomainError::Storage(format!(
            "rule_type desconocido: {other}"
        ))),
    }
}

fn map_block_rule_row(row: &SqliteRow) -> Result<BlockRule, DomainError> {
    let id_raw: String = row.get("id");
    let rt_raw: String = row.get("rule_type");
    let enabled_int: i64 = row.get("enabled");
    let category_raw: Option<String> = row.get("category_id");
    Ok(BlockRule {
        id: BlockRuleId(parse_uuid(&id_raw)?),
        rule_type: str_to_rule_type(&rt_raw)?,
        pattern: row.get("pattern"),
        enabled: enabled_int != 0,
        category_id: category_raw
            .as_deref()
            .map(parse_uuid)
            .transpose()?
            .map(CategoryId),
        created_at_ms: row.get("created_at_ms"),
        updated_at_ms: row.get("updated_at_ms"),
        deleted_at_ms: row.get("deleted_at_ms"),
    })
}

impl BlockRuleRepository for SqliteStorage {
    fn list_active(&self) -> BoxFuture<'_, Result<Vec<BlockRule>, DomainError>> {
        Box::pin(async move {
            let rows = sqlx::query(
                r#"
                SELECT id, rule_type, pattern, enabled, category_id, created_at_ms, updated_at_ms, deleted_at_ms
                FROM block_rules
                WHERE deleted_at_ms IS NULL
                ORDER BY created_at_ms ASC
                "#,
            )
            .fetch_all(&self.pool)
            .await
            .map_err(storage_err)?;

            rows.iter().map(map_block_rule_row).collect()
        })
    }

    fn upsert(&self, rule: &BlockRule) -> BoxFuture<'_, Result<(), DomainError>> {
        let rule = rule.clone();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let id_str = rule.id.0.to_string();
            let category_str = rule.category_id.map(|c| c.0.to_string());

            sqlx::query(
                r#"
                INSERT INTO block_rules (
                    id, rule_type, pattern, enabled, category_id, created_at_ms, updated_at_ms, deleted_at_ms
                )
                VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                ON CONFLICT(id) DO UPDATE SET
                    rule_type = excluded.rule_type,
                    pattern = excluded.pattern,
                    enabled = excluded.enabled,
                    category_id = excluded.category_id,
                    updated_at_ms = excluded.updated_at_ms,
                    deleted_at_ms = excluded.deleted_at_ms
                "#,
            )
            .bind(&id_str)
            .bind(rule_type_to_str(rule.rule_type))
            .bind(&rule.pattern)
            .bind(if rule.enabled { 1_i64 } else { 0_i64 })
            .bind(category_str)
            .bind(rule.created_at_ms)
            .bind(rule.updated_at_ms)
            .bind(rule.deleted_at_ms)
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;

            enqueue_outbox(
                &mut tx,
                SyncEntityType::BlockRule,
                &id_str,
                SyncOpKind::Upsert,
                &rule,
                rule.updated_at_ms,
            )
            .await?;

            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn soft_delete(
        &self,
        id: BlockRuleId,
        deleted_at_ms: i64,
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let id_str = id.0.to_string();

            sqlx::query(
                r#"
                UPDATE block_rules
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

            enqueue_outbox(
                &mut tx,
                SyncEntityType::BlockRule,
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
