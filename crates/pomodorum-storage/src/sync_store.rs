//! Motor local de convergencia LWW, cursores por par y configuración multi-transporte.

use std::collections::HashSet;

use pomodorum_domain::{
    AgendaEvent, AgendaEventId, AgendaItem, AgendaItemId, AgendaItemKind, AgendaTriageStatus,
    BlockRule, BlockRuleId, BlockRuleType, Category, CategoryId, DomainError, FocusRating, Mood,
    PlanImportId, PlanTemplate, PlanTemplateId, Preferences, RecurrenceRule, Reflection,
    ReflectionId, Session, SessionId, SessionKind, SessionStatus, Task, TaskId, TaskPriority,
    TaskStatus, WebhookEndpoint, WebhookEventKind, WebhookFormat, WebhookId,
};
use pomodorum_sync_protocol::{SyncEntityType, SyncOpKind, SyncOperation, SyncTransportKind};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{Row, Sqlite, Transaction};
use uuid::Uuid;

use crate::SqliteStorage;

const PREFERENCES_KEY: &str = "user_preferences";

fn storage_err(e: impl std::fmt::Display) -> DomainError {
    DomainError::Storage(e.to_string())
}

fn default_device_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Pomodorum Desktop".to_string())
}

/// Configuración persistida de sincronización en `sync_config`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncConfigRecord {
    pub device_id: Uuid,
    pub device_name: String,
    pub mode: SyncTransportKind,
    pub folder_path: Option<String>,
    pub server_url: Option<String>,
    pub fallback_server_url: Option<String>,
    pub e2ee_enabled: bool,
    pub auto_sync_enabled: bool,
    pub sync_interval_secs: u32,
    pub p2p_port: u16,
    pub live_session_sync_enabled: bool,
    pub live_sync_apply_blocker: bool,
    pub live_sync_mute_remote_audio: bool,
    pub last_sync_at_ms: Option<i64>,
    pub last_error: Option<String>,
    pub updated_at_ms: i64,
}

/// Par P2P emparejado en `sync_paired_peers`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedPeerRecord {
    pub peer_id: Uuid,
    pub name: String,
    pub address: String,
    pub last_seen_ms: Option<i64>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

/// Resumen de aplicación de operaciones remotas sobre SQLite.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncApplyReport {
    pub applied: usize,
    pub skipped_duplicate: usize,
    pub skipped_stale: usize,
}

#[derive(Deserialize)]
struct DeletePayload {
    deleted_at_ms: i64,
}

#[derive(Deserialize)]
struct SessionEventPayload {
    id: String,
    session_id: String,
    kind: String,
    occurred_at_ms: i64,
    #[serde(default)]
    payload_json: Option<String>,
    #[serde(default)]
    payload: Option<Value>,
}

fn entity_topo_rank(entity_type: SyncEntityType) -> u8 {
    match entity_type {
        SyncEntityType::Category | SyncEntityType::CalendarAccount | SyncEntityType::PlanImport => {
            0
        }
        SyncEntityType::Task => 1,
        SyncEntityType::Session => 2,
        SyncEntityType::SessionEvent
        | SyncEntityType::Reflection
        | SyncEntityType::SessionCalendarExport => 3,
        SyncEntityType::AgendaEvent => 4,
        SyncEntityType::AgendaItem => 5,
        SyncEntityType::BlockRule
        | SyncEntityType::Webhook
        | SyncEntityType::PlanTemplate
        | SyncEntityType::Preferences => 6,
    }
}

fn parse_uuid(raw: &str) -> Result<Uuid, DomainError> {
    Uuid::parse_str(raw).map_err(|e| DomainError::Storage(format!("UUID inválido '{raw}': {e}")))
}

fn parse_opt_uuid(raw: Option<String>) -> Result<Option<Uuid>, DomainError> {
    raw.map(|s| parse_uuid(&s)).transpose()
}

fn kind_str(kind: SessionKind) -> &'static str {
    match kind {
        SessionKind::Focus => "focus",
        SessionKind::ShortBreak => "short_break",
        SessionKind::LongBreak => "long_break",
    }
}

fn str_kind(raw: &str) -> Result<SessionKind, DomainError> {
    match raw {
        "focus" => Ok(SessionKind::Focus),
        "short_break" => Ok(SessionKind::ShortBreak),
        "long_break" => Ok(SessionKind::LongBreak),
        other => Err(DomainError::Storage(format!("kind inválido: {other}"))),
    }
}

fn status_str(status: SessionStatus) -> &'static str {
    match status {
        SessionStatus::Active => "active",
        SessionStatus::Completed => "completed",
        SessionStatus::Abandoned => "abandoned",
    }
}

fn str_status(raw: &str) -> Result<SessionStatus, DomainError> {
    match raw {
        "active" => Ok(SessionStatus::Active),
        "completed" => Ok(SessionStatus::Completed),
        "abandoned" => Ok(SessionStatus::Abandoned),
        other => Err(DomainError::Storage(format!("status inválido: {other}"))),
    }
}

fn rating_str(rating: FocusRating) -> &'static str {
    match rating {
        FocusRating::Focused => "focused",
        FocusRating::Neutral => "neutral",
        FocusRating::Distracted => "distracted",
    }
}

fn str_rating(raw: Option<String>) -> Option<FocusRating> {
    match raw.as_deref() {
        Some("focused") => Some(FocusRating::Focused),
        Some("neutral") => Some(FocusRating::Neutral),
        Some("distracted") => Some(FocusRating::Distracted),
        _ => None,
    }
}

fn rule_type_str(rt: BlockRuleType) -> &'static str {
    match rt {
        BlockRuleType::Website => "website",
        BlockRuleType::App => "app",
    }
}

fn str_rule_type(raw: &str) -> Result<BlockRuleType, DomainError> {
    match raw {
        "website" => Ok(BlockRuleType::Website),
        "app" => Ok(BlockRuleType::App),
        other => Err(DomainError::Storage(format!("rule_type inválido: {other}"))),
    }
}

fn task_status_str(status: TaskStatus) -> &'static str {
    match status {
        TaskStatus::Todo => "todo",
        TaskStatus::InProgress => "in_progress",
        TaskStatus::Done => "done",
        TaskStatus::Archived => "archived",
    }
}

fn str_task_status(raw: &str) -> Result<TaskStatus, DomainError> {
    match raw {
        "todo" => Ok(TaskStatus::Todo),
        "in_progress" => Ok(TaskStatus::InProgress),
        "done" => Ok(TaskStatus::Done),
        "archived" => Ok(TaskStatus::Archived),
        other => Err(DomainError::Storage(format!(
            "task_status inválido: {other}"
        ))),
    }
}

fn task_priority_str(priority: TaskPriority) -> &'static str {
    match priority {
        TaskPriority::Low => "low",
        TaskPriority::Medium => "medium",
        TaskPriority::High => "high",
    }
}

fn str_task_priority(raw: &str) -> Result<TaskPriority, DomainError> {
    match raw {
        "low" => Ok(TaskPriority::Low),
        "medium" => Ok(TaskPriority::Medium),
        "high" => Ok(TaskPriority::High),
        other => Err(DomainError::Storage(format!(
            "task_priority inválido: {other}"
        ))),
    }
}

fn webhook_format_str(format: WebhookFormat) -> &'static str {
    match format {
        WebhookFormat::GenericJson => "generic_json",
        WebhookFormat::Slack => "slack",
        WebhookFormat::Discord => "discord",
        WebhookFormat::HomeAssistant => "home_assistant",
    }
}

fn str_webhook_format(raw: &str) -> Result<WebhookFormat, DomainError> {
    match raw {
        "generic_json" => Ok(WebhookFormat::GenericJson),
        "slack" => Ok(WebhookFormat::Slack),
        "discord" => Ok(WebhookFormat::Discord),
        "home_assistant" => Ok(WebhookFormat::HomeAssistant),
        other => Err(DomainError::Storage(format!(
            "webhook format inválido: {other}"
        ))),
    }
}

fn agenda_kind_str(kind: AgendaItemKind) -> &'static str {
    match kind {
        AgendaItemKind::TaskDraft => "task_draft",
        AgendaItemKind::EventDraft => "event_draft",
        AgendaItemKind::Note => "note",
    }
}

fn str_agenda_kind(raw: &str) -> Result<AgendaItemKind, DomainError> {
    match raw {
        "task_draft" => Ok(AgendaItemKind::TaskDraft),
        "event_draft" => Ok(AgendaItemKind::EventDraft),
        "note" => Ok(AgendaItemKind::Note),
        other => Err(DomainError::Storage(format!(
            "agenda kind inválido: {other}"
        ))),
    }
}

fn triage_status_str(status: AgendaTriageStatus) -> &'static str {
    match status {
        AgendaTriageStatus::Pending => "pending",
        AgendaTriageStatus::PromotedToTask => "promoted_to_task",
        AgendaTriageStatus::PromotedToEvent => "promoted_to_event",
        AgendaTriageStatus::Snoozed => "snoozed",
        AgendaTriageStatus::Dismissed => "dismissed",
    }
}

fn str_triage_status(raw: &str) -> Result<AgendaTriageStatus, DomainError> {
    match raw {
        "pending" => Ok(AgendaTriageStatus::Pending),
        "promoted_to_task" => Ok(AgendaTriageStatus::PromotedToTask),
        "promoted_to_event" => Ok(AgendaTriageStatus::PromotedToEvent),
        "snoozed" => Ok(AgendaTriageStatus::Snoozed),
        "dismissed" => Ok(AgendaTriageStatus::Dismissed),
        other => Err(DomainError::Storage(format!(
            "triage status inválido: {other}"
        ))),
    }
}

fn str_mood(raw: &str) -> Result<Mood, DomainError> {
    serde_json::from_str(&format!("\"{raw}\"")).map_err(storage_err)
}

async fn local_updated_at(
    tx: &mut Transaction<'_, Sqlite>,
    table: &'static str,
    id_col: &'static str,
    id_val: &str,
) -> Result<Option<i64>, DomainError> {
    let sql = format!("SELECT updated_at_ms FROM {table} WHERE {id_col} = ?");
    let row = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id_val)
        .fetch_optional(&mut **tx)
        .await
        .map_err(storage_err)?;
    Ok(row.map(|r| r.get::<i64, _>("updated_at_ms")))
}

async fn apply_soft_delete(
    tx: &mut Transaction<'_, Sqlite>,
    table: &'static str,
    id_val: &str,
    deleted_at_ms: i64,
) -> Result<bool, DomainError> {
    if let Some(existing_ts) = local_updated_at(tx, table, "id", id_val).await? {
        if existing_ts > deleted_at_ms {
            return Ok(false);
        }
    } else {
        return Ok(false);
    }

    let sql = format!("UPDATE {table} SET deleted_at_ms = ?, updated_at_ms = ? WHERE id = ?");
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(deleted_at_ms)
        .bind(deleted_at_ms)
        .bind(id_val)
        .execute(&mut **tx)
        .await
        .map_err(storage_err)?;
    Ok(true)
}

impl SqliteStorage {
    /// Carga la fila única de `sync_config` o la inicializa con un `device_id` UUIDv7 nuevo.
    pub async fn load_or_init_sync_config(
        &self,
        now_ms: i64,
    ) -> Result<SyncConfigRecord, DomainError> {
        if let Some(row) = sqlx::query(
            r#"
            SELECT device_id, device_name, mode, folder_path, server_url, fallback_server_url,
                   e2ee_enabled, auto_sync_enabled, sync_interval_secs, p2p_port,
                   live_session_sync_enabled, live_sync_apply_blocker, live_sync_mute_remote_audio,
                   last_sync_at_ms, last_error, updated_at_ms
            FROM sync_config
            WHERE id = 1
            "#,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(storage_err)?
        {
            let mode_raw: String = row.get("mode");
            let mode = SyncTransportKind::from_str_name(&mode_raw)
                .ok_or_else(|| DomainError::Storage(format!("modo sync inválido: {mode_raw}")))?;
            return Ok(SyncConfigRecord {
                device_id: parse_uuid(&row.get::<String, _>("device_id"))?,
                device_name: row.get("device_name"),
                mode,
                folder_path: row.get("folder_path"),
                server_url: row.get("server_url"),
                fallback_server_url: row.get("fallback_server_url"),
                e2ee_enabled: row.get::<i64, _>("e2ee_enabled") != 0,
                auto_sync_enabled: row.get::<i64, _>("auto_sync_enabled") != 0,
                sync_interval_secs: u32::try_from(row.get::<i64, _>("sync_interval_secs"))
                    .unwrap_or(60),
                p2p_port: u16::try_from(row.get::<i64, _>("p2p_port")).unwrap_or(47219),
                live_session_sync_enabled: row.get::<i64, _>("live_session_sync_enabled") != 0,
                live_sync_apply_blocker: row.get::<i64, _>("live_sync_apply_blocker") != 0,
                live_sync_mute_remote_audio: row.get::<i64, _>("live_sync_mute_remote_audio") != 0,
                last_sync_at_ms: row.get("last_sync_at_ms"),
                last_error: row.get("last_error"),
                updated_at_ms: row.get("updated_at_ms"),
            });
        }

        let legacy_row = sqlx::query("SELECT device_id, server_url FROM sync_state WHERE id = 1")
            .fetch_optional(&self.pool)
            .await
            .map_err(storage_err)?;
        let device_id = legacy_row
            .as_ref()
            .and_then(|r| Uuid::parse_str(&r.get::<String, _>("device_id")).ok())
            .unwrap_or_else(Uuid::now_v7);
        let server_url = legacy_row
            .as_ref()
            .and_then(|r| r.get::<Option<String>, _>("server_url"));

        let cfg = SyncConfigRecord {
            device_id,
            device_name: default_device_name(),
            mode: SyncTransportKind::Disabled,
            folder_path: None,
            server_url,
            fallback_server_url: None,
            e2ee_enabled: false,
            auto_sync_enabled: true,
            sync_interval_secs: 60,
            p2p_port: 47219,
            live_session_sync_enabled: false,
            live_sync_apply_blocker: true,
            live_sync_mute_remote_audio: true,
            last_sync_at_ms: None,
            last_error: None,
            updated_at_ms: now_ms,
        };
        self.save_sync_config(&cfg).await?;
        Ok(cfg)
    }

    /// Persiste la configuración de sincronización en `sync_config`.
    pub async fn save_sync_config(&self, cfg: &SyncConfigRecord) -> Result<(), DomainError> {
        sqlx::query(
            r#"
            INSERT INTO sync_config (
                id, device_id, device_name, mode, folder_path, server_url, fallback_server_url,
                e2ee_enabled, auto_sync_enabled, sync_interval_secs, p2p_port,
                live_session_sync_enabled, live_sync_apply_blocker, live_sync_mute_remote_audio,
                last_sync_at_ms, last_error, updated_at_ms
            )
            VALUES (1, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(id) DO UPDATE SET
                device_id = excluded.device_id,
                device_name = excluded.device_name,
                mode = excluded.mode,
                folder_path = excluded.folder_path,
                server_url = excluded.server_url,
                fallback_server_url = excluded.fallback_server_url,
                e2ee_enabled = excluded.e2ee_enabled,
                auto_sync_enabled = excluded.auto_sync_enabled,
                sync_interval_secs = excluded.sync_interval_secs,
                p2p_port = excluded.p2p_port,
                live_session_sync_enabled = excluded.live_session_sync_enabled,
                live_sync_apply_blocker = excluded.live_sync_apply_blocker,
                live_sync_mute_remote_audio = excluded.live_sync_mute_remote_audio,
                last_sync_at_ms = excluded.last_sync_at_ms,
                last_error = excluded.last_error,
                updated_at_ms = excluded.updated_at_ms
            "#,
        )
        .bind(cfg.device_id.to_string())
        .bind(&cfg.device_name)
        .bind(cfg.mode.as_str())
        .bind(&cfg.folder_path)
        .bind(&cfg.server_url)
        .bind(&cfg.fallback_server_url)
        .bind(if cfg.e2ee_enabled { 1_i64 } else { 0_i64 })
        .bind(if cfg.auto_sync_enabled { 1_i64 } else { 0_i64 })
        .bind(i64::from(cfg.sync_interval_secs.max(5)))
        .bind(i64::from(cfg.p2p_port))
        .bind(if cfg.live_session_sync_enabled {
            1_i64
        } else {
            0_i64
        })
        .bind(if cfg.live_sync_apply_blocker {
            1_i64
        } else {
            0_i64
        })
        .bind(if cfg.live_sync_mute_remote_audio {
            1_i64
        } else {
            0_i64
        })
        .bind(cfg.last_sync_at_ms)
        .bind(&cfg.last_error)
        .bind(cfg.updated_at_ms)
        .execute(&self.pool)
        .await
        .map_err(storage_err)?;
        Ok(())
    }

    /// Registra el resultado de una pasada de sincronización en `sync_config`.
    pub async fn record_sync_outcome(
        &self,
        now_ms: i64,
        error: Option<&str>,
    ) -> Result<(), DomainError> {
        if error.is_none() {
            sqlx::query(
                "UPDATE sync_config SET last_sync_at_ms = ?, last_error = NULL, updated_at_ms = ? WHERE id = 1",
            )
            .bind(now_ms)
            .bind(now_ms)
            .execute(&self.pool)
            .await
            .map_err(storage_err)?;
        } else {
            sqlx::query("UPDATE sync_config SET last_error = ?, updated_at_ms = ? WHERE id = 1")
                .bind(error)
                .bind(now_ms)
                .execute(&self.pool)
                .await
                .map_err(storage_err)?;
        }
        Ok(())
    }

    /// Indica si este dispositivo ya tiene cursores registrados para el transporte/destino dado.
    pub async fn has_peer_cursors_for_transport(
        &self,
        transport_key: &str,
    ) -> Result<bool, DomainError> {
        let row = sqlx::query("SELECT 1 FROM sync_peer_cursors WHERE transport_key = ? LIMIT 1")
            .bind(transport_key)
            .fetch_optional(&self.pool)
            .await
            .map_err(storage_err)?;
        Ok(row.is_some())
    }

    /// Obtiene el cursor guardado para un transporte y un par remoto.
    pub async fn get_peer_cursor(
        &self,
        transport_key: &str,
        peer_device_id: &str,
    ) -> Result<Option<String>, DomainError> {
        let row = sqlx::query(
            "SELECT cursor_value FROM sync_peer_cursors WHERE transport_key = ? AND peer_device_id = ?",
        )
        .bind(transport_key)
        .bind(peer_device_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(storage_err)?;
        Ok(row.map(|r| r.get("cursor_value")))
    }

    /// Actualiza el cursor de lectura de un par remoto.
    pub async fn set_peer_cursor(
        &self,
        transport_key: &str,
        peer_device_id: &str,
        cursor_value: &str,
        now_ms: i64,
    ) -> Result<(), DomainError> {
        sqlx::query(
            r#"
            INSERT INTO sync_peer_cursors (transport_key, peer_device_id, cursor_value, updated_at_ms)
            VALUES (?, ?, ?, ?)
            ON CONFLICT(transport_key, peer_device_id) DO UPDATE SET
                cursor_value = excluded.cursor_value,
                updated_at_ms = excluded.updated_at_ms
            "#,
        )
        .bind(transport_key)
        .bind(peer_device_id)
        .bind(cursor_value)
        .bind(now_ms)
        .execute(&self.pool)
        .await
        .map_err(storage_err)?;
        Ok(())
    }

    /// Lista todos los pares P2P emparejados.
    pub async fn list_paired_peers(&self) -> Result<Vec<PairedPeerRecord>, DomainError> {
        let rows = sqlx::query(
            "SELECT peer_id, name, address, last_seen_ms, created_at_ms, updated_at_ms FROM sync_paired_peers ORDER BY created_at_ms ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(storage_err)?;

        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            out.push(PairedPeerRecord {
                peer_id: parse_uuid(&row.get::<String, _>("peer_id"))?,
                name: row.get("name"),
                address: row.get("address"),
                last_seen_ms: row.get("last_seen_ms"),
                created_at_ms: row.get("created_at_ms"),
                updated_at_ms: row.get("updated_at_ms"),
            });
        }
        Ok(out)
    }

    /// Inserta o actualiza un par P2P emparejado.
    pub async fn upsert_paired_peer(&self, peer: &PairedPeerRecord) -> Result<(), DomainError> {
        sqlx::query(
            r#"
            INSERT INTO sync_paired_peers (peer_id, name, address, last_seen_ms, created_at_ms, updated_at_ms)
            VALUES (?, ?, ?, ?, ?, ?)
            ON CONFLICT(peer_id) DO UPDATE SET
                name = excluded.name,
                address = excluded.address,
                last_seen_ms = excluded.last_seen_ms,
                updated_at_ms = excluded.updated_at_ms
            "#,
        )
        .bind(peer.peer_id.to_string())
        .bind(&peer.name)
        .bind(&peer.address)
        .bind(peer.last_seen_ms)
        .bind(peer.created_at_ms)
        .bind(peer.updated_at_ms)
        .execute(&self.pool)
        .await
        .map_err(storage_err)?;
        Ok(())
    }

    /// Elimina un par P2P emparejado.
    pub async fn delete_paired_peer(&self, peer_id: Uuid) -> Result<(), DomainError> {
        sqlx::query("DELETE FROM sync_paired_peers WHERE peer_id = ?")
            .bind(peer_id.to_string())
            .execute(&self.pool)
            .await
            .map_err(storage_err)?;
        Ok(())
    }

    /// Cuenta las operaciones pendientes en `sync_outbox`.
    pub async fn pending_outbox_count(&self) -> Result<u64, DomainError> {
        let row = sqlx::query("SELECT COUNT(*) AS cnt FROM sync_outbox WHERE sent_at_ms IS NULL")
            .fetch_one(&self.pool)
            .await
            .map_err(storage_err)?;
        let cnt: i64 = row.get("cnt");
        Ok(u64::try_from(cnt).unwrap_or(0))
    }

    /// Marca como enviadas las entradas de `sync_outbox` especificadas.
    pub async fn mark_outbox_sent(
        &self,
        op_ids: &[Uuid],
        sent_at_ms: i64,
    ) -> Result<(), DomainError> {
        if op_ids.is_empty() {
            return Ok(());
        }
        let mut tx = self.pool.begin().await.map_err(storage_err)?;
        for op_id in op_ids {
            sqlx::query(
                "UPDATE sync_outbox SET sent_at_ms = ? WHERE op_id = ? AND sent_at_ms IS NULL",
            )
            .bind(sent_at_ms)
            .bind(op_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;
        }
        tx.commit().await.map_err(storage_err)?;
        Ok(())
    }

    /// Marca todas las entradas pendientes en `sync_outbox` como enviadas (p. ej. tras un snapshot completo).
    pub async fn mark_all_pending_outbox_sent(&self, sent_at_ms: i64) -> Result<(), DomainError> {
        sqlx::query("UPDATE sync_outbox SET sent_at_ms = ? WHERE sent_at_ms IS NULL")
            .bind(sent_at_ms)
            .execute(&self.pool)
            .await
            .map_err(storage_err)?;
        Ok(())
    }

    /// Exporta una fotografía completa del estado local en orden topológico para bootstrap o compactación.
    pub async fn export_full_snapshot_operations(
        &self,
        device_id: Uuid,
    ) -> Result<Vec<SyncOperation>, DomainError> {
        let mut ops = Vec::new();
        let mut seq = 1_i64;
        let mut push_op = |entity_type: SyncEntityType,
                           entity_id: String,
                           op_kind: SyncOpKind,
                           payload_json: String,
                           updated_at_ms: i64| {
            ops.push(SyncOperation {
                op_id: Uuid::now_v7(),
                device_id,
                seq,
                entity_type,
                entity_id,
                op_kind,
                payload_json,
                updated_at_ms,
            });
            seq += 1;
        };

        // 1. Categories
        let cat_rows = sqlx::query(
            "SELECT id, name, color_hex, default_duration_mins, sort_order, created_at_ms, updated_at_ms, deleted_at_ms FROM categories",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(storage_err)?;
        for r in cat_rows {
            let id_str: String = r.get("id");
            let cat = Category {
                id: CategoryId(parse_uuid(&id_str)?),
                name: r.get("name"),
                color_hex: r.get("color_hex"),
                default_duration_mins: u16::try_from(r.get::<i64, _>("default_duration_mins"))
                    .unwrap_or(25),
                sort_order: i32::try_from(r.get::<i64, _>("sort_order")).unwrap_or(0),
                created_at_ms: r.get("created_at_ms"),
                updated_at_ms: r.get("updated_at_ms"),
                deleted_at_ms: r.get("deleted_at_ms"),
            };
            push_op(
                SyncEntityType::Category,
                id_str,
                SyncOpKind::Upsert,
                serde_json::to_string(&cat).map_err(storage_err)?,
                cat.updated_at_ms,
            );
        }

        // 2. Tasks
        let task_rows = sqlx::query(
            "SELECT id, title, description, category_id, status, priority, estimated_mins, \
             due_at_ms, pinned_for_date, recurrence_rule_json, source_plan_id, external_key, \
             sort_order, completed_at_ms, created_at_ms, updated_at_ms, deleted_at_ms \
             FROM tasks",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(storage_err)?;
        for r in task_rows {
            let id_str: String = r.get("id");
            let rec_json: Option<String> = r.get("recurrence_rule_json");
            let recurrence_rule: Option<RecurrenceRule> = rec_json
                .as_deref()
                .map(serde_json::from_str)
                .transpose()
                .map_err(storage_err)?;
            let task = Task {
                id: TaskId(parse_uuid(&id_str)?),
                title: r.get("title"),
                description: r.get("description"),
                category_id: parse_opt_uuid(r.get("category_id"))?.map(CategoryId),
                status: str_task_status(&r.get::<String, _>("status"))?,
                priority: str_task_priority(&r.get::<String, _>("priority"))?,
                estimated_mins: r
                    .get::<Option<i64>, _>("estimated_mins")
                    .and_then(|v| u32::try_from(v).ok()),
                due_at_ms: r.get("due_at_ms"),
                pinned_for_date: r.get("pinned_for_date"),
                recurrence_rule,
                source_plan_id: parse_opt_uuid(r.get("source_plan_id"))?.map(PlanImportId),
                external_key: r.get("external_key"),
                sort_order: i32::try_from(r.get::<i64, _>("sort_order")).unwrap_or(0),
                completed_at_ms: r.get("completed_at_ms"),
                created_at_ms: r.get("created_at_ms"),
                updated_at_ms: r.get("updated_at_ms"),
                deleted_at_ms: r.get("deleted_at_ms"),
            };
            push_op(
                SyncEntityType::Task,
                id_str,
                SyncOpKind::Upsert,
                serde_json::to_string(&task).map_err(storage_err)?,
                task.updated_at_ms,
            );
        }

        // 3. Sessions
        let sess_rows = sqlx::query(
            "SELECT id, kind, category_id, task_id, intention, notes, focus_rating, planned_duration_ms, actual_duration_ms, paused_duration_ms, status, started_at_ms, ended_at_ms, updated_at_ms, deleted_at_ms FROM sessions",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(storage_err)?;
        for r in sess_rows {
            let id_str: String = r.get("id");
            let session = Session {
                id: SessionId(parse_uuid(&id_str)?),
                kind: str_kind(&r.get::<String, _>("kind"))?,
                category_id: parse_opt_uuid(r.get("category_id"))?.map(CategoryId),
                task_id: parse_opt_uuid(r.get("task_id"))?.map(TaskId),
                intention: r.get("intention"),
                notes: r.get("notes"),
                focus_rating: str_rating(r.get("focus_rating")),
                planned_duration_ms: u64::try_from(r.get::<i64, _>("planned_duration_ms"))
                    .unwrap_or(0),
                actual_duration_ms: u64::try_from(r.get::<i64, _>("actual_duration_ms"))
                    .unwrap_or(0),
                paused_duration_ms: u64::try_from(r.get::<i64, _>("paused_duration_ms"))
                    .unwrap_or(0),
                status: str_status(&r.get::<String, _>("status"))?,
                started_at_ms: r.get("started_at_ms"),
                ended_at_ms: r.get("ended_at_ms"),
                updated_at_ms: r.get("updated_at_ms"),
                deleted_at_ms: r.get("deleted_at_ms"),
            };
            push_op(
                SyncEntityType::Session,
                id_str,
                SyncOpKind::Upsert,
                serde_json::to_string(&session).map_err(storage_err)?,
                session.updated_at_ms,
            );
        }

        // 3b. Session Events
        let sev_rows = sqlx::query(
            "SELECT id, session_id, kind, occurred_at_ms, payload_json FROM session_events",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(storage_err)?;
        for r in sev_rows {
            let id_str: String = r.get("id");
            let session_id_str: String = r.get("session_id");
            let kind_str: String = r.get("kind");
            let occurred_at_ms: i64 = r.get("occurred_at_ms");
            let payload_json_raw: String = r.get("payload_json");
            let payload = serde_json::json!({
                "id": id_str,
                "session_id": session_id_str,
                "kind": kind_str,
                "occurred_at_ms": occurred_at_ms,
                "payload_json": payload_json_raw,
            });
            push_op(
                SyncEntityType::SessionEvent,
                id_str,
                SyncOpKind::Upsert,
                serde_json::to_string(&payload).map_err(storage_err)?,
                occurred_at_ms,
            );
        }

        // 4. Reflections
        let refl_rows = sqlx::query(
            "SELECT id, session_id, focus_score, mood, notes, created_at_ms, updated_at_ms, deleted_at_ms FROM reflections",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(storage_err)?;
        for r in refl_rows {
            let id_str: String = r.get("id");
            let refl = Reflection {
                id: ReflectionId(parse_uuid(&id_str)?),
                session_id: SessionId(parse_uuid(&r.get::<String, _>("session_id"))?),
                focus_score: u8::try_from(r.get::<i64, _>("focus_score")).unwrap_or(3),
                mood: str_mood(&r.get::<String, _>("mood"))?,
                notes: r.get("notes"),
                created_at_ms: r.get("created_at_ms"),
                updated_at_ms: r.get("updated_at_ms"),
                deleted_at_ms: r.get("deleted_at_ms"),
            };
            push_op(
                SyncEntityType::Reflection,
                id_str,
                SyncOpKind::Upsert,
                serde_json::to_string(&refl).map_err(storage_err)?,
                refl.updated_at_ms,
            );
        }

        // 5. Agenda Events
        let ev_rows = sqlx::query(
            "SELECT id, title, description, location, meeting_url, category_id, linked_task_id, \
             starts_at_ms, ends_at_ms, all_day, color_hex, reminder_offsets_json, source_plan_id, \
             external_key, created_at_ms, updated_at_ms, deleted_at_ms \
             FROM agenda_events",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(storage_err)?;
        for r in ev_rows {
            let id_str: String = r.get("id");
            let offsets_json: Option<String> = r.get("reminder_offsets_json");
            let reminder_offsets_mins: Option<Vec<u16>> = offsets_json
                .as_deref()
                .map(serde_json::from_str)
                .transpose()
                .map_err(storage_err)?;
            let ev = AgendaEvent {
                id: AgendaEventId(parse_uuid(&id_str)?),
                title: r.get("title"),
                description: r.get("description"),
                location: r.get("location"),
                meeting_url: r.get("meeting_url"),
                category_id: parse_opt_uuid(r.get("category_id"))?.map(CategoryId),
                linked_task_id: parse_opt_uuid(r.get("linked_task_id"))?.map(TaskId),
                starts_at_ms: r.get("starts_at_ms"),
                ends_at_ms: r.get("ends_at_ms"),
                all_day: r.get::<i64, _>("all_day") != 0,
                color_hex: r.get("color_hex"),
                reminder_offsets_mins,
                source_plan_id: parse_opt_uuid(r.get("source_plan_id"))?.map(PlanImportId),
                external_key: r.get("external_key"),
                created_at_ms: r.get("created_at_ms"),
                updated_at_ms: r.get("updated_at_ms"),
                deleted_at_ms: r.get("deleted_at_ms"),
            };
            push_op(
                SyncEntityType::AgendaEvent,
                id_str,
                SyncOpKind::Upsert,
                serde_json::to_string(&ev).map_err(storage_err)?,
                ev.updated_at_ms,
            );
        }

        // 6. Agenda Items
        let item_rows = sqlx::query(
            "SELECT id, agenda_date, raw_text, notes, kind, triage_status, promoted_task_id, promoted_event_id, source_plan_id, external_key, captured_at_ms, updated_at_ms, deleted_at_ms FROM agenda_items",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(storage_err)?;
        for r in item_rows {
            let id_str: String = r.get("id");
            let item = AgendaItem {
                id: AgendaItemId(parse_uuid(&id_str)?),
                agenda_date: r.get("agenda_date"),
                raw_text: r.get("raw_text"),
                notes: r.get("notes"),
                kind: str_agenda_kind(&r.get::<String, _>("kind"))?,
                triage_status: str_triage_status(&r.get::<String, _>("triage_status"))?,
                promoted_task_id: parse_opt_uuid(r.get("promoted_task_id"))?.map(TaskId),
                promoted_event_id: parse_opt_uuid(r.get("promoted_event_id"))?.map(AgendaEventId),
                source_plan_id: parse_opt_uuid(r.get("source_plan_id"))?.map(PlanImportId),
                external_key: r.get("external_key"),
                captured_at_ms: r.get("captured_at_ms"),
                updated_at_ms: r.get("updated_at_ms"),
                deleted_at_ms: r.get("deleted_at_ms"),
            };
            push_op(
                SyncEntityType::AgendaItem,
                id_str,
                SyncOpKind::Upsert,
                serde_json::to_string(&item).map_err(storage_err)?,
                item.updated_at_ms,
            );
        }

        // 7. Block Rules
        let br_rows = sqlx::query(
            "SELECT id, rule_type, pattern, enabled, category_id, created_at_ms, updated_at_ms, deleted_at_ms FROM block_rules",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(storage_err)?;
        for r in br_rows {
            let id_str: String = r.get("id");
            let category_raw: Option<String> = r.get("category_id");
            let rule = BlockRule {
                id: BlockRuleId(parse_uuid(&id_str)?),
                rule_type: str_rule_type(&r.get::<String, _>("rule_type"))?,
                pattern: r.get("pattern"),
                enabled: r.get::<i64, _>("enabled") != 0,
                category_id: category_raw
                    .as_deref()
                    .map(parse_uuid)
                    .transpose()?
                    .map(CategoryId),
                created_at_ms: r.get("created_at_ms"),
                updated_at_ms: r.get("updated_at_ms"),
                deleted_at_ms: r.get("deleted_at_ms"),
            };
            push_op(
                SyncEntityType::BlockRule,
                id_str,
                SyncOpKind::Upsert,
                serde_json::to_string(&rule).map_err(storage_err)?,
                rule.updated_at_ms,
            );
        }

        // 8. Webhooks
        let wh_rows = sqlx::query(
            "SELECT id, name, url, format, events_json, enabled, last_status_code, last_error, last_triggered_at_ms, created_at_ms, updated_at_ms, deleted_at_ms FROM webhooks",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(storage_err)?;
        for r in wh_rows {
            let id_str: String = r.get("id");
            let events_json: String = r.get("events_json");
            let events: Vec<WebhookEventKind> =
                serde_json::from_str(&events_json).map_err(storage_err)?;
            let wh = WebhookEndpoint {
                id: WebhookId(parse_uuid(&id_str)?),
                name: r.get("name"),
                url: r.get("url"),
                format: str_webhook_format(&r.get::<String, _>("format"))?,
                events,
                enabled: r.get::<i64, _>("enabled") != 0,
                last_status_code: r
                    .get::<Option<i64>, _>("last_status_code")
                    .and_then(|c| u16::try_from(c).ok()),
                last_error: r.get("last_error"),
                last_triggered_at_ms: r.get("last_triggered_at_ms"),
                created_at_ms: r.get("created_at_ms"),
                updated_at_ms: r.get("updated_at_ms"),
                deleted_at_ms: r.get("deleted_at_ms"),
            };
            push_op(
                SyncEntityType::Webhook,
                id_str,
                SyncOpKind::Upsert,
                serde_json::to_string(&wh).map_err(storage_err)?,
                wh.updated_at_ms,
            );
        }

        // 9. Plan Templates
        let tpl_rows = sqlx::query(
            "SELECT id, name, description, ppf_json, created_at_ms, updated_at_ms, deleted_at_ms FROM plan_templates",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(storage_err)?;
        for r in tpl_rows {
            let id_str: String = r.get("id");
            let tpl = PlanTemplate {
                id: PlanTemplateId(parse_uuid(&id_str)?),
                name: r.get("name"),
                description: r.get("description"),
                ppf_json: r.get("ppf_json"),
                created_at_ms: r.get("created_at_ms"),
                updated_at_ms: r.get("updated_at_ms"),
                deleted_at_ms: r.get("deleted_at_ms"),
            };
            push_op(
                SyncEntityType::PlanTemplate,
                id_str,
                SyncOpKind::Upsert,
                serde_json::to_string(&tpl).map_err(storage_err)?,
                tpl.updated_at_ms,
            );
        }

        // 10. Preferences
        if let Some(pref_row) =
            sqlx::query("SELECT value_json, updated_at_ms FROM preferences WHERE key = ?")
                .bind(PREFERENCES_KEY)
                .fetch_optional(&self.pool)
                .await
                .map_err(storage_err)?
        {
            let value_json: String = pref_row.get("value_json");
            let updated_at_ms: i64 = pref_row.get("updated_at_ms");
            push_op(
                SyncEntityType::Preferences,
                PREFERENCES_KEY.to_string(),
                SyncOpKind::Upsert,
                value_json,
                updated_at_ms,
            );
        }

        // 11. Plan Imports
        let pi_rows = sqlx::query(
            "SELECT id, plan_key, title, anchor_date, summary_json, imported_at_ms, undone_at_ms FROM plan_imports",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(storage_err)?;
        for r in pi_rows {
            let id_str: String = r.get("id");
            let imported_at_ms: i64 = r.get("imported_at_ms");
            let undone_at_ms: Option<i64> = r.get("undone_at_ms");
            let payload = serde_json::json!({
                "id": id_str,
                "plan_key": r.get::<Option<String>, _>("plan_key"),
                "title": r.get::<String, _>("title"),
                "anchor_date": r.get::<Option<String>, _>("anchor_date"),
                "summary_json": r.get::<String, _>("summary_json"),
                "imported_at_ms": imported_at_ms,
                "undone_at_ms": undone_at_ms,
            });
            push_op(
                SyncEntityType::PlanImport,
                id_str,
                SyncOpKind::Upsert,
                serde_json::to_string(&payload).map_err(storage_err)?,
                undone_at_ms.unwrap_or(imported_at_ms),
            );
        }

        // 12. Calendar Accounts (solo metadatos no efímeros)
        let cal_rows = sqlx::query(
            "SELECT id, provider, display_name, endpoint_url, calendar_href, username, color_hex, read_enabled, write_target, subcalendars_json, created_at_ms, updated_at_ms, deleted_at_ms FROM calendar_accounts",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(storage_err)?;
        for r in cal_rows {
            let id_str: String = r.get("id");
            let updated_at_ms: i64 = r.get("updated_at_ms");
            let payload = serde_json::json!({
                "id": id_str,
                "provider": r.get::<String, _>("provider"),
                "display_name": r.get::<String, _>("display_name"),
                "endpoint_url": r.get::<String, _>("endpoint_url"),
                "calendar_href": r.get::<Option<String>, _>("calendar_href"),
                "username": r.get::<Option<String>, _>("username"),
                "color_hex": r.get::<String, _>("color_hex"),
                "read_enabled": r.get::<i64, _>("read_enabled") != 0,
                "write_target": r.get::<i64, _>("write_target") != 0,
                "subcalendars_json": r.get::<String, _>("subcalendars_json"),
                "created_at_ms": r.get::<i64, _>("created_at_ms"),
                "updated_at_ms": updated_at_ms,
                "deleted_at_ms": r.get::<Option<i64>, _>("deleted_at_ms"),
            });
            push_op(
                SyncEntityType::CalendarAccount,
                id_str,
                SyncOpKind::Upsert,
                serde_json::to_string(&payload).map_err(storage_err)?,
                updated_at_ms,
            );
        }

        // 13. Session Calendar Exports
        let exp_rows = sqlx::query(
            "SELECT session_id, account_id, external_uid, external_etag, status, last_error, updated_at_ms FROM session_calendar_exports",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(storage_err)?;
        for r in exp_rows {
            let sid: String = r.get("session_id");
            let aid: String = r.get("account_id");
            let updated_at_ms: i64 = r.get("updated_at_ms");
            let entity_id = format!("{sid}:{aid}");
            let payload = serde_json::json!({
                "session_id": sid,
                "account_id": aid,
                "external_uid": r.get::<String, _>("external_uid"),
                "external_etag": r.get::<Option<String>, _>("external_etag"),
                "status": r.get::<String, _>("status"),
                "last_error": r.get::<Option<String>, _>("last_error"),
                "updated_at_ms": updated_at_ms,
            });
            push_op(
                SyncEntityType::SessionCalendarExport,
                entity_id,
                SyncOpKind::Upsert,
                serde_json::to_string(&payload).map_err(storage_err)?,
                updated_at_ms,
            );
        }

        Ok(ops)
    }

    /// Aplica operaciones remotas de forma idempotente y convergente (LWW) sin escribir en `sync_outbox`.
    pub async fn apply_remote_operations(
        &self,
        ops: &[SyncOperation],
        applied_at_ms: i64,
    ) -> Result<SyncApplyReport, DomainError> {
        if ops.is_empty() {
            return Ok(SyncApplyReport::default());
        }

        let mut ordered = ops.to_vec();
        ordered.sort_by_key(|o| (entity_topo_rank(o.entity_type), o.updated_at_ms, o.op_id));

        let mut tx = self.pool.begin().await.map_err(storage_err)?;
        sqlx::query("PRAGMA defer_foreign_keys = ON")
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;

        let mut seen_in_batch = HashSet::new();
        let mut report = SyncApplyReport::default();

        for op in ordered {
            let op_id_str = op.op_id.to_string();
            if !seen_in_batch.insert(op.op_id) {
                report.skipped_duplicate += 1;
                continue;
            }

            let already_applied =
                sqlx::query("SELECT 1 FROM sync_applied_ops WHERE op_id = ? LIMIT 1")
                    .bind(&op_id_str)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(storage_err)?
                    .is_some();
            if already_applied {
                report.skipped_duplicate += 1;
                continue;
            }

            let applied = apply_single_operation(&mut tx, &op).await.map_err(|e| {
                DomainError::Storage(format!("{:?}({}): {e}", op.entity_type, op.entity_id))
            })?;
            if applied {
                report.applied += 1;
            } else {
                report.skipped_stale += 1;
            }

            sqlx::query(
                r#"
                INSERT INTO sync_applied_ops (op_id, source_device_id, entity_type, entity_id, applied_at_ms)
                VALUES (?, ?, ?, ?, ?)
                "#,
            )
            .bind(&op_id_str)
            .bind(op.device_id.to_string())
            .bind(op.entity_type.as_str())
            .bind(&op.entity_id)
            .bind(applied_at_ms)
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;
        }

        tx.commit().await.map_err(storage_err)?;
        Ok(report)
    }
}

async fn apply_single_operation(
    tx: &mut Transaction<'_, Sqlite>,
    op: &SyncOperation,
) -> Result<bool, DomainError> {
    match (op.entity_type, op.op_kind) {
        (SyncEntityType::Category, SyncOpKind::Upsert) => {
            let cat: Category = serde_json::from_str(&op.payload_json).map_err(storage_err)?;
            let id_str = cat.id.0.to_string();
            if let Some(ts) = local_updated_at(tx, "categories", "id", &id_str).await? {
                if ts > cat.updated_at_ms {
                    return Ok(false);
                }
            }
            sqlx::query(
                r#"
                INSERT INTO categories (id, name, color_hex, default_duration_mins, sort_order, created_at_ms, updated_at_ms, deleted_at_ms)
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
            .bind(&cat.name)
            .bind(&cat.color_hex)
            .bind(i64::from(cat.default_duration_mins))
            .bind(i64::from(cat.sort_order))
            .bind(cat.created_at_ms)
            .bind(cat.updated_at_ms)
            .bind(cat.deleted_at_ms)
            .execute(&mut **tx)
            .await
            .map_err(storage_err)?;
            Ok(true)
        }
        (SyncEntityType::Category, SyncOpKind::Delete) => {
            let del: DeletePayload = serde_json::from_str(&op.payload_json).map_err(storage_err)?;
            apply_soft_delete(tx, "categories", &op.entity_id, del.deleted_at_ms).await
        }
        (SyncEntityType::Task, SyncOpKind::Upsert) => {
            let task: Task = serde_json::from_str(&op.payload_json).map_err(storage_err)?;
            let id_str = task.id.0.to_string();
            if let Some(ts) = local_updated_at(tx, "tasks", "id", &id_str).await? {
                if ts > task.updated_at_ms {
                    return Ok(false);
                }
            }
            let rec_json = task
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
            .bind(task_status_str(task.status))
            .bind(task_priority_str(task.priority))
            .bind(task.estimated_mins.map(i64::from))
            .bind(task.due_at_ms)
            .bind(&task.pinned_for_date)
            .bind(rec_json)
            .bind(task.source_plan_id.map(|p| p.0.to_string()))
            .bind(&task.external_key)
            .bind(i64::from(task.sort_order))
            .bind(task.completed_at_ms)
            .bind(task.created_at_ms)
            .bind(task.updated_at_ms)
            .bind(task.deleted_at_ms)
            .execute(&mut **tx)
            .await
            .map_err(storage_err)?;
            Ok(true)
        }
        (SyncEntityType::Task, SyncOpKind::Delete) => {
            let del: DeletePayload = serde_json::from_str(&op.payload_json).map_err(storage_err)?;
            apply_soft_delete(tx, "tasks", &op.entity_id, del.deleted_at_ms).await
        }
        (SyncEntityType::Session, SyncOpKind::Upsert) => {
            if let Ok(sess) = serde_json::from_str::<Session>(&op.payload_json) {
                let id_str = sess.id.0.to_string();
                if let Some(ts) = local_updated_at(tx, "sessions", "id", &id_str).await? {
                    if ts > sess.updated_at_ms {
                        return Ok(false);
                    }
                }
                sqlx::query(
                    r#"
                    INSERT INTO sessions (
                        id, kind, category_id, task_id, intention, notes, focus_rating,
                        planned_duration_ms, actual_duration_ms, paused_duration_ms, status,
                        started_at_ms, ended_at_ms, updated_at_ms, deleted_at_ms
                    )
                    VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                    ON CONFLICT(id) DO UPDATE SET
                        kind = excluded.kind,
                        category_id = excluded.category_id,
                        task_id = excluded.task_id,
                        intention = excluded.intention,
                        notes = excluded.notes,
                        focus_rating = excluded.focus_rating,
                        planned_duration_ms = excluded.planned_duration_ms,
                        actual_duration_ms = excluded.actual_duration_ms,
                        paused_duration_ms = excluded.paused_duration_ms,
                        status = excluded.status,
                        started_at_ms = excluded.started_at_ms,
                        ended_at_ms = excluded.ended_at_ms,
                        updated_at_ms = excluded.updated_at_ms,
                        deleted_at_ms = excluded.deleted_at_ms
                    "#,
                )
                .bind(&id_str)
                .bind(kind_str(sess.kind))
                .bind(sess.category_id.map(|c| c.0.to_string()))
                .bind(sess.task_id.map(|t| t.0.to_string()))
                .bind(&sess.intention)
                .bind(&sess.notes)
                .bind(sess.focus_rating.map(rating_str))
                .bind(i64::try_from(sess.planned_duration_ms).map_err(storage_err)?)
                .bind(i64::try_from(sess.actual_duration_ms).map_err(storage_err)?)
                .bind(i64::try_from(sess.paused_duration_ms).map_err(storage_err)?)
                .bind(status_str(sess.status))
                .bind(sess.started_at_ms)
                .bind(sess.ended_at_ms)
                .bind(sess.updated_at_ms)
                .bind(sess.deleted_at_ms)
                .execute(&mut **tx)
                .await
                .map_err(storage_err)?;
                return Ok(true);
            }

            // Fallback para deltas parciales legacy de sesiones anteriores
            let val: Value = serde_json::from_str(&op.payload_json).map_err(storage_err)?;
            let updated_at_ms = val
                .get("updated_at_ms")
                .and_then(Value::as_i64)
                .unwrap_or(op.updated_at_ms);
            let Some(local_ts) = local_updated_at(tx, "sessions", "id", &op.entity_id).await?
            else {
                return Ok(false);
            };
            if local_ts > updated_at_ms {
                return Ok(false);
            }
            if let Some(status_raw) = val.get("status").and_then(Value::as_str) {
                sqlx::query(
                    "UPDATE sessions SET status = ?, actual_duration_ms = COALESCE(?, actual_duration_ms), paused_duration_ms = COALESCE(?, paused_duration_ms), ended_at_ms = COALESCE(?, ended_at_ms), updated_at_ms = ? WHERE id = ?",
                )
                .bind(status_raw)
                .bind(val.get("actual_duration_ms").and_then(Value::as_i64))
                .bind(val.get("paused_duration_ms").and_then(Value::as_i64))
                .bind(val.get("ended_at_ms").and_then(Value::as_i64))
                .bind(updated_at_ms)
                .bind(&op.entity_id)
                .execute(&mut **tx)
                .await
                .map_err(storage_err)?;
            } else if let Some(notes) = val.get("notes").and_then(Value::as_str) {
                sqlx::query("UPDATE sessions SET notes = ?, updated_at_ms = ? WHERE id = ?")
                    .bind(notes)
                    .bind(updated_at_ms)
                    .bind(&op.entity_id)
                    .execute(&mut **tx)
                    .await
                    .map_err(storage_err)?;
            } else if let Some(planned) = val.get("planned_duration_ms").and_then(Value::as_i64) {
                sqlx::query(
                    "UPDATE sessions SET planned_duration_ms = ?, updated_at_ms = ? WHERE id = ?",
                )
                .bind(planned)
                .bind(updated_at_ms)
                .bind(&op.entity_id)
                .execute(&mut **tx)
                .await
                .map_err(storage_err)?;
            }
            Ok(true)
        }
        (SyncEntityType::Session, SyncOpKind::Delete) => {
            let del: DeletePayload = serde_json::from_str(&op.payload_json).map_err(storage_err)?;
            apply_soft_delete(tx, "sessions", &op.entity_id, del.deleted_at_ms).await
        }
        (SyncEntityType::SessionEvent, SyncOpKind::Upsert) => {
            let ev: SessionEventPayload =
                serde_json::from_str(&op.payload_json).map_err(storage_err)?;
            let payload_str = if let Some(raw) = ev.payload_json {
                raw
            } else if let Some(val) = ev.payload {
                serde_json::to_string(&val).map_err(storage_err)?
            } else {
                "{}".to_string()
            };
            sqlx::query(
                "INSERT OR IGNORE INTO session_events (id, session_id, kind, occurred_at_ms, payload_json) VALUES (?, ?, ?, ?, ?)",
            )
            .bind(&ev.id)
            .bind(&ev.session_id)
            .bind(&ev.kind)
            .bind(ev.occurred_at_ms)
            .bind(&payload_str)
            .execute(&mut **tx)
            .await
            .map_err(storage_err)?;
            Ok(true)
        }
        (SyncEntityType::Reflection, SyncOpKind::Upsert) => {
            let refl: Reflection = serde_json::from_str(&op.payload_json).map_err(storage_err)?;
            let sess_id_str = refl.session_id.0.to_string();
            if let Some(ts) =
                local_updated_at(tx, "reflections", "session_id", &sess_id_str).await?
            {
                if ts > refl.updated_at_ms {
                    return Ok(false);
                }
            }
            let mood_json = serde_json::to_string(&refl.mood).map_err(storage_err)?;
            let mood_str = mood_json.trim_matches('"');
            sqlx::query(
                r#"
                INSERT INTO reflections (id, session_id, focus_score, mood, notes, created_at_ms, updated_at_ms, deleted_at_ms)
                VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                ON CONFLICT(session_id) DO UPDATE SET
                    focus_score = excluded.focus_score,
                    mood = excluded.mood,
                    notes = excluded.notes,
                    updated_at_ms = excluded.updated_at_ms,
                    deleted_at_ms = excluded.deleted_at_ms
                "#,
            )
            .bind(refl.id.0.to_string())
            .bind(&sess_id_str)
            .bind(i64::from(refl.focus_score))
            .bind(mood_str)
            .bind(&refl.notes)
            .bind(refl.created_at_ms)
            .bind(refl.updated_at_ms)
            .bind(refl.deleted_at_ms)
            .execute(&mut **tx)
            .await
            .map_err(storage_err)?;
            Ok(true)
        }
        (SyncEntityType::BlockRule, SyncOpKind::Upsert) => {
            let rule: BlockRule = serde_json::from_str(&op.payload_json).map_err(storage_err)?;
            let id_str = rule.id.0.to_string();
            if let Some(ts) = local_updated_at(tx, "block_rules", "id", &id_str).await? {
                if ts > rule.updated_at_ms {
                    return Ok(false);
                }
            }
            sqlx::query(
                r#"
                INSERT INTO block_rules (id, rule_type, pattern, enabled, category_id, created_at_ms, updated_at_ms, deleted_at_ms)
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
            .bind(rule_type_str(rule.rule_type))
            .bind(&rule.pattern)
            .bind(if rule.enabled { 1_i64 } else { 0_i64 })
            .bind(rule.category_id.map(|c| c.0.to_string()))
            .bind(rule.created_at_ms)
            .bind(rule.updated_at_ms)
            .bind(rule.deleted_at_ms)
            .execute(&mut **tx)
            .await
            .map_err(storage_err)?;
            Ok(true)
        }
        (SyncEntityType::BlockRule, SyncOpKind::Delete) => {
            let del: DeletePayload = serde_json::from_str(&op.payload_json).map_err(storage_err)?;
            apply_soft_delete(tx, "block_rules", &op.entity_id, del.deleted_at_ms).await
        }
        (SyncEntityType::Webhook, SyncOpKind::Upsert) => {
            let wh: WebhookEndpoint =
                serde_json::from_str(&op.payload_json).map_err(storage_err)?;
            let id_str = wh.id.0.to_string();
            if let Some(ts) = local_updated_at(tx, "webhooks", "id", &id_str).await? {
                if ts > wh.updated_at_ms {
                    return Ok(false);
                }
            }
            let events_json = serde_json::to_string(&wh.events).map_err(storage_err)?;
            sqlx::query(
                r#"
                INSERT INTO webhooks (id, name, url, format, events_json, enabled, last_status_code, last_error, last_triggered_at_ms, created_at_ms, updated_at_ms, deleted_at_ms)
                VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                ON CONFLICT(id) DO UPDATE SET
                    name = excluded.name,
                    url = excluded.url,
                    format = excluded.format,
                    events_json = excluded.events_json,
                    enabled = excluded.enabled,
                    updated_at_ms = excluded.updated_at_ms,
                    deleted_at_ms = excluded.deleted_at_ms
                "#,
            )
            .bind(&id_str)
            .bind(&wh.name)
            .bind(&wh.url)
            .bind(webhook_format_str(wh.format))
            .bind(events_json)
            .bind(if wh.enabled { 1_i64 } else { 0_i64 })
            .bind(wh.last_status_code.map(i64::from))
            .bind(&wh.last_error)
            .bind(wh.last_triggered_at_ms)
            .bind(wh.created_at_ms)
            .bind(wh.updated_at_ms)
            .bind(wh.deleted_at_ms)
            .execute(&mut **tx)
            .await
            .map_err(storage_err)?;
            Ok(true)
        }
        (SyncEntityType::Webhook, SyncOpKind::Delete) => {
            let del: DeletePayload = serde_json::from_str(&op.payload_json).map_err(storage_err)?;
            apply_soft_delete(tx, "webhooks", &op.entity_id, del.deleted_at_ms).await
        }
        (SyncEntityType::AgendaEvent, SyncOpKind::Upsert) => {
            let ev: AgendaEvent = serde_json::from_str(&op.payload_json).map_err(storage_err)?;
            let id_str = ev.id.0.to_string();
            if let Some(ts) = local_updated_at(tx, "agenda_events", "id", &id_str).await? {
                if ts > ev.updated_at_ms {
                    return Ok(false);
                }
            }
            let offsets_json = ev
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
            .bind(&ev.title)
            .bind(&ev.description)
            .bind(&ev.location)
            .bind(&ev.meeting_url)
            .bind(ev.category_id.map(|c| c.0.to_string()))
            .bind(ev.linked_task_id.map(|t| t.0.to_string()))
            .bind(ev.starts_at_ms)
            .bind(ev.ends_at_ms)
            .bind(if ev.all_day { 1_i64 } else { 0_i64 })
            .bind(&ev.color_hex)
            .bind(offsets_json)
            .bind(ev.source_plan_id.map(|p| p.0.to_string()))
            .bind(&ev.external_key)
            .bind(ev.created_at_ms)
            .bind(ev.updated_at_ms)
            .bind(ev.deleted_at_ms)
            .execute(&mut **tx)
            .await
            .map_err(storage_err)?;
            Ok(true)
        }
        (SyncEntityType::AgendaEvent, SyncOpKind::Delete) => {
            let del: DeletePayload = serde_json::from_str(&op.payload_json).map_err(storage_err)?;
            apply_soft_delete(tx, "agenda_events", &op.entity_id, del.deleted_at_ms).await
        }
        (SyncEntityType::AgendaItem, SyncOpKind::Upsert) => {
            let item: AgendaItem = serde_json::from_str(&op.payload_json).map_err(storage_err)?;
            let id_str = item.id.0.to_string();
            if let Some(ts) = local_updated_at(tx, "agenda_items", "id", &id_str).await? {
                if ts > item.updated_at_ms {
                    return Ok(false);
                }
            }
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
            .bind(agenda_kind_str(item.kind))
            .bind(triage_status_str(item.triage_status))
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
            Ok(true)
        }
        (SyncEntityType::AgendaItem, SyncOpKind::Delete) => {
            let del: DeletePayload = serde_json::from_str(&op.payload_json).map_err(storage_err)?;
            apply_soft_delete(tx, "agenda_items", &op.entity_id, del.deleted_at_ms).await
        }
        (SyncEntityType::PlanTemplate, SyncOpKind::Upsert) => {
            let tpl: PlanTemplate = serde_json::from_str(&op.payload_json).map_err(storage_err)?;
            let id_str = tpl.id.0.to_string();
            if let Some(ts) = local_updated_at(tx, "plan_templates", "id", &id_str).await? {
                if ts > tpl.updated_at_ms {
                    return Ok(false);
                }
            }
            sqlx::query(
                r#"
                INSERT INTO plan_templates (id, name, description, ppf_json, created_at_ms, updated_at_ms, deleted_at_ms)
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
            .bind(&tpl.name)
            .bind(&tpl.description)
            .bind(&tpl.ppf_json)
            .bind(tpl.created_at_ms)
            .bind(tpl.updated_at_ms)
            .bind(tpl.deleted_at_ms)
            .execute(&mut **tx)
            .await
            .map_err(storage_err)?;
            Ok(true)
        }
        (SyncEntityType::PlanTemplate, SyncOpKind::Delete) => {
            let del: DeletePayload = serde_json::from_str(&op.payload_json).map_err(storage_err)?;
            apply_soft_delete(tx, "plan_templates", &op.entity_id, del.deleted_at_ms).await
        }
        (SyncEntityType::Preferences, SyncOpKind::Upsert) => {
            let prefs: Preferences = serde_json::from_str(&op.payload_json).map_err(storage_err)?;
            if let Some(ts) = local_updated_at(tx, "preferences", "key", PREFERENCES_KEY).await? {
                if ts > prefs.updated_at_ms {
                    return Ok(false);
                }
            }
            let value_json = serde_json::to_string(&prefs).map_err(storage_err)?;
            sqlx::query(
                r#"
                INSERT INTO preferences (key, value_json, updated_at_ms)
                VALUES (?, ?, ?)
                ON CONFLICT(key) DO UPDATE SET
                    value_json = excluded.value_json,
                    updated_at_ms = excluded.updated_at_ms
                "#,
            )
            .bind(PREFERENCES_KEY)
            .bind(value_json)
            .bind(prefs.updated_at_ms)
            .execute(&mut **tx)
            .await
            .map_err(storage_err)?;
            Ok(true)
        }
        (SyncEntityType::PlanImport, SyncOpKind::Upsert) => {
            #[derive(Deserialize)]
            struct PlanImportPayload {
                id: String,
                plan_key: Option<String>,
                title: String,
                anchor_date: Option<String>,
                summary_json: String,
                imported_at_ms: i64,
                undone_at_ms: Option<i64>,
            }
            let pi: PlanImportPayload =
                serde_json::from_str(&op.payload_json).map_err(storage_err)?;
            let incoming_ts = pi.undone_at_ms.unwrap_or(pi.imported_at_ms);
            if let Some(row) =
                sqlx::query("SELECT imported_at_ms, undone_at_ms FROM plan_imports WHERE id = ?")
                    .bind(&pi.id)
                    .fetch_optional(&mut **tx)
                    .await
                    .map_err(storage_err)?
            {
                let imp: i64 = row.get("imported_at_ms");
                let und: Option<i64> = row.get("undone_at_ms");
                if und.unwrap_or(imp) > incoming_ts {
                    return Ok(false);
                }
            }
            sqlx::query(
                r#"
                INSERT INTO plan_imports (id, plan_key, title, anchor_date, summary_json, imported_at_ms, undone_at_ms)
                VALUES (?, ?, ?, ?, ?, ?, ?)
                ON CONFLICT(id) DO UPDATE SET
                    plan_key = excluded.plan_key,
                    title = excluded.title,
                    anchor_date = excluded.anchor_date,
                    summary_json = excluded.summary_json,
                    imported_at_ms = excluded.imported_at_ms,
                    undone_at_ms = excluded.undone_at_ms
                "#,
            )
            .bind(&pi.id)
            .bind(&pi.plan_key)
            .bind(&pi.title)
            .bind(&pi.anchor_date)
            .bind(&pi.summary_json)
            .bind(pi.imported_at_ms)
            .bind(pi.undone_at_ms)
            .execute(&mut **tx)
            .await
            .map_err(storage_err)?;
            Ok(true)
        }
        (SyncEntityType::CalendarAccount, SyncOpKind::Upsert) => {
            #[derive(Deserialize)]
            struct CalAccountPayload {
                id: String,
                provider: String,
                display_name: String,
                endpoint_url: String,
                calendar_href: Option<String>,
                username: Option<String>,
                color_hex: String,
                read_enabled: bool,
                write_target: bool,
                #[serde(default = "default_empty_array_json")]
                subcalendars_json: String,
                created_at_ms: i64,
                updated_at_ms: i64,
                deleted_at_ms: Option<i64>,
            }
            fn default_empty_array_json() -> String {
                "[]".to_string()
            }
            let acc: CalAccountPayload =
                serde_json::from_str(&op.payload_json).map_err(storage_err)?;
            if let Some(ts) = local_updated_at(tx, "calendar_accounts", "id", &acc.id).await? {
                if ts > acc.updated_at_ms {
                    return Ok(false);
                }
            }
            sqlx::query(
                r#"
                INSERT INTO calendar_accounts (
                    id, provider, display_name, endpoint_url, calendar_href, username,
                    color_hex, read_enabled, write_target, subcalendars_json,
                    created_at_ms, updated_at_ms, deleted_at_ms
                )
                VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                ON CONFLICT(id) DO UPDATE SET
                    provider = excluded.provider,
                    display_name = excluded.display_name,
                    endpoint_url = excluded.endpoint_url,
                    calendar_href = excluded.calendar_href,
                    username = excluded.username,
                    color_hex = excluded.color_hex,
                    read_enabled = excluded.read_enabled,
                    write_target = excluded.write_target,
                    subcalendars_json = excluded.subcalendars_json,
                    updated_at_ms = excluded.updated_at_ms,
                    deleted_at_ms = excluded.deleted_at_ms
                "#,
            )
            .bind(&acc.id)
            .bind(&acc.provider)
            .bind(&acc.display_name)
            .bind(&acc.endpoint_url)
            .bind(&acc.calendar_href)
            .bind(&acc.username)
            .bind(&acc.color_hex)
            .bind(i64::from(acc.read_enabled))
            .bind(i64::from(acc.write_target))
            .bind(&acc.subcalendars_json)
            .bind(acc.created_at_ms)
            .bind(acc.updated_at_ms)
            .bind(acc.deleted_at_ms)
            .execute(&mut **tx)
            .await
            .map_err(storage_err)?;
            Ok(true)
        }
        (SyncEntityType::CalendarAccount, SyncOpKind::Delete) => {
            let del: DeletePayload = serde_json::from_str(&op.payload_json).map_err(storage_err)?;
            apply_soft_delete(tx, "calendar_accounts", &op.entity_id, del.deleted_at_ms).await
        }
        (SyncEntityType::SessionCalendarExport, SyncOpKind::Upsert) => {
            #[derive(Deserialize)]
            struct ExportPayload {
                session_id: String,
                account_id: String,
                external_uid: String,
                external_etag: Option<String>,
                status: String,
                last_error: Option<String>,
                updated_at_ms: i64,
            }
            let exp: ExportPayload = serde_json::from_str(&op.payload_json).map_err(storage_err)?;
            if let Some(row) = sqlx::query(
                "SELECT updated_at_ms FROM session_calendar_exports WHERE session_id = ? AND account_id = ?",
            )
            .bind(&exp.session_id)
            .bind(&exp.account_id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(storage_err)?
            {
                let local_ts: i64 = row.get("updated_at_ms");
                if local_ts > exp.updated_at_ms {
                    return Ok(false);
                }
            }
            sqlx::query(
                r#"
                INSERT INTO session_calendar_exports (
                    session_id, account_id, external_uid, external_etag,
                    status, last_error, updated_at_ms
                )
                VALUES (?, ?, ?, ?, ?, ?, ?)
                ON CONFLICT(session_id, account_id) DO UPDATE SET
                    external_uid = excluded.external_uid,
                    external_etag = excluded.external_etag,
                    status = excluded.status,
                    last_error = excluded.last_error,
                    updated_at_ms = excluded.updated_at_ms
                "#,
            )
            .bind(&exp.session_id)
            .bind(&exp.account_id)
            .bind(&exp.external_uid)
            .bind(&exp.external_etag)
            .bind(&exp.status)
            .bind(&exp.last_error)
            .bind(exp.updated_at_ms)
            .execute(&mut **tx)
            .await
            .map_err(storage_err)?;
            Ok(true)
        }
        (SyncEntityType::SessionCalendarExport, SyncOpKind::Delete) => {
            #[derive(Deserialize)]
            struct ExportDeletePayload {
                session_id: String,
                account_id: String,
                deleted_at_ms: i64,
            }
            let del: ExportDeletePayload =
                serde_json::from_str(&op.payload_json).map_err(storage_err)?;
            let res = sqlx::query(
                "DELETE FROM session_calendar_exports WHERE session_id = ? AND account_id = ? AND updated_at_ms <= ?",
            )
            .bind(&del.session_id)
            .bind(&del.account_id)
            .bind(del.deleted_at_ms)
            .execute(&mut **tx)
            .await
            .map_err(storage_err)?;
            Ok(res.rows_affected() > 0)
        }
        (
            SyncEntityType::SessionEvent
            | SyncEntityType::Reflection
            | SyncEntityType::Preferences
            | SyncEntityType::PlanImport,
            SyncOpKind::Delete,
        ) => Ok(false),
    }
}
