use std::sync::Arc;

use pomodorum_domain::*;

use crate::commands::*;
use crate::time_utils::*;
use crate::types::*;
use crate::AppService;

impl AppService {
    pub async fn list_tasks(&self) -> Result<Vec<TaskWithStats>, AppError> {
        let Some(repo) = &self.tasks else {
            return Ok(Vec::new());
        };
        Ok(repo.list_with_stats().await?)
    }

    pub async fn save_task(&self, cmd: SaveTaskCommand) -> Result<Task, AppError> {
        let repo = self.tasks.as_ref().ok_or_else(|| {
            DomainError::Storage("subsistema de tareas no configurado".to_string())
        })?;
        let validated_recurrence = cmd
            .recurrence_rule
            .as_ref()
            .map(validate_recurrence_rule)
            .transpose()?;
        let now = self.clock.now_utc_ms();
        let existing = match cmd.id {
            Some(id) => repo.find_by_id(id).await?,
            None => None,
        };

        let task = match existing {
            Some(mut prev) => {
                let was_done = prev.status == TaskStatus::Done;
                let title = cmd.title.trim().to_string();
                if title.is_empty() {
                    return Err(DomainError::EmptyTaskTitle.into());
                }
                prev.title = title;
                prev.description = cmd.description.trim().to_string();
                prev.category_id = cmd.category_id;
                if let Some(status) = cmd.status {
                    prev.status = status;
                    prev.completed_at_ms = match status {
                        TaskStatus::Done => Some(prev.completed_at_ms.unwrap_or(now)),
                        TaskStatus::Todo | TaskStatus::InProgress => None,
                        TaskStatus::Archived => prev.completed_at_ms,
                    };
                }
                if let Some(priority) = cmd.priority {
                    prev.priority = priority;
                }
                prev.estimated_mins = cmd.estimated_mins.filter(|&m| m > 0);
                prev.due_at_ms = cmd.due_at_ms;
                if let Some(pin_date) = cmd.pinned_for_date {
                    prev.pinned_for_date = Some(validate_agenda_date(&pin_date)?);
                }
                prev.recurrence_rule = validated_recurrence.clone();
                prev.updated_at_ms = now;

                if !was_done && prev.status == TaskStatus::Done && prev.recurrence_rule.is_some() {
                    return self
                        .complete_task_and_maybe_spawn_next(repo, prev, now)
                        .await;
                }
                prev
            }
            None => {
                let existing_count = repo.list_all().await?.len();
                let mut created = Task::new(
                    cmd.id.unwrap_or_else(|| self.ids.next_task_id()),
                    cmd.title,
                    cmd.description,
                    cmd.category_id,
                    cmd.priority.unwrap_or_default(),
                    cmd.estimated_mins,
                    cmd.due_at_ms,
                    i32::try_from(existing_count).unwrap_or(0),
                    now,
                )?;
                if let Some(pin_date) = cmd.pinned_for_date {
                    created.pinned_for_date = Some(validate_agenda_date(&pin_date)?);
                }
                created.recurrence_rule = validated_recurrence;
                if let Some(status) = cmd.status {
                    created.status = status;
                    if status == TaskStatus::Done {
                        created.completed_at_ms = Some(now);
                    }
                }
                created
            }
        };

        repo.upsert(&task).await?;
        Ok(task)
    }

    pub(crate) async fn complete_task_and_maybe_spawn_next(
        &self,
        repo: &Arc<dyn TaskRepository>,
        mut task: Task,
        now: i64,
    ) -> Result<Task, AppError> {
        task.status = TaskStatus::Done;
        task.completed_at_ms = Some(task.completed_at_ms.unwrap_or(now));
        task.updated_at_ms = now;

        if let Some(rule) = task.recurrence_rule.clone() {
            let (today_iso, _, _) = local_date_and_hm_from_ms(now);
            let (base_iso, hour, min) = match task.due_at_ms {
                Some(due_ms) => local_date_and_hm_from_ms(due_ms),
                None => match &task.pinned_for_date {
                    Some(pinned) => (pinned.clone(), 12, 0),
                    None => (today_iso.clone(), 12, 0),
                },
            };
            let effective_base = if base_iso.as_str() < today_iso.as_str() {
                today_iso
            } else {
                base_iso
            };
            let next_iso = next_recurrence_date(&effective_base, &rule)?;
            let next_due_at_ms = local_hhmm_to_ms(&next_iso, hour, min);
            let mut next_task = Task::new(
                self.ids.next_task_id(),
                &task.title,
                &task.description,
                task.category_id,
                task.priority,
                task.estimated_mins,
                Some(next_due_at_ms),
                task.sort_order,
                now,
            )?;
            next_task.recurrence_rule = Some(rule);
            repo.complete_with_next_occurrence(&task, &next_task)
                .await?;
        } else {
            repo.upsert(&task).await?;
        }
        Ok(task)
    }

    pub async fn set_task_status(&self, id: TaskId, status: TaskStatus) -> Result<Task, AppError> {
        let repo = self.tasks.as_ref().ok_or_else(|| {
            DomainError::Storage("subsistema de tareas no configurado".to_string())
        })?;
        let mut task = repo.find_by_id(id).await?.ok_or(DomainError::NotFound {
            entity: "task",
            id: id.0.to_string(),
        })?;
        let now = self.clock.now_utc_ms();
        if status == TaskStatus::Done && task.status != TaskStatus::Done {
            return self
                .complete_task_and_maybe_spawn_next(repo, task, now)
                .await;
        }
        task.status = status;
        task.completed_at_ms = match status {
            TaskStatus::Done => Some(task.completed_at_ms.unwrap_or(now)),
            TaskStatus::Todo | TaskStatus::InProgress => None,
            TaskStatus::Archived => task.completed_at_ms,
        };
        task.updated_at_ms = now;
        repo.upsert(&task).await?;
        Ok(task)
    }

    pub async fn delete_task(&self, id: TaskId) -> Result<(), AppError> {
        let Some(repo) = &self.tasks else {
            return Ok(());
        };
        repo.soft_delete(id, self.clock.now_utc_ms()).await?;
        Ok(())
    }

    /// Fija o desfija una tarea en el Top del día indicado (`YYYY-MM-DD`).
    pub async fn pin_task_for_date(
        &self,
        id: TaskId,
        date: Option<String>,
    ) -> Result<Task, AppError> {
        let repo = self.tasks.as_ref().ok_or_else(|| {
            DomainError::Storage("subsistema de tareas no configurado".to_string())
        })?;
        let mut task = repo.find_by_id(id).await?.ok_or(DomainError::NotFound {
            entity: "task",
            id: id.0.to_string(),
        })?;
        let validated = date.map(|d| validate_agenda_date(&d)).transpose()?;
        task.pinned_for_date = validated;
        task.updated_at_ms = self.clock.now_utc_ms();
        repo.upsert(&task).await?;
        Ok(task)
    }
}
