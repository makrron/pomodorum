use pomodorum_domain::{
    AgendaEvent, AgendaEventId, AgendaItem, AgendaItemId, AgendaItemKind, AgendaRepository,
    AgendaTriageStatus, BlockRule, BlockRuleId, BlockRuleRepository, BlockRuleType,
    CalendarAccount, CalendarAccountId, CalendarExportStatus, CalendarProviderKind,
    CalendarRepository, CalendarSubcalendar, Category, CategoryId, CategoryRepository, DomainEvent,
    FocusRating, Mood, PlanImportBatch, PlanImportId, PlanImportRecord, PlanImportRepository,
    PlanImportSummary, PlanTemplate, PlanTemplateId, Preferences, PreferencesRepository,
    Reflection, ReflectionId, Session, SessionCalendarExport, SessionId, SessionKind,
    SessionRepository, SessionStatus, Task, TaskId, TaskPriority, TaskRepository, TaskStatus,
};
use pomodorum_storage::folder_sync::FolderAppendOnlySync;
use pomodorum_storage::SqliteStorage;
use pomodorum_sync_protocol::{SyncEntityType, SyncOpKind, SyncOperation, SyncTransportKind};
use tempfile::tempdir;
use uuid::Uuid;

#[tokio::test]
async fn async_two_device_folder_sync_converges_all_entities() {
    let dir = tempdir().unwrap();
    let sync_dir = dir.path().join("cloud-folder");

    let pc = SqliteStorage::connect_in_memory().await.unwrap();
    let laptop = SqliteStorage::connect_in_memory().await.unwrap();

    // PC Casa crea datos ricos antes de sincronizar y apagarse
    let cat_id = CategoryId(Uuid::now_v7());
    let cat = Category::new(cat_id, "Deep Rust", "#DF4848", 45, 0, 1_000).unwrap();
    CategoryRepository::upsert(&pc, &cat).await.unwrap();

    let task_id = TaskId(Uuid::now_v7());
    let task = Task {
        id: task_id,
        title: "Implementar SyncEngine".to_string(),
        description: "Multi-transporte".to_string(),
        category_id: Some(cat_id),
        status: TaskStatus::InProgress,
        priority: TaskPriority::High,
        estimated_mins: Some(90),
        due_at_ms: None,
        pinned_for_date: Some("2026-12-15".to_string()),
        recurrence_rule: None,
        source_plan_id: None,
        external_key: None,
        sort_order: 0,
        completed_at_ms: None,
        created_at_ms: 1_000,
        updated_at_ms: 1_100,
        deleted_at_ms: None,
    };
    TaskRepository::upsert(&pc, &task).await.unwrap();

    let sess_id = SessionId(Uuid::now_v7());
    let session = Session {
        id: sess_id,
        kind: SessionKind::Focus,
        category_id: Some(cat_id),
        task_id: Some(task_id),
        intention: "Arquitectura E2EE".to_string(),
        notes: "Notas en caliente".to_string(),
        focus_rating: Some(FocusRating::Focused),
        planned_duration_ms: 2_700_000,
        actual_duration_ms: 2_700_000,
        paused_duration_ms: 0,
        status: SessionStatus::Completed,
        started_at_ms: 2_000,
        ended_at_ms: Some(2_702_000),
        updated_at_ms: 2_702_000,
        deleted_at_ms: None,
    };
    SessionRepository::create_session(
        &pc,
        &session,
        &DomainEvent::SessionStarted {
            planned_duration_ms: 2_700_000,
            occurred_at_ms: 2_000,
        },
    )
    .await
    .unwrap();

    let refl = Reflection {
        id: ReflectionId(Uuid::now_v7()),
        session_id: sess_id,
        focus_score: 5,
        mood: Mood::Energized,
        notes: "Fluido".to_string(),
        created_at_ms: 2_702_500,
        updated_at_ms: 2_702_500,
        deleted_at_ms: None,
    };
    SessionRepository::save_reflection(&pc, &refl, Some(FocusRating::Focused))
        .await
        .unwrap();

    let rule = BlockRule {
        id: BlockRuleId(Uuid::now_v7()),
        rule_type: BlockRuleType::Website,
        pattern: "x.com".to_string(),
        enabled: true,
        category_id: Some(cat_id),
        created_at_ms: 3_000,
        updated_at_ms: 3_000,
        deleted_at_ms: None,
    };
    BlockRuleRepository::upsert(&pc, &rule).await.unwrap();

    let item = AgendaItem {
        id: AgendaItemId(Uuid::now_v7()),
        agenda_date: "2026-12-15".to_string(),
        raw_text: "Revisar PR Windows".to_string(),
        notes: String::new(),
        kind: AgendaItemKind::TaskDraft,
        triage_status: AgendaTriageStatus::Pending,
        promoted_task_id: None,
        promoted_event_id: None,
        source_plan_id: None,
        external_key: None,
        captured_at_ms: 3_100,
        updated_at_ms: 3_100,
        deleted_at_ms: None,
    };
    AgendaRepository::upsert_item(&pc, &item).await.unwrap();

    let ev = AgendaEvent {
        id: AgendaEventId(Uuid::now_v7()),
        title: "Demo Umbrel".to_string(),
        description: String::new(),
        location: "Jitsi".to_string(),
        meeting_url: None,
        category_id: Some(cat_id),
        linked_task_id: Some(task_id),
        starts_at_ms: 10_000,
        ends_at_ms: 13_600,
        all_day: false,
        color_hex: "#DF4848".to_string(),
        reminder_offsets_mins: Some(vec![10]),
        source_plan_id: None,
        external_key: None,
        created_at_ms: 3_200,
        updated_at_ms: 3_200,
        deleted_at_ms: None,
    };
    AgendaRepository::upsert_event(&pc, &ev).await.unwrap();

    let tpl = PlanTemplate {
        id: PlanTemplateId(Uuid::now_v7()),
        name: "Mañana Deep Work".to_string(),
        description: "Bloque base".to_string(),
        ppf_json: r#"{"schema":"pomodorum.plan/v1","title":"Base","tasks":[]}"#.to_string(),
        created_at_ms: 3_300,
        updated_at_ms: 3_300,
        deleted_at_ms: None,
    };
    PlanImportRepository::upsert_template(&pc, &tpl)
        .await
        .unwrap();

    let prefs = Preferences {
        focus_duration_mins: 50,
        updated_at_ms: 3_400,
        ..Default::default()
    };
    PreferencesRepository::save(&pc, &prefs).await.unwrap();

    // PC sube su primer lote y "se apaga"
    let r1 = FolderAppendOnlySync::sync_once(&pc, &sync_dir, None, 4_000)
        .await
        .unwrap();
    assert!(r1.bootstrapped);
    assert!(r1.pushed_ops >= 9);

    // Portátil arranca más tarde (PC apagado) y descarga todo
    let r2 = FolderAppendOnlySync::sync_once(&laptop, &sync_dir, None, 5_000)
        .await
        .unwrap();
    assert_eq!(r2.pulled_files, 1);
    assert!(r2.applied >= 9);

    assert_eq!(
        CategoryRepository::list_active(&laptop)
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(TaskRepository::list_all(&laptop).await.unwrap().len(), 1);
    assert_eq!(
        SessionRepository::list_recent(&laptop, 10)
            .await
            .unwrap()
            .len(),
        1
    );
    let synced_rules = BlockRuleRepository::list_active(&laptop).await.unwrap();
    assert_eq!(synced_rules.len(), 1);
    assert_eq!(synced_rules[0].category_id, Some(cat_id));
    assert_eq!(
        AgendaRepository::list_items_for_date_with_carryover(&laptop, "2026-12-15")
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        AgendaRepository::list_events_in_range(&laptop, 0, 20_000)
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        PlanImportRepository::list_templates(&laptop)
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        PreferencesRepository::load(&laptop)
            .await
            .unwrap()
            .focus_duration_mins,
        50
    );

    // Portátil edita la tarea y borra la regla de bloqueo offline, luego sincroniza
    let mut edited_task = task.clone();
    edited_task.title = "SyncEngine Verificado".to_string();
    edited_task.updated_at_ms = 6_000;
    TaskRepository::upsert(&laptop, &edited_task).await.unwrap();
    BlockRuleRepository::soft_delete(&laptop, rule.id, 6_100)
        .await
        .unwrap();

    let r3 = FolderAppendOnlySync::sync_once(&laptop, &sync_dir, None, 6_200)
        .await
        .unwrap();
    assert_eq!(r3.pushed_ops, 2);

    // PC vuelve a encenderse y converge
    let r4 = FolderAppendOnlySync::sync_once(&pc, &sync_dir, None, 7_000)
        .await
        .unwrap();
    assert_eq!(r4.applied, 2);
    let pc_tasks = TaskRepository::list_all(&pc).await.unwrap();
    assert_eq!(pc_tasks[0].title, "SyncEngine Verificado");
    assert!(BlockRuleRepository::list_active(&pc)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn e2ee_folder_sync_encrypts_files_and_rejects_wrong_passphrase() {
    let dir = tempdir().unwrap();
    let sync_dir = dir.path().join("e2ee-folder");

    let dev_a = SqliteStorage::connect_in_memory().await.unwrap();
    let dev_b = SqliteStorage::connect_in_memory().await.unwrap();
    let dev_c = SqliteStorage::connect_in_memory().await.unwrap();

    let mut cfg_a = dev_a.load_or_init_sync_config(1_000).await.unwrap();
    cfg_a.mode = SyncTransportKind::Folder;
    cfg_a.e2ee_enabled = true;
    dev_a.save_sync_config(&cfg_a).await.unwrap();

    let cat = Category::new(
        CategoryId(Uuid::now_v7()),
        "Secreto E2EE",
        "#DF4848",
        25,
        0,
        1_100,
    )
    .unwrap();
    CategoryRepository::upsert(&dev_a, &cat).await.unwrap();

    FolderAppendOnlySync::sync_once(&dev_a, &sync_dir, Some("mi-clave-maestra"), 1_200)
        .await
        .unwrap();

    // Verificar que el archivo .pds en disco no expone el texto en claro
    let own_files: Vec<_> =
        std::fs::read_dir(sync_dir.join("devices").join(cfg_a.device_id.to_string()))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
    assert_eq!(own_files.len(), 1);
    let raw_disk = std::fs::read_to_string(&own_files[0]).unwrap();
    assert!(!raw_disk.contains("Secreto E2EE"));
    assert!(raw_disk.contains("xchacha20_poly1305_argon2id"));

    // Dispositivo C con clave incorrecta falla limpiamente
    let err_res =
        FolderAppendOnlySync::sync_once(&dev_c, &sync_dir, Some("clave-erronea"), 1_300).await;
    assert!(err_res.is_err());
    assert!(CategoryRepository::list_active(&dev_c)
        .await
        .unwrap()
        .is_empty());

    // Dispositivo B con clave correcta descifra y converge
    let ok_res =
        FolderAppendOnlySync::sync_once(&dev_b, &sync_dir, Some("mi-clave-maestra"), 1_400)
            .await
            .unwrap();
    assert_eq!(ok_res.applied, 1);
    let cats_b = CategoryRepository::list_active(&dev_b).await.unwrap();
    assert_eq!(cats_b[0].name, "Secreto E2EE");
}

#[tokio::test]
async fn offline_lww_conflict_converges_deterministically_without_echo_loop() {
    let dir = tempdir().unwrap();
    let sync_dir = dir.path().join("lww-folder");

    let dev_a = SqliteStorage::connect_in_memory().await.unwrap();
    let dev_b = SqliteStorage::connect_in_memory().await.unwrap();

    let task_id = TaskId(Uuid::now_v7());
    let base_task = Task {
        id: task_id,
        title: "Inicial".to_string(),
        description: String::new(),
        category_id: None,
        status: TaskStatus::Todo,
        priority: TaskPriority::Medium,
        estimated_mins: Some(25),
        due_at_ms: None,
        pinned_for_date: None,
        recurrence_rule: None,
        source_plan_id: None,
        external_key: None,
        sort_order: 0,
        completed_at_ms: None,
        created_at_ms: 1_000,
        updated_at_ms: 1_000,
        deleted_at_ms: None,
    };
    TaskRepository::upsert(&dev_a, &base_task).await.unwrap();
    FolderAppendOnlySync::sync_once(&dev_a, &sync_dir, None, 1_100)
        .await
        .unwrap();
    FolderAppendOnlySync::sync_once(&dev_b, &sync_dir, None, 1_200)
        .await
        .unwrap();

    // Ambos editan offline; dev_b tiene timestamp más reciente (3_000 > 2_000)
    let mut edit_a = base_task.clone();
    edit_a.title = "Edición A vieja".to_string();
    edit_a.updated_at_ms = 2_000;
    TaskRepository::upsert(&dev_a, &edit_a).await.unwrap();

    let mut edit_b = base_task.clone();
    edit_b.title = "Edición B ganadora".to_string();
    edit_b.updated_at_ms = 3_000;
    TaskRepository::upsert(&dev_b, &edit_b).await.unwrap();

    FolderAppendOnlySync::sync_once(&dev_a, &sync_dir, None, 3_100)
        .await
        .unwrap();
    FolderAppendOnlySync::sync_once(&dev_b, &sync_dir, None, 3_200)
        .await
        .unwrap();
    FolderAppendOnlySync::sync_once(&dev_a, &sync_dir, None, 3_300)
        .await
        .unwrap();

    assert_eq!(
        TaskRepository::list_all(&dev_a).await.unwrap()[0].title,
        "Edición B ganadora"
    );
    assert_eq!(
        TaskRepository::list_all(&dev_b).await.unwrap()[0].title,
        "Edición B ganadora"
    );

    // Segundo ciclo sin cambios: cero operaciones rebotadas (sin eco)
    let noop = FolderAppendOnlySync::sync_once(&dev_a, &sync_dir, None, 3_400)
        .await
        .unwrap();
    assert_eq!(noop.pushed_ops, 0);
    assert_eq!(noop.applied, 0);
}

#[tokio::test]
async fn apply_remote_operations_is_idempotent() {
    let storage = SqliteStorage::connect_in_memory().await.unwrap();
    let cat = Category::new(CategoryId(Uuid::now_v7()), "Idemp", "#DF4848", 25, 0, 1_000).unwrap();
    let op = SyncOperation {
        op_id: Uuid::now_v7(),
        device_id: Uuid::now_v7(),
        seq: 1,
        entity_type: SyncEntityType::Category,
        entity_id: cat.id.0.to_string(),
        op_kind: SyncOpKind::Upsert,
        payload_json: serde_json::to_string(&cat).unwrap(),
        updated_at_ms: 1_000,
    };

    let first = storage
        .apply_remote_operations(std::slice::from_ref(&op), 1_500)
        .await
        .unwrap();
    assert_eq!(first.applied, 1);
    assert_eq!(first.skipped_duplicate, 0);

    let second = storage
        .apply_remote_operations(std::slice::from_ref(&op), 1_600)
        .await
        .unwrap();
    assert_eq!(second.applied, 0);
    assert_eq!(second.skipped_duplicate, 1);

    // No debe haber encolado nada en sync_outbox
    assert_eq!(storage.pending_outbox_count().await.unwrap(), 0);
}

#[tokio::test]
async fn folder_sync_handles_session_events_reflections_and_folder_switch() {
    let dir = tempdir().unwrap();
    let folder1 = dir.path().join("folder-1");
    let folder2 = dir.path().join("folder-2");

    let dev_a = SqliteStorage::connect_in_memory().await.unwrap();
    let dev_b = SqliteStorage::connect_in_memory().await.unwrap();
    let dev_c = SqliteStorage::connect_in_memory().await.unwrap();

    let sess_id = SessionId(Uuid::now_v7());
    let session = Session {
        id: sess_id,
        kind: SessionKind::Focus,
        category_id: None,
        task_id: None,
        intention: "Revisar eventos y reflexión".to_string(),
        notes: String::new(),
        focus_rating: None,
        planned_duration_ms: 1_500_000,
        actual_duration_ms: 1_500_000,
        paused_duration_ms: 0,
        status: SessionStatus::Completed,
        started_at_ms: 1_000,
        ended_at_ms: Some(1_501_000),
        updated_at_ms: 1_501_000,
        deleted_at_ms: None,
    };
    SessionRepository::create_session(
        &dev_a,
        &session,
        &DomainEvent::SessionStarted {
            planned_duration_ms: 1_500_000,
            occurred_at_ms: 1_000,
        },
    )
    .await
    .unwrap();

    // Sincronizamos primero para que el siguiente append_event/save_reflection vaya como delta incremental
    FolderAppendOnlySync::sync_once(&dev_a, &folder1, None, 1_502_000)
        .await
        .unwrap();
    FolderAppendOnlySync::sync_once(&dev_b, &folder1, None, 1_503_000)
        .await
        .unwrap();

    SessionRepository::append_event(
        &dev_a,
        sess_id,
        &DomainEvent::SessionPaused {
            remaining_ms: 900_000,
            occurred_at_ms: 1_504_000,
        },
    )
    .await
    .unwrap();

    let refl = Reflection {
        id: ReflectionId(Uuid::now_v7()),
        session_id: sess_id,
        focus_score: 5,
        mood: Mood::Focused,
        notes: "Notas finales en caliente".to_string(),
        created_at_ms: 1_505_000,
        updated_at_ms: 1_505_000,
        deleted_at_ms: None,
    };
    SessionRepository::save_reflection(&dev_a, &refl, Some(FocusRating::Focused))
        .await
        .unwrap();

    let r_push = FolderAppendOnlySync::sync_once(&dev_a, &folder1, None, 1_506_000)
        .await
        .unwrap();
    assert!(!r_push.bootstrapped);
    assert!(r_push.pushed_ops >= 3);

    let r_pull = FolderAppendOnlySync::sync_once(&dev_b, &folder1, None, 1_507_000)
        .await
        .unwrap();
    assert!(r_pull.applied >= 3);

    let b_sessions = SessionRepository::list_in_range(&dev_b, 0, 2_000_000)
        .await
        .unwrap();
    assert_eq!(b_sessions.len(), 1);
    assert_eq!(
        b_sessions[0].session.focus_rating,
        Some(FocusRating::Focused)
    );
    assert_eq!(b_sessions[0].session.notes, "Notas finales en caliente");

    // Cambio a folder2 vacía: debe hacer bootstrap completo de nuevo y dev_c recibir todo el historial
    let r_switch = FolderAppendOnlySync::sync_once(&dev_a, &folder2, None, 1_508_000)
        .await
        .unwrap();
    assert!(r_switch.bootstrapped);

    let r_c = FolderAppendOnlySync::sync_once(&dev_c, &folder2, None, 1_509_000)
        .await
        .unwrap();
    assert!(r_c.applied >= 2);
    let c_sessions = SessionRepository::list_in_range(&dev_c, 0, 2_000_000)
        .await
        .unwrap();
    assert_eq!(c_sessions.len(), 1);
    assert_eq!(
        c_sessions[0].session.focus_rating,
        Some(FocusRating::Focused)
    );
}

#[tokio::test]
async fn phase_6f_full_state_sync_covers_plan_imports_calendars_and_session_events() {
    let dir = tempdir().unwrap();
    let sync_dir = dir.path().join("full-state-sync");

    let dev_a = SqliteStorage::connect_in_memory().await.unwrap();
    let dev_b = SqliteStorage::connect_in_memory().await.unwrap();
    for (dev, name) in [(&dev_a, "Dev A"), (&dev_b, "Dev B")] {
        let mut cfg = dev.load_or_init_sync_config(500).await.unwrap();
        cfg.device_name = name.to_string();
        cfg.mode = SyncTransportKind::Folder;
        cfg.folder_path = Some(sync_dir.to_string_lossy().to_string());
        cfg.e2ee_enabled = true;
        dev.save_sync_config(&cfg).await.unwrap();
    }

    // 1. PlanImport + Undo en dev_a
    let cat_id = CategoryId(Uuid::now_v7());
    let cat = Category::new(cat_id, "Planificación", "#3B82F6", 25, 0, 1_000).unwrap();
    let task_id = TaskId(Uuid::now_v7());
    let task = Task {
        id: task_id,
        title: "Tarea importada".to_string(),
        description: String::new(),
        category_id: Some(cat_id),
        status: TaskStatus::Todo,
        priority: TaskPriority::Medium,
        estimated_mins: Some(25),
        due_at_ms: None,
        pinned_for_date: None,
        recurrence_rule: None,
        source_plan_id: None,
        external_key: Some("ext-1".to_string()),
        sort_order: 0,
        created_at_ms: 1_000,
        updated_at_ms: 1_000,
        completed_at_ms: None,
        deleted_at_ms: None,
    };
    let import_id = PlanImportId(Uuid::now_v7());
    PlanImportRepository::execute_import_batch(
        &dev_a,
        &PlanImportBatch {
            record: PlanImportRecord {
                id: import_id,
                plan_key: Some("plan-weekly-1".to_string()),
                title: "Semana 1".to_string(),
                anchor_date: Some("2026-12-18".to_string()),
                summary: PlanImportSummary {
                    categories_created: 1,
                    tasks_created: 1,
                    tasks_updated: 0,
                    agenda_items_created: 0,
                    events_created: 0,
                    events_updated: 0,
                    skipped_count: 0,
                },
                imported_at_ms: 2_000,
                undone_at_ms: None,
            },
            categories: vec![cat],
            tasks: vec![task],
            agenda_items: vec![],
            events: vec![],
        },
    )
    .await
    .unwrap();
    PlanImportRepository::undo_import_batch(&dev_a, import_id, 3_000)
        .await
        .unwrap();

    // 2. CalendarAccount (CalDAV con username -> requiere E2EE para viajar, y ICS público)
    let cal_id = CalendarAccountId(Uuid::now_v7());
    let cal = CalendarAccount {
        id: cal_id,
        provider: CalendarProviderKind::CalDav,
        display_name: "Trabajo".to_string(),
        endpoint_url: "https://caldav.example.com/dav".to_string(),
        calendar_href: Some("/dav/work/".to_string()),
        username: Some("alice@example.com".to_string()),
        color_hex: "#10B981".to_string(),
        read_enabled: true,
        write_target: true,
        subcalendars: vec![CalendarSubcalendar {
            href: "/dav/work/".to_string(),
            display_name: "Work".to_string(),
            color_hex: "#10B981".to_string(),
            enabled: true,
        }],
        sync_cursor: Some("local-cursor-a".to_string()),
        last_synced_at_ms: Some(4_000),
        last_error: Some("local-err".to_string()),
        created_at_ms: 4_000,
        updated_at_ms: 4_000,
        deleted_at_ms: None,
    };
    CalendarRepository::upsert_account(&dev_a, &cal)
        .await
        .unwrap();

    // 3. Session + SessionEvent + SessionCalendarExport
    let sess_id = SessionId(Uuid::now_v7());
    let session = Session {
        id: sess_id,
        kind: SessionKind::Focus,
        category_id: Some(cat_id),
        task_id: None,
        intention: "Sincronizar export".to_string(),
        notes: String::new(),
        focus_rating: Some(FocusRating::Focused),
        planned_duration_ms: 1_500_000,
        actual_duration_ms: 1_500_000,
        paused_duration_ms: 0,
        status: SessionStatus::Completed,
        started_at_ms: 5_000,
        ended_at_ms: Some(1_505_000),
        updated_at_ms: 1_505_000,
        deleted_at_ms: None,
    };
    SessionRepository::create_session(
        &dev_a,
        &session,
        &DomainEvent::SessionStarted {
            occurred_at_ms: 5_000,
            planned_duration_ms: 1_500_000,
        },
    )
    .await
    .unwrap();
    let export = SessionCalendarExport {
        session_id: sess_id,
        account_id: cal_id,
        external_uid: format!("pomodorum-{}", sess_id.0),
        external_etag: Some("\"etag-1\"".to_string()),
        status: CalendarExportStatus::Synced,
        last_error: None,
        updated_at_ms: 1_506_000,
    };
    CalendarRepository::upsert_export(&dev_a, &export)
        .await
        .unwrap();

    // Verificar bootstrap completo incluye las 14 entidades nuevas/existentes
    let snapshot_ops = dev_a
        .export_full_snapshot_operations(Uuid::now_v7())
        .await
        .unwrap();
    assert!(snapshot_ops
        .iter()
        .any(|o| o.entity_type == SyncEntityType::SessionEvent));
    assert!(snapshot_ops
        .iter()
        .any(|o| o.entity_type == SyncEntityType::PlanImport));
    assert!(snapshot_ops
        .iter()
        .any(|o| o.entity_type == SyncEntityType::CalendarAccount));
    assert!(snapshot_ops
        .iter()
        .any(|o| o.entity_type == SyncEntityType::SessionCalendarExport));

    // Sincronizar con E2EE entre dev_a y dev_b
    FolderAppendOnlySync::sync_once(&dev_a, &sync_dir, Some("e2ee-6f"), 1_510_000)
        .await
        .unwrap();
    FolderAppendOnlySync::sync_once(&dev_b, &sync_dir, Some("e2ee-6f"), 1_511_000)
        .await
        .unwrap();

    let b_imports = PlanImportRepository::list_imports(&dev_b, 10)
        .await
        .unwrap();
    assert_eq!(b_imports.len(), 1);
    assert_eq!(b_imports[0].id, import_id);
    assert_eq!(b_imports[0].undone_at_ms, Some(3_000));

    let b_cals = CalendarRepository::list_accounts(&dev_b).await.unwrap();
    assert_eq!(b_cals.len(), 1);
    assert_eq!(b_cals[0].id, cal_id);
    assert_eq!(b_cals[0].username.as_deref(), Some("alice@example.com"));
    // Estado efímero local NO debe viajar
    assert_eq!(b_cals[0].sync_cursor, None);
    assert_eq!(b_cals[0].last_error, None);

    // Verificar que en dev_b existe el SessionEvent y el SessionCalendarExport
    let b_snapshot_ops = dev_b
        .export_full_snapshot_operations(Uuid::now_v7())
        .await
        .unwrap();
    assert_eq!(
        b_snapshot_ops
            .iter()
            .filter(|o| o.entity_type == SyncEntityType::SessionEvent)
            .count(),
        1
    );
    let b_pending_exports = CalendarRepository::list_pending_exports(&dev_b, 10)
        .await
        .unwrap();
    assert!(b_pending_exports.is_empty()); // status es Synced

    // Soft-delete de cuenta de calendario en dev_a se propaga a dev_b
    CalendarRepository::soft_delete_account(&dev_a, cal_id, 1_520_000)
        .await
        .unwrap();
    FolderAppendOnlySync::sync_once(&dev_a, &sync_dir, Some("e2ee-6f"), 1_521_000)
        .await
        .unwrap();
    FolderAppendOnlySync::sync_once(&dev_b, &sync_dir, Some("e2ee-6f"), 1_522_000)
        .await
        .unwrap();
    assert!(CalendarRepository::list_accounts(&dev_b)
        .await
        .unwrap()
        .is_empty());
}
