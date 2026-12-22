use std::collections::{BTreeMap, HashMap};

use pomodorum_domain::{
    AnalyticsReader, AnalyticsReport, BoxFuture, CategoryBreakdown, CategoryId, DayBucket,
    DomainError, FocusRating, SessionKind, SessionRepository, SessionStatus, TaskId, TaskTimeStats,
    TodaySummary,
};
use sqlx::Row;

use super::helpers::{parse_uuid, storage_err, DAY_MS};
use super::tasks::{str_to_task_priority, str_to_task_status};
use crate::SqliteStorage;

fn slot_label_for_hour(hour: i64) -> &'static str {
    match hour {
        5..=11 => "Morning",
        12..=14 => "Noon",
        15..=18 => "Afternoon",
        _ => "Evening",
    }
}

impl AnalyticsReader for SqliteStorage {
    fn summary_in_range(
        &self,
        start_utc_ms: i64,
        end_utc_ms: i64,
    ) -> BoxFuture<'_, Result<TodaySummary, DomainError>> {
        Box::pin(async move {
            let row = sqlx::query(
                r#"
                SELECT
                    COALESCE(SUM(CASE WHEN kind = 'focus' AND status = 'completed' THEN 1 ELSE 0 END), 0) AS completed_count,
                    COALESCE(SUM(CASE WHEN kind = 'focus' AND status = 'completed' THEN actual_duration_ms ELSE 0 END), 0) AS total_focus_ms,
                    COALESCE(SUM(CASE WHEN kind = 'focus' AND status = 'abandoned' THEN 1 ELSE 0 END), 0) AS abandoned_count,
                    COALESCE(SUM(CASE WHEN kind = 'focus' AND focus_rating = 'focused' THEN 1 ELSE 0 END), 0) AS focused_count,
                    COALESCE(SUM(CASE WHEN kind = 'focus' AND focus_rating = 'neutral' THEN 1 ELSE 0 END), 0) AS neutral_count,
                    COALESCE(SUM(CASE WHEN kind = 'focus' AND focus_rating = 'distracted' THEN 1 ELSE 0 END), 0) AS distracted_count
                FROM sessions
                WHERE deleted_at_ms IS NULL
                  AND started_at_ms >= ?
                  AND started_at_ms < ?
                "#,
            )
            .bind(start_utc_ms)
            .bind(end_utc_ms)
            .fetch_one(&self.pool)
            .await
            .map_err(storage_err)?;

            Ok(TodaySummary {
                completed_focus_sessions: u32::try_from(row.get::<i64, _>("completed_count"))
                    .map_err(storage_err)?,
                total_focus_ms: u64::try_from(row.get::<i64, _>("total_focus_ms"))
                    .map_err(storage_err)?,
                abandoned_sessions: u32::try_from(row.get::<i64, _>("abandoned_count"))
                    .map_err(storage_err)?,
                focused_count: u32::try_from(row.get::<i64, _>("focused_count"))
                    .map_err(storage_err)?,
                neutral_count: u32::try_from(row.get::<i64, _>("neutral_count"))
                    .map_err(storage_err)?,
                distracted_count: u32::try_from(row.get::<i64, _>("distracted_count"))
                    .map_err(storage_err)?,
            })
        })
    }

    fn analytics_report(
        &self,
        start_utc_ms: i64,
        end_utc_ms: i64,
    ) -> BoxFuture<'_, Result<AnalyticsReport, DomainError>> {
        Box::pin(async move {
            let items = self.list_in_range(start_utc_ms, end_utc_ms).await?;

            let mut total_focus_ms: u64 = 0;
            let mut total_break_ms: u64 = 0;
            let mut completed_focus_sessions: u32 = 0;
            let mut focused_count: u32 = 0;
            let mut neutral_count: u32 = 0;
            let mut distracted_count: u32 = 0;

            let mut buckets: BTreeMap<i64, DayBucket> = BTreeMap::new();
            let mut cat_map: HashMap<Option<CategoryId>, CategoryBreakdown> = HashMap::new();
            let mut slot_totals: HashMap<&'static str, u64> = HashMap::new();
            let mut task_totals: HashMap<TaskId, (u64, u32)> = HashMap::new();

            for item in &items {
                let s = &item.session;
                let day_start = s.started_at_ms - s.started_at_ms.rem_euclid(DAY_MS);
                let bucket = buckets.entry(day_start).or_insert(DayBucket {
                    day_start_utc_ms: day_start,
                    focus_ms: 0,
                    break_ms: 0,
                    session_count: 0,
                });

                match s.kind {
                    SessionKind::Focus => {
                        if s.status == SessionStatus::Completed {
                            total_focus_ms = total_focus_ms.saturating_add(s.actual_duration_ms);
                            completed_focus_sessions = completed_focus_sessions.saturating_add(1);
                            bucket.focus_ms = bucket.focus_ms.saturating_add(s.actual_duration_ms);
                            bucket.session_count = bucket.session_count.saturating_add(1);

                            let hour = (s.started_at_ms.rem_euclid(DAY_MS)) / 3_600_000;
                            let slot = slot_label_for_hour(hour);
                            *slot_totals.entry(slot).or_insert(0) += s.actual_duration_ms;

                            let entry = cat_map.entry(s.category_id).or_insert(CategoryBreakdown {
                                category_id: s.category_id,
                                category_name: item
                                    .category_name
                                    .clone()
                                    .unwrap_or_else(|| "Sin categoría".to_string()),
                                color_hex: item
                                    .category_color_hex
                                    .clone()
                                    .unwrap_or_else(|| "#DF4848".to_string()),
                                focus_ms: 0,
                                session_count: 0,
                            });
                            entry.focus_ms = entry.focus_ms.saturating_add(s.actual_duration_ms);
                            entry.session_count = entry.session_count.saturating_add(1);

                            if let Some(tid) = s.task_id {
                                let t_entry = task_totals.entry(tid).or_insert((0, 0));
                                t_entry.0 = t_entry.0.saturating_add(s.actual_duration_ms);
                                t_entry.1 = t_entry.1.saturating_add(1);
                            }
                        }

                        match s.focus_rating {
                            Some(FocusRating::Focused) => focused_count += 1,
                            Some(FocusRating::Neutral) => neutral_count += 1,
                            Some(FocusRating::Distracted) => distracted_count += 1,
                            None => {}
                        }
                    }
                    SessionKind::ShortBreak | SessionKind::LongBreak => {
                        if s.status != SessionStatus::Abandoned {
                            total_break_ms = total_break_ms.saturating_add(s.actual_duration_ms);
                            bucket.break_ms = bucket.break_ms.saturating_add(s.actual_duration_ms);
                        }
                    }
                }
            }

            let active_days = u64::try_from(buckets.len().max(1)).unwrap_or(1);
            let avg_focus_per_day_ms = total_focus_ms / active_days;
            let most_focused_slot = slot_totals
                .into_iter()
                .max_by_key(|(_, ms)| *ms)
                .map(|(slot, _)| slot.to_string());

            let mut category_breakdown: Vec<CategoryBreakdown> = cat_map.into_values().collect();
            category_breakdown.sort_by_key(|a| std::cmp::Reverse(a.focus_ms));

            let mut task_breakdown = Vec::with_capacity(task_totals.len());
            if !task_totals.is_empty() {
                let ids: Vec<String> = task_totals.keys().map(|tid| tid.0.to_string()).collect();
                let mut qb: sqlx::QueryBuilder<sqlx::Sqlite> = sqlx::QueryBuilder::new(
                    "SELECT t.id, t.title, t.status, t.priority, t.category_id, \
                     t.estimated_mins, t.completed_at_ms, \
                     c.name AS category_name, c.color_hex AS category_color_hex \
                     FROM tasks t \
                     LEFT JOIN categories c ON c.id = t.category_id \
                     WHERE t.id IN (",
                );
                let mut separated = qb.separated(", ");
                for id in &ids {
                    separated.push_bind(id);
                }
                separated.push_unseparated(")");
                let rows = qb
                    .build()
                    .fetch_all(&self.pool)
                    .await
                    .map_err(storage_err)?;
                for row in rows {
                    let id_raw: String = row.get("id");
                    let tid = TaskId(parse_uuid(&id_raw)?);
                    let Some(&(focus_ms, session_count)) = task_totals.get(&tid) else {
                        continue;
                    };
                    let cat_raw: Option<String> = row.get("category_id");
                    let status_raw: String = row.get("status");
                    let priority_raw: String = row.get("priority");
                    let est_raw: Option<i64> = row.get("estimated_mins");
                    task_breakdown.push(TaskTimeStats {
                        task_id: tid,
                        title: row.get("title"),
                        status: str_to_task_status(&status_raw)?,
                        priority: str_to_task_priority(&priority_raw)?,
                        category_id: cat_raw
                            .as_deref()
                            .map(parse_uuid)
                            .transpose()?
                            .map(CategoryId),
                        category_name: row.get("category_name"),
                        category_color_hex: row.get("category_color_hex"),
                        estimated_mins: est_raw
                            .map(u32::try_from)
                            .transpose()
                            .map_err(storage_err)?,
                        actual_focus_ms: focus_ms,
                        session_count,
                        completed_at_ms: row.get("completed_at_ms"),
                    });
                }
            }
            task_breakdown.sort_by_key(|a| std::cmp::Reverse(a.actual_focus_ms));

            Ok(AnalyticsReport {
                total_focus_ms,
                total_break_ms,
                completed_focus_sessions,
                avg_focus_per_day_ms,
                most_focused_slot,
                focused_count,
                neutral_count,
                distracted_count,
                daily_buckets: buckets.into_values().collect(),
                category_breakdown,
                task_breakdown,
                sessions: items,
            })
        })
    }
}
