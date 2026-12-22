use std::sync::Arc;

use jiff::tz::TimeZone;
use pomodorum_domain::*;

use crate::time_utils::*;
use crate::types::*;
use crate::AppService;

impl AppService {
    fn backup_store_and_dir(&self) -> Result<(&Arc<dyn BackupStore>, &str), AppError> {
        self.backups
            .as_ref()
            .map(|(store, dir)| (store, dir.as_str()))
            .ok_or_else(|| {
                AppError::Domain(DomainError::Storage("backup store no configurado".into()))
            })
    }

    /// Crea la copia diaria rotativa de SQLite si aún no existe hoy y aplica la retención configurada.
    pub async fn ensure_daily_backup(&self) -> Result<Option<BackupInfo>, AppError> {
        let Ok((store, dir)) = self.backup_store_and_dir() else {
            return Ok(None);
        };
        let prefs = self.preferences.load().await?;
        let (today_iso, _, _) = local_date_and_hm_from_ms(self.clock.now_utc_ms());
        let filename = format!("pomodorum-{today_iso}.sqlite");
        let existing = store.list_backups(dir).await?;
        let created = if existing.iter().any(|b| b.filename == filename) {
            None
        } else {
            Some(store.create_backup(dir, &filename).await?)
        };
        let keep = usize::from(prefs.backup_retention_days.max(1));
        let _ = store.prune_backups(dir, keep).await?;
        Ok(created)
    }

    /// Crea manualmente un respaldo inmediato de SQLite mediante `VACUUM INTO`.
    pub async fn create_backup_now(&self) -> Result<BackupInfo, AppError> {
        let (store, dir) = self.backup_store_and_dir()?;
        let local_dt =
            utc_timestamp_from_ms(self.clock.now_utc_ms()).to_zoned_datetime(TimeZone::system());
        let stamp = local_dt.strftime("%Y-%m-%d-%H%M%S");
        let filename = format!("pomodorum-manual-{stamp}.sqlite");
        Ok(store.create_backup(dir, &filename).await?)
    }

    /// Lista las copias de seguridad locales disponibles.
    pub async fn list_backups(&self) -> Result<Vec<BackupInfo>, AppError> {
        let Ok((store, dir)) = self.backup_store_and_dir() else {
            return Ok(Vec::new());
        };
        Ok(store.list_backups(dir).await?)
    }

    /// Exporta una copia consistente `.sqlite` hacia la ruta elegida por el usuario.
    pub async fn export_backup_to_path(
        &self,
        destination_path: &str,
    ) -> Result<BackupInfo, AppError> {
        let (store, _) = self.backup_store_and_dir()?;
        let path = std::path::Path::new(destination_path.trim());
        let parent = path
            .parent()
            .and_then(|p| p.to_str())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| DomainError::Storage("ruta destino inválida para exportar".into()))?;
        let filename = path.file_name().and_then(|n| n.to_str()).ok_or_else(|| {
            DomainError::Storage("nombre de archivo inválido para exportar".into())
        })?;
        Ok(store.create_backup(parent, filename).await?)
    }

    /// Restaura la base de datos desde una copia verificada con `PRAGMA integrity_check`.
    pub async fn restore_backup(&self, backup_path: &str) -> Result<BackupRestoreReport, AppError> {
        let is_running = {
            let guard = self.runtime.lock().await;
            !matches!(
                guard.timer,
                TimerState::Idle | TimerState::Reflecting { .. }
            )
        };
        if is_running {
            return Err(DomainError::CannotRestoreBackupDuringActiveSession.into());
        }
        let (store, dir) = self.backup_store_and_dir()?;
        let report = store
            .restore_from_backup(backup_path.trim(), Some(dir))
            .await?;
        self.sync_platform_block_rules().await;
        Ok(report)
    }
}
