use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use pomodorum_app::{
    AppError, AppService, CaptureAgendaItemCommand, DuplicateSessionCommand,
    ExecutePlanImportCommand, ExportPlanCommand, LogManualSessionCommand, MergeSessionsCommand,
    PreviewPlanImportCommand, PromoteAgendaToEventCommand, PromoteAgendaToTaskCommand,
    RescheduleAgendaEventCommand, RescheduleSessionCommand, SaveAgendaEventCommand,
    SavePlanTemplateCommand, SaveReflectionCommand, SaveTaskCommand, SaveWebhookCommand,
    SplitSessionCommand, StartFocusCommand, TimerPhase, UpdateSessionCommand,
};
use pomodorum_domain::{
    parse_and_validate_ppf_v1, AgendaItemKind, AgendaTriageStatus, BlockRuleType, BoxFuture,
    CategoryId, Clock, DiscoveredApp, DomainError, EventReminderFocusPolicy, EventReminderSource,
    FocusRating, IdleResolution, ImportConflictPolicy, Mood, PlatformAdapter, PlatformCapabilities,
    PpfItemAction, PpfTaskDestination, RecurrenceRule, SessionRepository, SoundCue, TaskPriority,
    TaskStatus, WebhookDeliveryResult, WebhookDispatcher, WebhookEndpoint, WebhookEventKind,
    WebhookFormat, WebhookPayload,
};
use pomodorum_platform::UuidV7Generator;
use pomodorum_storage::SqliteStorage;

struct FakeClock {
    mono: AtomicU64,
    utc: AtomicI64,
}

impl FakeClock {
    fn new(mono: u64, utc: i64) -> Self {
        Self {
            mono: AtomicU64::new(mono),
            utc: AtomicI64::new(utc),
        }
    }

    fn advance(&self, ms: u64) {
        self.mono.fetch_add(ms, Ordering::SeqCst);
        self.utc.fetch_add(ms as i64, Ordering::SeqCst);
    }
}

impl Clock for FakeClock {
    fn now_monotonic_ms(&self) -> u64 {
        self.mono.load(Ordering::SeqCst)
    }

    fn now_utc_ms(&self) -> i64 {
        self.utc.load(Ordering::SeqCst)
    }
}

#[derive(Default)]
struct RecordingPlatform {
    events: Mutex<Vec<String>>,
    idle_ms: Mutex<Option<u64>>,
}

impl PlatformAdapter for RecordingPlatform {
    fn capabilities(&self) -> PlatformCapabilities {
        PlatformCapabilities {
            idle_detection: true,
            ..PlatformCapabilities::default()
        }
    }

    fn set_blocking(&self, enabled: bool) -> Result<(), DomainError> {
        self.events
            .lock()
            .unwrap()
            .push(format!("blocker:{enabled}"));
        Ok(())
    }

    fn set_dnd(&self, enabled: bool) -> Result<(), DomainError> {
        self.events.lock().unwrap().push(format!("dnd:{enabled}"));
        Ok(())
    }

    fn update_tray(&self, label: &str, active: bool) -> Result<(), DomainError> {
        self.events
            .lock()
            .unwrap()
            .push(format!("tray:{active}:{label}"));
        Ok(())
    }

    fn notify(&self, title: &str, body: &str) -> Result<(), DomainError> {
        self.events
            .lock()
            .unwrap()
            .push(format!("notify:{title}|{body}"));
        Ok(())
    }

    fn play_sound(&self, cue: SoundCue) -> Result<(), DomainError> {
        self.events.lock().unwrap().push(format!("sound:{cue:?}"));
        Ok(())
    }

    fn idle_duration_ms(&self) -> Option<u64> {
        *self.idle_ms.lock().unwrap()
    }

    fn set_blocker_context(&self, category_id: Option<CategoryId>) {
        let cat = category_id
            .map(|c| c.0.to_string())
            .unwrap_or_else(|| "global".to_string());
        self.events
            .lock()
            .unwrap()
            .push(format!("blocker_ctx:{cat}"));
    }

    fn enforce_active_app_blocks(&self) -> Result<Vec<String>, DomainError> {
        self.events.lock().unwrap().push("enforce_apps".to_string());
        Ok(vec!["slack".to_string()])
    }

    fn discover_installed_apps(&self) -> Result<Vec<DiscoveredApp>, DomainError> {
        Ok(vec![DiscoveredApp {
            display_name: "Slack".to_string(),
            process_name: "slack".to_string(),
            identifier: "slack.desktop".to_string(),
            is_running: true,
        }])
    }
}

#[tokio::test]
async fn end_to_end_focus_overflow_notes_and_break_lifecycle_with_sqlite() {
    let storage = Arc::new(SqliteStorage::connect_in_memory().await.unwrap());
    storage
        .seed_default_categories_if_empty(1_000)
        .await
        .unwrap();

    let clock = Arc::new(FakeClock::new(0, 86_400_000 + 3_600_000));
    let ids = Arc::new(UuidV7Generator);
    let platform = Arc::new(RecordingPlatform::default());

    let app = AppService::new(
        clock.clone(),
        ids,
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        platform.clone(),
    );

    let categories = app.list_categories().await.unwrap();
    assert_eq!(categories.len(), 4);

    let mut prefs = app.get_preferences().await.unwrap();
    prefs.blocker_enabled = true;
    prefs.dnd_enabled = true;
    app.update_preferences(prefs).await.unwrap();

    let snap = app
        .start_focus(StartFocusCommand {
            category_id: Some(categories[0].id),
            task_id: None,
            intention: "Construir AppService".into(),
            notes: "Borrador previo".into(),
            duration_mins_override: Some(1),
            skip_breathing: false,
        })
        .await
        .unwrap();
    assert_eq!(snap.phase, TimerPhase::Breathing);

    let snap = app.skip_breathing().await.unwrap();
    assert_eq!(snap.phase, TimerPhase::Focusing);
    assert_eq!(snap.formatted_remaining, "01:00");
    assert_eq!(snap.notes, "Borrador previo");

    let snap = app
        .update_active_notes("Anotación en vivo".into())
        .await
        .unwrap();
    assert_eq!(snap.notes, "Anotación en vivo");

    clock.advance(20_000);
    let snap = app.pause().await.unwrap();
    assert_eq!(snap.phase, TimerPhase::Paused);
    assert_eq!(snap.formatted_remaining, "00:40");

    clock.advance(30_000);
    let snap = app.resume().await.unwrap();
    assert_eq!(snap.phase, TimerPhase::Focusing);
    assert_eq!(snap.formatted_remaining, "00:40");

    // Avanza 50s -> pasa por 00:00 y entra en FocusOverflow (10s de overtime)
    clock.advance(50_000);
    let tick_snap = app.tick().await.unwrap().unwrap();
    assert_eq!(tick_snap.phase, TimerPhase::FocusOverflow);
    assert_eq!(tick_snap.formatted_remaining, "00:10");

    // Finaliza overflow pasando a reflexión
    let reflect_snap = app.finish_session(false).await.unwrap();
    assert_eq!(reflect_snap.phase, TimerPhase::Reflecting);
    let session_id = reflect_snap.session_id.unwrap();

    let after_reflection = app
        .save_reflection(SaveReflectionCommand {
            session_id,
            focus_score: Some(5),
            mood: Some(Mood::Focused),
            rating: Some(FocusRating::Focused),
            notes: "Excelente ritmo".into(),
            start_break: true,
            complete_task: false,
        })
        .await
        .unwrap();
    assert_eq!(after_reflection.phase, TimerPhase::OnBreak);

    let summary = app.today_summary().await.unwrap();
    assert_eq!(summary.completed_focus_sessions, 1);
    assert_eq!(summary.total_focus_ms, 70_000);
    assert_eq!(summary.focused_count, 1);

    let report = app.analytics_report(0, 200_000_000).await.unwrap();
    assert_eq!(report.completed_focus_sessions, 1);
    assert_eq!(report.sessions.len(), 2); // 1 focus + 1 active break

    {
        let recorded = platform.events.lock().unwrap();
        assert!(recorded.iter().any(|e| e == "blocker:true"));
        assert!(recorded.iter().any(|e| e == "blocker:false"));
        assert!(recorded
            .iter()
            .any(|e| e.starts_with("notify:Sesión completada|")));
    }

    app.update_session(UpdateSessionCommand {
        session_id,
        category_id: Some(categories[1].id),
        task_id: None,
        intention: "Construir AppService (revisado)".into(),
        notes: "Notas finales".into(),
        rating: Some(FocusRating::Neutral),
        started_at_ms: None,
        ended_at_ms: None,
        paused_duration_ms: None,
    })
    .await
    .unwrap();
    let updated_report = app.analytics_report(0, 200_000_000).await.unwrap();
    let edited = updated_report
        .sessions
        .iter()
        .find(|item| item.session.id == session_id)
        .unwrap();
    assert_eq!(edited.session.intention, "Construir AppService (revisado)");
    assert_eq!(edited.session.notes, "Notas finales");

    app.delete_session(session_id).await.unwrap();
    let after_delete = app.analytics_report(0, 200_000_000).await.unwrap();
    assert!(!after_delete
        .sessions
        .iter()
        .any(|item| item.session.id == session_id));
}

#[tokio::test]
async fn recovers_in_progress_session_as_paused_and_finalizes_expired_sessions() {
    let storage = Arc::new(SqliteStorage::connect_in_memory().await.unwrap());
    storage
        .seed_default_categories_if_empty(1_000)
        .await
        .unwrap();

    let clock1 = Arc::new(FakeClock::new(0, 86_400_000));
    let ids = Arc::new(UuidV7Generator);
    let platform1 = Arc::new(RecordingPlatform::default());

    let app1 = AppService::new(
        clock1.clone(),
        ids.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        platform1,
    );

    let snap = app1
        .start_focus(StartFocusCommand {
            category_id: None,
            task_id: None,
            intention: "Recuperar tras crash".into(),
            notes: "Nota en curso".into(),
            duration_mins_override: Some(25),
            skip_breathing: true,
        })
        .await
        .unwrap();
    let active_id = snap.session_id.unwrap();

    // Simulamos cierre abrupto 5 minutos después y nuevo AppService
    let clock2 = Arc::new(FakeClock::new(0, 86_400_000 + 5 * 60_000));
    let platform2 = Arc::new(RecordingPlatform::default());
    let app2 = AppService::new(
        clock2,
        ids.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        platform2.clone(),
    );

    let report = app2.recover_after_crash().await.unwrap();
    assert_eq!(report.resumed_session_id, Some(active_id));
    assert_eq!(report.finalized_expired_count, 0);
    assert_eq!(app2.take_recovery_report().await, Some(report.clone()));
    assert_eq!(app2.take_recovery_report().await, None);

    let recovered = app2.snapshot().await;
    assert_eq!(recovered.phase, TimerPhase::Paused);
    assert_eq!(recovered.intention, "Recuperar tras crash");
    assert_eq!(recovered.notes, "Nota en curso");
    assert_eq!(recovered.remaining_ms, 20 * 60_000);
    {
        let recorded = platform2.events.lock().unwrap();
        assert!(recorded.iter().any(|e| e == "blocker:false"));
        assert!(recorded.iter().any(|e| e == "dnd:false"));
    }

    // Ahora probamos con una sesión que expiró mientras la app estaba cerrada
    let clock3 = Arc::new(FakeClock::new(0, 86_400_000 + 60 * 60_000));
    let app3 = AppService::new(
        clock3,
        ids,
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        Arc::new(RecordingPlatform::default()),
    );
    let report_expired = app3.recover_after_crash().await.unwrap();
    assert_eq!(report_expired.resumed_session_id, None);
    assert_eq!(report_expired.finalized_expired_count, 1);
    assert_eq!(app3.snapshot().await.phase, TimerPhase::Idle);

    let persisted = app3.recent_sessions(5).await.unwrap();
    assert_eq!(
        persisted[0].status,
        pomodorum_domain::SessionStatus::Completed
    );
}

#[tokio::test]
async fn task_lifecycle_links_focus_updates_status_and_feeds_analytics() {
    let storage = Arc::new(SqliteStorage::connect_in_memory().await.unwrap());
    storage
        .seed_default_categories_if_empty(1_000)
        .await
        .unwrap();

    let clock = Arc::new(FakeClock::new(0, 86_400_000 + 3_600_000));
    let ids = Arc::new(UuidV7Generator);
    let platform = Arc::new(RecordingPlatform::default());

    let app = AppService::new(
        clock.clone(),
        ids,
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        platform,
    )
    .with_tasks(storage);

    let categories = app.list_categories().await.unwrap();
    let task = app
        .save_task(SaveTaskCommand {
            id: None,
            title: "Diseñar esquema SQLite de tareas".into(),
            description: "Migración 0005 y pruebas".into(),
            category_id: Some(categories[0].id),
            status: None,
            priority: Some(TaskPriority::High),
            estimated_mins: Some(50),
            due_at_ms: None,
            pinned_for_date: None,
            recurrence_rule: None,
        })
        .await
        .unwrap();
    assert_eq!(task.status, TaskStatus::Todo);

    // Iniciar foco vinculando task_id sin intención explícita -> hereda título y pasa a InProgress
    let snap = app
        .start_focus(StartFocusCommand {
            category_id: None,
            task_id: Some(task.id),
            intention: String::new(),
            notes: String::new(),
            duration_mins_override: Some(25),
            skip_breathing: true,
        })
        .await
        .unwrap();
    assert_eq!(snap.phase, TimerPhase::Focusing);
    assert_eq!(snap.task_id, Some(task.id));
    assert_eq!(snap.category_id, Some(categories[0].id));
    assert_eq!(snap.intention, "Diseñar esquema SQLite de tareas");

    let tasks_mid = app.list_tasks().await.unwrap();
    assert_eq!(tasks_mid[0].task.status, TaskStatus::InProgress);

    clock.advance(25 * 60_000);
    let _ = app.tick().await.unwrap();
    let reflect_snap = app.finish_session(false).await.unwrap();
    assert_eq!(reflect_snap.phase, TimerPhase::Reflecting);

    let after = app
        .save_reflection(SaveReflectionCommand {
            session_id: reflect_snap.session_id.unwrap(),
            focus_score: Some(5),
            mood: Some(Mood::Focused),
            rating: Some(FocusRating::Focused),
            notes: "Lista".into(),
            start_break: false,
            complete_task: true,
        })
        .await
        .unwrap();
    assert_eq!(after.phase, TimerPhase::Idle);

    let tasks_done = app.list_tasks().await.unwrap();
    assert_eq!(tasks_done[0].task.status, TaskStatus::Done);
    assert!(tasks_done[0].task.completed_at_ms.is_some());
    assert_eq!(tasks_done[0].actual_focus_ms, 25 * 60_000);
    assert_eq!(tasks_done[0].session_count, 1);

    let report = app.analytics_report(0, 200_000_000).await.unwrap();
    assert_eq!(report.task_breakdown.len(), 1);
    assert_eq!(report.task_breakdown[0].task_id, task.id);
    assert_eq!(report.task_breakdown[0].actual_focus_ms, 25 * 60_000);
    assert_eq!(report.task_breakdown[0].estimated_mins, Some(50));
}

#[derive(Default)]
struct MockWebhookDispatcher {
    sent: Mutex<Vec<WebhookEventKind>>,
}

impl WebhookDispatcher for MockWebhookDispatcher {
    fn dispatch<'a>(
        &'a self,
        _endpoint: &'a WebhookEndpoint,
        _secret: Option<&'a str>,
        payload: &'a WebhookPayload,
    ) -> BoxFuture<'a, Result<WebhookDeliveryResult, DomainError>> {
        let ev = payload.event;
        Box::pin(async move {
            self.sent.lock().unwrap().push(ev);
            Ok(WebhookDeliveryResult {
                status_code: Some(200),
                ok: true,
                error: None,
            })
        })
    }
}

#[tokio::test]
async fn respects_blocker_dnd_preferences_and_dispatches_webhooks() {
    let storage = Arc::new(SqliteStorage::connect_in_memory().await.unwrap());
    storage
        .seed_default_categories_if_empty(1_000)
        .await
        .unwrap();

    let clock = Arc::new(FakeClock::new(0, 86_400_000));
    let ids = Arc::new(UuidV7Generator);
    let platform = Arc::new(RecordingPlatform::default());
    let dispatcher = Arc::new(MockWebhookDispatcher::default());

    let app = AppService::new(
        clock,
        ids,
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        platform.clone(),
    )
    .with_webhooks(storage, dispatcher.clone());

    let hook = app
        .save_webhook(SaveWebhookCommand {
            id: None,
            name: "Home Assistant".into(),
            url: "http://my-server.local:8123/api/webhook/pomodorum".into(),
            format: WebhookFormat::HomeAssistant,
            events: vec![
                WebhookEventKind::SessionStarted,
                WebhookEventKind::SessionCompleted,
            ],
            enabled: true,
            secret: None,
        })
        .await
        .unwrap();

    let test_res = app.test_webhook(hook.id).await.unwrap();
    assert!(test_res.ok);

    // Por defecto blocker_enabled y dnd_enabled son false -> no activa bloqueador ni DND
    app.start_focus(StartFocusCommand {
        category_id: None,
        task_id: None,
        intention: "Sin bloqueo".into(),
        notes: String::new(),
        duration_mins_override: Some(25),
        skip_breathing: true,
    })
    .await
    .unwrap();
    assert!(!platform
        .events
        .lock()
        .unwrap()
        .iter()
        .any(|e| e == "blocker:true" || e == "dnd:true"));

    let _ = app.complete_early().await.unwrap();

    let sent = dispatcher.sent.lock().unwrap().clone();
    assert!(sent.contains(&WebhookEventKind::SessionStarted));
    assert!(sent.contains(&WebhookEventKind::SessionCompleted));
}

#[tokio::test]
async fn agenda_capture_triage_time_budget_and_idempotent_reminders() {
    let storage = Arc::new(SqliteStorage::connect_in_memory().await.unwrap());
    storage
        .seed_default_categories_if_empty(1_000)
        .await
        .unwrap();

    let day_start = 86_400_000_i64;
    let day_end = day_start + 86_400_000;
    let clock = Arc::new(FakeClock::new(0, day_start + 9 * 3_600_000)); // 09:00
    let ids = Arc::new(UuidV7Generator);
    let platform = Arc::new(RecordingPlatform::default());

    let app = AppService::new(
        clock.clone(),
        ids,
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        platform.clone(),
    )
    .with_tasks(storage.clone())
    .with_agenda(storage.clone());

    let mut rx = app.subscribe_reminders();

    // 1. Captura en caliente + promoción atómica a Task fijada hoy
    let item1 = app
        .capture_agenda_item(CaptureAgendaItemCommand {
            agenda_date: "2026-12-14".into(),
            raw_text: "Preparar demo Fase 7A".into(),
            notes: "Incluir tests".into(),
            kind: AgendaItemKind::TaskDraft,
        })
        .await
        .unwrap();

    let task_res = app
        .promote_agenda_item_to_task(PromoteAgendaToTaskCommand {
            item_id: item1.id,
            category_id: None,
            priority: Some(TaskPriority::High),
            estimated_mins: Some(500),
            due_at_ms: None,
            pinned_for_date: Some("2026-12-14".into()),
            recurrence_rule: None,
        })
        .await
        .unwrap();
    assert_eq!(
        task_res.item.triage_status,
        AgendaTriageStatus::PromotedToTask
    );
    assert_eq!(task_res.task.pinned_for_date.as_deref(), Some("2026-12-14"));

    // 2. Captura en caliente + promoción a AgendaEvent (09:10 - 10:10, aviso a 15 min => ya en ventana)
    let item2 = app
        .capture_agenda_item(CaptureAgendaItemCommand {
            agenda_date: "2026-12-14".into(),
            raw_text: "Reunión de arquitectura".into(),
            notes: String::new(),
            kind: AgendaItemKind::EventDraft,
        })
        .await
        .unwrap();
    let event_res = app
        .promote_agenda_item_to_event(PromoteAgendaToEventCommand {
            item_id: item2.id,
            title: None,
            description: String::new(),
            location: "Meet".into(),
            meeting_url: Some("https://meet.example.com/arch".into()),
            category_id: None,
            linked_task_id: Some(task_res.task.id),
            starts_at_ms: day_start + 9 * 3_600_000 + 10 * 60_000,
            ends_at_ms: day_start + 10 * 3_600_000 + 10 * 60_000,
            all_day: false,
            color_hex: "#3B82F6".into(),
            reminder_offsets_mins: Some(vec![15]),
        })
        .await
        .unwrap();

    // 3. Time Budget: 480m jornada - 60m evento = 420m libres; 500m tarea => 80m sobrecarga
    let budget = app
        .daily_time_budget("2026-12-14", day_start, day_end)
        .await
        .unwrap();
    assert_eq!(budget.scheduled_events_mins, 60);
    assert_eq!(budget.available_focus_mins, 420);
    assert_eq!(budget.planned_tasks_mins, 500);
    assert_eq!(budget.overload_mins, 80);
    assert_eq!(budget.pinned_task_count, 1);

    // 4. Primer chequeo de avisos emite notificación y stream; el segundo no duplica
    let first = app.check_upcoming_event_reminders().await.unwrap();
    assert_eq!(first.len(), 1);
    assert!(!first[0].silent_during_focus);
    let streamed = rx.try_recv().unwrap();
    assert_eq!(streamed.title, "Reunión de arquitectura");

    let second = app.check_upcoming_event_reminders().await.unwrap();
    assert!(second.is_empty());

    // 5. Snooze 5m y avance del reloj durante Focusing con BannerOnly => silencioso
    app.snooze_event_reminder(
        EventReminderSource::Agenda,
        event_res.event.id.0.to_string(),
        15,
        event_res.event.starts_at_ms,
        5,
    )
    .await
    .unwrap();

    let mut prefs = app.get_preferences().await.unwrap();
    prefs.event_reminders_during_focus = EventReminderFocusPolicy::BannerOnly;
    app.update_preferences(prefs).await.unwrap();

    app.start_focus(StartFocusCommand {
        category_id: None,
        task_id: Some(task_res.task.id),
        intention: String::new(),
        notes: String::new(),
        duration_mins_override: Some(25),
        skip_breathing: true,
    })
    .await
    .unwrap();

    let before_count = platform
        .events
        .lock()
        .unwrap()
        .iter()
        .filter(|e| e.starts_with("notify:"))
        .count();

    clock.advance(5 * 60_000);
    let during_focus = app.check_upcoming_event_reminders().await.unwrap();
    assert_eq!(during_focus.len(), 1);
    assert!(during_focus[0].silent_during_focus);

    let after_count = platform
        .events
        .lock()
        .unwrap()
        .iter()
        .filter(|e| e.starts_with("notify:"))
        .count();
    assert_eq!(before_count, after_count);
}

#[tokio::test]
async fn ppf_v1_import_conflicts_undo_export_templates_and_recurring_tasks() {
    let storage = Arc::new(SqliteStorage::connect_in_memory().await.unwrap());
    let day_start = 1_797_206_400_000_i64; // 2026-12-14T00:00:00Z
    let day_end = 1_797_292_800_000_i64; // 2026-12-15T00:00:00Z
    let clock = Arc::new(FakeClock::new(10_000, 1_797_235_200_000)); // 2026-12-14T08:00:00Z
    let ids = Arc::new(UuidV7Generator);
    let platform = Arc::new(RecordingPlatform::default());

    let app = AppService::new(
        clock.clone(),
        ids,
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        platform,
    )
    .with_tasks(storage.clone())
    .with_agenda(storage.clone())
    .with_plan_imports(storage.clone());

    let raw_plan = r##"{
      "schema": "pomodorum.plan/v1",
      "plan_id": "ai-sprint-demo",
      "meta": {
        "title": "Plan IA de Arquitectura",
        "timezone": "UTC",
        "anchor_date": "2026-12-14"
      },
      "categories": [
        { "name": "Arquitectura", "color_hex": "#3B82F6", "default_duration_mins": 50 }
      ],
      "tasks": [
        {
          "external_key": "t-core",
          "title": "Diseñar módulo PPF",
          "category": "Arquitectura",
          "priority": "high",
          "estimated_sessions": 3,
          "due_relative": { "day_offset": 0, "time": "18:00" },
          "pinned": true,
          "recurrence": "weekdays",
          "destination": "todo"
        },
        {
          "external_key": "t-inbox",
          "title": "Revisar correo de equipo",
          "due_relative": { "day_offset": 0 },
          "destination": "agenda_inbox"
        }
      ],
      "events": [
        {
          "external_key": "e-core",
          "title": "Bloque profundo PPF",
          "category": "Arquitectura",
          "relative": { "day_offset": 0, "start_time": "09:00", "duration_mins": 120 },
          "reminders_mins": [15, 5],
          "linked_task_key": "t-core"
        }
      ]
    }"##;

    // 1. Preview dry-run: valida sesiones*duración (3*50 = 150m), eventos (120m) y Time Budget
    let preview = app
        .preview_plan_import(PreviewPlanImportCommand {
            raw_json: raw_plan.into(),
            anchor_date_override: None,
            conflict_policy: ImportConflictPolicy::Skip,
            default_timezone: Some("UTC".into()),
            excluded_task_indices: vec![],
            excluded_event_indices: vec![],
            create_missing_categories: true,
        })
        .await
        .unwrap();
    assert!(preview.valid);
    assert!(preview.can_import);
    assert_eq!(preview.tasks.len(), 2);
    assert_eq!(preview.tasks[0].estimated_mins, Some(150));
    assert_eq!(
        preview.tasks[1].destination,
        PpfTaskDestination::AgendaInbox
    );
    assert_eq!(preview.day_budgets.len(), 1);
    assert_eq!(preview.day_budgets[0].before.scheduled_events_mins, 0);
    assert_eq!(preview.day_budgets[0].after.scheduled_events_mins, 120);
    assert_eq!(preview.day_budgets[0].after.planned_tasks_mins, 150);

    // 2. Importación atómica
    let record = app
        .execute_plan_import(ExecutePlanImportCommand {
            raw_json: raw_plan.into(),
            anchor_date_override: None,
            conflict_policy: ImportConflictPolicy::Skip,
            default_timezone: Some("UTC".into()),
            excluded_task_indices: vec![],
            excluded_event_indices: vec![],
            create_missing_categories: true,
        })
        .await
        .unwrap();
    assert_eq!(record.summary.categories_created, 1);
    assert_eq!(record.summary.tasks_created, 1);
    assert_eq!(record.summary.agenda_items_created, 1);
    assert_eq!(record.summary.events_created, 1);

    let tasks = app.list_tasks().await.unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(
        tasks[0].task.recurrence_rule,
        Some(RecurrenceRule::Weekdays)
    );
    let events = app.list_agenda_events(day_start, day_end).await.unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].linked_task_id, Some(tasks[0].task.id));

    // 3. Re-preview con Skip vs Update y exclusiones / categorías
    let skip_preview = app
        .preview_plan_import(PreviewPlanImportCommand {
            raw_json: raw_plan.into(),
            anchor_date_override: None,
            conflict_policy: ImportConflictPolicy::Skip,
            default_timezone: None,
            excluded_task_indices: vec![],
            excluded_event_indices: vec![],
            create_missing_categories: true,
        })
        .await
        .unwrap();
    assert_eq!(skip_preview.tasks[0].action, PpfItemAction::Skip);
    assert_eq!(skip_preview.events[0].action, PpfItemAction::Skip);

    let update_preview = app
        .preview_plan_import(PreviewPlanImportCommand {
            raw_json: raw_plan.into(),
            anchor_date_override: None,
            conflict_policy: ImportConflictPolicy::Update,
            default_timezone: None,
            excluded_task_indices: vec![],
            excluded_event_indices: vec![],
            create_missing_categories: true,
        })
        .await
        .unwrap();
    assert_eq!(update_preview.tasks[0].action, PpfItemAction::Update);
    assert_eq!(update_preview.events[0].action, PpfItemAction::Update);

    let excluded_preview = app
        .preview_plan_import(PreviewPlanImportCommand {
            raw_json: raw_plan.into(),
            anchor_date_override: None,
            conflict_policy: ImportConflictPolicy::Update,
            default_timezone: Some("UTC".into()),
            excluded_task_indices: vec![0],
            excluded_event_indices: vec![0],
            create_missing_categories: false,
        })
        .await
        .unwrap();
    assert_eq!(excluded_preview.tasks[0].action, PpfItemAction::Skip);
    assert_eq!(excluded_preview.events[0].action, PpfItemAction::Skip);
    assert_eq!(excluded_preview.total_estimated_task_mins, 0);
    assert_eq!(excluded_preview.total_event_mins, 0);

    // 4. Exportación PPF v1 round-trip
    let exported = app
        .export_plan_ppf(ExportPlanCommand {
            title: "Export test".into(),
            anchor_date: "2026-12-14".into(),
            start_ms: day_start,
            end_ms: day_end,
            timezone: "UTC".into(),
            include_tasks: true,
            include_agenda_items: true,
            include_events: true,
            relative_dates: true,
        })
        .await
        .unwrap();
    let (exported_doc, _) = parse_and_validate_ppf_v1(&exported).unwrap();
    assert_eq!(exported_doc.tasks.len(), 2);
    assert_eq!(exported_doc.events.len(), 1);

    // 5. Undo atómico
    let undone = app.undo_plan_import(record.id).await.unwrap();
    assert!(undone.undone_at_ms.is_some());
    assert!(app.list_tasks().await.unwrap().is_empty());

    // 6. Plantillas guardadas CRUD + prompt IA
    let tpl = app
        .save_plan_template(SavePlanTemplateCommand {
            id: None,
            name: "Plantilla Arquitectura".into(),
            description: "Plan base".into(),
            ppf_json: raw_plan.into(),
        })
        .await
        .unwrap();
    assert_eq!(app.list_plan_templates().await.unwrap().len(), 1);
    let prompt = app
        .get_ppf_ai_prompt("2026-12-14".into(), "Europe/Madrid".into())
        .await
        .unwrap();
    assert!(prompt.contains("pomodorum.plan/v1"));
    app.delete_plan_template(tpl.id).await.unwrap();
    assert!(app.list_plan_templates().await.unwrap().is_empty());

    // 7. Completar tarea recurrente en reflexión genera automáticamente siguiente instancia
    let rec_task = app
        .save_task(SaveTaskCommand {
            id: None,
            title: "Repasar métricas".into(),
            description: String::new(),
            category_id: None,
            status: None,
            priority: Some(TaskPriority::Medium),
            estimated_mins: Some(25),
            due_at_ms: Some(1_797_249_600_000),
            pinned_for_date: None,
            recurrence_rule: Some(RecurrenceRule::Daily),
        })
        .await
        .unwrap();

    let snap = app
        .start_focus(StartFocusCommand {
            category_id: None,
            task_id: Some(rec_task.id),
            intention: String::new(),
            notes: String::new(),
            duration_mins_override: Some(25),
            skip_breathing: true,
        })
        .await
        .unwrap();
    clock.advance(25 * 60_000);
    app.tick().await.unwrap();
    app.finish_session(false).await.unwrap();
    app.save_reflection(SaveReflectionCommand {
        session_id: snap.session_id.unwrap(),
        focus_score: Some(5),
        mood: Some(Mood::Focused),
        rating: Some(FocusRating::Focused),
        notes: "Hecho".into(),
        start_break: false,
        complete_task: true,
    })
    .await
    .unwrap();

    let after_tasks = app.list_tasks().await.unwrap();
    assert_eq!(after_tasks.len(), 2);
    assert!(after_tasks
        .iter()
        .any(|t| t.task.id == rec_task.id && t.task.status == TaskStatus::Done));
    assert!(after_tasks.iter().any(|t| t.task.id != rec_task.id
        && t.task.status == TaskStatus::Todo
        && t.task.recurrence_rule == Some(RecurrenceRule::Daily)));

    // 8. Re-importar con Update + Undo del segundo lote NO borra entidades del primer lote
    let update_batch = app
        .execute_plan_import(ExecutePlanImportCommand {
            raw_json: raw_plan.into(),
            anchor_date_override: None,
            conflict_policy: ImportConflictPolicy::Skip,
            default_timezone: Some("UTC".into()),
            excluded_task_indices: vec![],
            excluded_event_indices: vec![],
            create_missing_categories: true,
        })
        .await
        .unwrap();
    assert_eq!(update_batch.summary.tasks_created, 1);

    let second_update = app
        .execute_plan_import(ExecutePlanImportCommand {
            raw_json: raw_plan.into(),
            anchor_date_override: None,
            conflict_policy: ImportConflictPolicy::Update,
            default_timezone: Some("UTC".into()),
            excluded_task_indices: vec![],
            excluded_event_indices: vec![],
            create_missing_categories: true,
        })
        .await
        .unwrap();
    assert_eq!(second_update.summary.tasks_updated, 1);
    app.undo_plan_import(second_update.id).await.unwrap();
    // La tarea y evento del primer lote deben seguir vivos
    assert!(app
        .list_tasks()
        .await
        .unwrap()
        .iter()
        .any(|t| t.task.external_key.as_deref() == Some("t-core")));
    assert!(!app
        .list_agenda_events(day_start, day_end)
        .await
        .unwrap()
        .is_empty());

    // 9. Completar tarea recurrente vencida (hace 3 días) genera la siguiente instancia desde hoy, no en el pasado
    let three_days_ago = clock.now_utc_ms() - 3 * 86_400_000;
    let overdue_rec = app
        .save_task(SaveTaskCommand {
            id: None,
            title: "Hábito vencido".into(),
            description: String::new(),
            category_id: None,
            status: None,
            priority: Some(TaskPriority::Low),
            estimated_mins: Some(15),
            due_at_ms: Some(three_days_ago),
            pinned_for_date: None,
            recurrence_rule: Some(RecurrenceRule::Daily),
        })
        .await
        .unwrap();
    app.set_task_status(overdue_rec.id, TaskStatus::Done)
        .await
        .unwrap();
    let spawned = app
        .list_tasks()
        .await
        .unwrap()
        .into_iter()
        .find(|t| t.task.title == "Hábito vencido" && t.task.status == TaskStatus::Todo)
        .expect("debe crearse la siguiente ocurrencia");
    assert!(spawned.task.due_at_ms.unwrap() > clock.now_utc_ms());
}

#[tokio::test]
async fn reschedules_updates_and_restores_sessions_and_protects_active_session() {
    let storage = Arc::new(SqliteStorage::connect_in_memory().await.unwrap());
    storage
        .seed_default_categories_if_empty(1_000)
        .await
        .unwrap();

    let day_start = 86_400_000_i64;
    let clock = Arc::new(FakeClock::new(0, day_start + 10 * 3_600_000));
    let ids = Arc::new(UuidV7Generator);
    let platform = Arc::new(RecordingPlatform::default());

    let app = AppService::new(
        clock.clone(),
        ids,
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        platform,
    )
    .with_agenda(storage.clone());

    let created = app
        .log_manual_session(LogManualSessionCommand {
            category_id: None,
            task_id: None,
            intention: "Bloque inicial".into(),
            notes: String::new(),
            started_at_ms: day_start + 9 * 3_600_000,
            duration_mins: 25,
            rating: Some(FocusRating::Focused),
        })
        .await
        .unwrap();

    let moved = app
        .reschedule_session(RescheduleSessionCommand {
            session_id: created.id,
            started_at_ms: day_start + 11 * 3_600_000,
            ended_at_ms: day_start + 11 * 3_600_000 + 45 * 60_000,
            paused_duration_ms: None,
        })
        .await
        .unwrap();
    assert_eq!(moved.actual_duration_ms, 45 * 60_000);

    // UpdateSessionCommand con rango horario
    app.update_session(UpdateSessionCommand {
        session_id: created.id,
        category_id: None,
        task_id: None,
        intention: "Bloque editado".into(),
        notes: "Notas actualizadas".into(),
        rating: Some(FocusRating::Neutral),
        started_at_ms: Some(day_start + 12 * 3_600_000),
        ended_at_ms: Some(day_start + 12 * 3_600_000 + 30 * 60_000),
        paused_duration_ms: None,
    })
    .await
    .unwrap();
    let fetched = SessionRepository::find_by_id(&*storage, created.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(fetched.intention, "Bloque editado");
    assert_eq!(fetched.actual_duration_ms, 30 * 60_000);

    // Delete + Restore
    app.delete_session(created.id).await.unwrap();
    let restored = app.restore_session(created.id).await.unwrap();
    assert!(restored.deleted_at_ms.is_none());

    // Reprogramar AgendaEvent
    let ev = app
        .save_agenda_event(SaveAgendaEventCommand {
            id: None,
            title: "Revisión".into(),
            description: String::new(),
            location: String::new(),
            meeting_url: None,
            category_id: None,
            linked_task_id: None,
            starts_at_ms: day_start + 13 * 3_600_000,
            ends_at_ms: day_start + 14 * 3_600_000,
            all_day: false,
            color_hex: "#3B82F6".into(),
            reminder_offsets_mins: None,
        })
        .await
        .unwrap();
    let moved_ev = app
        .reschedule_agenda_event(RescheduleAgendaEventCommand {
            id: ev.id,
            starts_at_ms: day_start + 15 * 3_600_000,
            ends_at_ms: day_start + 16 * 3_600_000 + 15 * 60_000,
        })
        .await
        .unwrap();
    assert_eq!(moved_ev.starts_at_ms, day_start + 15 * 3_600_000);
    assert_eq!(
        moved_ev.ends_at_ms,
        day_start + 16 * 3_600_000 + 15 * 60_000
    );

    // Sesión activa protegida frente a reschedule
    let active_snap = app
        .start_focus(StartFocusCommand {
            category_id: None,
            task_id: None,
            intention: "En curso".into(),
            notes: String::new(),
            duration_mins_override: Some(25),
            skip_breathing: true,
        })
        .await
        .unwrap();
    let active_id = active_snap.session_id.unwrap();
    let err = app
        .reschedule_session(RescheduleSessionCommand {
            session_id: active_id,
            started_at_ms: day_start + 10 * 3_600_000,
            ended_at_ms: day_start + 10 * 3_600_000 + 30 * 60_000,
            paused_duration_ms: None,
        })
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        AppError::Domain(DomainError::CannotEditActiveSession)
    ));

    // Duplicar sesión completada y restaurar evento eliminado
    let dup = app
        .duplicate_session(DuplicateSessionCommand {
            session_id: created.id,
            started_at_ms: None,
        })
        .await
        .unwrap();
    assert_ne!(dup.id, created.id);
    assert_eq!(dup.intention, "Bloque editado");
    assert_eq!(dup.actual_duration_ms, 30 * 60_000);

    app.delete_agenda_event(ev.id).await.unwrap();
    let restored_ev = app.restore_agenda_event(ev.id).await.unwrap();
    assert!(restored_ev.deleted_at_ms.is_none());

    // Split + Merge en AppService
    let split = app
        .split_session(SplitSessionCommand {
            session_id: created.id,
            split_at_ms: day_start + 12 * 3_600_000 + 10 * 60_000,
        })
        .await
        .unwrap();
    assert_eq!(split.first.actual_duration_ms, 10 * 60_000);
    assert_eq!(split.second.actual_duration_ms, 20 * 60_000);

    let merged = app
        .merge_sessions(MergeSessionsCommand {
            primary_session_id: split.first.id,
            secondary_session_id: split.second.id,
        })
        .await
        .unwrap();
    assert_eq!(merged.actual_duration_ms, 30 * 60_000);
    let sec_after = SessionRepository::find_by_id(&*storage, split.second.id)
        .await
        .unwrap()
        .unwrap();
    assert!(sec_after.deleted_at_ms.is_some());

    // Merge con hueco de 15m -> Undo restaurando paused_duration_ms: Some(0)
    let gap_sec = app
        .log_manual_session(LogManualSessionCommand {
            category_id: None,
            task_id: None,
            intention: "Bloque tras hueco".into(),
            notes: String::new(),
            started_at_ms: day_start + 12 * 3_600_000 + 45 * 60_000,
            duration_mins: 20,
            rating: Some(FocusRating::Focused),
        })
        .await
        .unwrap();
    let merged_gap = app
        .merge_sessions(MergeSessionsCommand {
            primary_session_id: merged.id,
            secondary_session_id: gap_sec.id,
        })
        .await
        .unwrap();
    assert_eq!(merged_gap.paused_duration_ms, 15 * 60_000);

    app.restore_session(gap_sec.id).await.unwrap();
    app.update_session(UpdateSessionCommand {
        session_id: merged.id,
        category_id: None,
        task_id: None,
        intention: merged.intention.clone(),
        notes: merged.notes.clone(),
        rating: merged.focus_rating,
        started_at_ms: Some(merged.started_at_ms),
        ended_at_ms: merged.ended_at_ms,
        paused_duration_ms: Some(0),
    })
    .await
    .unwrap();
    let restored_primary = SessionRepository::find_by_id(&*storage, merged.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(restored_primary.actual_duration_ms, 30 * 60_000);
    assert_eq!(restored_primary.paused_duration_ms, 0);
}

#[tokio::test]
async fn detects_and_resolves_idle_and_manages_sqlite_backups() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("pomodorum.db");
    let backup_dir = dir.path().join("backups");
    let storage = Arc::new(SqliteStorage::connect_file(&db_path).await.unwrap());
    let clock = Arc::new(FakeClock::new(0, 1_765_789_200_000));
    let platform = Arc::new(RecordingPlatform::default());

    let app = AppService::new(
        clock.clone(),
        Arc::new(UuidV7Generator),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        platform.clone(),
    )
    .with_backups(storage.clone(), backup_dir.to_string_lossy().to_string());

    // Backup diario + manual antes de iniciar foco
    let daily = app.ensure_daily_backup().await.unwrap();
    assert!(daily.is_some());
    assert!(app.ensure_daily_backup().await.unwrap().is_none());
    let manual = app.create_backup_now().await.unwrap();
    assert!(app.list_backups().await.unwrap().len() >= 2);

    // Iniciar foco y simular inactividad de 6 min -> retorno a actividad
    app.start_focus(StartFocusCommand {
        category_id: None,
        task_id: None,
        intention: "Deep Work con Idle".into(),
        notes: String::new(),
        duration_mins_override: Some(25),
        skip_breathing: true,
    })
    .await
    .unwrap();

    clock.advance(10 * 60_000);
    app.tick().await.unwrap();

    *platform.idle_ms.lock().unwrap() = Some(6 * 60_000);
    assert!(app.check_idle().await.unwrap().is_none());
    *platform.idle_ms.lock().unwrap() = Some(100);
    let ev = app.check_idle().await.unwrap().unwrap();
    assert_eq!(ev.idle_ms, 6 * 60_000);
    assert!(app.get_pending_idle().await.is_some());

    // Restaurar backup bloqueado mientras hay sesión activa
    let err = app.restore_backup(&manual.path).await.unwrap_err();
    assert!(matches!(
        err,
        AppError::Domain(DomainError::CannotRestoreBackupDuringActiveSession)
    ));

    // Resolver idle descontando como pausa (+6 min a remaining_ms)
    let resolved = app
        .resolve_idle(ev.idle_ms, IdleResolution::DeductAsPause)
        .await
        .unwrap();
    assert_eq!(resolved.remaining_ms, 21 * 60_000);
    assert!(app.get_pending_idle().await.is_none());

    app.abandon().await.unwrap();
    let report = app.restore_backup(&manual.path).await.unwrap();
    assert!(report.integrity_ok);
}

#[tokio::test]
async fn phase_5b_packs_category_profiles_and_app_watcher() {
    let storage = Arc::new(SqliteStorage::connect_in_memory().await.unwrap());
    storage
        .seed_default_categories_if_empty(1_000)
        .await
        .unwrap();
    let cats = app_categories(&storage).await;
    let cat_a = cats[0].id;
    let cat_b = cats[1].id;

    let clock = Arc::new(FakeClock::new(0, 1_765_789_200_000));
    let platform = Arc::new(RecordingPlatform::default());
    let app = AppService::new(
        clock.clone(),
        Arc::new(UuidV7Generator),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        platform.clone(),
    );

    // Validación patrón vacío
    let empty_err = app
        .upsert_block_rule(None, BlockRuleType::Website, "   ".into(), true, None)
        .await
        .unwrap_err();
    assert!(matches!(
        empty_err,
        AppError::Domain(DomainError::EmptyBlockRulePattern)
    ));

    // Packs de 1 clic + idempotencia + ámbito por categoría
    assert_eq!(app.list_block_packs().len(), 4);
    let rules = app
        .apply_block_pack("social", true, Some(cat_a))
        .await
        .unwrap();
    let count_after_first = rules.len();
    assert_eq!(count_after_first, 8);
    assert!(rules.iter().all(|r| r.category_id == Some(cat_a)));

    let rules_idem = app
        .apply_block_pack("social", true, Some(cat_a))
        .await
        .unwrap();
    assert_eq!(rules_idem.len(), count_after_first);

    // Regla global de app
    app.upsert_block_rule(None, BlockRuleType::App, "slack".into(), true, None)
        .await
        .unwrap();

    // Desactivar pack en cat_a deja solo la regla global
    let after_disable = app
        .apply_block_pack("social", false, Some(cat_a))
        .await
        .unwrap();
    assert_eq!(after_disable.len(), 1);
    assert_eq!(after_disable[0].pattern, "slack");

    // Discovery pasa por spawn_blocking y devuelve apps
    let discovered = app.discover_installed_apps().await.unwrap();
    assert_eq!(discovered.len(), 1);
    assert_eq!(discovered[0].process_name, "slack");

    // Watcher no actúa en Idle ni si blocker_enabled = false
    assert!(app.enforce_active_app_blocks().await.unwrap().is_empty());

    let mut prefs = app.get_preferences().await.unwrap();
    prefs.blocker_enabled = true;
    app.update_preferences(prefs.clone()).await.unwrap();

    app.start_focus(StartFocusCommand {
        category_id: Some(cat_a),
        task_id: None,
        intention: "Deep Work".into(),
        notes: String::new(),
        duration_mins_override: Some(25),
        skip_breathing: true,
    })
    .await
    .unwrap();

    // Al iniciar Focus ya cerró slack y notificó una vez; dentro de los 5s de cooldown no duplica notificación
    assert_eq!(
        app.enforce_active_app_blocks().await.unwrap(),
        vec!["slack"]
    );
    let notify_count_within_cooldown = platform
        .events
        .lock()
        .unwrap()
        .iter()
        .filter(|e| e.starts_with("notify:App bloqueada durante Focus|"))
        .count();
    assert_eq!(notify_count_within_cooldown, 1);

    // Tras avanzar el reloj >5s y cambiar idioma a EN, vuelve a notificar en inglés
    clock.advance(5_500);
    prefs.language = pomodorum_domain::UiLanguage::En;
    app.update_preferences(prefs).await.unwrap();
    assert_eq!(
        app.enforce_active_app_blocks().await.unwrap(),
        vec!["slack"]
    );

    // Cambiar categoría en caliente actualiza contexto y reaplica bloqueo
    app.update_active_details(Some(cat_b), None, "Deep Work B".into())
        .await
        .unwrap();

    let events = platform.events.lock().unwrap().clone();
    assert!(events
        .iter()
        .any(|e| e == &format!("blocker_ctx:{}", cat_a.0)));
    assert!(events
        .iter()
        .any(|e| e == &format!("blocker_ctx:{}", cat_b.0)));
    assert!(events.iter().any(|e| e == "enforce_apps"));
    assert!(events.iter().any(|e| e == "sound:DistractionBlocked"));
    assert!(events.iter().any(|e| e == "notify:App bloqueada durante Focus|Tienes una sesión de enfoque activa y «slack» está en tu lista de bloqueo."));
    assert!(events.iter().any(|e| e == "notify:App blocked during Focus|You have an active focus session and \"slack\" is on your block list."));

    // Debounce de sonido de bloqueo (1.5 s) y respeto de sound_enabled = false
    assert!(!app.play_distraction_blocked_sound().await.unwrap());
    clock.advance(1_600);
    assert!(app.play_distraction_blocked_sound().await.unwrap());

    let mut muted_prefs = app.get_preferences().await.unwrap();
    muted_prefs.sound_enabled = false;
    app.update_preferences(muted_prefs).await.unwrap();
    clock.advance(2_000);
    assert!(!app.play_distraction_blocked_sound().await.unwrap());
}

#[tokio::test]
async fn phase_5c_extension_state_path_rules_and_quick_block() {
    let storage = Arc::new(SqliteStorage::connect_in_memory().await.unwrap());
    storage
        .seed_default_categories_if_empty(1_000)
        .await
        .unwrap();
    let cats = app_categories(&storage).await;
    let cat_a = cats[0].id;
    let cat_a_name = cats[0].name.clone();

    let clock = Arc::new(FakeClock::new(0, 1_765_789_200_000));
    let platform = Arc::new(RecordingPlatform::default());
    let app = AppService::new(
        clock.clone(),
        Arc::new(UuidV7Generator),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        platform,
    );

    // En Idle el bloqueador de extensión está inactivo
    let idle_state = app.extension_blocker_state().await.unwrap();
    assert!(!idle_state.active);
    assert!(idle_state.rules.is_empty());

    // Reglas con ruta y allowlist
    app.upsert_block_rule(
        None,
        BlockRuleType::Website,
        "youtube.com/shorts".into(),
        true,
        None,
    )
    .await
    .unwrap();
    app.upsert_block_rule(
        None,
        BlockRuleType::Website,
        "!youtube.com/watch".into(),
        true,
        Some(cat_a),
    )
    .await
    .unwrap();

    let mut prefs = app.get_preferences().await.unwrap();
    prefs.blocker_enabled = true;
    app.update_preferences(prefs).await.unwrap();

    app.start_focus(StartFocusCommand {
        category_id: Some(cat_a),
        task_id: None,
        intention: "Estudiar arquitectura".into(),
        notes: "Nota previa".into(),
        duration_mins_override: Some(25),
        skip_breathing: true,
    })
    .await
    .unwrap();

    let active_state = app.extension_blocker_state().await.unwrap();
    assert!(active_state.active);
    assert_eq!(active_state.phase, "focusing");
    assert_eq!(
        active_state.category_name.as_deref(),
        Some(cat_a_name.as_str())
    );
    assert_eq!(active_state.rules.len(), 2);
    assert!(active_state.rules.iter().any(|r| r.host == "youtube.com"
        && r.path_prefix.as_deref() == Some("/shorts")
        && !r.allow));
    assert!(active_state
        .rules
        .iter()
        .any(|r| r.host == "youtube.com" && r.path_prefix.as_deref() == Some("/watch") && r.allow));

    // Quick-block desde extensión (global e idempotente + por categoría)
    let qb1 = app
        .quick_block_website_from_extension("news.ycombinator.com".into(), false)
        .await
        .unwrap();
    let qb1_idem = app
        .quick_block_website_from_extension("news.ycombinator.com".into(), false)
        .await
        .unwrap();
    assert_eq!(qb1.id, qb1_idem.id);
    assert_eq!(qb1.category_id, None);

    let qb_cat = app
        .quick_block_website_from_extension("twitch.tv".into(), true)
        .await
        .unwrap();
    assert_eq!(qb_cat.category_id, Some(cat_a));

    // Pausar desactiva el bloqueador de extensión
    app.pause().await.unwrap();
    let paused_state = app.extension_blocker_state().await.unwrap();
    assert!(!paused_state.active);
}

#[derive(Default)]
struct PreferNativeAudioPlatform {
    events: std::sync::Mutex<Vec<String>>,
}

impl PlatformAdapter for PreferNativeAudioPlatform {
    fn capabilities(&self) -> PlatformCapabilities {
        PlatformCapabilities {
            prefer_native_audio: true,
            ..PlatformCapabilities::default()
        }
    }

    fn set_blocking(&self, _enabled: bool) -> Result<(), pomodorum_domain::DomainError> {
        Ok(())
    }

    fn set_dnd(&self, _enabled: bool) -> Result<(), pomodorum_domain::DomainError> {
        Ok(())
    }

    fn update_tray(
        &self,
        _label: &str,
        _active: bool,
    ) -> Result<(), pomodorum_domain::DomainError> {
        Ok(())
    }

    fn notify(&self, _title: &str, _body: &str) -> Result<(), pomodorum_domain::DomainError> {
        Ok(())
    }

    fn play_sound(&self, cue: SoundCue) -> Result<(), pomodorum_domain::DomainError> {
        self.events.lock().unwrap().push(format!("sound:{cue:?}"));
        Ok(())
    }

    fn set_native_audio(
        &self,
        enabled: bool,
        volume: u8,
        background: pomodorum_domain::BackgroundSound,
        focusing: bool,
    ) -> Result<(), pomodorum_domain::DomainError> {
        self.events
            .lock()
            .unwrap()
            .push(format!("bg:{enabled}:{volume}:{background:?}:{focusing}"));
        Ok(())
    }
}

#[tokio::test]
async fn prefer_native_audio_routes_cues_and_previews_when_toggle_is_false() {
    let storage = Arc::new(SqliteStorage::connect_in_memory().await.unwrap());
    storage
        .seed_default_categories_if_empty(1_000)
        .await
        .unwrap();
    let clock = Arc::new(FakeClock::new(0, 1_765_789_200_000));
    let platform = Arc::new(PreferNativeAudioPlatform::default());
    let app = AppService::new(
        clock,
        Arc::new(UuidV7Generator),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        platform.clone(),
    );

    let prefs = app.get_preferences().await.unwrap();
    assert!(!prefs.native_audio_enabled);

    app.sync_native_audio_preferences().await.unwrap();
    app.play_sound_cue(SoundCue::SessionComplete).await.unwrap();
    app.preview_background_sound(pomodorum_domain::BackgroundSound::Rain)
        .await
        .unwrap();
    app.preview_background_sound(pomodorum_domain::BackgroundSound::None)
        .await
        .unwrap();

    app.start_focus(pomodorum_app::StartFocusCommand {
        category_id: None,
        task_id: None,
        intention: "Audio test".into(),
        notes: String::new(),
        duration_mins_override: Some(25),
        skip_breathing: true,
    })
    .await
    .unwrap();

    let events = platform.events.lock().unwrap().clone();
    assert!(events.iter().any(|e| e == "sound:SessionComplete"));
    assert!(events.iter().any(|e| e == "sound:SessionStart"));
    assert!(events.iter().any(|e| e == "bg:true:70:Rain:true"));
    assert!(events.iter().any(|e| e == "bg:true:70:None:false"));
}

async fn app_categories(storage: &SqliteStorage) -> Vec<pomodorum_domain::Category> {
    pomodorum_domain::CategoryRepository::list_active(storage)
        .await
        .unwrap()
}

#[tokio::test]
async fn daily_backup_loop_creates_new_backup_after_midnight_rollover() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("pomodorum-loop.db");
    let backup_dir = temp.path().join("backups");
    let storage = Arc::new(SqliteStorage::connect_file(&db_path).await.unwrap());
    // 2026-12-22 12:00:00 UTC
    let clock = Arc::new(FakeClock::new(0, 1_797_940_800_000));
    let app = Arc::new(
        AppService::new(
            clock.clone(),
            Arc::new(UuidV7Generator),
            storage.clone(),
            storage.clone(),
            storage.clone(),
            storage.clone(),
            storage.clone(),
            Arc::new(pomodorum_platform::NoopPlatform),
        )
        .with_backups(storage.clone(), backup_dir.to_string_lossy().to_string()),
    );

    let handle = pomodorum_app::spawn_daily_backup_loop_with_interval(
        Arc::clone(&app),
        std::time::Duration::from_millis(15),
    );

    let mut day1_count = 0;
    for _ in 0..200 {
        day1_count = app.list_backups().await.unwrap().len();
        if day1_count >= 1 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert_eq!(day1_count, 1);

    // Advance 24 hours across midnight
    clock.advance(24 * 60 * 60 * 1_000);
    let mut day2_count = 0;
    for _ in 0..200 {
        day2_count = app.list_backups().await.unwrap().len();
        if day2_count >= 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    handle.abort();
    assert_eq!(day2_count, 2);
}

#[tokio::test]
async fn session_events_have_no_duplicates_and_record_signed_duration_deltas() {
    let storage = Arc::new(SqliteStorage::connect_in_memory().await.unwrap());
    storage
        .seed_default_categories_if_empty(1_000)
        .await
        .unwrap();
    let clock = Arc::new(FakeClock::new(0, 1_765_789_200_000));
    let app = AppService::new(
        clock.clone(),
        Arc::new(UuidV7Generator),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        storage.clone(),
        Arc::new(pomodorum_platform::NoopPlatform),
    );

    // 1. Sesión completada con +5 min y -5 min
    let snap = app
        .start_focus(StartFocusCommand {
            category_id: None,
            task_id: None,
            intention: "Event integrity".into(),
            notes: String::new(),
            duration_mins_override: Some(25),
            skip_breathing: true,
        })
        .await
        .unwrap();
    let completed_session_id = snap.session_id.unwrap();
    let completed_id = completed_session_id.0.to_string();

    app.adjust_duration(5).await.unwrap();
    app.adjust_duration(-5).await.unwrap();
    clock.advance(60_000);
    app.complete_early().await.unwrap();
    app.save_reflection(SaveReflectionCommand {
        session_id: completed_session_id,
        focus_score: Some(5),
        mood: Some(Mood::Focused),
        rating: Some(FocusRating::Focused),
        notes: String::new(),
        start_break: false,
        complete_task: false,
    })
    .await
    .unwrap();

    // 2. Sesión abandonada
    let snap2 = app
        .start_focus(StartFocusCommand {
            category_id: None,
            task_id: None,
            intention: "Abandoned integrity".into(),
            notes: String::new(),
            duration_mins_override: Some(25),
            skip_breathing: true,
        })
        .await
        .unwrap();
    let abandoned_id = snap2.session_id.unwrap().0.to_string();
    clock.advance(60_000);
    app.abandon().await.unwrap();

    let ops = storage
        .export_full_snapshot_operations(uuid::Uuid::nil())
        .await
        .unwrap();
    let session_events: Vec<serde_json::Value> = ops
        .iter()
        .filter(|op| op.entity_type.as_str() == "session_event")
        .filter_map(|op| serde_json::from_str::<serde_json::Value>(&op.payload_json).ok())
        .collect();

    let completed_events: Vec<_> = session_events
        .iter()
        .filter(|v| v["session_id"] == completed_id && v["kind"] == "session_completed")
        .collect();
    assert_eq!(completed_events.len(), 1);

    let abandoned_events: Vec<_> = session_events
        .iter()
        .filter(|v| v["session_id"] == abandoned_id && v["kind"] == "session_abandoned")
        .collect();
    assert_eq!(abandoned_events.len(), 1);

    let extended_deltas: Vec<i64> = session_events
        .iter()
        .filter(|v| v["session_id"] == completed_id && v["kind"] == "session_extended")
        .map(|v| {
            let payload_str = v["payload_json"].as_str().unwrap();
            let ev: pomodorum_domain::DomainEvent = serde_json::from_str(payload_str).unwrap();
            match ev {
                pomodorum_domain::DomainEvent::SessionExtended { delta_ms, .. } => delta_ms,
                other => panic!("unexpected event: {other:?}"),
            }
        })
        .collect();
    assert_eq!(extended_deltas, vec![300_000, -300_000]);

    // Compatibilidad retroactiva al deserializar filas históricas con `extra_ms`
    let legacy: pomodorum_domain::DomainEvent = serde_json::from_str(
        r#"{"type":"session_extended","occurred_at_ms":1000,"extra_ms":300000}"#,
    )
    .unwrap();
    assert_eq!(
        legacy,
        pomodorum_domain::DomainEvent::SessionExtended {
            occurred_at_ms: 1000,
            delta_ms: 300_000,
        }
    );
}
