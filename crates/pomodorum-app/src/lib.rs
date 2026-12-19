//! # `pomodorum-app`
//!
//! Capa de aplicación y casos de uso de **Pomodorum**.
//! Orquesta la máquina de estados del dominio (`pomodorum-domain`) con los puertos
//! de persistencia, plataforma y sincronización, manteniendo la lógica desacoplada de Tauri.

mod agenda;
mod backups;
mod blocker;
mod calendar;
mod categories;
mod commands;
mod loops;
mod plan_imports;
mod sessions;
mod system;
mod tasks;
mod time_utils;
mod timer;
mod types;
mod webhooks;

use std::collections::HashMap;
use std::sync::Arc;

use pomodorum_domain::{
    AgendaRepository, AnalyticsReader, BackupStore, BlockRuleRepository, CalendarConnector,
    CalendarRepository, CategoryRepository, Clock, IdGenerator, IdleDetectedEvent,
    PlanImportRepository, PlatformAdapter, PreferencesRepository, RemoteLiveSnapshot, SecretStore,
    SessionId, SessionRepository, TaskRepository, TimerState, UpcomingEventReminder,
    WebhookDispatcher, WebhookRepository,
};
use tokio::sync::{broadcast, Mutex};

pub use commands::*;
pub use loops::*;
pub use types::*;

struct RuntimeState {
    timer: TimerState,
    completed_focus_count: u32,
    started_at_utc_ms: Option<i64>,
    active_notes: String,
    live_source_device: Option<String>,
}

#[derive(Default)]
struct IdleTracker {
    active_session_id: Option<SessionId>,
    peak_idle_ms: u64,
    pending_event: Option<IdleDetectedEvent>,
}

/// Servicio principal de aplicación que coordina dominio, almacenamiento y plataforma.
pub struct AppService {
    clock: Arc<dyn Clock>,
    ids: Arc<dyn IdGenerator>,
    categories: Arc<dyn CategoryRepository>,
    sessions: Arc<dyn SessionRepository>,
    block_rules: Arc<dyn BlockRuleRepository>,
    preferences: Arc<dyn PreferencesRepository>,
    analytics: Arc<dyn AnalyticsReader>,
    platform: Arc<dyn PlatformAdapter>,
    calendars: Option<Arc<dyn CalendarRepository>>,
    calendar_connector: Option<Arc<dyn CalendarConnector>>,
    secrets: Option<Arc<dyn SecretStore>>,
    tasks: Option<Arc<dyn TaskRepository>>,
    agenda: Option<Arc<dyn AgendaRepository>>,
    plan_imports: Option<Arc<dyn PlanImportRepository>>,
    backups: Option<(Arc<dyn BackupStore>, String)>,
    webhooks: Option<Arc<dyn WebhookRepository>>,
    webhook_dispatcher: Option<Arc<dyn WebhookDispatcher>>,
    runtime: Mutex<RuntimeState>,
    idle_tracker: Mutex<IdleTracker>,
    app_block_notify_cooldowns: Mutex<HashMap<String, i64>>,
    last_block_sound_ms: Mutex<i64>,
    last_recovery: Mutex<Option<RecoveryReport>>,
    events_tx: broadcast::Sender<TimerSnapshot>,
    reminder_tx: broadcast::Sender<UpcomingEventReminder>,
    idle_tx: broadcast::Sender<IdleDetectedEvent>,
    live_outgoing_tx: broadcast::Sender<TimerSnapshot>,
    live_conflict_tx: broadcast::Sender<RemoteLiveSnapshot>,
}

impl AppService {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        clock: Arc<dyn Clock>,
        ids: Arc<dyn IdGenerator>,
        categories: Arc<dyn CategoryRepository>,
        sessions: Arc<dyn SessionRepository>,
        block_rules: Arc<dyn BlockRuleRepository>,
        preferences: Arc<dyn PreferencesRepository>,
        analytics: Arc<dyn AnalyticsReader>,
        platform: Arc<dyn PlatformAdapter>,
    ) -> Self {
        let (events_tx, _) = broadcast::channel(64);
        let (reminder_tx, _) = broadcast::channel(32);
        let (idle_tx, _) = broadcast::channel(16);
        let (live_outgoing_tx, _) = broadcast::channel(32);
        let (live_conflict_tx, _) = broadcast::channel(16);
        Self {
            clock,
            ids,
            categories,
            sessions,
            block_rules,
            preferences,
            analytics,
            platform,
            calendars: None,
            calendar_connector: None,
            secrets: None,
            tasks: None,
            agenda: None,
            plan_imports: None,
            backups: None,
            webhooks: None,
            webhook_dispatcher: None,
            runtime: Mutex::new(RuntimeState {
                timer: TimerState::Idle,
                completed_focus_count: 0,
                started_at_utc_ms: None,
                active_notes: String::new(),
                live_source_device: None,
            }),
            idle_tracker: Mutex::new(IdleTracker::default()),
            app_block_notify_cooldowns: Mutex::new(HashMap::new()),
            last_block_sound_ms: Mutex::new(0),
            last_recovery: Mutex::new(None),
            events_tx,
            reminder_tx,
            idle_tx,
            live_outgoing_tx,
            live_conflict_tx,
        }
    }

    /// Conecta almacenamiento, conector HTTP/CalDAV y almacén de secretos para calendarios.
    pub fn with_calendar(
        mut self,
        calendars: Arc<dyn CalendarRepository>,
        connector: Arc<dyn CalendarConnector>,
        secrets: Arc<dyn SecretStore>,
    ) -> Self {
        self.calendars = Some(calendars);
        self.calendar_connector = Some(connector);
        self.secrets = Some(secrets);
        self
    }

    /// Conecta el repositorio de tareas (To-Do List) al servicio de aplicación.
    pub fn with_tasks(mut self, tasks: Arc<dyn TaskRepository>) -> Self {
        self.tasks = Some(tasks);
        self
    }

    /// Conecta el repositorio de Agenda diaria y eventos locales.
    pub fn with_agenda(mut self, agenda: Arc<dyn AgendaRepository>) -> Self {
        self.agenda = Some(agenda);
        self
    }

    /// Conecta el repositorio de importación `PPF v1` y plantillas guardadas.
    pub fn with_plan_imports(mut self, plan_imports: Arc<dyn PlanImportRepository>) -> Self {
        self.plan_imports = Some(plan_imports);
        self
    }

    /// Conecta el almacén de respaldos locales SQLite y su carpeta destino.
    pub fn with_backups(mut self, backups: Arc<dyn BackupStore>, backup_dir: String) -> Self {
        self.backups = Some((backups, backup_dir));
        self
    }

    /// Conecta repositorio y despachador HTTP de webhooks salientes.
    pub fn with_webhooks(
        mut self,
        repo: Arc<dyn WebhookRepository>,
        dispatcher: Arc<dyn WebhookDispatcher>,
    ) -> Self {
        self.webhooks = Some(repo);
        self.webhook_dispatcher = Some(dispatcher);
        self
    }

    /// Suscribe un consumidor al flujo reactivo de snapshots del temporizador.
    pub fn subscribe(&self) -> broadcast::Receiver<TimerSnapshot> {
        self.events_tx.subscribe()
    }

    /// Suscribe un consumidor al flujo reactivo de avisos de eventos próximos.
    pub fn subscribe_reminders(&self) -> broadcast::Receiver<UpcomingEventReminder> {
        self.reminder_tx.subscribe()
    }

    /// Suscribe un consumidor al flujo reactivo de detección de inactividad.
    pub fn subscribe_idle(&self) -> broadcast::Receiver<IdleDetectedEvent> {
        self.idle_tx.subscribe()
    }

    /// Suscribe el cliente de Live Session Sync a transiciones locales salientes.
    pub fn subscribe_live_outgoing(&self) -> broadcast::Receiver<TimerSnapshot> {
        self.live_outgoing_tx.subscribe()
    }

    /// Suscribe la UI a conflictos detectados entre sesión local y sesión en vivo remota.
    pub fn subscribe_live_conflicts(&self) -> broadcast::Receiver<RemoteLiveSnapshot> {
        self.live_conflict_tx.subscribe()
    }
}
