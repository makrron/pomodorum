use pomodorum_domain::{BoxFuture, DomainError, Preferences, PreferencesRepository};
use pomodorum_sync_protocol::{SyncEntityType, SyncOpKind};
use sqlx::Row;

use super::helpers::storage_err;
use crate::outbox::enqueue_outbox;
use crate::SqliteStorage;

const PREFERENCES_KEY: &str = "user_preferences";

impl PreferencesRepository for SqliteStorage {
    fn load(&self) -> BoxFuture<'_, Result<Preferences, DomainError>> {
        Box::pin(async move {
            let row = sqlx::query("SELECT value_json FROM preferences WHERE key = ?")
                .bind(PREFERENCES_KEY)
                .fetch_optional(&self.pool)
                .await
                .map_err(storage_err)?;

            match row {
                Some(row) => {
                    let raw: String = row.get("value_json");
                    serde_json::from_str(&raw).map_err(storage_err)
                }
                None => Ok(Preferences::default()),
            }
        })
    }

    fn save(&self, prefs: &Preferences) -> BoxFuture<'_, Result<(), DomainError>> {
        let prefs = prefs.clone();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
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
            .bind(&value_json)
            .bind(prefs.updated_at_ms)
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;

            enqueue_outbox(
                &mut tx,
                SyncEntityType::Preferences,
                PREFERENCES_KEY,
                SyncOpKind::Upsert,
                &prefs,
                prefs.updated_at_ms,
            )
            .await?;

            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }
}
