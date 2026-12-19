use pomodorum_domain::{
    BoxFuture, DomainError, WebhookEndpoint, WebhookEventKind, WebhookFormat, WebhookId,
    WebhookRepository,
};
use pomodorum_sync_protocol::{SyncEntityType, SyncOpKind};
use serde_json::json;
use sqlx::{sqlite::SqliteRow, Row};

use super::helpers::{parse_uuid, storage_err};
use crate::outbox::enqueue_outbox;
use crate::SqliteStorage;

fn webhook_format_to_str(format: WebhookFormat) -> &'static str {
    match format {
        WebhookFormat::GenericJson => "generic_json",
        WebhookFormat::Slack => "slack",
        WebhookFormat::Discord => "discord",
        WebhookFormat::HomeAssistant => "home_assistant",
    }
}

fn str_to_webhook_format(raw: &str) -> Result<WebhookFormat, DomainError> {
    match raw {
        "generic_json" => Ok(WebhookFormat::GenericJson),
        "slack" => Ok(WebhookFormat::Slack),
        "discord" => Ok(WebhookFormat::Discord),
        "home_assistant" => Ok(WebhookFormat::HomeAssistant),
        other => Err(DomainError::Storage(format!(
            "formato de webhook desconocido: {other}"
        ))),
    }
}

fn map_webhook_row(row: &SqliteRow) -> Result<WebhookEndpoint, DomainError> {
    let id_raw: String = row.get("id");
    let fmt_raw: String = row.get("format");
    let events_raw: String = row.get("events_json");
    let events: Vec<WebhookEventKind> = serde_json::from_str(&events_raw).unwrap_or_default();
    let enabled_int: i64 = row.get("enabled");
    let status_raw: Option<i64> = row.get("last_status_code");
    let last_status_code = status_raw
        .map(u16::try_from)
        .transpose()
        .map_err(storage_err)?;

    Ok(WebhookEndpoint {
        id: WebhookId(parse_uuid(&id_raw)?),
        name: row.get("name"),
        url: row.get("url"),
        format: str_to_webhook_format(&fmt_raw)?,
        events,
        enabled: enabled_int != 0,
        last_status_code,
        last_error: row.get("last_error"),
        last_triggered_at_ms: row.get("last_triggered_at_ms"),
        created_at_ms: row.get("created_at_ms"),
        updated_at_ms: row.get("updated_at_ms"),
        deleted_at_ms: row.get("deleted_at_ms"),
    })
}

impl WebhookRepository for SqliteStorage {
    fn list_all(&self) -> BoxFuture<'_, Result<Vec<WebhookEndpoint>, DomainError>> {
        Box::pin(async move {
            let rows = sqlx::query(
                r#"
                SELECT id, name, url, format, events_json, enabled,
                       last_status_code, last_error, last_triggered_at_ms,
                       created_at_ms, updated_at_ms, deleted_at_ms
                FROM webhooks
                WHERE deleted_at_ms IS NULL
                ORDER BY created_at_ms ASC
                "#,
            )
            .fetch_all(&self.pool)
            .await
            .map_err(storage_err)?;

            rows.iter().map(map_webhook_row).collect()
        })
    }

    fn find_by_id(
        &self,
        id: WebhookId,
    ) -> BoxFuture<'_, Result<Option<WebhookEndpoint>, DomainError>> {
        Box::pin(async move {
            let row = sqlx::query(
                r#"
                SELECT id, name, url, format, events_json, enabled,
                       last_status_code, last_error, last_triggered_at_ms,
                       created_at_ms, updated_at_ms, deleted_at_ms
                FROM webhooks
                WHERE id = ? AND deleted_at_ms IS NULL
                "#,
            )
            .bind(id.0.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(storage_err)?;

            row.as_ref().map(map_webhook_row).transpose()
        })
    }

    fn upsert(&self, webhook: &WebhookEndpoint) -> BoxFuture<'_, Result<(), DomainError>> {
        let webhook = webhook.clone();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let id_str = webhook.id.0.to_string();
            let events_json = serde_json::to_string(&webhook.events).map_err(storage_err)?;

            sqlx::query(
                r#"
                INSERT INTO webhooks (
                    id, name, url, format, events_json, enabled,
                    last_status_code, last_error, last_triggered_at_ms,
                    created_at_ms, updated_at_ms, deleted_at_ms
                )
                VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                ON CONFLICT(id) DO UPDATE SET
                    name = excluded.name,
                    url = excluded.url,
                    format = excluded.format,
                    events_json = excluded.events_json,
                    enabled = excluded.enabled,
                    last_status_code = excluded.last_status_code,
                    last_error = excluded.last_error,
                    last_triggered_at_ms = excluded.last_triggered_at_ms,
                    updated_at_ms = excluded.updated_at_ms,
                    deleted_at_ms = excluded.deleted_at_ms
                "#,
            )
            .bind(&id_str)
            .bind(&webhook.name)
            .bind(&webhook.url)
            .bind(webhook_format_to_str(webhook.format))
            .bind(&events_json)
            .bind(if webhook.enabled { 1_i64 } else { 0_i64 })
            .bind(webhook.last_status_code.map(i64::from))
            .bind(&webhook.last_error)
            .bind(webhook.last_triggered_at_ms)
            .bind(webhook.created_at_ms)
            .bind(webhook.updated_at_ms)
            .bind(webhook.deleted_at_ms)
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;

            enqueue_outbox(
                &mut tx,
                SyncEntityType::Webhook,
                &id_str,
                SyncOpKind::Upsert,
                &webhook,
                webhook.updated_at_ms,
            )
            .await?;

            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn soft_delete(
        &self,
        id: WebhookId,
        deleted_at_ms: i64,
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let id_str = id.0.to_string();

            let result = sqlx::query(
                r#"
                UPDATE webhooks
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
                    entity: "webhook",
                    id: id_str,
                });
            }

            enqueue_outbox(
                &mut tx,
                SyncEntityType::Webhook,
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
