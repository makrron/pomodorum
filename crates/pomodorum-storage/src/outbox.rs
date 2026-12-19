//! Helper del patrón Transactional Outbox sobre SQLite.

use pomodorum_domain::DomainError;
use pomodorum_sync_protocol::{OutboxEntry, SyncEntityType, SyncOpKind};
use serde::Serialize;
use sqlx::{Row, Sqlite, Transaction};
use uuid::Uuid;

/// Inserta una operación en `sync_outbox` dentro de la misma transacción SQLite.
pub async fn enqueue_outbox<T: Serialize>(
    tx: &mut Transaction<'_, Sqlite>,
    entity_type: SyncEntityType,
    entity_id: &str,
    op_kind: SyncOpKind,
    payload: &T,
    created_at_ms: i64,
) -> Result<(), DomainError> {
    let op_id = Uuid::now_v7().to_string();
    let payload_json =
        serde_json::to_string(payload).map_err(|e| DomainError::Storage(e.to_string()))?;

    sqlx::query(
        r#"
        INSERT INTO sync_outbox (op_id, entity_type, entity_id, op_kind, payload_json, created_at_ms)
        VALUES (?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(op_id)
    .bind(entity_type.as_str())
    .bind(entity_id)
    .bind(op_kind.as_str())
    .bind(payload_json)
    .bind(created_at_ms)
    .execute(&mut **tx)
    .await
    .map_err(|e| DomainError::Storage(e.to_string()))?;

    Ok(())
}

/// Lee entradas pendientes de `sync_outbox`.
pub async fn fetch_pending_outbox(
    pool: &sqlx::SqlitePool,
    limit: u32,
) -> Result<Vec<OutboxEntry>, DomainError> {
    let rows = sqlx::query(
        r#"
        SELECT seq, op_id, entity_type, entity_id, op_kind, payload_json, created_at_ms
        FROM sync_outbox
        WHERE sent_at_ms IS NULL
        ORDER BY seq ASC
        LIMIT ?
        "#,
    )
    .bind(i64::from(limit))
    .fetch_all(pool)
    .await
    .map_err(|e| DomainError::Storage(e.to_string()))?;

    let mut entries = Vec::with_capacity(rows.len());
    for row in rows {
        let op_id_raw: String = row.get("op_id");
        let op_id = Uuid::parse_str(&op_id_raw)
            .map_err(|e| DomainError::Storage(format!("op_id inválido: {e}")))?;
        entries.push(OutboxEntry {
            seq: row.get("seq"),
            op_id,
            entity_type: row.get("entity_type"),
            entity_id: row.get("entity_id"),
            op_kind: row.get("op_kind"),
            payload_json: row.get("payload_json"),
            created_at_ms: row.get("created_at_ms"),
        });
    }

    Ok(entries)
}
