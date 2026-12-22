//! # `pomodorum-storage`
//!
//! Adaptador de persistencia SQLite local-first para **Pomodorum**.
//! Implementa repositorios del dominio, consultas analíticas (CQRS-lite) y el patrón
//! **Transactional Outbox** para sincronización delta sin pérdida de datos.

pub mod backup;
pub mod folder_sync;
pub mod outbox;
pub mod repositories;
pub mod sync_store;

use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use pomodorum_domain::{Category, CategoryId, CategoryRepository, DomainError};
use pomodorum_sync_protocol::OutboxEntry;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

/// Adaptador principal de almacenamiento SQLite.
#[derive(Clone, Debug)]
pub struct SqliteStorage {
    pool: SqlitePool,
    db_path: Option<PathBuf>,
}

/// Restringe los permisos de un directorio privado de datos a `0700` en sistemas Unix (Linux/macOS).
pub fn harden_private_dir(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700));
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

/// Restringe los permisos de un archivo sensible (SQLite, WAL, backup) a `0600` en sistemas Unix.
pub fn harden_private_file(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if path.exists() {
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

impl SqliteStorage {
    /// Abre una base de datos SQLite en memoria y ejecuta migraciones (útil para tests).
    pub async fn connect_in_memory() -> Result<Self, DomainError> {
        let options = SqliteConnectOptions::from_str("sqlite::memory:")
            .map_err(|e| DomainError::Storage(e.to_string()))?
            .foreign_keys(true);

        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .map_err(|e| DomainError::Storage(e.to_string()))?;

        sqlx::migrate!("./migrations")
            .run(&pool)
            .await
            .map_err(|e| DomainError::Storage(e.to_string()))?;

        Ok(Self {
            pool,
            db_path: None,
        })
    }

    /// Abre o crea una base de datos SQLite en disco en modo WAL y ejecuta migraciones.
    pub async fn connect_file(path: &Path) -> Result<Self, DomainError> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
                harden_private_dir(parent);
            }
        }
        let existed_with_data = std::fs::metadata(path)
            .map(|m| m.len() > 0)
            .unwrap_or(false);

        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .foreign_keys(true);

        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await
            .map_err(|e| DomainError::Storage(e.to_string()))?;

        let migrator = sqlx::migrate!("./migrations");
        if existed_with_data {
            let has_mig_table = sqlx::query(
                "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = '_sqlx_migrations' LIMIT 1",
            )
            .fetch_optional(&pool)
            .await
            .ok()
            .flatten()
            .is_some();

            let applied_count: usize = if has_mig_table {
                sqlx::query("SELECT COUNT(*) as cnt FROM _sqlx_migrations WHERE success = 1")
                    .fetch_optional(&pool)
                    .await
                    .ok()
                    .flatten()
                    .and_then(|r| r.try_get::<i64, _>("cnt").ok())
                    .and_then(|c| usize::try_from(c).ok())
                    .unwrap_or(0)
            } else {
                0
            };

            if applied_count < migrator.iter().count() {
                if let Some(parent) = path.parent() {
                    let now_ms = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .ok()
                        .and_then(|d| i64::try_from(d.as_millis()).ok())
                        .unwrap_or(0);
                    let snap = parent
                        .join("backups")
                        .join(format!("pomodorum-pre-migration-{now_ms}.sqlite"));
                    let _ = backup::vacuum_into_file(&pool, &snap).await;
                }
            }
        }

        migrator
            .run(&pool)
            .await
            .map_err(|e| DomainError::Storage(e.to_string()))?;

        harden_private_file(path);
        let base_str = path.as_os_str().to_string_lossy();
        harden_private_file(Path::new(&format!("{base_str}-wal")));
        harden_private_file(Path::new(&format!("{base_str}-shm")));

        Ok(Self {
            pool,
            db_path: Some(path.to_path_buf()),
        })
    }

    /// Devuelve la ruta en disco si la base fue abierta con `connect_file`.
    pub fn db_path(&self) -> Option<&Path> {
        self.db_path.as_deref()
    }

    /// Si no hay categorías activas, inserta 4 categorías iniciales inspiradas en Session.
    pub async fn seed_default_categories_if_empty(
        &self,
        now_utc_ms: i64,
    ) -> Result<(), DomainError> {
        let existing = self.list_active().await?;
        if !existing.is_empty() {
            return Ok(());
        }

        let defaults = [
            ("Deep Work", "#E85D4A", 25_u16, 0_i32),
            ("Aprendizaje", "#5B6EE1", 25, 1),
            ("Diseño", "#3DA68A", 45, 2),
            ("Comunicación", "#E5953C", 15, 3),
        ];

        for (name, color_hex, mins, order) in defaults {
            let category = Category::new(
                CategoryId(Uuid::now_v7()),
                name,
                color_hex,
                mins,
                order,
                now_utc_ms,
            )?;
            self.upsert(&category).await?;
        }

        Ok(())
    }

    /// Devuelve las entradas pendientes en `sync_outbox`.
    pub async fn pending_outbox_entries(
        &self,
        limit: u32,
    ) -> Result<Vec<OutboxEntry>, DomainError> {
        outbox::fetch_pending_outbox(&self.pool, limit).await
    }

    /// Ejecuta `PRAGMA wal_checkpoint(TRUNCATE)` para mantener acotado el WAL en despliegues 24/7.
    pub async fn checkpoint_wal(&self) -> Result<(), DomainError> {
        sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
            .execute(&self.pool)
            .await
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(())
    }

    /// Poda filas ya sincronizadas de `sync_outbox` anteriores a `older_than_ms`,
    /// conservando siempre las `keep_recent` más recientes y todas las pendientes (`sent_at_ms IS NULL`).
    pub async fn prune_sent_outbox(
        &self,
        older_than_ms: i64,
        keep_recent: u32,
    ) -> Result<u64, DomainError> {
        let res = sqlx::query(
            r#"
            DELETE FROM sync_outbox
            WHERE sent_at_ms IS NOT NULL
              AND sent_at_ms < ?
              AND seq NOT IN (
                  SELECT seq FROM sync_outbox
                  WHERE sent_at_ms IS NOT NULL
                  ORDER BY seq DESC
                  LIMIT ?
              )
            "#,
        )
        .bind(older_than_ms)
        .bind(i64::from(keep_recent))
        .execute(&self.pool)
        .await
        .map_err(|e| DomainError::Storage(e.to_string()))?;

        Ok(res.rows_affected())
    }

    /// Ejecuta mantenimiento periódico 24/7: poda de `sync_outbox` enviada + `PRAGMA wal_checkpoint(TRUNCATE)`.
    pub async fn run_maintenance(
        &self,
        now_utc_ms: i64,
        outbox_retention_ms: i64,
        keep_recent: u32,
    ) -> Result<u64, DomainError> {
        let cutoff = now_utc_ms.saturating_sub(outbox_retention_ms.max(0));
        let pruned = self.prune_sent_outbox(cutoff, keep_recent).await?;
        self.checkpoint_wal().await?;
        Ok(pruned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn maintenance_prunes_old_sent_outbox_and_preserves_pending_and_recent() {
        let storage = SqliteStorage::connect_in_memory()
            .await
            .expect("in-memory sqlite");

        let rows = [
            ("op-old-1", Some(1_000_i64), 1_000_i64),
            ("op-old-2", Some(2_000_i64), 2_000_i64),
            ("op-recent-3", Some(3_000_i64), 3_000_i64),
            ("op-recent-4", Some(9_500_i64), 9_500_i64),
            ("op-pending-5", None, 500_i64),
        ];

        for (op_id, sent_at, created_at) in rows {
            sqlx::query(
                r#"
                INSERT INTO sync_outbox (op_id, entity_type, entity_id, op_kind, payload_json, created_at_ms, sent_at_ms)
                VALUES (?, 'task', ?, 'upsert', '{}', ?, ?)
                "#,
            )
            .bind(op_id)
            .bind(op_id)
            .bind(created_at)
            .bind(sent_at)
            .execute(&storage.pool)
            .await
            .expect("insert outbox row");
        }

        // Con retention 5_000 ms a t=10_000 (cutoff=5_000) y keep_recent=2:
        // op-recent-4 (sent_at=9500) y op-recent-3 (sent_at=3000) quedan protegidas por keep_recent=2;
        // op-old-1 y op-old-2 se podan; op-pending-5 (sent_at=NULL) se conserva siempre.
        let pruned = storage
            .run_maintenance(10_000, 5_000, 2)
            .await
            .expect("run maintenance");
        assert_eq!(pruned, 2);

        let remaining: Vec<String> =
            sqlx::query_scalar("SELECT op_id FROM sync_outbox ORDER BY seq ASC")
                .fetch_all(&storage.pool)
                .await
                .expect("query remaining");
        assert_eq!(
            remaining,
            vec!["op-recent-3", "op-recent-4", "op-pending-5"]
        );
    }
}
