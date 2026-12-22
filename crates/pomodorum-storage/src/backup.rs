//! Respaldos locales consistentes con `VACUUM INTO`, rotación y restauración verificada.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use pomodorum_domain::{BackupInfo, BackupRestoreReport, BackupStore, BoxFuture, DomainError};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Executor, Row, SqlitePool};
use uuid::Uuid;

use crate::SqliteStorage;

fn storage_err(err: impl std::fmt::Display) -> DomainError {
    DomainError::Storage(err.to_string())
}

fn validate_backup_filename(filename: &str) -> Result<(), DomainError> {
    if filename.is_empty()
        || filename.contains('/')
        || filename.contains('\\')
        || filename.contains("..")
        || (!filename.ends_with(".sqlite") && !filename.ends_with(".db"))
    {
        return Err(DomainError::Storage(format!(
            "nombre de backup inválido: {filename}"
        )));
    }
    Ok(())
}

fn escape_sqlite_literal(path: &Path) -> Result<String, DomainError> {
    let raw = path
        .to_str()
        .ok_or_else(|| DomainError::Storage("ruta no UTF-8 para SQLite".to_string()))?;
    Ok(raw.replace('\'', "''"))
}

fn quote_ident(ident: &str) -> String {
    format!("\"{}\"", ident.replace('"', "\"\""))
}

fn system_time_to_ms(st: SystemTime) -> i64 {
    st.duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

fn is_same_path(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => false,
    }
}

fn is_daily_auto_backup(name: &str) -> bool {
    if name.len() != 27 || !name.starts_with("pomodorum-") || !name.ends_with(".sqlite") {
        return false;
    }
    let date_part = &name[10..20];
    let bytes = date_part.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
}

/// Ejecuta `VACUUM INTO` hacia archivo temporal y renombra atómicamente al destino final.
pub(crate) async fn vacuum_into_file(
    pool: &SqlitePool,
    dest_path: &Path,
) -> Result<BackupInfo, DomainError> {
    let parent = dest_path
        .parent()
        .ok_or_else(|| DomainError::Storage("ruta destino sin directorio padre".to_string()))?;
    std::fs::create_dir_all(parent).map_err(storage_err)?;
    crate::harden_private_dir(parent);

    let filename = dest_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| DomainError::Storage("nombre de archivo de backup inválido".to_string()))?
        .to_string();

    let tmp_name = format!(".{filename}.{}.tmp", Uuid::now_v7());
    let tmp_path = parent.join(tmp_name);
    if tmp_path.exists() {
        let _ = std::fs::remove_file(&tmp_path);
    }

    let escaped = escape_sqlite_literal(&tmp_path)?;
    let vacuum_sql = format!("VACUUM INTO '{escaped}'");
    if let Err(err) = sqlx::query(sqlx::AssertSqlSafe(vacuum_sql))
        .execute(pool)
        .await
    {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(storage_err(err));
    }

    if let Err(err) = std::fs::rename(&tmp_path, dest_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(storage_err(err));
    }
    crate::harden_private_file(dest_path);

    let meta = std::fs::metadata(dest_path).map_err(storage_err)?;
    let created_at_ms = meta
        .modified()
        .or_else(|_| meta.created())
        .map(system_time_to_ms)
        .unwrap_or(0);

    Ok(BackupInfo {
        filename,
        path: dest_path.to_string_lossy().to_string(),
        size_bytes: meta.len(),
        created_at_ms,
    })
}

async fn verify_sqlite_integrity_file(path: &Path) -> Result<bool, DomainError> {
    if !path.is_file() {
        return Ok(false);
    }
    let options = SqliteConnectOptions::new().filename(path).read_only(true);
    let pool = match SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
    {
        Ok(pool) => pool,
        Err(_) => return Ok(false),
    };

    let integrity = sqlx::query("PRAGMA integrity_check;")
        .fetch_optional(&pool)
        .await
        .ok()
        .flatten()
        .and_then(|row| row.try_get::<String, _>(0).ok());

    if !matches!(integrity.as_deref(), Some("ok")) {
        pool.close().await;
        return Ok(false);
    }

    let has_sessions = sqlx::query(
        "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'sessions' LIMIT 1",
    )
    .fetch_optional(&pool)
    .await
    .ok()
    .flatten()
    .is_some();

    pool.close().await;
    Ok(has_sessions)
}

async fn table_columns(
    conn: &mut sqlx::SqliteConnection,
    schema: &'static str,
    table: &str,
) -> Result<Vec<String>, DomainError> {
    let sql = format!("PRAGMA {schema}.table_info({})", quote_ident(table));
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
        .fetch_all(&mut *conn)
        .await
        .map_err(storage_err)?;
    let mut cols = Vec::with_capacity(rows.len());
    for row in rows {
        let name: String = row.try_get("name").map_err(storage_err)?;
        cols.push(name);
    }
    Ok(cols)
}

async fn run_restore_copy(
    conn: &mut sqlx::SqliteConnection,
    src_path: &Path,
) -> Result<(), DomainError> {
    let escaped_src = escape_sqlite_literal(src_path)?;
    conn.execute("PRAGMA foreign_keys = OFF;")
        .await
        .map_err(storage_err)?;

    let attach_sql = format!("ATTACH DATABASE '{escaped_src}' AS restore_src;");
    if let Err(err) = conn.execute(sqlx::AssertSqlSafe(attach_sql)).await {
        let _ = conn.execute("PRAGMA foreign_keys = ON;").await;
        return Err(storage_err(err));
    }

    let inner = async {
        conn.execute("BEGIN IMMEDIATE;")
            .await
            .map_err(storage_err)?;

        let main_tables = sqlx::query(
            "SELECT name FROM main.sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name != '_sqlx_migrations' ORDER BY name",
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(storage_err)?;

        let src_tables_rows = sqlx::query(
            "SELECT name FROM restore_src.sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
        )
        .fetch_all(&mut *conn)
        .await
        .map_err(storage_err)?;
        let src_tables: HashSet<String> = src_tables_rows
            .into_iter()
            .filter_map(|r| r.try_get::<String, _>("name").ok())
            .collect();

        for row in main_tables {
            let table: String = row.try_get("name").map_err(storage_err)?;
            let q_table = quote_ident(&table);
            let del_sql = format!("DELETE FROM main.{q_table};");
            conn.execute(sqlx::AssertSqlSafe(del_sql))
                .await
                .map_err(storage_err)?;

            if !src_tables.contains(&table) {
                continue;
            }

            let main_cols = table_columns(conn, "main", &table).await?;
            let src_cols: HashSet<String> = table_columns(conn, "restore_src", &table)
                .await?
                .into_iter()
                .collect();
            let common_cols: Vec<String> = main_cols
                .into_iter()
                .filter(|c| src_cols.contains(c))
                .map(|c| quote_ident(&c))
                .collect();
            if common_cols.is_empty() {
                continue;
            }
            let col_list = common_cols.join(", ");
            let insert_sql = format!(
                "INSERT INTO main.{q_table} ({col_list}) SELECT {col_list} FROM restore_src.{q_table};"
            );
            conn.execute(sqlx::AssertSqlSafe(insert_sql))
                .await
                .map_err(storage_err)?;
        }

        conn.execute("COMMIT;").await.map_err(storage_err)?;
        Ok::<(), DomainError>(())
    }
    .await;

    if inner.is_err() {
        let _ = conn.execute("ROLLBACK;").await;
    }
    let detach_res = conn.execute("DETACH DATABASE restore_src;").await;
    let fk_res = conn.execute("PRAGMA foreign_keys = ON;").await;

    inner?;
    detach_res.map_err(storage_err)?;
    fk_res.map_err(storage_err)?;

    let check = sqlx::query("PRAGMA integrity_check;")
        .fetch_optional(&mut *conn)
        .await
        .map_err(storage_err)?
        .and_then(|row| row.try_get::<String, _>(0).ok());

    if !matches!(check.as_deref(), Some("ok")) {
        return Err(DomainError::Storage(format!(
            "PRAGMA integrity_check falló tras restaurar: {}",
            check.unwrap_or_else(|| "desconocido".to_string())
        )));
    }

    Ok(())
}

impl BackupStore for SqliteStorage {
    fn create_backup(
        &self,
        backup_dir: &str,
        filename: &str,
    ) -> BoxFuture<'_, Result<BackupInfo, DomainError>> {
        let dir = PathBuf::from(backup_dir);
        let name = filename.to_string();
        Box::pin(async move {
            validate_backup_filename(&name)?;
            let dest = dir.join(&name);
            if let Some(active_path) = self.db_path() {
                if is_same_path(active_path, &dest) {
                    return Err(DomainError::Storage(
                        "no se puede sobrescribir la base de datos activa".to_string(),
                    ));
                }
            }
            vacuum_into_file(&self.pool, &dest).await
        })
    }

    fn list_backups(
        &self,
        backup_dir: &str,
    ) -> BoxFuture<'_, Result<Vec<BackupInfo>, DomainError>> {
        let dir = PathBuf::from(backup_dir);
        Box::pin(async move {
            if !dir.exists() {
                return Ok(Vec::new());
            }
            let entries = std::fs::read_dir(&dir).map_err(storage_err)?;
            let mut items = Vec::new();
            for entry in entries {
                let entry = match entry {
                    Ok(e) => e,
                    Err(_) => continue,
                };
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let filename = match path.file_name().and_then(|n| n.to_str()) {
                    Some(n)
                        if !n.starts_with('.')
                            && (n.ends_with(".sqlite") || n.ends_with(".db")) =>
                    {
                        n.to_string()
                    }
                    _ => continue,
                };
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                let created_at_ms = meta
                    .modified()
                    .or_else(|_| meta.created())
                    .map(system_time_to_ms)
                    .unwrap_or(0);
                items.push(BackupInfo {
                    filename,
                    path: path.to_string_lossy().to_string(),
                    size_bytes: meta.len(),
                    created_at_ms,
                });
            }
            items.sort_by(|a, b| {
                b.created_at_ms
                    .cmp(&a.created_at_ms)
                    .then_with(|| b.filename.cmp(&a.filename))
            });
            Ok(items)
        })
    }

    fn prune_backups(
        &self,
        backup_dir: &str,
        keep_latest: usize,
    ) -> BoxFuture<'_, Result<u32, DomainError>> {
        let dir = PathBuf::from(backup_dir);
        Box::pin(async move {
            if !dir.exists() {
                return Ok(0);
            }
            let entries = std::fs::read_dir(&dir).map_err(storage_err)?;
            let mut daily_files: Vec<(String, PathBuf)> = Vec::new();
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    if is_daily_auto_backup(name) {
                        daily_files.push((name.to_string(), path));
                    }
                }
            }
            daily_files.sort_by(|a, b| b.0.cmp(&a.0));
            let mut removed = 0_u32;
            for (_, path) in daily_files.into_iter().skip(keep_latest) {
                if std::fs::remove_file(&path).is_ok() {
                    removed = removed.saturating_add(1);
                }
            }
            Ok(removed)
        })
    }

    fn verify_backup_integrity(
        &self,
        backup_path: &str,
    ) -> BoxFuture<'_, Result<bool, DomainError>> {
        let path = PathBuf::from(backup_path);
        Box::pin(async move { verify_sqlite_integrity_file(&path).await })
    }

    fn restore_from_backup(
        &self,
        backup_path: &str,
        safety_backup_dir: Option<&str>,
    ) -> BoxFuture<'_, Result<BackupRestoreReport, DomainError>> {
        let src_path = PathBuf::from(backup_path);
        let safety_dir = safety_backup_dir.map(PathBuf::from);
        Box::pin(async move {
            if let Some(active_path) = self.db_path() {
                if is_same_path(active_path, &src_path) {
                    return Err(DomainError::Storage(
                        "no se puede restaurar usando la base de datos activa como origen"
                            .to_string(),
                    ));
                }
            }
            if !verify_sqlite_integrity_file(&src_path).await? {
                return Err(DomainError::Storage(
                    "el archivo de backup no supera PRAGMA integrity_check o no es válido"
                        .to_string(),
                ));
            }

            let safety_backup_path = if let Some(dir) = safety_dir {
                let now_ms = system_time_to_ms(SystemTime::now());
                let safety_dest = dir.join(format!("pomodorum-pre-restore-{now_ms}.sqlite"));
                let info = vacuum_into_file(&self.pool, &safety_dest).await?;
                Some(info.path)
            } else {
                None
            };

            let mut conn = self.pool.acquire().await.map_err(storage_err)?;
            run_restore_copy(&mut conn, &src_path).await?;

            Ok(BackupRestoreReport {
                restored_from: src_path.to_string_lossy().to_string(),
                safety_backup_path,
                integrity_ok: true,
            })
        })
    }
}
