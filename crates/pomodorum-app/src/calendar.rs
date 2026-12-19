use pomodorum_domain::*;

use crate::commands::*;
use crate::types::*;
use crate::AppService;

impl AppService {
    pub async fn list_calendar_accounts(&self) -> Result<Vec<CalendarAccount>, AppError> {
        let Some(repo) = &self.calendars else {
            return Ok(Vec::new());
        };
        Ok(repo.list_accounts().await?)
    }

    pub async fn discover_system_calendars(&self) -> Result<Vec<SystemCalendarInfo>, AppError> {
        let Some(connector) = &self.calendar_connector else {
            return Ok(Vec::new());
        };
        Ok(connector.discover_system_calendars().await?)
    }

    pub async fn save_calendar_account(
        &self,
        cmd: SaveCalendarAccountCommand,
    ) -> Result<CalendarAccount, AppError> {
        let repo = self.calendars.as_ref().ok_or_else(|| {
            DomainError::Storage("subsistema de calendario no configurado".to_string())
        })?;
        let name = cmd.display_name.trim().to_string();
        if name.is_empty() {
            return Err(DomainError::EmptyCategoryName.into());
        }
        let color = cmd.color_hex.trim().to_string();
        validate_hex_color(&color)?;

        let now = self.clock.now_utc_ms();
        let existing = match cmd.id {
            Some(id) => repo.find_account(id).await?,
            None => None,
        };
        let id = cmd
            .id
            .unwrap_or_else(|| self.ids.next_calendar_account_id());

        let account = CalendarAccount {
            id,
            provider: cmd.provider,
            display_name: name,
            endpoint_url: cmd.endpoint_url.trim().to_string(),
            calendar_href: cmd
                .calendar_href
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .or_else(|| existing.as_ref().and_then(|e| e.calendar_href.clone())),
            username: cmd
                .username
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            color_hex: color,
            read_enabled: cmd.read_enabled,
            write_target: cmd.write_target,
            subcalendars: existing
                .as_ref()
                .map(|e| e.subcalendars.clone())
                .unwrap_or_default(),
            sync_cursor: existing.as_ref().and_then(|e| e.sync_cursor.clone()),
            last_synced_at_ms: existing.as_ref().and_then(|e| e.last_synced_at_ms),
            last_error: None,
            created_at_ms: existing.as_ref().map(|e| e.created_at_ms).unwrap_or(now),
            updated_at_ms: now,
            deleted_at_ms: None,
        };

        repo.upsert_account(&account).await?;

        if let (Some(secrets), Some(secret_val)) = (
            &self.secrets,
            cmd.secret.as_deref().filter(|s| !s.is_empty()),
        ) {
            secrets.set_secret(&format!("calendar:{}", id.0), secret_val)?;
        }

        Ok(account)
    }

    pub async fn update_calendar_subcalendars(
        &self,
        account_id: CalendarAccountId,
        subcalendars: Vec<CalendarSubcalendar>,
        write_calendar_href: Option<String>,
    ) -> Result<CalendarAccount, AppError> {
        let Some(repo) = &self.calendars else {
            return Err(DomainError::NotFound {
                entity: "calendar_account",
                id: account_id.0.to_string(),
            }
            .into());
        };
        let mut account = repo
            .find_account(account_id)
            .await?
            .ok_or(DomainError::NotFound {
                entity: "calendar_account",
                id: account_id.0.to_string(),
            })?;
        account.subcalendars = subcalendars;
        if let Some(href) = write_calendar_href
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
        {
            account.calendar_href = Some(href);
        }
        account.updated_at_ms = self.clock.now_utc_ms();
        repo.upsert_account(&account).await?;
        Ok(account)
    }

    pub async fn delete_calendar_account(&self, id: CalendarAccountId) -> Result<(), AppError> {
        let Some(repo) = &self.calendars else {
            return Ok(());
        };
        repo.soft_delete_account(id, self.clock.now_utc_ms())
            .await?;
        if let Some(secrets) = &self.secrets {
            let _ = secrets.delete_secret(&format!("calendar:{}", id.0));
        }
        Ok(())
    }

    pub async fn list_external_events(
        &self,
        start_utc_ms: i64,
        end_utc_ms: i64,
    ) -> Result<Vec<ExternalCalendarEvent>, AppError> {
        let Some(repo) = &self.calendars else {
            return Ok(Vec::new());
        };
        Ok(repo.list_events_in_range(start_utc_ms, end_utc_ms).await?)
    }

    pub async fn sync_calendars_now(&self) -> Result<CalendarSyncSummary, AppError> {
        let (Some(repo), Some(connector)) = (&self.calendars, &self.calendar_connector) else {
            return Ok(CalendarSyncSummary::default());
        };
        let mut summary = CalendarSyncSummary::default();
        let now = self.clock.now_utc_ms();
        let day_ms: i64 = 86_400_000;
        let window_start = now - 14 * day_ms;
        let window_end = now + 30 * day_ms;

        let accounts = repo.list_accounts().await?;
        for mut acc in accounts {
            if !acc.read_enabled {
                continue;
            }
            let secret = self.secrets.as_ref().and_then(|s| {
                s.get_secret(&format!("calendar:{}", acc.id.0))
                    .ok()
                    .flatten()
            });
            match connector
                .pull_events(&acc, secret.as_deref(), window_start, window_end)
                .await
            {
                Ok(res) => {
                    summary.synced_accounts += 1;
                    if !res.not_modified {
                        summary.imported_events += u32::try_from(res.events.len()).unwrap_or(0);
                        repo.replace_events_in_window(
                            acc.id,
                            window_start,
                            window_end,
                            &res.events,
                        )
                        .await?;
                    }
                    if let Some(cursor) = res.next_cursor {
                        acc.sync_cursor = Some(cursor);
                    }
                    if let Some(href) = res.discovered_calendar_href {
                        if acc.calendar_href.is_none() {
                            acc.calendar_href = Some(href);
                        }
                    }
                    if !res.discovered_subcalendars.is_empty() {
                        acc.subcalendars = res.discovered_subcalendars;
                    }
                    acc.last_synced_at_ms = Some(now);
                    acc.last_error = None;
                    acc.updated_at_ms = now;
                    repo.upsert_account(&acc).await?;
                }
                Err(err) => {
                    let msg = err.to_string();
                    summary.errors.push(format!("{}: {msg}", acc.display_name));
                    acc.last_error = Some(msg);
                    acc.updated_at_ms = now;
                    repo.upsert_account(&acc).await?;
                }
            }
        }

        let (exported, export_errors) = self.flush_pending_calendar_exports().await?;
        summary.exported_sessions = exported;
        summary.errors.extend(export_errors);
        Ok(summary)
    }

    pub(crate) async fn enqueue_session_export_if_enabled(
        &self,
        session_id: SessionId,
        delete: bool,
    ) {
        let Some(repo) = &self.calendars else {
            return;
        };
        let Ok(prefs) = self.preferences.load().await else {
            return;
        };
        let Ok(Some(session)) = self.sessions.find_by_id(session_id).await else {
            return;
        };

        if !delete {
            if session.status != SessionStatus::Completed {
                return;
            }
            if session.kind == SessionKind::Focus && !prefs.calendar_auto_export_focus {
                return;
            }
            if session.kind != SessionKind::Focus && !prefs.calendar_export_include_breaks {
                return;
            }
        }

        let existing = repo.find_export_by_session(session_id).await.ok().flatten();
        let target_account_id = if let Some(exp) = &existing {
            exp.account_id
        } else if !delete {
            let Ok(accounts) = repo.list_accounts().await else {
                return;
            };
            let Some(target) = accounts.into_iter().find(|a| a.write_target) else {
                return;
            };
            target.id
        } else {
            return;
        };

        let export = SessionCalendarExport {
            session_id,
            account_id: target_account_id,
            external_uid: existing
                .as_ref()
                .map(|e| e.external_uid.clone())
                .unwrap_or_else(|| format!("pomodorum-{}@pomodorum.app", session_id.0)),
            external_etag: existing.and_then(|e| e.external_etag),
            status: if delete {
                CalendarExportStatus::DeletePending
            } else {
                CalendarExportStatus::Pending
            },
            last_error: None,
            updated_at_ms: self.clock.now_utc_ms(),
        };
        let _ = repo.upsert_export(&export).await;
    }

    pub(crate) async fn flush_pending_calendar_exports(
        &self,
    ) -> Result<(u32, Vec<String>), AppError> {
        let (Some(repo), Some(connector)) = (&self.calendars, &self.calendar_connector) else {
            return Ok((0, Vec::new()));
        };
        let prefs = self.preferences.load().await?;
        let pending = repo.list_pending_exports(20).await?;
        let mut exported: u32 = 0;
        let mut errors = Vec::new();
        let now = self.clock.now_utc_ms();

        for mut item in pending {
            let Some(account) = repo.find_account(item.account_id).await? else {
                continue;
            };
            let secret = self.secrets.as_ref().and_then(|s| {
                s.get_secret(&format!("calendar:{}", account.id.0))
                    .ok()
                    .flatten()
            });

            match item.status {
                CalendarExportStatus::DeletePending => {
                    match connector
                        .delete_session_event(
                            &account,
                            secret.as_deref(),
                            &item.external_uid,
                            item.external_etag.as_deref(),
                        )
                        .await
                    {
                        Ok(()) => {
                            item.status = CalendarExportStatus::Synced;
                            item.last_error = None;
                            item.updated_at_ms = now;
                            repo.upsert_export(&item).await?;
                            exported += 1;
                        }
                        Err(err) => {
                            let msg = err.to_string();
                            errors.push(msg.clone());
                            item.status = CalendarExportStatus::Failed;
                            item.last_error = Some(msg);
                            item.updated_at_ms = now;
                            repo.upsert_export(&item).await?;
                        }
                    }
                }
                CalendarExportStatus::Pending | CalendarExportStatus::Failed => {
                    let Some(session) = self.sessions.find_by_id(item.session_id).await? else {
                        continue;
                    };
                    let cat_name = match session.category_id {
                        Some(cid) => self.categories.find_by_id(cid).await?.map(|c| c.name),
                        None => None,
                    };
                    let task_title = match (session.task_id, &self.tasks) {
                        (Some(tid), Some(tasks_repo)) => {
                            tasks_repo.find_by_id(tid).await?.map(|t| t.title)
                        }
                        _ => None,
                    };
                    match connector
                        .upsert_session_event(
                            &account,
                            secret.as_deref(),
                            &session,
                            cat_name.as_deref(),
                            task_title.as_deref(),
                            prefs.calendar_export_include_notes,
                            item.external_etag.as_deref(),
                        )
                        .await
                    {
                        Ok(new_etag) => {
                            item.external_etag = new_etag.or(item.external_etag);
                            item.status = CalendarExportStatus::Synced;
                            item.last_error = None;
                            item.updated_at_ms = now;
                            repo.upsert_export(&item).await?;
                            exported += 1;
                        }
                        Err(err) => {
                            let msg = err.to_string();
                            errors.push(msg.clone());
                            item.status = CalendarExportStatus::Failed;
                            item.last_error = Some(msg);
                            item.updated_at_ms = now;
                            repo.upsert_export(&item).await?;
                        }
                    }
                }
                CalendarExportStatus::Synced => {}
            }
        }

        Ok((exported, errors))
    }
}
