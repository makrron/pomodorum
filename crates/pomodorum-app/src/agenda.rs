use std::sync::Arc;

use pomodorum_domain::*;

use crate::commands::*;
use crate::types::*;
use crate::AppService;

impl AppService {
    pub(crate) fn agenda_repo(&self) -> Result<&Arc<dyn AgendaRepository>, DomainError> {
        self.agenda
            .as_ref()
            .ok_or_else(|| DomainError::Storage("subsistema de agenda no configurado".to_string()))
    }

    /// Lista los ítems de la fecha solicitada junto con los pendientes arrastrados de días anteriores.
    pub async fn list_agenda_items(&self, agenda_date: &str) -> Result<Vec<AgendaItem>, AppError> {
        let validated = validate_agenda_date(agenda_date)?;
        let Some(repo) = &self.agenda else {
            return Ok(Vec::new());
        };
        Ok(repo.list_items_for_date_with_carryover(&validated).await?)
    }

    /// Captura en caliente un nuevo ítem en la Agenda diaria.
    pub async fn capture_agenda_item(
        &self,
        cmd: CaptureAgendaItemCommand,
    ) -> Result<AgendaItem, AppError> {
        let repo = self.agenda_repo()?;
        let now = self.clock.now_utc_ms();
        let item = AgendaItem::new(
            self.ids.next_agenda_item_id(),
            cmd.agenda_date,
            cmd.raw_text,
            cmd.notes,
            cmd.kind,
            now,
        )?;
        repo.upsert_item(&item).await?;
        Ok(item)
    }

    /// Edita el texto, notas, tipo o fecha de un ítem de Agenda.
    pub async fn update_agenda_item(
        &self,
        cmd: UpdateAgendaItemCommand,
    ) -> Result<AgendaItem, AppError> {
        let repo = self.agenda_repo()?;
        let mut item = repo
            .find_item_by_id(cmd.id)
            .await?
            .ok_or(DomainError::NotFound {
                entity: "agenda_item",
                id: cmd.id.0.to_string(),
            })?;
        let raw_text = cmd.raw_text.trim().to_string();
        if raw_text.is_empty() {
            return Err(DomainError::EmptyAgendaItemText.into());
        }
        item.agenda_date = validate_agenda_date(&cmd.agenda_date)?;
        item.raw_text = raw_text;
        item.notes = cmd.notes.trim().to_string();
        item.kind = cmd.kind;
        item.updated_at_ms = self.clock.now_utc_ms();
        repo.upsert_item(&item).await?;
        Ok(item)
    }

    /// Pospone un ítem de Agenda a otra fecha dejándolo pendiente en ese nuevo día.
    pub async fn snooze_agenda_item(
        &self,
        id: AgendaItemId,
        next_date: String,
    ) -> Result<AgendaItem, AppError> {
        let repo = self.agenda_repo()?;
        let mut item = repo
            .find_item_by_id(id)
            .await?
            .ok_or(DomainError::NotFound {
                entity: "agenda_item",
                id: id.0.to_string(),
            })?;
        item.agenda_date = validate_agenda_date(&next_date)?;
        item.triage_status = AgendaTriageStatus::Pending;
        item.updated_at_ms = self.clock.now_utc_ms();
        repo.upsert_item(&item).await?;
        Ok(item)
    }

    /// Descarta un ítem de la Agenda diaria.
    pub async fn dismiss_agenda_item(&self, id: AgendaItemId) -> Result<AgendaItem, AppError> {
        let repo = self.agenda_repo()?;
        let mut item = repo
            .find_item_by_id(id)
            .await?
            .ok_or(DomainError::NotFound {
                entity: "agenda_item",
                id: id.0.to_string(),
            })?;
        item.triage_status = AgendaTriageStatus::Dismissed;
        item.updated_at_ms = self.clock.now_utc_ms();
        repo.upsert_item(&item).await?;
        Ok(item)
    }

    /// Elimina (soft-delete) un ítem de la Agenda diaria.
    pub async fn delete_agenda_item(&self, id: AgendaItemId) -> Result<(), AppError> {
        let Some(repo) = &self.agenda else {
            return Ok(());
        };
        repo.soft_delete_item(id, self.clock.now_utc_ms()).await?;
        Ok(())
    }

    /// Promueve atómicamente un ítem de Agenda al To-Do List creando una `Task`.
    pub async fn promote_agenda_item_to_task(
        &self,
        cmd: PromoteAgendaToTaskCommand,
    ) -> Result<AgendaTaskPromotionResult, AppError> {
        let agenda_repo = self.agenda_repo()?;
        let tasks_repo = self.tasks.as_ref().ok_or_else(|| {
            DomainError::Storage("subsistema de tareas no configurado".to_string())
        })?;
        let mut item =
            agenda_repo
                .find_item_by_id(cmd.item_id)
                .await?
                .ok_or(DomainError::NotFound {
                    entity: "agenda_item",
                    id: cmd.item_id.0.to_string(),
                })?;
        if !matches!(
            item.triage_status,
            AgendaTriageStatus::Pending | AgendaTriageStatus::Snoozed
        ) {
            return Err(DomainError::InvalidAgendaPromotion(
                "el ítem ya fue promovido o descartado".to_string(),
            )
            .into());
        }

        let validated_recurrence = cmd
            .recurrence_rule
            .as_ref()
            .map(validate_recurrence_rule)
            .transpose()?;
        let now = self.clock.now_utc_ms();
        let existing_count = tasks_repo.list_all().await?.len();
        let mut task = Task::new(
            self.ids.next_task_id(),
            &item.raw_text,
            &item.notes,
            cmd.category_id,
            cmd.priority.unwrap_or_default(),
            cmd.estimated_mins,
            cmd.due_at_ms,
            i32::try_from(existing_count).unwrap_or(0),
            now,
        )?;
        if let Some(pin_date) = cmd.pinned_for_date {
            task.pinned_for_date = Some(validate_agenda_date(&pin_date)?);
        }
        task.recurrence_rule = validated_recurrence;

        item.triage_status = AgendaTriageStatus::PromotedToTask;
        item.promoted_task_id = Some(task.id);
        item.updated_at_ms = now;

        agenda_repo.promote_item_to_task(&item, &task).await?;
        Ok(AgendaTaskPromotionResult { item, task })
    }

    /// Promueve atómicamente un ítem de Agenda hacia un evento propio (`AgendaEvent`).
    pub async fn promote_agenda_item_to_event(
        &self,
        cmd: PromoteAgendaToEventCommand,
    ) -> Result<AgendaEventPromotionResult, AppError> {
        let agenda_repo = self.agenda_repo()?;
        let mut item =
            agenda_repo
                .find_item_by_id(cmd.item_id)
                .await?
                .ok_or(DomainError::NotFound {
                    entity: "agenda_item",
                    id: cmd.item_id.0.to_string(),
                })?;
        if !matches!(
            item.triage_status,
            AgendaTriageStatus::Pending | AgendaTriageStatus::Snoozed
        ) {
            return Err(DomainError::InvalidAgendaPromotion(
                "el ítem ya fue promovido o descartado".to_string(),
            )
            .into());
        }

        let now = self.clock.now_utc_ms();
        let title = cmd
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&item.raw_text);
        let desc = if cmd.description.trim().is_empty() {
            item.notes.as_str()
        } else {
            cmd.description.as_str()
        };
        let event = AgendaEvent::new(
            self.ids.next_agenda_event_id(),
            title,
            desc,
            cmd.location,
            cmd.meeting_url,
            cmd.category_id,
            cmd.linked_task_id,
            cmd.starts_at_ms,
            cmd.ends_at_ms,
            cmd.all_day,
            cmd.color_hex,
            cmd.reminder_offsets_mins,
            now,
        )?;

        item.triage_status = AgendaTriageStatus::PromotedToEvent;
        item.promoted_event_id = Some(event.id);
        item.updated_at_ms = now;

        agenda_repo.promote_item_to_event(&item, &event).await?;
        Ok(AgendaEventPromotionResult { item, event })
    }

    /// Lista los eventos propios de Agenda dentro de un rango horario UTC.
    pub async fn list_agenda_events(
        &self,
        start_ms: i64,
        end_ms: i64,
    ) -> Result<Vec<AgendaEvent>, AppError> {
        let Some(repo) = &self.agenda else {
            return Ok(Vec::new());
        };
        Ok(repo.list_events_in_range(start_ms, end_ms).await?)
    }

    /// Crea o actualiza un evento propio de Agenda.
    pub async fn save_agenda_event(
        &self,
        cmd: SaveAgendaEventCommand,
    ) -> Result<AgendaEvent, AppError> {
        let repo = self.agenda_repo()?;
        let now = self.clock.now_utc_ms();
        let existing = match cmd.id {
            Some(id) => repo.find_event_by_id(id).await?,
            None => None,
        };

        let mut event = AgendaEvent::new(
            cmd.id.unwrap_or_else(|| self.ids.next_agenda_event_id()),
            cmd.title,
            cmd.description,
            cmd.location,
            cmd.meeting_url,
            cmd.category_id,
            cmd.linked_task_id,
            cmd.starts_at_ms,
            cmd.ends_at_ms,
            cmd.all_day,
            cmd.color_hex,
            cmd.reminder_offsets_mins,
            now,
        )?;
        if let Some(prev) = existing {
            event.created_at_ms = prev.created_at_ms;
        }
        repo.upsert_event(&event).await?;
        Ok(event)
    }

    /// Elimina (soft-delete) un evento propio de Agenda.
    pub async fn delete_agenda_event(&self, id: AgendaEventId) -> Result<(), AppError> {
        let Some(repo) = &self.agenda else {
            return Ok(());
        };
        repo.soft_delete_event(id, self.clock.now_utc_ms()).await?;
        Ok(())
    }

    /// Restaura un evento propio de Agenda eliminado previamente (soporte a Undo).
    pub async fn restore_agenda_event(&self, id: AgendaEventId) -> Result<AgendaEvent, AppError> {
        let repo = self.agenda_repo()?;
        let restored = repo.restore_event(id, self.clock.now_utc_ms()).await?;
        Ok(restored)
    }

    /// Reprograma o redimensiona un evento propio de Agenda directamente desde el timeline.
    pub async fn reschedule_agenda_event(
        &self,
        cmd: RescheduleAgendaEventCommand,
    ) -> Result<AgendaEvent, AppError> {
        let repo = self.agenda_repo()?;
        let prev = repo
            .find_event_by_id(cmd.id)
            .await?
            .ok_or_else(|| DomainError::NotFound {
                entity: "agenda_event",
                id: cmd.id.0.to_string(),
            })?;
        let now = self.clock.now_utc_ms();
        let mut updated = AgendaEvent::new(
            prev.id,
            prev.title,
            prev.description,
            prev.location,
            prev.meeting_url,
            prev.category_id,
            prev.linked_task_id,
            cmd.starts_at_ms,
            cmd.ends_at_ms,
            false,
            prev.color_hex,
            prev.reminder_offsets_mins,
            now,
        )?;
        updated.created_at_ms = prev.created_at_ms;
        updated.source_plan_id = prev.source_plan_id;
        updated.external_key = prev.external_key;
        repo.upsert_event(&updated).await?;
        Ok(updated)
    }

    /// Calcula el presupuesto de tiempo real disponible para enfocar en una fecha.
    pub async fn daily_time_budget(
        &self,
        agenda_date: &str,
        day_start_ms: i64,
        day_end_ms: i64,
    ) -> Result<TimeBudgetSummary, AppError> {
        let validated = validate_agenda_date(agenda_date)?;
        let prefs = self.preferences.load().await?;
        let mut intervals: Vec<(i64, i64)> = Vec::new();

        if let Some(agenda_repo) = &self.agenda {
            for ev in agenda_repo
                .list_events_in_range(day_start_ms, day_end_ms)
                .await?
            {
                if !ev.all_day {
                    intervals.push((ev.starts_at_ms, ev.ends_at_ms));
                }
            }
        }
        if let Some(cal_repo) = &self.calendars {
            for ev in cal_repo
                .list_events_in_range(day_start_ms, day_end_ms)
                .await?
            {
                if !ev.all_day && !ev.is_pomodorum_export {
                    intervals.push((ev.starts_at_ms, ev.ends_at_ms));
                }
            }
        }
        let tasks = match &self.tasks {
            Some(repo) => repo.list_all().await?,
            None => Vec::new(),
        };

        Ok(compute_time_budget(
            validated,
            day_start_ms,
            day_end_ms,
            prefs.workday_duration_mins,
            &intervals,
            &tasks,
        ))
    }

    /// Evalúa eventos próximos (locales y externos) y dispara avisos idempotentes sin duplicados.
    pub async fn check_upcoming_event_reminders(
        &self,
    ) -> Result<Vec<UpcomingEventReminder>, AppError> {
        let Some(agenda_repo) = &self.agenda else {
            return Ok(Vec::new());
        };
        let prefs = self.preferences.load().await?;
        if !prefs.event_reminders_enabled {
            return Ok(Vec::new());
        }

        let now = self.clock.now_utc_ms();
        let window_start = now - 60_000;
        let window_end = now + 86_400_000;

        struct Candidate {
            source: EventReminderSource,
            key: String,
            title: String,
            location: String,
            meeting_url: Option<String>,
            category_id: Option<CategoryId>,
            linked_task_id: Option<TaskId>,
            starts_at_ms: i64,
            ends_at_ms: i64,
            color_hex: String,
            offsets: Vec<u16>,
        }

        let mut candidates: Vec<Candidate> = Vec::new();
        for ev in agenda_repo
            .list_events_in_range(window_start, window_end)
            .await?
        {
            if ev.all_day {
                continue;
            }
            let offsets = ev
                .reminder_offsets_mins
                .unwrap_or_else(|| prefs.default_event_reminder_mins.clone());
            candidates.push(Candidate {
                source: EventReminderSource::Agenda,
                key: ev.id.0.to_string(),
                title: ev.title,
                location: ev.location,
                meeting_url: ev.meeting_url,
                category_id: ev.category_id,
                linked_task_id: ev.linked_task_id,
                starts_at_ms: ev.starts_at_ms,
                ends_at_ms: ev.ends_at_ms,
                color_hex: ev.color_hex,
                offsets,
            });
        }
        if let Some(cal_repo) = &self.calendars {
            for ev in cal_repo
                .list_events_in_range(window_start, window_end)
                .await?
            {
                if ev.all_day || ev.is_pomodorum_export {
                    continue;
                }
                candidates.push(Candidate {
                    source: EventReminderSource::External,
                    key: format!("{}:{}", ev.account_id.0, ev.external_uid),
                    title: ev.title,
                    location: ev.location,
                    meeting_url: ev.meeting_url,
                    category_id: None,
                    linked_task_id: None,
                    starts_at_ms: ev.starts_at_ms,
                    ends_at_ms: ev.ends_at_ms,
                    color_hex: ev.color_hex,
                    offsets: prefs.default_event_reminder_mins.clone(),
                });
            }
        }

        let in_focus = matches!(
            self.runtime.lock().await.timer,
            TimerState::Focusing { .. } | TimerState::Breathing { .. }
        );
        if in_focus && prefs.event_reminders_during_focus == EventReminderFocusPolicy::Muted {
            return Ok(Vec::new());
        }

        let mut emitted = Vec::new();
        for cand in candidates {
            for offset_mins in cand.offsets {
                let trigger_at_ms = cand.starts_at_ms - i64::from(offset_mins) * 60_000;
                if now < trigger_at_ms || now > cand.starts_at_ms + 60_000 {
                    continue;
                }

                if let Some(existing) = agenda_repo
                    .find_reminder_delivery(cand.source, &cand.key, offset_mins, cand.starts_at_ms)
                    .await?
                {
                    if existing.dismissed_at_ms.is_some() {
                        continue;
                    }
                    match existing.snoozed_until_ms {
                        Some(snooze_until) if now >= snooze_until => {}
                        _ => continue,
                    }
                }

                let mins_left = ((cand.starts_at_ms - now).max(0) + 59_999) / 60_000;
                let silent_during_focus = in_focus
                    && prefs.event_reminders_during_focus == EventReminderFocusPolicy::BannerOnly;
                let reminder = UpcomingEventReminder {
                    event_source: cand.source,
                    event_key: cand.key.clone(),
                    title: cand.title.clone(),
                    location: cand.location.clone(),
                    meeting_url: cand.meeting_url.clone(),
                    category_id: cand.category_id,
                    linked_task_id: cand.linked_task_id,
                    starts_at_ms: cand.starts_at_ms,
                    ends_at_ms: cand.ends_at_ms,
                    offset_mins,
                    minutes_until_start: mins_left,
                    color_hex: cand.color_hex.clone(),
                    silent_during_focus,
                };

                agenda_repo
                    .upsert_reminder_delivery(&EventReminderDelivery {
                        event_source: cand.source,
                        event_key: cand.key.clone(),
                        offset_mins,
                        scheduled_for_ms: cand.starts_at_ms,
                        delivered_at_ms: now,
                        snoozed_until_ms: None,
                        dismissed_at_ms: None,
                    })
                    .await?;

                let _ = self.reminder_tx.send(reminder.clone());
                if !silent_during_focus {
                    let is_en = prefs.language == UiLanguage::En;
                    let title = match (is_en, mins_left) {
                        (true, 0) => format!("Starting now: {}", reminder.title),
                        (true, m) => format!("In {m} min: {}", reminder.title),
                        (false, 0) => format!("Empieza ahora: {}", reminder.title),
                        (false, m) => format!("En {m} min: {}", reminder.title),
                    };
                    let body = if reminder.location.is_empty() {
                        if is_en {
                            "Upcoming event in your Agenda".to_string()
                        } else {
                            "Evento próximo en tu Agenda".to_string()
                        }
                    } else {
                        reminder.location.clone()
                    };
                    if let Err(err) = self.platform.notify(&title, &body) {
                        tracing::warn!(?err, "error al notificar evento próximo");
                    }
                    if prefs.sound_enabled && self.use_native_audio(&prefs) {
                        let _ = self
                            .platform
                            .play_sound(pomodorum_domain::SoundCue::SessionStart);
                    }
                }
                emitted.push(reminder);
            }
        }
        Ok(emitted)
    }

    /// Pospone un aviso de evento durante `snooze_mins` minutos.
    pub async fn snooze_event_reminder(
        &self,
        source: EventReminderSource,
        event_key: String,
        offset_mins: u16,
        scheduled_for_ms: i64,
        snooze_mins: u16,
    ) -> Result<(), AppError> {
        let repo = self.agenda_repo()?;
        let now = self.clock.now_utc_ms();
        let snooze_ms = i64::from(snooze_mins.max(1)) * 60_000;
        let existing = repo
            .find_reminder_delivery(source, &event_key, offset_mins, scheduled_for_ms)
            .await?;
        let delivered_at_ms = existing.map(|d| d.delivered_at_ms).unwrap_or(now);
        repo.upsert_reminder_delivery(&EventReminderDelivery {
            event_source: source,
            event_key,
            offset_mins,
            scheduled_for_ms,
            delivered_at_ms,
            snoozed_until_ms: Some(now + snooze_ms),
            dismissed_at_ms: None,
        })
        .await?;
        Ok(())
    }

    /// Descarta definitivamente la ocurrencia de un aviso de evento.
    pub async fn dismiss_event_reminder(
        &self,
        source: EventReminderSource,
        event_key: String,
        offset_mins: u16,
        scheduled_for_ms: i64,
    ) -> Result<(), AppError> {
        let repo = self.agenda_repo()?;
        let now = self.clock.now_utc_ms();
        let existing = repo
            .find_reminder_delivery(source, &event_key, offset_mins, scheduled_for_ms)
            .await?;
        let delivered_at_ms = existing.map(|d| d.delivered_at_ms).unwrap_or(now);
        repo.upsert_reminder_delivery(&EventReminderDelivery {
            event_source: source,
            event_key,
            offset_mins,
            scheduled_for_ms,
            delivered_at_ms,
            snoozed_until_ms: None,
            dismissed_at_ms: Some(now),
        })
        .await?;
        Ok(())
    }
}
