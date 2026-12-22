use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use jiff::tz::TimeZone;
use pomodorum_domain::*;

use crate::commands::*;
use crate::time_utils::*;
use crate::types::*;
use crate::AppService;

impl AppService {
    fn plan_imports_repo(&self) -> Result<&Arc<dyn PlanImportRepository>, DomainError> {
        self.plan_imports.as_ref().ok_or_else(|| {
            DomainError::Storage("subsistema de importación de planes no configurado".to_string())
        })
    }

    async fn prepare_plan_import(
        &self,
        params: PreparePlanImportParams<'_>,
    ) -> Result<(PpfPreview, Option<PlanImportBatch>), AppError> {
        let PreparePlanImportParams {
            raw_json,
            anchor_date_override,
            conflict_policy,
            default_timezone,
            excluded_task_indices,
            excluded_event_indices,
            create_missing_categories,
        } = params;
        let now = self.clock.now_utc_ms();
        let prefs = self.preferences.load().await?;
        let default_tz_str = default_timezone
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("UTC");
        let default_tz = TimeZone::get(default_tz_str).unwrap_or(TimeZone::UTC);
        let fallback_anchor = date_iso_in_tz(now, &default_tz);

        let (doc, mut issues) = match parse_and_validate_ppf_v1(raw_json) {
            Ok(parsed) => parsed,
            Err(errs) => {
                return Ok((
                    PpfPreview {
                        valid: false,
                        plan_id: None,
                        title: String::new(),
                        description: String::new(),
                        resolved_anchor_date: fallback_anchor,
                        resolved_timezone: default_tz.iana_name().unwrap_or("UTC").to_string(),
                        can_import: false,
                        issues: errs,
                        categories: Vec::new(),
                        tasks: Vec::new(),
                        events: Vec::new(),
                        day_budgets: Vec::new(),
                        total_estimated_task_mins: 0,
                        total_event_mins: 0,
                    },
                    None,
                ));
            }
        };

        let resolved_tz = if let Some(raw_tz) = &doc.meta.timezone {
            match TimeZone::get(raw_tz) {
                Ok(parsed) => parsed,
                Err(_) => {
                    issues.push(PpfValidationIssue {
                        path: "meta.timezone".to_string(),
                        message: format!("zona horaria IANA desconocida: '{raw_tz}'"),
                        severity: PpfIssueSeverity::Error,
                    });
                    default_tz
                }
            }
        } else {
            default_tz
        };

        let resolved_anchor_date = if let Some(override_raw) = anchor_date_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            match validate_agenda_date(override_raw) {
                Ok(valid) => valid,
                Err(err) => {
                    issues.push(PpfValidationIssue {
                        path: "anchor_date_override".to_string(),
                        message: err.to_string(),
                        severity: PpfIssueSeverity::Error,
                    });
                    doc.meta
                        .anchor_date
                        .clone()
                        .unwrap_or_else(|| date_iso_in_tz(now, &resolved_tz))
                }
            }
        } else {
            doc.meta
                .anchor_date
                .clone()
                .unwrap_or_else(|| date_iso_in_tz(now, &resolved_tz))
        };

        let existing_categories = self.categories.list_active().await?;
        let mut category_map: HashMap<String, Category> = existing_categories
            .iter()
            .map(|c| (c.name.trim().to_ascii_lowercase(), c.clone()))
            .collect();
        let mut max_cat_sort = existing_categories
            .iter()
            .map(|c| c.sort_order)
            .max()
            .unwrap_or(-1);

        let mut preview_categories = Vec::new();
        let mut batch_categories = Vec::new();
        let mut seen_declared = HashSet::new();

        for cat_spec in &doc.categories {
            let key = cat_spec.name.trim().to_ascii_lowercase();
            if key.is_empty() || !seen_declared.insert(key.clone()) {
                continue;
            }
            if let Some(existing) = category_map.get(&key) {
                preview_categories.push(PpfPreviewCategory {
                    name: existing.name.clone(),
                    color_hex: existing.color_hex.clone(),
                    default_duration_mins: existing.default_duration_mins,
                    action: PpfItemAction::Skip,
                });
            } else if create_missing_categories {
                max_cat_sort += 1;
                let created = Category::new(
                    self.ids.next_category_id(),
                    &cat_spec.name,
                    &cat_spec.color_hex,
                    cat_spec.default_duration_mins,
                    max_cat_sort,
                    now,
                )?;
                category_map.insert(key, created.clone());
                batch_categories.push(created.clone());
                preview_categories.push(PpfPreviewCategory {
                    name: created.name,
                    color_hex: created.color_hex,
                    default_duration_mins: created.default_duration_mins,
                    action: PpfItemAction::Create,
                });
            } else {
                preview_categories.push(PpfPreviewCategory {
                    name: cat_spec.name.clone(),
                    color_hex: cat_spec.color_hex.clone(),
                    default_duration_mins: cat_spec.default_duration_mins,
                    action: PpfItemAction::Skip,
                });
            }
        }

        let existing_tasks = match &self.tasks {
            Some(repo) => repo.list_all().await?,
            None => Vec::new(),
        };
        let mut existing_tasks_by_key: HashMap<String, Task> = HashMap::new();
        for task in &existing_tasks {
            if let Some(key) = &task.external_key {
                existing_tasks_by_key
                    .entry(key.clone())
                    .or_insert_with(|| task.clone());
            }
        }
        let mut next_task_sort = existing_tasks
            .iter()
            .map(|t| t.sort_order)
            .max()
            .unwrap_or(-1)
            + 1;

        let excluded_tasks: HashSet<usize> = excluded_task_indices.iter().copied().collect();
        let excluded_events: HashSet<usize> = excluded_event_indices.iter().copied().collect();
        let import_id = self.ids.next_plan_import_id();

        let mut preview_tasks = Vec::with_capacity(doc.tasks.len());
        let mut batch_tasks = Vec::new();
        let mut batch_agenda_items = Vec::new();
        let mut linked_task_ids: HashMap<String, TaskId> = existing_tasks_by_key
            .iter()
            .map(|(k, t)| (k.clone(), t.id))
            .collect();
        let mut total_estimated_task_mins: u32 = 0;

        for (idx, task_spec) in doc.tasks.iter().enumerate() {
            let resolved_cat = match &task_spec.category {
                Some(raw_cat) => {
                    let key = raw_cat.trim().to_ascii_lowercase();
                    if let Some(found) = category_map.get(&key) {
                        Some(found.clone())
                    } else if create_missing_categories {
                        max_cat_sort += 1;
                        let created = Category::new(
                            self.ids.next_category_id(),
                            raw_cat,
                            "#3B82F6",
                            prefs.focus_duration_mins,
                            max_cat_sort,
                            now,
                        )?;
                        category_map.insert(key, created.clone());
                        batch_categories.push(created.clone());
                        preview_categories.push(PpfPreviewCategory {
                            name: created.name.clone(),
                            color_hex: created.color_hex.clone(),
                            default_duration_mins: created.default_duration_mins,
                            action: PpfItemAction::Create,
                        });
                        Some(created)
                    } else {
                        None
                    }
                }
                None => None,
            };

            let cat_duration = resolved_cat
                .as_ref()
                .map(|c| c.default_duration_mins)
                .unwrap_or(prefs.focus_duration_mins);
            let estimated_mins = task_spec.estimated_mins.or_else(|| {
                task_spec
                    .estimated_sessions
                    .map(|s| s.saturating_mul(u32::from(cat_duration)))
            });
            let recurrence_rule = task_spec
                .recurrence
                .as_ref()
                .and_then(|r| r.to_rule().ok().flatten());

            let mut due_at_ms = None;
            let mut target_date = None;

            if let Some(due_at) = &task_spec.due_at {
                match parse_iso_datetime_in_tz(due_at, &resolved_tz) {
                    Ok(ms) => {
                        due_at_ms = Some(ms);
                        target_date = Some(date_iso_in_tz(ms, &resolved_tz));
                    }
                    Err(msg) => {
                        issues.push(PpfValidationIssue {
                            path: format!("tasks[{idx}].due_at"),
                            message: msg,
                            severity: PpfIssueSeverity::Error,
                        });
                    }
                }
            } else if let Some(rel) = &task_spec.due_relative {
                match shift_iso_date(&resolved_anchor_date, rel.day_offset) {
                    Ok(date_iso) => {
                        let (hour, min) = match &rel.time {
                            Some(t) => validate_hhmm(t).unwrap_or((18, 0)),
                            None => (18, 0),
                        };
                        match resolve_hhmm_in_tz(&date_iso, hour, min, &resolved_tz) {
                            Ok(ms) => {
                                due_at_ms = Some(ms);
                                target_date = Some(date_iso);
                            }
                            Err(err) => issues.push(PpfValidationIssue {
                                path: format!("tasks[{idx}].due_relative"),
                                message: err.to_string(),
                                severity: PpfIssueSeverity::Error,
                            }),
                        }
                    }
                    Err(err) => issues.push(PpfValidationIssue {
                        path: format!("tasks[{idx}].due_relative.day_offset"),
                        message: err.to_string(),
                        severity: PpfIssueSeverity::Error,
                    }),
                }
            } else if task_spec.pinned || task_spec.destination == PpfTaskDestination::AgendaInbox {
                target_date = Some(resolved_anchor_date.clone());
            }

            let existing_match = task_spec
                .external_key
                .as_deref()
                .and_then(|k| existing_tasks_by_key.get(k));

            let action = if excluded_tasks.contains(&idx) {
                PpfItemAction::Skip
            } else if task_spec.destination == PpfTaskDestination::Todo {
                if existing_match.is_some() {
                    match conflict_policy {
                        ImportConflictPolicy::Skip => PpfItemAction::Skip,
                        ImportConflictPolicy::Update => PpfItemAction::Update,
                        ImportConflictPolicy::Duplicate => PpfItemAction::Duplicate,
                    }
                } else {
                    PpfItemAction::Create
                }
            } else {
                PpfItemAction::Create
            };

            if !excluded_tasks.contains(&idx) && action != PpfItemAction::Skip {
                total_estimated_task_mins =
                    total_estimated_task_mins.saturating_add(estimated_mins.unwrap_or(0));

                match task_spec.destination {
                    PpfTaskDestination::Todo => {
                        let mut task = if action == PpfItemAction::Update {
                            if let Some(prev) = existing_match {
                                let mut updated = prev.clone();
                                updated.title = task_spec.title.clone();
                                updated.description = task_spec.description.clone();
                                updated.category_id = resolved_cat.as_ref().map(|c| c.id);
                                updated.priority = task_spec.priority;
                                updated.estimated_mins = estimated_mins.filter(|&m| m > 0);
                                updated.due_at_ms = due_at_ms;
                                updated.pinned_for_date = if task_spec.pinned {
                                    target_date
                                        .clone()
                                        .or_else(|| Some(resolved_anchor_date.clone()))
                                } else {
                                    prev.pinned_for_date.clone()
                                };
                                updated.recurrence_rule = recurrence_rule.clone();
                                updated.source_plan_id = prev.source_plan_id;
                                updated.updated_at_ms = now;
                                updated
                            } else {
                                continue;
                            }
                        } else {
                            let sort_order = next_task_sort;
                            next_task_sort += 1;
                            let mut created = Task::new(
                                self.ids.next_task_id(),
                                &task_spec.title,
                                &task_spec.description,
                                resolved_cat.as_ref().map(|c| c.id),
                                task_spec.priority,
                                estimated_mins,
                                due_at_ms,
                                sort_order,
                                now,
                            )?;
                            if task_spec.pinned {
                                created.pinned_for_date = Some(
                                    target_date
                                        .clone()
                                        .unwrap_or_else(|| resolved_anchor_date.clone()),
                                );
                            }
                            created.recurrence_rule = recurrence_rule.clone();
                            created.source_plan_id = Some(import_id);
                            created.external_key = task_spec.external_key.clone();
                            created
                        };
                        if let Some(ext_key) = &task.external_key {
                            linked_task_ids.insert(ext_key.clone(), task.id);
                        }
                        // Garantiza created_at_ms/sort_order limpios tras mutar
                        task.updated_at_ms = now;
                        batch_tasks.push(task);
                    }
                    PpfTaskDestination::AgendaInbox => {
                        let agenda_date = target_date
                            .clone()
                            .unwrap_or_else(|| resolved_anchor_date.clone());
                        let mut item = AgendaItem::new(
                            self.ids.next_agenda_item_id(),
                            &agenda_date,
                            &task_spec.title,
                            &task_spec.description,
                            AgendaItemKind::TaskDraft,
                            now,
                        )?;
                        item.source_plan_id = Some(import_id);
                        item.external_key = task_spec.external_key.clone();
                        batch_agenda_items.push(item);
                    }
                }
            }

            preview_tasks.push(PpfPreviewTask {
                index: idx,
                external_key: task_spec.external_key.clone(),
                title: task_spec.title.clone(),
                category_name: resolved_cat.map(|c| c.name),
                priority: task_spec.priority,
                estimated_mins,
                target_date,
                destination: task_spec.destination,
                recurrence_rule,
                action,
            });
        }

        let mut preview_events = Vec::with_capacity(doc.events.len());
        let mut batch_events = Vec::new();
        let mut total_event_mins: u32 = 0;

        for (idx, ev_spec) in doc.events.iter().enumerate() {
            let resolved_cat = match &ev_spec.category {
                Some(raw_cat) => {
                    let key = raw_cat.trim().to_ascii_lowercase();
                    if let Some(found) = category_map.get(&key) {
                        Some(found.clone())
                    } else if create_missing_categories {
                        max_cat_sort += 1;
                        let created = Category::new(
                            self.ids.next_category_id(),
                            raw_cat,
                            ev_spec.color_hex.as_deref().unwrap_or("#3B82F6"),
                            prefs.focus_duration_mins,
                            max_cat_sort,
                            now,
                        )?;
                        category_map.insert(key, created.clone());
                        batch_categories.push(created.clone());
                        preview_categories.push(PpfPreviewCategory {
                            name: created.name.clone(),
                            color_hex: created.color_hex.clone(),
                            default_duration_mins: created.default_duration_mins,
                            action: PpfItemAction::Create,
                        });
                        Some(created)
                    } else {
                        None
                    }
                }
                None => None,
            };

            let resolved_color = ev_spec
                .color_hex
                .clone()
                .or_else(|| resolved_cat.as_ref().map(|c| c.color_hex.clone()))
                .unwrap_or_else(|| "#3B82F6".to_string());

            let (starts_at_ms, ends_at_ms, date_iso) = if let Some(rel) = &ev_spec.relative {
                match shift_iso_date(&resolved_anchor_date, rel.day_offset) {
                    Ok(date_iso) => {
                        if ev_spec.all_day {
                            let s =
                                resolve_hhmm_in_tz(&date_iso, 0, 0, &resolved_tz).unwrap_or(now);
                            let e = resolve_hhmm_in_tz(&date_iso, 23, 59, &resolved_tz)
                                .unwrap_or(s + 60_000);
                            (s, e, date_iso)
                        } else {
                            let (hh, mm) = rel
                                .start_time
                                .as_deref()
                                .and_then(|t| validate_hhmm(t).ok())
                                .unwrap_or((9, 0));
                            let s =
                                resolve_hhmm_in_tz(&date_iso, hh, mm, &resolved_tz).unwrap_or(now);
                            let dur = i64::from(rel.duration_mins.unwrap_or(30).max(1));
                            (s, s + dur * 60_000, date_iso)
                        }
                    }
                    Err(err) => {
                        issues.push(PpfValidationIssue {
                            path: format!("events[{idx}].relative.day_offset"),
                            message: err.to_string(),
                            severity: PpfIssueSeverity::Error,
                        });
                        (now, now + 1_800_000, resolved_anchor_date.clone())
                    }
                }
            } else {
                let s = match ev_spec.starts_at.as_deref() {
                    Some(raw_s) => match parse_iso_datetime_in_tz(raw_s, &resolved_tz) {
                        Ok(ms) => ms,
                        Err(msg) => {
                            issues.push(PpfValidationIssue {
                                path: format!("events[{idx}].starts_at"),
                                message: msg,
                                severity: PpfIssueSeverity::Error,
                            });
                            now
                        }
                    },
                    None => now,
                };
                let e = match ev_spec.ends_at.as_deref() {
                    Some(raw_e) => match parse_iso_datetime_in_tz(raw_e, &resolved_tz) {
                        Ok(ms) => ms,
                        Err(msg) => {
                            issues.push(PpfValidationIssue {
                                path: format!("events[{idx}].ends_at"),
                                message: msg,
                                severity: PpfIssueSeverity::Error,
                            });
                            s + 1_800_000
                        }
                    },
                    None if ev_spec.all_day => s + 86_340_000,
                    None => s + 1_800_000,
                };
                if e <= s {
                    issues.push(PpfValidationIssue {
                        path: format!("events[{idx}].ends_at"),
                        message: "ends_at debe ser posterior a starts_at".to_string(),
                        severity: PpfIssueSeverity::Error,
                    });
                }
                let date_iso = date_iso_in_tz(s, &resolved_tz);
                (s, e.max(s + 60_000), date_iso)
            };

            let existing_match = if let (Some(ext_key), Some(plan_repo)) =
                (ev_spec.external_key.as_deref(), &self.plan_imports)
            {
                plan_repo.find_event_by_external_key(ext_key).await?
            } else {
                None
            };

            let action = if excluded_events.contains(&idx) {
                PpfItemAction::Skip
            } else if existing_match.is_some() {
                match conflict_policy {
                    ImportConflictPolicy::Skip => PpfItemAction::Skip,
                    ImportConflictPolicy::Update => PpfItemAction::Update,
                    ImportConflictPolicy::Duplicate => PpfItemAction::Duplicate,
                }
            } else {
                PpfItemAction::Create
            };

            let linked_task_id = ev_spec
                .linked_task_key
                .as_deref()
                .and_then(|k| linked_task_ids.get(k).copied());

            if !excluded_events.contains(&idx) && action != PpfItemAction::Skip {
                if !ev_spec.all_day && ends_at_ms > starts_at_ms {
                    let mins = u32::try_from((ends_at_ms - starts_at_ms) / 60_000).unwrap_or(0);
                    total_event_mins = total_event_mins.saturating_add(mins);
                }
                let event = if action == PpfItemAction::Update {
                    if let Some(prev) = existing_match {
                        let mut updated = AgendaEvent::new(
                            prev.id,
                            &ev_spec.title,
                            &ev_spec.description,
                            &ev_spec.location,
                            ev_spec.meeting_url.clone(),
                            resolved_cat.as_ref().map(|c| c.id),
                            linked_task_id,
                            starts_at_ms,
                            ends_at_ms,
                            ev_spec.all_day,
                            &resolved_color,
                            ev_spec.reminders_mins.clone(),
                            now,
                        )?;
                        updated.created_at_ms = prev.created_at_ms;
                        updated.source_plan_id = prev.source_plan_id;
                        updated.external_key = ev_spec.external_key.clone();
                        updated
                    } else {
                        continue;
                    }
                } else {
                    let mut created = AgendaEvent::new(
                        self.ids.next_agenda_event_id(),
                        &ev_spec.title,
                        &ev_spec.description,
                        &ev_spec.location,
                        ev_spec.meeting_url.clone(),
                        resolved_cat.as_ref().map(|c| c.id),
                        linked_task_id,
                        starts_at_ms,
                        ends_at_ms,
                        ev_spec.all_day,
                        &resolved_color,
                        ev_spec.reminders_mins.clone(),
                        now,
                    )?;
                    created.source_plan_id = Some(import_id);
                    created.external_key = ev_spec.external_key.clone();
                    created
                };
                batch_events.push(event);
            }

            preview_events.push(PpfPreviewEvent {
                index: idx,
                external_key: ev_spec.external_key.clone(),
                title: ev_spec.title.clone(),
                category_name: resolved_cat.map(|c| c.name),
                starts_at_ms,
                ends_at_ms,
                all_day: ev_spec.all_day,
                date_iso,
                linked_task_key: ev_spec.linked_task_key.clone(),
                action,
            });
        }

        // Calcular comparativa Time Budget por cada fecha afectada
        let mut affected_dates = BTreeSet::new();
        for pt in &preview_tasks {
            if pt.action != PpfItemAction::Skip && pt.destination == PpfTaskDestination::Todo {
                if let Some(d) = &pt.target_date {
                    affected_dates.insert(d.clone());
                }
            }
        }
        for pe in &preview_events {
            if pe.action != PpfItemAction::Skip {
                affected_dates.insert(pe.date_iso.clone());
            }
        }
        if affected_dates.is_empty() {
            affected_dates.insert(resolved_anchor_date.clone());
        }

        let mut merged_tasks = existing_tasks.clone();
        for bt in &batch_tasks {
            if let Some(pos) = merged_tasks.iter().position(|t| t.id == bt.id) {
                merged_tasks[pos] = bt.clone();
            } else {
                merged_tasks.push(bt.clone());
            }
        }

        let mut day_budgets = Vec::with_capacity(affected_dates.len());
        for date in affected_dates {
            let (day_start, day_end) = day_bounds_in_tz(&date, &resolved_tz)?;
            let mut before_intervals = Vec::new();
            let mut existing_agenda_events = Vec::new();
            if let Some(agenda_repo) = &self.agenda {
                existing_agenda_events =
                    agenda_repo.list_events_in_range(day_start, day_end).await?;
                for ev in &existing_agenda_events {
                    if !ev.all_day {
                        before_intervals.push((ev.starts_at_ms, ev.ends_at_ms));
                    }
                }
            }
            let mut external_intervals = Vec::new();
            if let Some(cal_repo) = &self.calendars {
                for ev in cal_repo.list_events_in_range(day_start, day_end).await? {
                    if !ev.all_day && !ev.is_pomodorum_export {
                        external_intervals.push((ev.starts_at_ms, ev.ends_at_ms));
                    }
                }
            }
            before_intervals.extend(external_intervals.iter().copied());
            let before = compute_time_budget(
                date.clone(),
                day_start,
                day_end,
                prefs.workday_duration_mins,
                &before_intervals,
                &existing_tasks,
            );

            let mut after_intervals = Vec::new();
            for ev in &existing_agenda_events {
                let replaced = batch_events.iter().any(|be| be.id == ev.id);
                if !replaced && !ev.all_day {
                    after_intervals.push((ev.starts_at_ms, ev.ends_at_ms));
                }
            }
            for be in &batch_events {
                if !be.all_day && be.ends_at_ms > day_start && be.starts_at_ms < day_end {
                    after_intervals.push((be.starts_at_ms, be.ends_at_ms));
                }
            }
            after_intervals.extend(external_intervals);
            let after = compute_time_budget(
                date.clone(),
                day_start,
                day_end,
                prefs.workday_duration_mins,
                &after_intervals,
                &merged_tasks,
            );

            day_budgets.push(PpfDayBudgetPreview {
                agenda_date: date,
                before,
                after,
            });
        }

        let has_errors = issues.iter().any(|i| i.severity == PpfIssueSeverity::Error);

        let tasks_created = u32::try_from(
            preview_tasks
                .iter()
                .filter(|t| {
                    t.destination == PpfTaskDestination::Todo
                        && matches!(t.action, PpfItemAction::Create | PpfItemAction::Duplicate)
                })
                .count(),
        )
        .unwrap_or(0);
        let tasks_updated = u32::try_from(
            preview_tasks
                .iter()
                .filter(|t| {
                    t.destination == PpfTaskDestination::Todo && t.action == PpfItemAction::Update
                })
                .count(),
        )
        .unwrap_or(0);
        let agenda_items_created = u32::try_from(batch_agenda_items.len()).unwrap_or(0);
        let events_created = u32::try_from(
            preview_events
                .iter()
                .filter(|e| matches!(e.action, PpfItemAction::Create | PpfItemAction::Duplicate))
                .count(),
        )
        .unwrap_or(0);
        let events_updated = u32::try_from(
            preview_events
                .iter()
                .filter(|e| e.action == PpfItemAction::Update)
                .count(),
        )
        .unwrap_or(0);
        let skipped_count = u32::try_from(
            preview_tasks
                .iter()
                .filter(|t| t.action == PpfItemAction::Skip)
                .count()
                + preview_events
                    .iter()
                    .filter(|e| e.action == PpfItemAction::Skip)
                    .count(),
        )
        .unwrap_or(0);

        let title = if doc.meta.title.is_empty() {
            doc.plan_id
                .clone()
                .unwrap_or_else(|| format!("Plan {resolved_anchor_date}"))
        } else {
            doc.meta.title.clone()
        };

        let preview = PpfPreview {
            valid: !has_errors,
            plan_id: doc.plan_id.clone(),
            title: title.clone(),
            description: doc.meta.description.clone(),
            resolved_anchor_date: resolved_anchor_date.clone(),
            resolved_timezone: resolved_tz.iana_name().unwrap_or("UTC").to_string(),
            can_import: !has_errors,
            issues,
            categories: preview_categories,
            tasks: preview_tasks,
            events: preview_events,
            day_budgets,
            total_estimated_task_mins,
            total_event_mins,
        };

        let batch = if has_errors {
            None
        } else {
            Some(PlanImportBatch {
                record: PlanImportRecord {
                    id: import_id,
                    plan_key: doc.plan_id,
                    title,
                    anchor_date: Some(resolved_anchor_date),
                    summary: PlanImportSummary {
                        categories_created: u32::try_from(batch_categories.len()).unwrap_or(0),
                        tasks_created,
                        tasks_updated,
                        agenda_items_created,
                        events_created,
                        events_updated,
                        skipped_count,
                    },
                    imported_at_ms: now,
                    undone_at_ms: None,
                },
                categories: batch_categories,
                tasks: batch_tasks,
                agenda_items: batch_agenda_items,
                events: batch_events,
            })
        };

        Ok((preview, batch))
    }

    /// Analiza (*dry-run*) un documento `PPF v1` mostrando errores, conflictos y *Time Budget*.
    pub async fn preview_plan_import(
        &self,
        cmd: PreviewPlanImportCommand,
    ) -> Result<PpfPreview, AppError> {
        let (preview, _) = self
            .prepare_plan_import(PreparePlanImportParams {
                raw_json: &cmd.raw_json,
                anchor_date_override: cmd.anchor_date_override.as_deref(),
                conflict_policy: cmd.conflict_policy,
                default_timezone: cmd.default_timezone.as_deref(),
                excluded_task_indices: &cmd.excluded_task_indices,
                excluded_event_indices: &cmd.excluded_event_indices,
                create_missing_categories: cmd.create_missing_categories,
            })
            .await?;
        Ok(preview)
    }

    /// Importa atómicamente una planificación `PPF v1` validada en una transacción SQLite + `sync_outbox`.
    pub async fn execute_plan_import(
        &self,
        cmd: ExecutePlanImportCommand,
    ) -> Result<PlanImportRecord, AppError> {
        let repo = self.plan_imports_repo()?;
        let (preview, batch) = self
            .prepare_plan_import(PreparePlanImportParams {
                raw_json: &cmd.raw_json,
                anchor_date_override: cmd.anchor_date_override.as_deref(),
                conflict_policy: cmd.conflict_policy,
                default_timezone: cmd.default_timezone.as_deref(),
                excluded_task_indices: &cmd.excluded_task_indices,
                excluded_event_indices: &cmd.excluded_event_indices,
                create_missing_categories: cmd.create_missing_categories,
            })
            .await?;

        let Some(batch) = batch else {
            let msg = preview
                .issues
                .iter()
                .find(|i| i.severity == PpfIssueSeverity::Error)
                .map(|i| format!("{}: {}", i.path, i.message))
                .unwrap_or_else(|| "el documento PPF v1 contiene errores".to_string());
            return Err(DomainError::InvalidPlanDocument(msg).into());
        };

        repo.execute_import_batch(&batch).await?;
        Ok(batch.record)
    }

    /// Lista los lotes de importación recientes.
    pub async fn list_plan_imports(&self, limit: u32) -> Result<Vec<PlanImportRecord>, AppError> {
        let Some(repo) = &self.plan_imports else {
            return Ok(Vec::new());
        };
        Ok(repo.list_imports(limit.max(1)).await?)
    }

    /// Deshace atómicamente todas las entidades creadas por un lote de importación `PPF v1`.
    pub async fn undo_plan_import(&self, id: PlanImportId) -> Result<PlanImportRecord, AppError> {
        let repo = self.plan_imports_repo()?;
        let now = self.clock.now_utc_ms();
        Ok(repo.undo_import_batch(id, now).await?)
    }

    /// Exporta categorías, tareas, ítems de agenda y eventos del rango indicado a JSON `PPF v1`.
    pub async fn export_plan_ppf(&self, cmd: ExportPlanCommand) -> Result<String, AppError> {
        let anchor_date = validate_agenda_date(&cmd.anchor_date)?;
        let anchor_days = pomodorum_domain::iso_date_to_days(&anchor_date)?;
        let tz = TimeZone::get(cmd.timezone.trim()).unwrap_or(TimeZone::UTC);
        let prefs = self.preferences.load().await?;

        let categories = self.categories.list_active().await?;
        let cat_names: HashMap<CategoryId, String> =
            categories.iter().map(|c| (c.id, c.name.clone())).collect();
        let ppf_categories: Vec<PpfCategory> = categories
            .iter()
            .map(|c| PpfCategory {
                name: c.name.clone(),
                color_hex: c.color_hex.clone(),
                default_duration_mins: c.default_duration_mins,
            })
            .collect();

        let mut ppf_tasks = Vec::new();
        let mut task_keys_by_id: HashMap<TaskId, String> = HashMap::new();

        if cmd.include_tasks {
            if let Some(tasks_repo) = &self.tasks {
                for task in tasks_repo.list_all().await? {
                    if !matches!(task.status, TaskStatus::Todo | TaskStatus::InProgress) {
                        continue;
                    }
                    let ext_key = task
                        .external_key
                        .clone()
                        .unwrap_or_else(|| format!("task-{}", task.id.0));
                    task_keys_by_id.insert(task.id, ext_key.clone());

                    let (due_at, due_relative) = match task.due_at_ms {
                        Some(ms) if cmd.relative_dates => {
                            let (d_iso, hh, mm) = date_and_hm_in_tz(ms, &tz);
                            let d_days =
                                pomodorum_domain::iso_date_to_days(&d_iso).unwrap_or(anchor_days);
                            (
                                None,
                                Some(PpfRelativeDue {
                                    day_offset: i32::try_from(d_days - anchor_days).unwrap_or(0),
                                    time: Some(format!("{hh:02}:{mm:02}")),
                                }),
                            )
                        }
                        Some(ms) => (Some(format_rfc3339_in_tz(ms, &tz)), None),
                        None => (None, None),
                    };

                    let recurrence = task.recurrence_rule.clone().map(PpfRecurrence::Rule);

                    ppf_tasks.push(PpfTask {
                        external_key: Some(ext_key),
                        title: task.title,
                        description: task.description,
                        category: task.category_id.and_then(|id| cat_names.get(&id).cloned()),
                        priority: task.priority,
                        estimated_mins: task.estimated_mins,
                        estimated_sessions: None,
                        due_at,
                        due_relative,
                        pinned: task.pinned_for_date.as_deref() == Some(anchor_date.as_str()),
                        recurrence,
                        destination: PpfTaskDestination::Todo,
                    });
                }
            }
        }

        if cmd.include_agenda_items {
            if let Some(agenda_repo) = &self.agenda {
                for item in agenda_repo
                    .list_items_for_date_with_carryover(&anchor_date)
                    .await?
                {
                    if item.triage_status != AgendaTriageStatus::Pending {
                        continue;
                    }
                    let item_days = pomodorum_domain::iso_date_to_days(&item.agenda_date)
                        .unwrap_or(anchor_days);
                    let (due_at, due_relative) = if cmd.relative_dates {
                        (
                            None,
                            Some(PpfRelativeDue {
                                day_offset: i32::try_from(item_days - anchor_days).unwrap_or(0),
                                time: None,
                            }),
                        )
                    } else {
                        (Some(item.agenda_date.clone()), None)
                    };
                    ppf_tasks.push(PpfTask {
                        external_key: item
                            .external_key
                            .or_else(|| Some(format!("agenda-{}", item.id.0))),
                        title: item.raw_text,
                        description: item.notes,
                        category: None,
                        priority: TaskPriority::Medium,
                        estimated_mins: None,
                        estimated_sessions: None,
                        due_at,
                        due_relative,
                        pinned: false,
                        recurrence: None,
                        destination: PpfTaskDestination::AgendaInbox,
                    });
                }
            }
        }

        let mut ppf_events = Vec::new();
        if cmd.include_events {
            if let Some(agenda_repo) = &self.agenda {
                for ev in agenda_repo
                    .list_events_in_range(cmd.start_ms, cmd.end_ms)
                    .await?
                {
                    let ext_key = ev
                        .external_key
                        .clone()
                        .unwrap_or_else(|| format!("evt-{}", ev.id.0));
                    let (starts_at, ends_at, relative) = if cmd.relative_dates {
                        let (d_iso, hh, mm) = date_and_hm_in_tz(ev.starts_at_ms, &tz);
                        let d_days =
                            pomodorum_domain::iso_date_to_days(&d_iso).unwrap_or(anchor_days);
                        let dur =
                            u32::try_from(((ev.ends_at_ms - ev.starts_at_ms) / 60_000).max(1))
                                .unwrap_or(30);
                        (
                            None,
                            None,
                            Some(PpfRelativeEventTime {
                                day_offset: i32::try_from(d_days - anchor_days).unwrap_or(0),
                                start_time: if ev.all_day {
                                    None
                                } else {
                                    Some(format!("{hh:02}:{mm:02}"))
                                },
                                duration_mins: if ev.all_day { None } else { Some(dur) },
                            }),
                        )
                    } else {
                        (
                            Some(format_rfc3339_in_tz(ev.starts_at_ms, &tz)),
                            Some(format_rfc3339_in_tz(ev.ends_at_ms, &tz)),
                            None,
                        )
                    };

                    ppf_events.push(PpfEvent {
                        external_key: Some(ext_key),
                        title: ev.title,
                        description: ev.description,
                        location: ev.location,
                        meeting_url: ev.meeting_url,
                        category: ev.category_id.and_then(|id| cat_names.get(&id).cloned()),
                        starts_at,
                        ends_at,
                        relative,
                        all_day: ev.all_day,
                        reminders_mins: ev.reminder_offsets_mins,
                        linked_task_key: ev
                            .linked_task_id
                            .and_then(|tid| task_keys_by_id.get(&tid).cloned()),
                        color_hex: Some(ev.color_hex),
                        target: PpfEventTarget::Agenda,
                    });
                }
            }
        }

        let clean_title = if cmd.title.trim().is_empty() {
            format!("Pomodorum {anchor_date}")
        } else {
            cmd.title.trim().to_string()
        };

        let doc = PpfDocument {
            schema: PPF_V1_SCHEMA.to_string(),
            plan_id: Some(format!("export-{anchor_date}")),
            meta: PpfMeta {
                title: clean_title,
                description: match prefs.language {
                    UiLanguage::Es => "Exportado desde Pomodorum".to_string(),
                    UiLanguage::En => "Exported from Pomodorum".to_string(),
                },
                timezone: Some(tz.iana_name().unwrap_or("UTC").to_string()),
                anchor_date: Some(anchor_date),
            },
            categories: ppf_categories,
            tasks: ppf_tasks,
            events: ppf_events,
        };

        serde_json::to_string_pretty(&doc)
            .map_err(|e| DomainError::InvalidPlanDocument(e.to_string()).into())
    }

    /// Lista todas las plantillas `PPF v1` guardadas.
    pub async fn list_plan_templates(&self) -> Result<Vec<PlanTemplate>, AppError> {
        let Some(repo) = &self.plan_imports else {
            return Ok(Vec::new());
        };
        Ok(repo.list_templates().await?)
    }

    /// Crea o actualiza una plantilla `PPF v1` validando previamente su esquema JSON.
    pub async fn save_plan_template(
        &self,
        cmd: SavePlanTemplateCommand,
    ) -> Result<PlanTemplate, AppError> {
        let repo = self.plan_imports_repo()?;
        let clean_json = strip_markdown_json_fence(&cmd.ppf_json).to_string();
        if let Err(issues) = parse_and_validate_ppf_v1(&clean_json) {
            let msg = issues
                .into_iter()
                .map(|i| format!("{}: {}", i.path, i.message))
                .collect::<Vec<_>>()
                .join("; ");
            return Err(DomainError::InvalidPlanDocument(msg).into());
        }

        let now = self.clock.now_utc_ms();
        let template = match cmd.id {
            Some(id) => {
                let mut prev =
                    repo.find_template_by_id(id)
                        .await?
                        .ok_or(DomainError::NotFound {
                            entity: "plan_template",
                            id: id.0.to_string(),
                        })?;
                let name = cmd.name.trim().to_string();
                if name.is_empty() {
                    return Err(DomainError::EmptyTemplateName.into());
                }
                prev.name = name;
                prev.description = cmd.description.trim().to_string();
                prev.ppf_json = clean_json;
                prev.updated_at_ms = now;
                prev
            }
            None => PlanTemplate::new(
                self.ids.next_plan_template_id(),
                cmd.name,
                cmd.description,
                clean_json,
                now,
            )?,
        };

        repo.upsert_template(&template).await?;
        Ok(template)
    }

    /// Elimina (soft-delete) una plantilla `PPF v1`.
    pub async fn delete_plan_template(&self, id: PlanTemplateId) -> Result<(), AppError> {
        let Some(repo) = &self.plan_imports else {
            return Ok(());
        };
        repo.soft_delete_template(id, self.clock.now_utc_ms())
            .await?;
        Ok(())
    }

    /// Devuelve un prompt listo para pedir a cualquier IA una planificación `PPF v1` válida.
    pub async fn get_ppf_ai_prompt(
        &self,
        today_iso: String,
        timezone: String,
    ) -> Result<String, AppError> {
        let prefs = self.preferences.load().await?;
        let valid_date = validate_agenda_date(&today_iso)
            .unwrap_or_else(|_| date_iso_in_tz(self.clock.now_utc_ms(), &TimeZone::UTC));
        let tz = TimeZone::get(timezone.trim())
            .ok()
            .and_then(|z| z.iana_name().map(ToString::to_string))
            .unwrap_or_else(|| "UTC".to_string());
        Ok(ppf_v1_ai_prompt_template(prefs.language, &valid_date, &tz))
    }
}

struct PreparePlanImportParams<'a> {
    raw_json: &'a str,
    anchor_date_override: Option<&'a str>,
    conflict_policy: ImportConflictPolicy,
    default_timezone: Option<&'a str>,
    excluded_task_indices: &'a [usize],
    excluded_event_indices: &'a [usize],
    create_missing_categories: bool,
}
