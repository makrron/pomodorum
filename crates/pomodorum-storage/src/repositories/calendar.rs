use pomodorum_domain::{
    BoxFuture, CalendarAccount, CalendarAccountId, CalendarExportStatus, CalendarProviderKind,
    CalendarRepository, CalendarSubcalendar, DomainError, ExternalCalendarEvent, ExternalEventId,
    SessionCalendarExport, SessionId,
};
use pomodorum_sync_protocol::{SyncEntityType, SyncOpKind};
use serde_json::json;
use sqlx::{sqlite::SqliteRow, Row};

use super::helpers::{parse_uuid, storage_err};
use crate::outbox::enqueue_outbox;
use crate::SqliteStorage;

fn provider_to_str(provider: CalendarProviderKind) -> &'static str {
    match provider {
        CalendarProviderKind::IcsFeed => "ics_feed",
        CalendarProviderKind::CalDav => "cal_dav",
        CalendarProviderKind::SystemNative => "system_native",
        CalendarProviderKind::Google => "google",
        CalendarProviderKind::Microsoft => "microsoft",
    }
}

fn str_to_provider(raw: &str) -> Result<CalendarProviderKind, DomainError> {
    match raw {
        "ics_feed" => Ok(CalendarProviderKind::IcsFeed),
        "cal_dav" => Ok(CalendarProviderKind::CalDav),
        "system_native" => Ok(CalendarProviderKind::SystemNative),
        "google" => Ok(CalendarProviderKind::Google),
        "microsoft" => Ok(CalendarProviderKind::Microsoft),
        other => Err(DomainError::Storage(format!(
            "proveedor de calendario desconocido: {other}"
        ))),
    }
}

fn export_status_to_str(status: CalendarExportStatus) -> &'static str {
    match status {
        CalendarExportStatus::Pending => "pending",
        CalendarExportStatus::Synced => "synced",
        CalendarExportStatus::DeletePending => "delete_pending",
        CalendarExportStatus::Failed => "failed",
    }
}

fn str_to_export_status(raw: &str) -> Result<CalendarExportStatus, DomainError> {
    match raw {
        "pending" => Ok(CalendarExportStatus::Pending),
        "synced" => Ok(CalendarExportStatus::Synced),
        "delete_pending" => Ok(CalendarExportStatus::DeletePending),
        "failed" => Ok(CalendarExportStatus::Failed),
        other => Err(DomainError::Storage(format!(
            "estado de exportación desconocido: {other}"
        ))),
    }
}

fn map_calendar_account_row(row: &SqliteRow) -> Result<CalendarAccount, DomainError> {
    let id_raw: String = row.get("id");
    let provider_raw: String = row.get("provider");
    let read_int: i64 = row.get("read_enabled");
    let write_int: i64 = row.get("write_target");
    let subcals_raw: String = row.get("subcalendars_json");
    let subcalendars: Vec<CalendarSubcalendar> =
        serde_json::from_str(&subcals_raw).unwrap_or_default();
    Ok(CalendarAccount {
        id: CalendarAccountId(parse_uuid(&id_raw)?),
        provider: str_to_provider(&provider_raw)?,
        display_name: row.get("display_name"),
        endpoint_url: row.get("endpoint_url"),
        calendar_href: row.get("calendar_href"),
        username: row.get("username"),
        color_hex: row.get("color_hex"),
        read_enabled: read_int != 0,
        write_target: write_int != 0,
        subcalendars,
        sync_cursor: row.get("sync_cursor"),
        last_synced_at_ms: row.get("last_synced_at_ms"),
        last_error: row.get("last_error"),
        created_at_ms: row.get("created_at_ms"),
        updated_at_ms: row.get("updated_at_ms"),
        deleted_at_ms: row.get("deleted_at_ms"),
    })
}

fn map_external_event_row(row: &SqliteRow) -> Result<ExternalCalendarEvent, DomainError> {
    let id_raw: String = row.get("id");
    let acc_raw: String = row.get("account_id");
    let all_day_int: i64 = row.get("all_day");
    let export_int: i64 = row.get("is_pomodorum_export");
    Ok(ExternalCalendarEvent {
        id: ExternalEventId(parse_uuid(&id_raw)?),
        account_id: CalendarAccountId(parse_uuid(&acc_raw)?),
        external_uid: row.get("external_uid"),
        title: row.get("title"),
        description: row.get("description"),
        location: row.get("location"),
        meeting_url: row.get("meeting_url"),
        starts_at_ms: row.get("starts_at_ms"),
        ends_at_ms: row.get("ends_at_ms"),
        all_day: all_day_int != 0,
        color_hex: row.get("color_hex"),
        calendar_name: row.get("calendar_name"),
        is_pomodorum_export: export_int != 0,
        updated_at_ms: row.get("updated_at_ms"),
    })
}

fn map_calendar_export_row(row: &SqliteRow) -> Result<SessionCalendarExport, DomainError> {
    let sid_raw: String = row.get("session_id");
    let acc_raw: String = row.get("account_id");
    let status_raw: String = row.get("status");
    Ok(SessionCalendarExport {
        session_id: SessionId(parse_uuid(&sid_raw)?),
        account_id: CalendarAccountId(parse_uuid(&acc_raw)?),
        external_uid: row.get("external_uid"),
        external_etag: row.get("external_etag"),
        status: str_to_export_status(&status_raw)?,
        last_error: row.get("last_error"),
        updated_at_ms: row.get("updated_at_ms"),
    })
}

impl CalendarRepository for SqliteStorage {
    fn list_accounts(&self) -> BoxFuture<'_, Result<Vec<CalendarAccount>, DomainError>> {
        Box::pin(async move {
            let rows = sqlx::query(
                r#"
                SELECT id, provider, display_name, endpoint_url, calendar_href, username,
                       color_hex, read_enabled, write_target, subcalendars_json, sync_cursor,
                       last_synced_at_ms, last_error, created_at_ms, updated_at_ms, deleted_at_ms
                FROM calendar_accounts
                WHERE deleted_at_ms IS NULL
                ORDER BY created_at_ms ASC
                "#,
            )
            .fetch_all(&self.pool)
            .await
            .map_err(storage_err)?;

            rows.iter().map(map_calendar_account_row).collect()
        })
    }

    fn find_account(
        &self,
        id: CalendarAccountId,
    ) -> BoxFuture<'_, Result<Option<CalendarAccount>, DomainError>> {
        Box::pin(async move {
            let row = sqlx::query(
                r#"
                SELECT id, provider, display_name, endpoint_url, calendar_href, username,
                       color_hex, read_enabled, write_target, subcalendars_json, sync_cursor,
                       last_synced_at_ms, last_error, created_at_ms, updated_at_ms, deleted_at_ms
                FROM calendar_accounts
                WHERE id = ? AND deleted_at_ms IS NULL
                "#,
            )
            .bind(id.0.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(storage_err)?;

            row.as_ref().map(map_calendar_account_row).transpose()
        })
    }

    fn upsert_account(&self, account: &CalendarAccount) -> BoxFuture<'_, Result<(), DomainError>> {
        let account = account.clone();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let id_str = account.id.0.to_string();

            if account.write_target {
                let flipped_rows = sqlx::query(
                    r#"
                    SELECT id, provider, display_name, endpoint_url, calendar_href, username,
                           color_hex, read_enabled, subcalendars_json, created_at_ms, deleted_at_ms
                    FROM calendar_accounts
                    WHERE id != ? AND write_target = 1 AND deleted_at_ms IS NULL
                    "#,
                )
                .bind(&id_str)
                .fetch_all(&mut *tx)
                .await
                .map_err(storage_err)?;

                sqlx::query(
                    "UPDATE calendar_accounts SET write_target = 0, updated_at_ms = ? WHERE id != ? AND write_target = 1 AND deleted_at_ms IS NULL",
                )
                .bind(account.updated_at_ms)
                .bind(&id_str)
                .execute(&mut *tx)
                .await
                .map_err(storage_err)?;

                for row in flipped_rows {
                    let sib_id: String = row.get("id");
                    enqueue_outbox(
                        &mut tx,
                        SyncEntityType::CalendarAccount,
                        &sib_id,
                        SyncOpKind::Upsert,
                        &json!({
                            "id": sib_id,
                            "provider": row.get::<String, _>("provider"),
                            "display_name": row.get::<String, _>("display_name"),
                            "endpoint_url": row.get::<String, _>("endpoint_url"),
                            "calendar_href": row.get::<Option<String>, _>("calendar_href"),
                            "username": row.get::<Option<String>, _>("username"),
                            "color_hex": row.get::<String, _>("color_hex"),
                            "read_enabled": row.get::<i64, _>("read_enabled") != 0,
                            "write_target": false,
                            "subcalendars_json": row.get::<String, _>("subcalendars_json"),
                            "created_at_ms": row.get::<i64, _>("created_at_ms"),
                            "updated_at_ms": account.updated_at_ms,
                            "deleted_at_ms": row.get::<Option<i64>, _>("deleted_at_ms"),
                        }),
                        account.updated_at_ms,
                    )
                    .await?;
                }
            }

            let subcalendars_json =
                serde_json::to_string(&account.subcalendars).map_err(storage_err)?;

            sqlx::query(
                r#"
                INSERT INTO calendar_accounts (
                    id, provider, display_name, endpoint_url, calendar_href, username,
                    color_hex, read_enabled, write_target, subcalendars_json, sync_cursor,
                    last_synced_at_ms, last_error, created_at_ms, updated_at_ms, deleted_at_ms
                )
                VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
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
                    sync_cursor = excluded.sync_cursor,
                    last_synced_at_ms = excluded.last_synced_at_ms,
                    last_error = excluded.last_error,
                    updated_at_ms = excluded.updated_at_ms,
                    deleted_at_ms = excluded.deleted_at_ms
                "#,
            )
            .bind(&id_str)
            .bind(provider_to_str(account.provider))
            .bind(&account.display_name)
            .bind(&account.endpoint_url)
            .bind(&account.calendar_href)
            .bind(&account.username)
            .bind(&account.color_hex)
            .bind(i64::from(account.read_enabled))
            .bind(i64::from(account.write_target))
            .bind(&subcalendars_json)
            .bind(&account.sync_cursor)
            .bind(account.last_synced_at_ms)
            .bind(&account.last_error)
            .bind(account.created_at_ms)
            .bind(account.updated_at_ms)
            .bind(account.deleted_at_ms)
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;

            enqueue_outbox(
                &mut tx,
                SyncEntityType::CalendarAccount,
                &id_str,
                SyncOpKind::Upsert,
                &json!({
                    "id": id_str,
                    "provider": provider_to_str(account.provider),
                    "display_name": account.display_name,
                    "endpoint_url": account.endpoint_url,
                    "calendar_href": account.calendar_href,
                    "username": account.username,
                    "color_hex": account.color_hex,
                    "read_enabled": account.read_enabled,
                    "write_target": account.write_target,
                    "subcalendars_json": subcalendars_json,
                    "created_at_ms": account.created_at_ms,
                    "updated_at_ms": account.updated_at_ms,
                    "deleted_at_ms": account.deleted_at_ms,
                }),
                account.updated_at_ms,
            )
            .await?;

            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn soft_delete_account(
        &self,
        id: CalendarAccountId,
        deleted_at_ms: i64,
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let id_str = id.0.to_string();

            sqlx::query("DELETE FROM external_calendar_events WHERE account_id = ?")
                .bind(&id_str)
                .execute(&mut *tx)
                .await
                .map_err(storage_err)?;

            let result = sqlx::query(
                r#"
                UPDATE calendar_accounts
                SET deleted_at_ms = ?, updated_at_ms = ?, write_target = 0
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
                    entity: "calendar_account",
                    id: id_str,
                });
            }

            enqueue_outbox(
                &mut tx,
                SyncEntityType::CalendarAccount,
                &id_str,
                SyncOpKind::Delete,
                &json!({
                    "id": id_str,
                    "deleted_at_ms": deleted_at_ms,
                }),
                deleted_at_ms,
            )
            .await?;

            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn replace_events_in_window(
        &self,
        account_id: CalendarAccountId,
        window_start_ms: i64,
        window_end_ms: i64,
        events: &[ExternalCalendarEvent],
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        let events = events.to_vec();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let acc_str = account_id.0.to_string();

            sqlx::query(
                r#"
                DELETE FROM external_calendar_events
                WHERE account_id = ?
                  AND ends_at_ms > ?
                  AND starts_at_ms < ?
                "#,
            )
            .bind(&acc_str)
            .bind(window_start_ms)
            .bind(window_end_ms)
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;

            for ev in &events {
                sqlx::query(
                    r#"
                    INSERT OR REPLACE INTO external_calendar_events (
                        id, account_id, external_uid, title, description, location,
                        meeting_url, starts_at_ms, ends_at_ms, all_day,
                        color_hex, calendar_name, is_pomodorum_export, updated_at_ms
                    )
                    VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                    "#,
                )
                .bind(ev.id.0.to_string())
                .bind(&acc_str)
                .bind(&ev.external_uid)
                .bind(&ev.title)
                .bind(&ev.description)
                .bind(&ev.location)
                .bind(&ev.meeting_url)
                .bind(ev.starts_at_ms)
                .bind(ev.ends_at_ms)
                .bind(i64::from(ev.all_day))
                .bind(&ev.color_hex)
                .bind(&ev.calendar_name)
                .bind(i64::from(ev.is_pomodorum_export))
                .bind(ev.updated_at_ms)
                .execute(&mut *tx)
                .await
                .map_err(storage_err)?;
            }

            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn list_events_in_range(
        &self,
        start_ms: i64,
        end_ms: i64,
    ) -> BoxFuture<'_, Result<Vec<ExternalCalendarEvent>, DomainError>> {
        Box::pin(async move {
            let rows = sqlx::query(
                r#"
                SELECT e.id, e.account_id, e.external_uid, e.title, e.description, e.location,
                       e.meeting_url, e.starts_at_ms, e.ends_at_ms, e.all_day,
                       e.color_hex, e.calendar_name, e.is_pomodorum_export, e.updated_at_ms
                FROM external_calendar_events e
                INNER JOIN calendar_accounts a ON a.id = e.account_id
                WHERE a.deleted_at_ms IS NULL
                  AND a.read_enabled = 1
                  AND e.ends_at_ms > ?
                  AND e.starts_at_ms < ?
                ORDER BY e.all_day DESC, e.starts_at_ms ASC
                "#,
            )
            .bind(start_ms)
            .bind(end_ms)
            .fetch_all(&self.pool)
            .await
            .map_err(storage_err)?;

            rows.iter().map(map_external_event_row).collect()
        })
    }

    fn upsert_export(
        &self,
        export: &SessionCalendarExport,
    ) -> BoxFuture<'_, Result<(), DomainError>> {
        let export = export.clone();
        Box::pin(async move {
            let mut tx = self.pool.begin().await.map_err(storage_err)?;
            let sid_str = export.session_id.0.to_string();
            let aid_str = export.account_id.0.to_string();
            let status_str = export_status_to_str(export.status);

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
            .bind(&sid_str)
            .bind(&aid_str)
            .bind(&export.external_uid)
            .bind(&export.external_etag)
            .bind(status_str)
            .bind(&export.last_error)
            .bind(export.updated_at_ms)
            .execute(&mut *tx)
            .await
            .map_err(storage_err)?;

            let entity_id = format!("{sid_str}:{aid_str}");
            enqueue_outbox(
                &mut tx,
                SyncEntityType::SessionCalendarExport,
                &entity_id,
                SyncOpKind::Upsert,
                &json!({
                    "session_id": sid_str,
                    "account_id": aid_str,
                    "external_uid": export.external_uid,
                    "external_etag": export.external_etag,
                    "status": status_str,
                    "last_error": export.last_error,
                    "updated_at_ms": export.updated_at_ms,
                }),
                export.updated_at_ms,
            )
            .await?;

            tx.commit().await.map_err(storage_err)?;
            Ok(())
        })
    }

    fn list_pending_exports(
        &self,
        limit: u32,
    ) -> BoxFuture<'_, Result<Vec<SessionCalendarExport>, DomainError>> {
        Box::pin(async move {
            let rows = sqlx::query(
                r#"
                SELECT session_id, account_id, external_uid, external_etag,
                       status, last_error, updated_at_ms
                FROM session_calendar_exports
                WHERE status IN ('pending', 'delete_pending', 'failed')
                ORDER BY updated_at_ms ASC
                LIMIT ?
                "#,
            )
            .bind(i64::from(limit))
            .fetch_all(&self.pool)
            .await
            .map_err(storage_err)?;

            rows.iter().map(map_calendar_export_row).collect()
        })
    }

    fn find_export_by_session(
        &self,
        session_id: SessionId,
    ) -> BoxFuture<'_, Result<Option<SessionCalendarExport>, DomainError>> {
        Box::pin(async move {
            let row = sqlx::query(
                r#"
                SELECT session_id, account_id, external_uid, external_etag,
                       status, last_error, updated_at_ms
                FROM session_calendar_exports
                WHERE session_id = ?
                LIMIT 1
                "#,
            )
            .bind(session_id.0.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(storage_err)?;

            row.as_ref().map(map_calendar_export_row).transpose()
        })
    }
}
