//! Puertos hexagonales (traits) para reloj, persistencia y adaptadores de plataforma.

use std::future::Future;
use std::pin::Pin;

use crate::blocker::DiscoveredApp;
use crate::error::DomainError;
use crate::events::DomainEvent;
use crate::model::{
    AgendaEvent, AgendaEventId, AgendaItem, AgendaItemId, AnalyticsReport, BackgroundSound,
    BackupInfo, BackupRestoreReport, BlockRule, BlockRuleId, BlockerStatus, CalendarAccount,
    CalendarAccountId, CalendarSubcalendar, Category, CategoryId, EventReminderDelivery,
    EventReminderSource, ExternalCalendarEvent, ExternalEventId, FocusRating, IntentionSuggestion,
    PlanImportBatch, PlanImportId, PlanImportRecord, PlanTemplate, PlanTemplateId,
    PlatformCapabilities, Preferences, Reflection, Session, SessionCalendarExport,
    SessionHistoryItem, SessionId, SessionStatus, SystemCalendarInfo, Task, TaskId, TaskWithStats,
    TodaySummary, WebhookDeliveryResult, WebhookEndpoint, WebhookId, WebhookPayload,
};
use crate::timer::SoundCue;

/// Futuro en caja para mantener `pomodorum-domain` libre de `async-trait` o `tokio`.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Proveedor de tiempo monotónico (para duración) y UTC (para marcas de auditoría/sync).
pub trait Clock: Send + Sync {
    fn now_monotonic_ms(&self) -> u64;
    fn now_utc_ms(&self) -> i64;
}

/// Generador de identificadores únicos (UUIDv7 en producción).
pub trait IdGenerator: Send + Sync {
    fn next_session_id(&self) -> SessionId;
    fn next_category_id(&self) -> CategoryId;
    fn next_reflection_id(&self) -> crate::model::ReflectionId;
    fn next_event_id(&self) -> crate::model::EventId;
    fn next_block_rule_id(&self) -> BlockRuleId;
    fn next_calendar_account_id(&self) -> CalendarAccountId;
    fn next_external_event_id(&self) -> ExternalEventId;
    fn next_task_id(&self) -> TaskId;
    fn next_webhook_id(&self) -> WebhookId;
    fn next_agenda_item_id(&self) -> AgendaItemId;
    fn next_agenda_event_id(&self) -> AgendaEventId;
    fn next_plan_import_id(&self) -> PlanImportId;
    fn next_plan_template_id(&self) -> PlanTemplateId;
}

/// Repositorio de categorías.
pub trait CategoryRepository: Send + Sync {
    fn list_active(&self) -> BoxFuture<'_, Result<Vec<Category>, DomainError>>;
    fn find_by_id(&self, id: CategoryId) -> BoxFuture<'_, Result<Option<Category>, DomainError>>;
    fn upsert(&self, category: &Category) -> BoxFuture<'_, Result<(), DomainError>>;
    fn soft_delete(
        &self,
        id: CategoryId,
        deleted_at_ms: i64,
    ) -> BoxFuture<'_, Result<(), DomainError>>;
}

/// Repositorio transaccional de sesiones, eventos, notas y reflexiones.
pub trait SessionRepository: Send + Sync {
    fn create_session(
        &self,
        session: &Session,
        initial_event: &DomainEvent,
    ) -> BoxFuture<'_, Result<(), DomainError>>;
    fn create_completed_manual(&self, session: &Session) -> BoxFuture<'_, Result<(), DomainError>>;
    fn finish_session(
        &self,
        session_id: SessionId,
        status: SessionStatus,
        actual_duration_ms: u64,
        paused_duration_ms: u64,
        ended_at_ms: i64,
        event: &DomainEvent,
    ) -> BoxFuture<'_, Result<(), DomainError>>;
    fn extend_session(
        &self,
        session_id: SessionId,
        new_planned_duration_ms: u64,
        updated_at_ms: i64,
        event: &DomainEvent,
    ) -> BoxFuture<'_, Result<(), DomainError>>;
    fn update_notes(
        &self,
        session_id: SessionId,
        notes: &str,
        updated_at_ms: i64,
    ) -> BoxFuture<'_, Result<(), DomainError>>;
    fn update_details(
        &self,
        session_id: SessionId,
        category_id: Option<CategoryId>,
        task_id: Option<TaskId>,
        intention: &str,
        updated_at_ms: i64,
    ) -> BoxFuture<'_, Result<(), DomainError>>;
    #[allow(clippy::too_many_arguments)]
    fn update_session(
        &self,
        session_id: SessionId,
        category_id: Option<CategoryId>,
        task_id: Option<TaskId>,
        intention: &str,
        notes: &str,
        focus_rating: Option<FocusRating>,
        updated_at_ms: i64,
    ) -> BoxFuture<'_, Result<(), DomainError>>;
    fn update_session_timing(&self, session: &Session) -> BoxFuture<'_, Result<(), DomainError>>;
    fn restore_session(
        &self,
        session_id: SessionId,
        restored_at_ms: i64,
    ) -> BoxFuture<'_, Result<Session, DomainError>>;
    fn split_session_tx(
        &self,
        first_updated: &Session,
        second_created: &Session,
    ) -> BoxFuture<'_, Result<(), DomainError>>;
    fn merge_sessions_tx(
        &self,
        merged_primary: &Session,
        secondary_id: SessionId,
        deleted_at_ms: i64,
    ) -> BoxFuture<'_, Result<(), DomainError>>;
    fn soft_delete(
        &self,
        session_id: SessionId,
        deleted_at_ms: i64,
    ) -> BoxFuture<'_, Result<(), DomainError>>;
    fn append_event(
        &self,
        session_id: SessionId,
        event: &DomainEvent,
    ) -> BoxFuture<'_, Result<(), DomainError>>;
    fn save_reflection(
        &self,
        reflection: &Reflection,
        rating: Option<FocusRating>,
    ) -> BoxFuture<'_, Result<(), DomainError>>;
    fn list_recent(&self, limit: u32) -> BoxFuture<'_, Result<Vec<Session>, DomainError>>;
    fn list_active_sessions(&self) -> BoxFuture<'_, Result<Vec<Session>, DomainError>>;
    fn find_by_id(&self, id: SessionId) -> BoxFuture<'_, Result<Option<Session>, DomainError>>;
    fn list_in_range(
        &self,
        start_utc_ms: i64,
        end_utc_ms: i64,
    ) -> BoxFuture<'_, Result<Vec<SessionHistoryItem>, DomainError>>;
    fn recent_intentions(
        &self,
        limit: u32,
    ) -> BoxFuture<'_, Result<Vec<IntentionSuggestion>, DomainError>>;
}

/// Repositorio de tareas (To-Do List) y estadísticas acumuladas por tarea.
pub trait TaskRepository: Send + Sync {
    fn list_all(&self) -> BoxFuture<'_, Result<Vec<Task>, DomainError>>;
    fn list_with_stats(&self) -> BoxFuture<'_, Result<Vec<TaskWithStats>, DomainError>>;
    fn find_by_id(&self, id: TaskId) -> BoxFuture<'_, Result<Option<Task>, DomainError>>;
    fn upsert(&self, task: &Task) -> BoxFuture<'_, Result<(), DomainError>>;
    fn complete_with_next_occurrence(
        &self,
        completed: &Task,
        next_occurrence: &Task,
    ) -> BoxFuture<'_, Result<(), DomainError>>;
    fn soft_delete(&self, id: TaskId, deleted_at_ms: i64)
        -> BoxFuture<'_, Result<(), DomainError>>;
}

/// Repositorio de reglas de bloqueo de sitios web y aplicaciones.
pub trait BlockRuleRepository: Send + Sync {
    fn list_active(&self) -> BoxFuture<'_, Result<Vec<BlockRule>, DomainError>>;
    fn upsert(&self, rule: &BlockRule) -> BoxFuture<'_, Result<(), DomainError>>;
    fn soft_delete(
        &self,
        id: BlockRuleId,
        deleted_at_ms: i64,
    ) -> BoxFuture<'_, Result<(), DomainError>>;
}

/// Repositorio de preferencias de usuario.
pub trait PreferencesRepository: Send + Sync {
    fn load(&self) -> BoxFuture<'_, Result<Preferences, DomainError>>;
    fn save(&self, prefs: &Preferences) -> BoxFuture<'_, Result<(), DomainError>>;
}

/// Lecturas agregadas CQRS-lite para estadísticas rápidas y analítica completa.
pub trait AnalyticsReader: Send + Sync {
    fn summary_in_range(
        &self,
        start_utc_ms: i64,
        end_utc_ms: i64,
    ) -> BoxFuture<'_, Result<TodaySummary, DomainError>>;

    fn analytics_report(
        &self,
        start_utc_ms: i64,
        end_utc_ms: i64,
    ) -> BoxFuture<'_, Result<AnalyticsReport, DomainError>>;
}

/// Puerto agrupado de efectos nativos dependientes del sistema operativo.
pub trait PlatformAdapter: Send + Sync {
    fn capabilities(&self) -> PlatformCapabilities;
    fn set_blocking(&self, enabled: bool) -> Result<(), DomainError>;
    fn set_dnd(&self, enabled: bool) -> Result<(), DomainError>;
    fn update_tray(&self, label: &str, active: bool) -> Result<(), DomainError>;
    fn notify(&self, title: &str, body: &str) -> Result<(), DomainError>;
    fn play_sound(&self, cue: SoundCue) -> Result<(), DomainError>;
    fn sync_block_rules(&self, _rules: &[BlockRule]) -> Result<(), DomainError> {
        Ok(())
    }
    fn set_blocker_context(&self, _category_id: Option<CategoryId>) {}
    fn enforce_active_app_blocks(&self) -> Result<Vec<String>, DomainError> {
        Ok(Vec::new())
    }
    fn discover_installed_apps(&self) -> Result<Vec<DiscoveredApp>, DomainError> {
        Ok(Vec::new())
    }
    fn set_native_audio(
        &self,
        _enabled: bool,
        _volume: u8,
        _background: BackgroundSound,
        _focusing: bool,
    ) -> Result<(), DomainError> {
        Ok(())
    }
    fn blocker_status(&self) -> BlockerStatus {
        BlockerStatus::default()
    }
    fn idle_duration_ms(&self) -> Option<u64> {
        None
    }
}

/// Puerto de copias de seguridad locales y restauración verificada de SQLite.
pub trait BackupStore: Send + Sync {
    fn create_backup(
        &self,
        backup_dir: &str,
        filename: &str,
    ) -> BoxFuture<'_, Result<BackupInfo, DomainError>>;

    fn list_backups(&self, backup_dir: &str)
        -> BoxFuture<'_, Result<Vec<BackupInfo>, DomainError>>;

    fn prune_backups(
        &self,
        backup_dir: &str,
        keep_latest: usize,
    ) -> BoxFuture<'_, Result<u32, DomainError>>;

    fn verify_backup_integrity(
        &self,
        backup_path: &str,
    ) -> BoxFuture<'_, Result<bool, DomainError>>;

    fn restore_from_backup(
        &self,
        backup_path: &str,
        safety_backup_dir: Option<&str>,
    ) -> BoxFuture<'_, Result<BackupRestoreReport, DomainError>>;
}

/// Almacén seguro de secretos fuera de SQLite y del outbox de sincronización.
pub trait SecretStore: Send + Sync {
    fn set_secret(&self, key: &str, value: &str) -> Result<(), DomainError>;
    fn get_secret(&self, key: &str) -> Result<Option<String>, DomainError>;
    fn delete_secret(&self, key: &str) -> Result<(), DomainError>;
}

/// Repositorio local de cuentas de calendario, eventos cacheados y cola de exportación.
pub trait CalendarRepository: Send + Sync {
    fn list_accounts(&self) -> BoxFuture<'_, Result<Vec<CalendarAccount>, DomainError>>;
    fn find_account(
        &self,
        id: CalendarAccountId,
    ) -> BoxFuture<'_, Result<Option<CalendarAccount>, DomainError>>;
    fn upsert_account(&self, account: &CalendarAccount) -> BoxFuture<'_, Result<(), DomainError>>;
    fn soft_delete_account(
        &self,
        id: CalendarAccountId,
        deleted_at_ms: i64,
    ) -> BoxFuture<'_, Result<(), DomainError>>;
    fn replace_events_in_window(
        &self,
        account_id: CalendarAccountId,
        window_start_ms: i64,
        window_end_ms: i64,
        events: &[ExternalCalendarEvent],
    ) -> BoxFuture<'_, Result<(), DomainError>>;
    fn list_events_in_range(
        &self,
        start_ms: i64,
        end_ms: i64,
    ) -> BoxFuture<'_, Result<Vec<ExternalCalendarEvent>, DomainError>>;
    fn upsert_export(
        &self,
        export: &SessionCalendarExport,
    ) -> BoxFuture<'_, Result<(), DomainError>>;
    fn list_pending_exports(
        &self,
        limit: u32,
    ) -> BoxFuture<'_, Result<Vec<SessionCalendarExport>, DomainError>>;
    fn find_export_by_session(
        &self,
        session_id: SessionId,
    ) -> BoxFuture<'_, Result<Option<SessionCalendarExport>, DomainError>>;
}

/// Resultado de sincronización entrante de un calendario externo.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PullCalendarResult {
    pub not_modified: bool,
    pub events: Vec<ExternalCalendarEvent>,
    pub next_cursor: Option<String>,
    pub discovered_calendar_href: Option<String>,
    pub discovered_subcalendars: Vec<CalendarSubcalendar>,
}

/// Conector de lectura/escritura hacia proveedores de calendario (ICS, CalDAV, etc.).
pub trait CalendarConnector: Send + Sync {
    fn discover_system_calendars(
        &self,
    ) -> BoxFuture<'_, Result<Vec<SystemCalendarInfo>, DomainError>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn pull_events<'a>(
        &'a self,
        account: &'a CalendarAccount,
        secret: Option<&'a str>,
        window_start_ms: i64,
        window_end_ms: i64,
    ) -> BoxFuture<'a, Result<PullCalendarResult, DomainError>>;

    #[allow(clippy::too_many_arguments)]
    fn upsert_session_event<'a>(
        &'a self,
        account: &'a CalendarAccount,
        secret: Option<&'a str>,
        session: &'a Session,
        category_name: Option<&'a str>,
        task_title: Option<&'a str>,
        include_notes: bool,
        existing_etag: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<String>, DomainError>>;

    fn delete_session_event<'a>(
        &'a self,
        account: &'a CalendarAccount,
        secret: Option<&'a str>,
        external_uid: &'a str,
        existing_etag: Option<&'a str>,
    ) -> BoxFuture<'a, Result<(), DomainError>>;
}

/// Repositorio local de webhooks salientes.
pub trait WebhookRepository: Send + Sync {
    fn list_all(&self) -> BoxFuture<'_, Result<Vec<WebhookEndpoint>, DomainError>>;
    fn find_by_id(
        &self,
        id: WebhookId,
    ) -> BoxFuture<'_, Result<Option<WebhookEndpoint>, DomainError>>;
    fn upsert(&self, webhook: &WebhookEndpoint) -> BoxFuture<'_, Result<(), DomainError>>;
    fn soft_delete(
        &self,
        id: WebhookId,
        deleted_at_ms: i64,
    ) -> BoxFuture<'_, Result<(), DomainError>>;
}

/// Despachador HTTP saliente de eventos Pomodoro hacia webhooks configurados.
pub trait WebhookDispatcher: Send + Sync {
    fn dispatch<'a>(
        &'a self,
        endpoint: &'a WebhookEndpoint,
        secret: Option<&'a str>,
        payload: &'a WebhookPayload,
    ) -> BoxFuture<'a, Result<WebhookDeliveryResult, DomainError>>;
}

/// Repositorio local-first de Agenda diaria, eventos propios y entregas de recordatorios.
pub trait AgendaRepository: Send + Sync {
    fn list_items_for_date_with_carryover(
        &self,
        agenda_date: &str,
    ) -> BoxFuture<'_, Result<Vec<AgendaItem>, DomainError>>;

    fn find_item_by_id(
        &self,
        id: AgendaItemId,
    ) -> BoxFuture<'_, Result<Option<AgendaItem>, DomainError>>;

    fn upsert_item(&self, item: &AgendaItem) -> BoxFuture<'_, Result<(), DomainError>>;

    fn soft_delete_item(
        &self,
        id: AgendaItemId,
        deleted_at_ms: i64,
    ) -> BoxFuture<'_, Result<(), DomainError>>;

    fn promote_item_to_task(
        &self,
        item: &AgendaItem,
        task: &Task,
    ) -> BoxFuture<'_, Result<(), DomainError>>;

    fn promote_item_to_event(
        &self,
        item: &AgendaItem,
        event: &AgendaEvent,
    ) -> BoxFuture<'_, Result<(), DomainError>>;

    fn list_events_in_range(
        &self,
        start_ms: i64,
        end_ms: i64,
    ) -> BoxFuture<'_, Result<Vec<AgendaEvent>, DomainError>>;

    fn find_event_by_id(
        &self,
        id: AgendaEventId,
    ) -> BoxFuture<'_, Result<Option<AgendaEvent>, DomainError>>;

    fn upsert_event(&self, event: &AgendaEvent) -> BoxFuture<'_, Result<(), DomainError>>;

    fn soft_delete_event(
        &self,
        id: AgendaEventId,
        deleted_at_ms: i64,
    ) -> BoxFuture<'_, Result<(), DomainError>>;

    fn restore_event(
        &self,
        id: AgendaEventId,
        restored_at_ms: i64,
    ) -> BoxFuture<'_, Result<AgendaEvent, DomainError>>;

    fn find_reminder_delivery(
        &self,
        source: EventReminderSource,
        event_key: &str,
        offset_mins: u16,
        scheduled_for_ms: i64,
    ) -> BoxFuture<'_, Result<Option<EventReminderDelivery>, DomainError>>;

    fn upsert_reminder_delivery(
        &self,
        delivery: &EventReminderDelivery,
    ) -> BoxFuture<'_, Result<(), DomainError>>;
}

/// Repositorio local-first para lotes de importación `PPF v1` y plantillas guardadas.
pub trait PlanImportRepository: Send + Sync {
    fn execute_import_batch(
        &self,
        batch: &PlanImportBatch,
    ) -> BoxFuture<'_, Result<(), DomainError>>;
    fn list_imports(&self, limit: u32)
        -> BoxFuture<'_, Result<Vec<PlanImportRecord>, DomainError>>;
    fn find_import_by_id(
        &self,
        id: PlanImportId,
    ) -> BoxFuture<'_, Result<Option<PlanImportRecord>, DomainError>>;
    fn undo_import_batch(
        &self,
        id: PlanImportId,
        undone_at_ms: i64,
    ) -> BoxFuture<'_, Result<PlanImportRecord, DomainError>>;
    fn find_task_by_external_key(
        &self,
        external_key: &str,
    ) -> BoxFuture<'_, Result<Option<Task>, DomainError>>;
    fn find_event_by_external_key(
        &self,
        external_key: &str,
    ) -> BoxFuture<'_, Result<Option<AgendaEvent>, DomainError>>;
    fn list_templates(&self) -> BoxFuture<'_, Result<Vec<PlanTemplate>, DomainError>>;
    fn find_template_by_id(
        &self,
        id: PlanTemplateId,
    ) -> BoxFuture<'_, Result<Option<PlanTemplate>, DomainError>>;
    fn upsert_template(&self, template: &PlanTemplate) -> BoxFuture<'_, Result<(), DomainError>>;
    fn soft_delete_template(
        &self,
        id: PlanTemplateId,
        deleted_at_ms: i64,
    ) -> BoxFuture<'_, Result<(), DomainError>>;
}
