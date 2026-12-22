use pomodorum_domain::{
    merge_sessions, reschedule_session, split_session, AgendaEvent, AgendaEventId, AgendaItem,
    AgendaItemId, AgendaItemKind, AgendaRepository, AgendaTriageStatus, AnalyticsReader,
    BackupStore, BlockRule, BlockRuleId, BlockRuleRepository, BlockRuleType, CalendarAccount,
    CalendarAccountId, CalendarExportStatus, CalendarProviderKind, CalendarRepository, Category,
    CategoryId, CategoryRepository, DomainError, DomainEvent, EventReminderDelivery,
    EventReminderSource, ExternalCalendarEvent, ExternalEventId, FocusRating, Mood,
    PlanImportBatch, PlanImportId, PlanImportRecord, PlanImportRepository, PlanImportSummary,
    PlanTemplate, PlanTemplateId, RecurrenceRule, Reflection, ReflectionId, Session,
    SessionCalendarExport, SessionId, SessionKind, SessionRepository, SessionStatus,
    SessionTimePatch, Task, TaskId, TaskPriority, TaskRepository, TaskStatus, WebhookEndpoint,
    WebhookEventKind, WebhookFormat, WebhookId, WebhookRepository,
};
use pomodorum_storage::SqliteStorage;
use tempfile::tempdir;
use uuid::Uuid;

#[tokio::test]
async fn seeds_categories_and_enqueues_outbox_atomically() {
    let storage = SqliteStorage::connect_in_memory().await.unwrap();
    storage
        .seed_default_categories_if_empty(1_000)
        .await
        .unwrap();

    let categories = CategoryRepository::list_active(&storage).await.unwrap();
    assert_eq!(categories.len(), 4);

    let outbox = storage.pending_outbox_entries(20).await.unwrap();
    assert_eq!(outbox.len(), 4);
    assert!(outbox.iter().all(|e| e.entity_type == "category"));

    let custom = Category::new(
        CategoryId(Uuid::now_v7()),
        "Escritura",
        "#9B5DE5",
        30,
        4,
        2_000,
    )
    .unwrap();
    CategoryRepository::upsert(&storage, &custom).await.unwrap();
    CategoryRepository::soft_delete(&storage, custom.id, 3_000)
        .await
        .unwrap();

    let active_after = CategoryRepository::list_active(&storage).await.unwrap();
    assert_eq!(active_after.len(), 4);
}

#[tokio::test]
async fn persists_sessions_notes_reflections_block_rules_and_analytics() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("pomodorum.db");
    let storage = SqliteStorage::connect_file(&db_path).await.unwrap();

    let s1 = SessionId(Uuid::now_v7());
    let session = Session {
        id: s1,
        kind: SessionKind::Focus,
        category_id: None,
        task_id: None,
        intention: "Implementar SQLite".into(),
        notes: String::new(),
        focus_rating: None,
        planned_duration_ms: 1_500_000,
        actual_duration_ms: 0,
        paused_duration_ms: 0,
        status: SessionStatus::Active,
        started_at_ms: 10_000,
        ended_at_ms: None,
        updated_at_ms: 10_000,
        deleted_at_ms: None,
    };

    storage
        .create_session(
            &session,
            &DomainEvent::SessionStarted {
                occurred_at_ms: 10_000,
                planned_duration_ms: 1_500_000,
            },
        )
        .await
        .unwrap();

    storage
        .update_notes(s1, "Nota en vivo durante foco", 20_000)
        .await
        .unwrap();

    storage
        .finish_session(
            s1,
            SessionStatus::Completed,
            1_500_000,
            0,
            1_510_000,
            &DomainEvent::SessionCompleted {
                occurred_at_ms: 1_510_000,
                actual_duration_ms: 1_500_000,
            },
        )
        .await
        .unwrap();

    let reflection = Reflection::new(
        ReflectionId(Uuid::now_v7()),
        s1,
        5,
        Mood::Focused,
        "Fluido sin interrupciones",
        1_515_000,
    )
    .unwrap();
    storage
        .save_reflection(&reflection, Some(FocusRating::Focused))
        .await
        .unwrap();

    let summary = storage.summary_in_range(0, 2_000_000).await.unwrap();
    assert_eq!(summary.completed_focus_sessions, 1);
    assert_eq!(summary.total_focus_ms, 1_500_000);
    assert_eq!(summary.focused_count, 1);

    let report = storage.analytics_report(0, 2_000_000).await.unwrap();
    assert_eq!(report.completed_focus_sessions, 1);
    assert_eq!(report.sessions.len(), 1);
    assert_eq!(
        report.sessions[0].session.notes,
        "Fluido sin interrupciones"
    );

    let intentions = storage.recent_intentions(5).await.unwrap();
    assert_eq!(intentions.len(), 1);
    assert_eq!(intentions[0].intention, "Implementar SQLite");

    let cat_id = CategoryId(Uuid::now_v7());
    let cat = Category::new(cat_id, "Deep Work", "#DF4848", 25, 0, 9_000).unwrap();
    CategoryRepository::upsert(&storage, &cat).await.unwrap();

    let rule = BlockRule {
        id: BlockRuleId(Uuid::now_v7()),
        rule_type: BlockRuleType::Website,
        pattern: "x.com".into(),
        enabled: true,
        category_id: None,
        created_at_ms: 10_000,
        updated_at_ms: 10_000,
        deleted_at_ms: None,
    };
    BlockRuleRepository::upsert(&storage, &rule).await.unwrap();
    let cat_rule = BlockRule {
        id: BlockRuleId(Uuid::now_v7()),
        rule_type: BlockRuleType::App,
        pattern: "slack".into(),
        enabled: true,
        category_id: Some(cat_id),
        created_at_ms: 10_100,
        updated_at_ms: 10_100,
        deleted_at_ms: None,
    };
    BlockRuleRepository::upsert(&storage, &cat_rule)
        .await
        .unwrap();
    let active_rules = BlockRuleRepository::list_active(&storage).await.unwrap();
    assert_eq!(active_rules.len(), 2);
    assert_eq!(active_rules[0].category_id, None);
    assert_eq!(active_rules[1].category_id, Some(cat_id));
    BlockRuleRepository::soft_delete(&storage, rule.id, 11_000)
        .await
        .unwrap();
    BlockRuleRepository::soft_delete(&storage, cat_rule.id, 11_100)
        .await
        .unwrap();
    assert_eq!(
        BlockRuleRepository::list_active(&storage)
            .await
            .unwrap()
            .len(),
        0
    );

    SessionRepository::update_session(
        &storage,
        s1,
        None,
        None,
        "SQLite editado",
        "Notas actualizadas",
        Some(FocusRating::Neutral),
        1_520_000,
    )
    .await
    .unwrap();
    let updated_report = storage.analytics_report(0, 2_000_000).await.unwrap();
    assert_eq!(
        updated_report.sessions[0].session.intention,
        "SQLite editado"
    );
    assert_eq!(
        updated_report.sessions[0].session.notes,
        "Notas actualizadas"
    );
    assert_eq!(updated_report.neutral_count, 1);

    SessionRepository::soft_delete(&storage, s1, 1_530_000)
        .await
        .unwrap();
    let after_delete = storage.analytics_report(0, 2_000_000).await.unwrap();
    assert_eq!(after_delete.sessions.len(), 0);
}

#[tokio::test]
async fn persists_calendar_accounts_cached_events_and_export_queue() {
    let storage = SqliteStorage::connect_in_memory().await.unwrap();

    let acc_id = CalendarAccountId(Uuid::now_v7());
    let account = CalendarAccount {
        id: acc_id,
        provider: CalendarProviderKind::CalDav,
        display_name: "Nextcloud Trabajo".into(),
        endpoint_url: "https://cloud.example.com/remote.php/dav".into(),
        calendar_href: Some("/remote.php/dav/calendars/user/work/".into()),
        username: Some("demo".into()),
        color_hex: "#5B6EE1".into(),
        read_enabled: true,
        write_target: true,
        subcalendars: Vec::new(),
        sync_cursor: None,
        last_synced_at_ms: None,
        last_error: None,
        created_at_ms: 1_000,
        updated_at_ms: 1_000,
        deleted_at_ms: None,
    };

    CalendarRepository::upsert_account(&storage, &account)
        .await
        .unwrap();
    assert_eq!(
        CalendarRepository::list_accounts(&storage)
            .await
            .unwrap()
            .len(),
        1
    );

    let ev = ExternalCalendarEvent {
        id: ExternalEventId(Uuid::now_v7()),
        account_id: acc_id,
        external_uid: "uid-meeting-1".into(),
        title: "Daily Standup".into(),
        description: "Equipo Core".into(),
        location: "Meet".into(),
        meeting_url: Some("https://meet.google.com/abc-defg-hij".into()),
        starts_at_ms: 36_000_000,
        ends_at_ms: 37_800_000,
        all_day: false,
        color_hex: "#5B6EE1".into(),
        calendar_name: "Nextcloud Trabajo".into(),
        is_pomodorum_export: false,
        updated_at_ms: 1_000,
    };
    CalendarRepository::replace_events_in_window(&storage, acc_id, 0, 86_400_000, &[ev])
        .await
        .unwrap();
    let range_events = CalendarRepository::list_events_in_range(&storage, 0, 86_400_000)
        .await
        .unwrap();
    assert_eq!(range_events.len(), 1);
    assert_eq!(range_events[0].title, "Daily Standup");

    let s1 = SessionId(Uuid::now_v7());
    let session = Session {
        id: s1,
        kind: SessionKind::Focus,
        category_id: None,
        task_id: None,
        intention: "Deep Work".into(),
        notes: String::new(),
        focus_rating: None,
        planned_duration_ms: 1_500_000,
        actual_duration_ms: 1_500_000,
        paused_duration_ms: 0,
        status: SessionStatus::Completed,
        started_at_ms: 10_000,
        ended_at_ms: Some(1_510_000),
        updated_at_ms: 1_510_000,
        deleted_at_ms: None,
    };
    storage.create_completed_manual(&session).await.unwrap();

    let export = SessionCalendarExport {
        session_id: s1,
        account_id: acc_id,
        external_uid: format!("pomodorum-{}@pomodorum.app", s1.0),
        external_etag: None,
        status: CalendarExportStatus::Pending,
        last_error: None,
        updated_at_ms: 1_510_000,
    };
    CalendarRepository::upsert_export(&storage, &export)
        .await
        .unwrap();
    let pending = CalendarRepository::list_pending_exports(&storage, 10)
        .await
        .unwrap();
    assert_eq!(pending.len(), 1);
}

#[tokio::test]
async fn persists_tasks_links_sessions_and_computes_task_analytics() {
    let storage = SqliteStorage::connect_in_memory().await.unwrap();

    let cat = Category::new(
        CategoryId(Uuid::now_v7()),
        "Engineering",
        "#5B6EE1",
        25,
        0,
        1_000,
    )
    .unwrap();
    CategoryRepository::upsert(&storage, &cat).await.unwrap();

    let tid = TaskId(Uuid::now_v7());
    let mut task = Task::new(
        tid,
        "Implementar To-Do List",
        "Persistencia y analítica",
        Some(cat.id),
        TaskPriority::High,
        Some(50),
        None,
        0,
        1_000,
    )
    .unwrap();
    TaskRepository::upsert(&storage, &task).await.unwrap();

    let all_tasks = TaskRepository::list_all(&storage).await.unwrap();
    assert_eq!(all_tasks.len(), 1);
    assert_eq!(all_tasks[0].title, "Implementar To-Do List");

    let s1 = SessionId(Uuid::now_v7());
    let session = Session {
        id: s1,
        kind: SessionKind::Focus,
        category_id: Some(cat.id),
        task_id: Some(tid),
        intention: "Implementar To-Do List".into(),
        notes: "Migración 0005".into(),
        focus_rating: Some(FocusRating::Focused),
        planned_duration_ms: 1_500_000,
        actual_duration_ms: 1_500_000,
        paused_duration_ms: 0,
        status: SessionStatus::Completed,
        started_at_ms: 10_000,
        ended_at_ms: Some(1_510_000),
        updated_at_ms: 1_510_000,
        deleted_at_ms: None,
    };
    storage.create_completed_manual(&session).await.unwrap();

    let with_stats = TaskRepository::list_with_stats(&storage).await.unwrap();
    assert_eq!(with_stats.len(), 1);
    assert_eq!(with_stats[0].actual_focus_ms, 1_500_000);
    assert_eq!(with_stats[0].session_count, 1);
    assert_eq!(with_stats[0].category_name.as_deref(), Some("Engineering"));

    let history = storage.list_in_range(0, 2_000_000).await.unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(
        history[0].task_title.as_deref(),
        Some("Implementar To-Do List")
    );

    let report = storage.analytics_report(0, 2_000_000).await.unwrap();
    assert_eq!(report.task_breakdown.len(), 1);
    assert_eq!(report.task_breakdown[0].task_id, tid);
    assert_eq!(report.task_breakdown[0].actual_focus_ms, 1_500_000);
    assert_eq!(report.task_breakdown[0].estimated_mins, Some(50));

    task.status = TaskStatus::Done;
    task.completed_at_ms = Some(1_600_000);
    task.updated_at_ms = 1_600_000;
    TaskRepository::upsert(&storage, &task).await.unwrap();

    let outbox = storage.pending_outbox_entries(20).await.unwrap();
    assert!(outbox.iter().any(|e| e.entity_type == "task"));

    TaskRepository::soft_delete(&storage, tid, 2_000_000)
        .await
        .unwrap();
    assert!(TaskRepository::list_all(&storage).await.unwrap().is_empty());
}

#[tokio::test]
async fn persists_webhooks_and_enqueues_outbox_atomically() {
    let storage = SqliteStorage::connect_in_memory().await.unwrap();
    let wid = WebhookId(Uuid::now_v7());
    let hook = WebhookEndpoint {
        id: wid,
        name: "Home Assistant".into(),
        url: "http://my-server.local:8123/api/webhook/pomodorum".into(),
        format: WebhookFormat::HomeAssistant,
        events: vec![
            WebhookEventKind::SessionStarted,
            WebhookEventKind::SessionCompleted,
        ],
        enabled: true,
        last_status_code: None,
        last_error: None,
        last_triggered_at_ms: None,
        created_at_ms: 1_000,
        updated_at_ms: 1_000,
        deleted_at_ms: None,
    };

    WebhookRepository::upsert(&storage, &hook).await.unwrap();
    let list = WebhookRepository::list_all(&storage).await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].format, WebhookFormat::HomeAssistant);

    let outbox = storage.pending_outbox_entries(20).await.unwrap();
    assert!(outbox.iter().any(|e| e.entity_type == "webhook"));

    WebhookRepository::soft_delete(&storage, wid, 2_000)
        .await
        .unwrap();
    assert!(WebhookRepository::list_all(&storage)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn persists_agenda_carryover_atomic_promotions_and_reminder_deliveries() {
    let storage = SqliteStorage::connect_in_memory().await.unwrap();

    let old_pending = AgendaItem::new(
        AgendaItemId(Uuid::now_v7()),
        "2026-12-13",
        "Revisar factura pendiente",
        "",
        AgendaItemKind::TaskDraft,
        1_000,
    )
    .unwrap();
    let mut old_dismissed = AgendaItem::new(
        AgendaItemId(Uuid::now_v7()),
        "2026-12-13",
        "Descartada ayer",
        "",
        AgendaItemKind::Note,
        1_100,
    )
    .unwrap();
    old_dismissed.triage_status = AgendaTriageStatus::Dismissed;

    let today_event_draft = AgendaItem::new(
        AgendaItemId(Uuid::now_v7()),
        "2026-12-14",
        "Sync de arquitectura",
        "",
        AgendaItemKind::EventDraft,
        2_000,
    )
    .unwrap();

    AgendaRepository::upsert_item(&storage, &old_pending)
        .await
        .unwrap();
    AgendaRepository::upsert_item(&storage, &old_dismissed)
        .await
        .unwrap();
    AgendaRepository::upsert_item(&storage, &today_event_draft)
        .await
        .unwrap();

    let items = AgendaRepository::list_items_for_date_with_carryover(&storage, "2026-12-14")
        .await
        .unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].id, old_pending.id);
    assert_eq!(items[1].id, today_event_draft.id);

    // Promoción atómica a Task (con pinned_for_date)
    let mut promoted_task = Task::new(
        TaskId(Uuid::now_v7()),
        &old_pending.raw_text,
        "",
        None,
        TaskPriority::High,
        Some(30),
        None,
        0,
        3_000,
    )
    .unwrap();
    promoted_task.pinned_for_date = Some("2026-12-14".to_string());

    let mut promoted_item = old_pending.clone();
    promoted_item.triage_status = AgendaTriageStatus::PromotedToTask;
    promoted_item.promoted_task_id = Some(promoted_task.id);
    promoted_item.updated_at_ms = 3_000;

    AgendaRepository::promote_item_to_task(&storage, &promoted_item, &promoted_task)
        .await
        .unwrap();

    let tasks = TaskRepository::list_all(&storage).await.unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].pinned_for_date.as_deref(), Some("2026-12-14"));

    // Promoción atómica a AgendaEvent
    let event = AgendaEvent::new(
        AgendaEventId(Uuid::now_v7()),
        &today_event_draft.raw_text,
        "",
        "Sala 1",
        None,
        None,
        Some(promoted_task.id),
        100_000,
        200_000,
        false,
        "#3B82F6",
        Some(vec![15, 5]),
        4_000,
    )
    .unwrap();
    let mut event_item = today_event_draft.clone();
    event_item.triage_status = AgendaTriageStatus::PromotedToEvent;
    event_item.promoted_event_id = Some(event.id);
    event_item.updated_at_ms = 4_000;

    AgendaRepository::promote_item_to_event(&storage, &event_item, &event)
        .await
        .unwrap();

    let events = AgendaRepository::list_events_in_range(&storage, 0, 300_000)
        .await
        .unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].linked_task_id, Some(promoted_task.id));
    assert_eq!(events[0].reminder_offsets_mins, Some(vec![15, 5]));

    let outbox = storage.pending_outbox_entries(50).await.unwrap();
    assert!(outbox.iter().any(|e| e.entity_type == "task"));
    assert!(outbox.iter().any(|e| e.entity_type == "agenda_item"));
    assert!(outbox.iter().any(|e| e.entity_type == "agenda_event"));

    // Idempotencia de recordatorios
    let delivery = EventReminderDelivery {
        event_source: EventReminderSource::Agenda,
        event_key: event.id.0.to_string(),
        offset_mins: 15,
        scheduled_for_ms: 100_000,
        delivered_at_ms: 90_000,
        snoozed_until_ms: None,
        dismissed_at_ms: None,
    };
    AgendaRepository::upsert_reminder_delivery(&storage, &delivery)
        .await
        .unwrap();
    let fetched = AgendaRepository::find_reminder_delivery(
        &storage,
        EventReminderSource::Agenda,
        &event.id.0.to_string(),
        15,
        100_000,
    )
    .await
    .unwrap();
    assert_eq!(fetched, Some(delivery));
}

#[tokio::test]
async fn executes_plan_import_batch_undo_recurrence_and_templates_atomically() {
    let storage = SqliteStorage::connect_in_memory().await.unwrap();
    let import_id = PlanImportId(Uuid::now_v7());

    let category = Category::new(
        CategoryId(Uuid::now_v7()),
        "Deep AI",
        "#3B82F6",
        50,
        0,
        1_000,
    )
    .unwrap();
    let mut task = Task::new(
        TaskId(Uuid::now_v7()),
        "Implementar PPF",
        "Generado por plan",
        Some(category.id),
        TaskPriority::High,
        Some(100),
        Some(200_000),
        0,
        1_000,
    )
    .unwrap();
    task.source_plan_id = Some(import_id);
    task.external_key = Some("ppf-task-1".to_string());
    task.recurrence_rule = Some(RecurrenceRule::Daily);

    let mut inbox_item = AgendaItem::new(
        AgendaItemId(Uuid::now_v7()),
        "2026-12-14",
        "Revisar backlog",
        "",
        AgendaItemKind::TaskDraft,
        1_000,
    )
    .unwrap();
    inbox_item.source_plan_id = Some(import_id);
    inbox_item.external_key = Some("ppf-inbox-1".to_string());

    let mut event = AgendaEvent::new(
        AgendaEventId(Uuid::now_v7()),
        "Bloque PPF",
        "",
        "",
        None,
        Some(category.id),
        Some(task.id),
        300_000,
        400_000,
        false,
        "#3B82F6",
        Some(vec![10]),
        1_000,
    )
    .unwrap();
    event.source_plan_id = Some(import_id);
    event.external_key = Some("ppf-evt-1".to_string());

    let batch = PlanImportBatch {
        record: PlanImportRecord {
            id: import_id,
            plan_key: Some("sprint-ppf".to_string()),
            title: "Sprint PPF".to_string(),
            anchor_date: Some("2026-12-14".to_string()),
            summary: PlanImportSummary {
                categories_created: 1,
                tasks_created: 1,
                tasks_updated: 0,
                agenda_items_created: 1,
                events_created: 1,
                events_updated: 0,
                skipped_count: 0,
            },
            imported_at_ms: 1_000,
            undone_at_ms: None,
        },
        categories: vec![category],
        tasks: vec![task.clone()],
        agenda_items: vec![inbox_item],
        events: vec![event],
    };

    PlanImportRepository::execute_import_batch(&storage, &batch)
        .await
        .unwrap();

    assert!(
        PlanImportRepository::find_task_by_external_key(&storage, "ppf-task-1")
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        PlanImportRepository::find_event_by_external_key(&storage, "ppf-evt-1")
            .await
            .unwrap()
            .is_some()
    );

    // Deshacer atómico + error si se intenta deshacer dos veces
    let undone = PlanImportRepository::undo_import_batch(&storage, import_id, 2_000)
        .await
        .unwrap();
    assert_eq!(undone.undone_at_ms, Some(2_000));
    assert!(TaskRepository::list_all(&storage).await.unwrap().is_empty());
    assert!(AgendaRepository::list_events_in_range(&storage, 0, 500_000)
        .await
        .unwrap()
        .is_empty());
    assert!(matches!(
        PlanImportRepository::undo_import_batch(&storage, import_id, 3_000).await,
        Err(DomainError::PlanAlreadyUndone(_))
    ));

    // Recurrencia atómica + SyncOutbox
    let mut completed = task.clone();
    completed.source_plan_id = None;
    completed.status = TaskStatus::Done;
    completed.completed_at_ms = Some(5_000);
    completed.updated_at_ms = 5_000;

    let next_occ = Task::new(
        TaskId(Uuid::now_v7()),
        &task.title,
        "",
        task.category_id,
        task.priority,
        task.estimated_mins,
        Some(200_000 + 86_400_000),
        1,
        5_000,
    )
    .unwrap();
    TaskRepository::complete_with_next_occurrence(&storage, &completed, &next_occ)
        .await
        .unwrap();
    assert_eq!(TaskRepository::list_all(&storage).await.unwrap().len(), 2);

    // Plantillas guardadas + SyncOutbox
    let template = PlanTemplate::new(
        PlanTemplateId(Uuid::now_v7()),
        "Semana tipo",
        "Base semanal",
        r#"{"schema":"pomodorum.plan/v1"}"#,
        6_000,
    )
    .unwrap();
    PlanImportRepository::upsert_template(&storage, &template)
        .await
        .unwrap();
    assert_eq!(
        PlanImportRepository::list_templates(&storage)
            .await
            .unwrap()
            .len(),
        1
    );
    PlanImportRepository::soft_delete_template(&storage, template.id, 7_000)
        .await
        .unwrap();
    assert!(PlanImportRepository::list_templates(&storage)
        .await
        .unwrap()
        .is_empty());

    let outbox = storage.pending_outbox_entries(50).await.unwrap();
    assert!(outbox.iter().any(|e| e.entity_type == "plan_template"));
}

#[tokio::test]
async fn updates_session_timing_restores_deleted_session_and_invalidates_stale_reminders() {
    let storage = SqliteStorage::connect_in_memory().await.unwrap();
    let session = Session {
        id: SessionId(Uuid::now_v7()),
        kind: SessionKind::Focus,
        category_id: None,
        task_id: None,
        intention: "Implementar timeline editable".to_string(),
        notes: String::new(),
        focus_rating: Some(FocusRating::Focused),
        planned_duration_ms: 1_500_000,
        actual_duration_ms: 1_500_000,
        paused_duration_ms: 60_000,
        status: SessionStatus::Completed,
        started_at_ms: 1_700_000_000_000,
        ended_at_ms: Some(1_700_001_560_000),
        updated_at_ms: 1_700_001_560_000,
        deleted_at_ms: None,
    };
    SessionRepository::create_completed_manual(&storage, &session)
        .await
        .unwrap();

    let updated = reschedule_session(
        &session,
        SessionTimePatch {
            started_at_ms: 1_700_003_600_000,
            ended_at_ms: 1_700_005_460_000,
            paused_duration_ms: None,
        },
        1_700_005_500_000,
    )
    .unwrap();
    SessionRepository::update_session_timing(&storage, &updated)
        .await
        .unwrap();

    let fetched = SessionRepository::find_by_id(&storage, session.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(fetched.started_at_ms, 1_700_003_600_000);
    assert_eq!(fetched.ended_at_ms, Some(1_700_005_460_000));
    assert_eq!(fetched.actual_duration_ms, 1_800_000);
    assert_eq!(fetched.paused_duration_ms, 60_000);

    // Soft-delete + restore para Undo
    SessionRepository::soft_delete(&storage, session.id, 1_700_006_000_000)
        .await
        .unwrap();
    let deleted = SessionRepository::find_by_id(&storage, session.id)
        .await
        .unwrap()
        .unwrap();
    assert!(deleted.deleted_at_ms.is_some());

    let restored = SessionRepository::restore_session(&storage, session.id, 1_700_006_500_000)
        .await
        .unwrap();
    assert!(restored.deleted_at_ms.is_none());
    assert_eq!(restored.updated_at_ms, 1_700_006_500_000);

    // Reprogramar AgendaEvent limpia avisos de horarios anteriores
    let mut ev = AgendaEvent::new(
        AgendaEventId(Uuid::now_v7()),
        "Daily Sync",
        "",
        "",
        None,
        None,
        None,
        1_700_010_000_000,
        1_700_011_800_000,
        false,
        "#3B82F6",
        Some(vec![10]),
        1_700_000_000_000,
    )
    .unwrap();
    AgendaRepository::upsert_event(&storage, &ev).await.unwrap();
    let delivery = EventReminderDelivery {
        event_source: EventReminderSource::Agenda,
        event_key: ev.id.0.to_string(),
        offset_mins: 10,
        scheduled_for_ms: ev.starts_at_ms,
        delivered_at_ms: ev.starts_at_ms - 600_000,
        snoozed_until_ms: None,
        dismissed_at_ms: None,
    };
    AgendaRepository::upsert_reminder_delivery(&storage, &delivery)
        .await
        .unwrap();
    assert!(AgendaRepository::find_reminder_delivery(
        &storage,
        EventReminderSource::Agenda,
        &ev.id.0.to_string(),
        10,
        1_700_010_000_000,
    )
    .await
    .unwrap()
    .is_some());

    ev.starts_at_ms = 1_700_020_000_000;
    ev.ends_at_ms = 1_700_021_800_000;
    ev.updated_at_ms = 1_700_007_000_000;
    AgendaRepository::upsert_event(&storage, &ev).await.unwrap();
    assert!(AgendaRepository::find_reminder_delivery(
        &storage,
        EventReminderSource::Agenda,
        &ev.id.0.to_string(),
        10,
        1_700_010_000_000,
    )
    .await
    .unwrap()
    .is_none());

    let outbox = storage.pending_outbox_entries(50).await.unwrap();
    assert!(outbox
        .iter()
        .any(|e| e.entity_type == "session" && e.entity_id == session.id.0.to_string()));

    // Soft-delete + restore_event para Undo de eventos locales
    AgendaRepository::soft_delete_event(&storage, ev.id, 1_700_007_500_000)
        .await
        .unwrap();
    let restored_ev = AgendaRepository::restore_event(&storage, ev.id, 1_700_008_000_000)
        .await
        .unwrap();
    assert!(restored_ev.deleted_at_ms.is_none());
    assert_eq!(restored_ev.updated_at_ms, 1_700_008_000_000);

    // Split + Merge atómicos en SQLite + sync_outbox
    let split_second_id = SessionId(Uuid::now_v7());
    let (first, second) = split_session(
        &restored,
        split_second_id,
        restored.started_at_ms + 900_000,
        1_700_009_000_000,
    )
    .unwrap();
    SessionRepository::split_session_tx(&storage, &first, &second)
        .await
        .unwrap();
    assert!(SessionRepository::find_by_id(&storage, split_second_id)
        .await
        .unwrap()
        .is_some());

    let merged = merge_sessions(&first, &second, 1_700_010_000_000).unwrap();
    SessionRepository::merge_sessions_tx(&storage, &merged, second.id, 1_700_010_000_000)
        .await
        .unwrap();
    let absorbed = SessionRepository::find_by_id(&storage, second.id)
        .await
        .unwrap()
        .unwrap();
    assert!(absorbed.deleted_at_ms.is_some());
}

#[tokio::test]
async fn creates_verifies_prunes_and_restores_sqlite_backups_via_vacuum_into() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("pomodorum.db");
    let backup_dir = dir.path().join("backups");
    let backup_dir_str = backup_dir.to_string_lossy().to_string();

    let storage = SqliteStorage::connect_file(&db_path).await.unwrap();
    let cat = Category::new(
        CategoryId(Uuid::now_v7()),
        "BackupTest",
        "#DF4848",
        25,
        0,
        1_700_000_000_000,
    )
    .unwrap();
    CategoryRepository::upsert(&storage, &cat).await.unwrap();

    // Crear 3 backups diarios y podar a 2
    let b1 = BackupStore::create_backup(&storage, &backup_dir_str, "pomodorum-2026-12-10.sqlite")
        .await
        .unwrap();
    let _b2 = BackupStore::create_backup(&storage, &backup_dir_str, "pomodorum-2026-12-11.sqlite")
        .await
        .unwrap();
    let b3 = BackupStore::create_backup(&storage, &backup_dir_str, "pomodorum-2026-12-12.sqlite")
        .await
        .unwrap();
    assert!(BackupStore::verify_backup_integrity(&storage, &b3.path)
        .await
        .unwrap());

    let pruned = BackupStore::prune_backups(&storage, &backup_dir_str, 2)
        .await
        .unwrap();
    assert_eq!(pruned, 1);
    assert!(!std::path::Path::new(&b1.path).exists());

    // Archivo corrupto falla verificación
    let corrupt_path = dir.path().join("corrupt.sqlite");
    std::fs::write(&corrupt_path, b"not a sqlite file").unwrap();
    assert!(
        !BackupStore::verify_backup_integrity(&storage, &corrupt_path.to_string_lossy())
            .await
            .unwrap()
    );

    // Modificar la BD activa y restaurar desde b3
    let cat_extra = Category::new(
        CategoryId(Uuid::now_v7()),
        "AfterBackup",
        "#3B82F6",
        30,
        1,
        1_700_000_050_000,
    )
    .unwrap();
    CategoryRepository::upsert(&storage, &cat_extra)
        .await
        .unwrap();
    assert_eq!(
        CategoryRepository::list_active(&storage)
            .await
            .unwrap()
            .len(),
        2
    );

    let report = BackupStore::restore_from_backup(&storage, &b3.path, Some(&backup_dir_str))
        .await
        .unwrap();
    assert!(report.integrity_ok);
    assert!(report.safety_backup_path.is_some());

    let restored_cats = CategoryRepository::list_active(&storage).await.unwrap();
    assert_eq!(restored_cats.len(), 1);
    assert_eq!(restored_cats[0].name, "BackupTest");

    // Protege frente a sobrescribir o restaurar desde la base de datos activa
    assert!(
        BackupStore::create_backup(&storage, &dir.path().to_string_lossy(), "pomodorum.db")
            .await
            .is_err()
    );
    assert!(
        BackupStore::restore_from_backup(&storage, &db_path.to_string_lossy(), None)
            .await
            .is_err()
    );
}

#[cfg(unix)]
#[tokio::test]
async fn connect_file_and_backups_enforce_private_unix_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().join("private_data");
    let db_path = data_dir.join("pomodorum.db");
    let backup_dir = data_dir.join("backups");

    let storage = SqliteStorage::connect_file(&db_path).await.unwrap();
    let backup = BackupStore::create_backup(
        &storage,
        &backup_dir.to_string_lossy(),
        "pomodorum-2026-12-22.sqlite",
    )
    .await
    .unwrap();

    let dir_mode = std::fs::metadata(&data_dir).unwrap().permissions().mode() & 0o777;
    let db_mode = std::fs::metadata(&db_path).unwrap().permissions().mode() & 0o777;
    let backup_dir_mode = std::fs::metadata(&backup_dir).unwrap().permissions().mode() & 0o777;
    let backup_file_mode = std::fs::metadata(&backup.path)
        .unwrap()
        .permissions()
        .mode()
        & 0o777;

    assert_eq!(dir_mode, 0o700);
    assert_eq!(db_mode, 0o600);
    assert_eq!(backup_dir_mode, 0o700);
    assert_eq!(backup_file_mode, 0o600);
}
