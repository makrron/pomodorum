//! Transporte 1: Carpeta *Append-Only* (Drive / iCloud / OneDrive / Dropbox / Nextcloud / Syncthing).
//!
//! Cada dispositivo escribe únicamente archivos `.pds` inmutables dentro de su
//! subcarpeta `devices/<device_id>/` usando escritura atómica (`.tmp` -> `rename`)
//! y lee únicamente las subcarpetas de otros dispositivos mediante cursores locales.

use std::fs;
use std::path::{Path, PathBuf};

use pomodorum_domain::DomainError;
use pomodorum_sync_protocol::{SyncEnvelope, SyncOperation, SYNC_PROTOCOL_VERSION};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::SqliteStorage;

const COMPACTION_THRESHOLD_FILES: usize = 50;

fn storage_err(e: impl std::fmt::Display) -> DomainError {
    DomainError::Storage(e.to_string())
}

/// Resumen de una sincronización completa sobre carpeta *append-only*.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderSyncReport {
    pub pushed_ops: usize,
    pub pulled_files: usize,
    pub applied: usize,
    pub skipped_duplicate: usize,
    pub skipped_stale: usize,
    pub bootstrapped: bool,
    pub compacted: bool,
}

#[derive(Serialize)]
struct FolderSchemaManifest {
    protocol_version: u16,
    format: &'static str,
}

fn write_file_atomic(target: &Path, bytes: &[u8]) -> Result<(), DomainError> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(storage_err)?;
    }
    let tmp_name = format!(
        ".tmp-{}-{}",
        target
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("batch"),
        Uuid::now_v7()
    );
    let tmp_path = target.with_file_name(tmp_name);
    fs::write(&tmp_path, bytes).map_err(storage_err)?;
    fs::rename(&tmp_path, target).map_err(storage_err)?;
    Ok(())
}

fn list_sorted_pds_files(dir: &Path) -> Result<Vec<PathBuf>, DomainError> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).map_err(storage_err)? {
        let entry = entry.map_err(storage_err)?;
        let path = entry.path();
        if path.is_file()
            && path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|name| !name.starts_with('.') && name.ends_with(".pds"))
        {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn build_envelope(
    device_id: Uuid,
    device_name: &str,
    now_ms: i64,
    is_checkpoint: bool,
    ops: Vec<SyncOperation>,
    e2ee_enabled: bool,
    passphrase: Option<&str>,
) -> Result<SyncEnvelope, DomainError> {
    let batch_id = Uuid::now_v7();
    if e2ee_enabled {
        let pass = passphrase.filter(|p| !p.is_empty()).ok_or_else(|| {
            DomainError::Storage(
                "el cifrado E2EE está activo pero falta la frase de paso".to_string(),
            )
        })?;
        SyncEnvelope::new_encrypted(
            batch_id,
            device_id,
            device_name,
            now_ms,
            is_checkpoint,
            &ops,
            pass,
        )
        .map_err(storage_err)
    } else {
        let filtered = pomodorum_sync_protocol::filter_plaintext_operations(ops, false);
        Ok(SyncEnvelope::new_plaintext(
            batch_id,
            device_id,
            device_name,
            now_ms,
            is_checkpoint,
            filtered,
        ))
    }
}

fn delta_filename(now_ms: i64, max_seq: i64, batch_id: Uuid) -> String {
    let ts = u64::try_from(now_ms.max(0)).unwrap_or(0);
    let seq = u64::try_from(max_seq.max(0)).unwrap_or(0);
    format!("delta-{ts:013}-{seq:010}-{batch_id}.pds")
}

/// Motor de sincronización sobre carpeta local o sincronizada por nube/Syncthing.
pub struct FolderAppendOnlySync;

impl FolderAppendOnlySync {
    /// Ejecuta una pasada completa de push + pull + compactación sobre `folder`.
    pub async fn sync_once(
        storage: &SqliteStorage,
        folder: &Path,
        passphrase: Option<&str>,
        now_ms: i64,
    ) -> Result<FolderSyncReport, DomainError> {
        let cfg = storage.load_or_init_sync_config(now_ms).await?;
        let res = Self::sync_inner(storage, folder, passphrase, now_ms, &cfg).await;
        match &res {
            Ok(_) => {
                let _ = storage.record_sync_outcome(now_ms, None).await;
            }
            Err(err) => {
                let _ = storage
                    .record_sync_outcome(now_ms, Some(&err.to_string()))
                    .await;
            }
        }
        res
    }

    async fn sync_inner(
        storage: &SqliteStorage,
        folder: &Path,
        passphrase: Option<&str>,
        now_ms: i64,
        cfg: &crate::sync_store::SyncConfigRecord,
    ) -> Result<FolderSyncReport, DomainError> {
        let devices_root = folder.join("devices");
        let own_dir = devices_root.join(cfg.device_id.to_string());
        fs::create_dir_all(&own_dir).map_err(storage_err)?;

        let schema_path = folder.join("schema.json");
        if !schema_path.exists() {
            let manifest = FolderSchemaManifest {
                protocol_version: SYNC_PROTOCOL_VERSION,
                format: "pomodorum-append-only-v1",
            };
            let bytes = serde_json::to_vec_pretty(&manifest).map_err(storage_err)?;
            write_file_atomic(&schema_path, &bytes)?;
        }

        let mut report = FolderSyncReport::default();
        let transport_key = format!("folder:{}", folder.to_string_lossy());
        let own_files = list_sorted_pds_files(&own_dir)?;
        let should_bootstrap = own_files.is_empty()
            && !storage
                .has_peer_cursors_for_transport(&transport_key)
                .await?;

        // 1. Push (Bootstrap inicial si es el primer sync del dispositivo, o deltas pendientes de sync_outbox)
        if should_bootstrap {
            let snapshot_ops = storage
                .export_full_snapshot_operations(cfg.device_id)
                .await?;
            if !snapshot_ops.is_empty() {
                let env = build_envelope(
                    cfg.device_id,
                    &cfg.device_name,
                    now_ms,
                    true,
                    snapshot_ops.clone(),
                    cfg.e2ee_enabled,
                    passphrase,
                )?;
                let target = own_dir.join(delta_filename(now_ms, env.max_seq, env.batch_id));
                let bytes = serde_json::to_vec(&env).map_err(storage_err)?;
                write_file_atomic(&target, &bytes)?;
                report.pushed_ops = snapshot_ops.len();
                report.bootstrapped = true;
            }
            storage.mark_all_pending_outbox_sent(now_ms).await?;
        } else {
            let pending = storage.pending_outbox_entries(2_000).await?;
            if !pending.is_empty() {
                let mut ops = Vec::with_capacity(pending.len());
                let mut op_ids = Vec::with_capacity(pending.len());
                for entry in &pending {
                    ops.push(
                        SyncOperation::from_outbox_entry(entry, cfg.device_id)
                            .map_err(storage_err)?,
                    );
                    op_ids.push(entry.op_id);
                }
                let env = build_envelope(
                    cfg.device_id,
                    &cfg.device_name,
                    now_ms,
                    false,
                    ops,
                    cfg.e2ee_enabled,
                    passphrase,
                )?;
                let target = own_dir.join(delta_filename(now_ms, env.max_seq, env.batch_id));
                let bytes = serde_json::to_vec(&env).map_err(storage_err)?;
                write_file_atomic(&target, &bytes)?;
                storage.mark_outbox_sent(&op_ids, now_ms).await?;
                report.pushed_ops = op_ids.len();
            }
        }

        // 2. Pull de todos los demás dispositivos en `devices/`
        let own_id_str = cfg.device_id.to_string();
        if devices_root.exists() {
            let mut peer_dirs = Vec::new();
            for entry in fs::read_dir(&devices_root).map_err(storage_err)? {
                let entry = entry.map_err(storage_err)?;
                let path = entry.path();
                if path.is_dir() {
                    if let Some(peer_name) = path.file_name().and_then(|n| n.to_str()) {
                        if !peer_name.starts_with('.') && peer_name != own_id_str {
                            peer_dirs.push((peer_name.to_string(), path));
                        }
                    }
                }
            }
            peer_dirs.sort_by(|a, b| a.0.cmp(&b.0));

            for (peer_id, peer_dir) in peer_dirs {
                let last_cursor = storage.get_peer_cursor(&transport_key, &peer_id).await?;
                let files = list_sorted_pds_files(&peer_dir)?;
                for file_path in files {
                    let Some(file_name) = file_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(str::to_string)
                    else {
                        continue;
                    };
                    if let Some(cursor) = &last_cursor {
                        if file_name <= *cursor {
                            continue;
                        }
                    }

                    let raw = fs::read(&file_path).map_err(storage_err)?;
                    let env: SyncEnvelope = serde_json::from_slice(&raw).map_err(storage_err)?;
                    let ops = env.extract_operations(passphrase).map_err(storage_err)?;
                    let apply_res = storage.apply_remote_operations(&ops, now_ms).await?;

                    report.pulled_files += 1;
                    report.applied += apply_res.applied;
                    report.skipped_duplicate += apply_res.skipped_duplicate;
                    report.skipped_stale += apply_res.skipped_stale;

                    storage
                        .set_peer_cursor(&transport_key, &peer_id, &file_name, now_ms)
                        .await?;
                }
            }
        }

        // 3. Compactación propia si el historial del dispositivo supera el umbral
        let current_own_files = list_sorted_pds_files(&own_dir)?;
        if current_own_files.len() > COMPACTION_THRESHOLD_FILES {
            let snapshot_ops = storage
                .export_full_snapshot_operations(cfg.device_id)
                .await?;
            if !snapshot_ops.is_empty() {
                let env = build_envelope(
                    cfg.device_id,
                    &cfg.device_name,
                    now_ms,
                    true,
                    snapshot_ops,
                    cfg.e2ee_enabled,
                    passphrase,
                )?;
                let target = own_dir.join(delta_filename(now_ms, env.max_seq, env.batch_id));
                let bytes = serde_json::to_vec(&env).map_err(storage_err)?;
                write_file_atomic(&target, &bytes)?;
                for old in current_own_files {
                    if old != target {
                        let _ = fs::remove_file(old);
                    }
                }
                report.compacted = true;
            }
        }

        Ok(report)
    }
}
