use std::sync::Arc;

use pomodorum_calendar::InMemorySecretStore;
use pomodorum_domain::{
    Category, CategoryId, CategoryRepository, Clock, Task, TaskId, TaskPriority, TaskRepository,
    TaskStatus,
};
use pomodorum_storage::SqliteStorage;
use pomodorum_sync_client::{PairSyncServerCommand, SaveSyncConfigCommand, SyncCoordinator};
use pomodorum_sync_protocol::SyncTransportKind;
use pomodorum_sync_server::{build_router, init_db, SyncServerState};
use sqlx::Row;
use uuid::Uuid;

#[derive(Debug)]
struct FixedClock(i64);

impl Clock for FixedClock {
    fn now_monotonic_ms(&self) -> u64 {
        0
    }
    fn now_utc_ms(&self) -> i64 {
        self.0
    }
}

#[tokio::test]
async fn http_sync_e2e_with_e2ee_converges_between_two_clients() {
    let dir = tempfile::tempdir().unwrap();
    let server_db = dir.path().join("server.db");
    let pool = init_db(&server_db.to_string_lossy()).await.unwrap();
    let app = build_router(SyncServerState {
        pool: pool.clone(),
        pairing_secret: Some("secret-umbrel".to_string()),
    });

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let server_url = format!("http://{addr}");

    let pc_storage = Arc::new(SqliteStorage::connect_in_memory().await.unwrap());
    let laptop_storage = Arc::new(SqliteStorage::connect_in_memory().await.unwrap());

    let pc_coord = SyncCoordinator::new(
        pc_storage.clone(),
        Arc::new(InMemorySecretStore::default()),
        Arc::new(FixedClock(10_000)),
    );
    let laptop_coord = SyncCoordinator::new(
        laptop_storage.clone(),
        Arc::new(InMemorySecretStore::default()),
        Arc::new(FixedClock(11_000)),
    );

    pc_coord
        .save_config(SaveSyncConfigCommand {
            device_name: "PC Casa".to_string(),
            mode: SyncTransportKind::HttpServer,
            folder_path: None,
            server_url: Some(server_url.clone()),
            fallback_server_url: None,
            e2ee_enabled: true,
            e2ee_passphrase: Some("clave-e2ee-compartida".to_string()),
            auto_sync_enabled: false,
            sync_interval_secs: 60,
            p2p_port: 47219,
            live_session_sync_enabled: false,
            live_sync_apply_blocker: true,
            live_sync_mute_remote_audio: true,
        })
        .await
        .unwrap();
    pc_coord
        .pair_http_server(PairSyncServerCommand {
            server_url: server_url.clone(),
            fallback_server_url: None,
            pairing_secret: Some("secret-umbrel".to_string()),
            device_name: Some("PC Casa".to_string()),
        })
        .await
        .unwrap();

    laptop_coord
        .save_config(SaveSyncConfigCommand {
            device_name: "Portátil".to_string(),
            mode: SyncTransportKind::HttpServer,
            folder_path: None,
            server_url: Some(server_url.clone()),
            fallback_server_url: None,
            e2ee_enabled: true,
            e2ee_passphrase: Some("clave-e2ee-compartida".to_string()),
            auto_sync_enabled: false,
            sync_interval_secs: 60,
            p2p_port: 47219,
            live_session_sync_enabled: false,
            live_sync_apply_blocker: true,
            live_sync_mute_remote_audio: true,
        })
        .await
        .unwrap();
    laptop_coord
        .pair_http_server(PairSyncServerCommand {
            server_url,
            fallback_server_url: None,
            pairing_secret: Some("secret-umbrel".to_string()),
            device_name: Some("Portátil".to_string()),
        })
        .await
        .unwrap();

    // PC crea categoría y tarea
    let cat_id = CategoryId(Uuid::now_v7());
    let cat = Category::new(cat_id, "Umbrel Sync", "#DF4848", 25, 0, 1_000).unwrap();
    CategoryRepository::upsert(&*pc_storage, &cat)
        .await
        .unwrap();

    let task = Task {
        id: TaskId(Uuid::now_v7()),
        title: "Sincronización Secreta".to_string(),
        description: String::new(),
        category_id: Some(cat_id),
        status: TaskStatus::Todo,
        priority: TaskPriority::High,
        estimated_mins: Some(30),
        due_at_ms: None,
        pinned_for_date: None,
        recurrence_rule: None,
        source_plan_id: None,
        external_key: None,
        sort_order: 0,
        completed_at_ms: None,
        created_at_ms: 1_000,
        updated_at_ms: 1_200,
        deleted_at_ms: None,
    };
    TaskRepository::upsert(&*pc_storage, &task).await.unwrap();

    let push_rep = pc_coord.sync_now().await.unwrap();
    assert!(push_rep.bootstrapped);
    assert_eq!(push_rep.pushed_ops, 2);

    // El servidor guarda el lote cifrado E2EE (cero texto plano)
    let row = sqlx::query("SELECT envelope_json FROM envelopes LIMIT 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    let stored_json: String = row.get("envelope_json");
    assert!(!stored_json.contains("Sincronización Secreta"));
    assert!(stored_json.contains("xchacha20_poly1305_argon2id"));

    // Portátil descarga y descifra
    let pull_rep = laptop_coord.sync_now().await.unwrap();
    assert_eq!(pull_rep.applied, 2);
    let laptop_tasks = TaskRepository::list_all(&*laptop_storage).await.unwrap();
    assert_eq!(laptop_tasks[0].title, "Sincronización Secreta");

    // Portátil edita la tarea y sube; PC converge
    let mut edited = laptop_tasks[0].clone();
    edited.title = "Convergencia HTTP E2EE OK".to_string();
    edited.updated_at_ms = 5_000;
    TaskRepository::upsert(&*laptop_storage, &edited)
        .await
        .unwrap();

    let laptop_push = laptop_coord.sync_now().await.unwrap();
    assert_eq!(laptop_push.pushed_ops, 1);

    let pc_pull = pc_coord.sync_now().await.unwrap();
    assert_eq!(pc_pull.applied, 1);
    assert_eq!(
        TaskRepository::list_all(&*pc_storage).await.unwrap()[0].title,
        "Convergencia HTTP E2EE OK"
    );
}

#[tokio::test]
async fn pair_and_sync_errors_persist_last_error_and_switch_mode() {
    let dir = tempfile::tempdir().unwrap();
    let server_db = dir.path().join("server.db");
    let pool = init_db(&server_db.to_string_lossy()).await.unwrap();
    let app = build_router(SyncServerState {
        pool,
        pairing_secret: Some("secret-umbrel".to_string()),
    });

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let server_url = format!("http://{addr}");

    let storage = Arc::new(SqliteStorage::connect_in_memory().await.unwrap());
    let coord = SyncCoordinator::new(
        storage,
        Arc::new(InMemorySecretStore::default()),
        Arc::new(FixedClock(20_000)),
    );

    // Partimos de modo Folder y sin emparejar
    coord
        .save_config(SaveSyncConfigCommand {
            device_name: "Debian".to_string(),
            mode: SyncTransportKind::Folder,
            folder_path: Some("/tmp/sync".to_string()),
            server_url: Some(server_url.clone()),
            fallback_server_url: None,
            e2ee_enabled: false,
            e2ee_passphrase: None,
            auto_sync_enabled: false,
            sync_interval_secs: 60,
            p2p_port: 47219,
            live_session_sync_enabled: false,
            live_sync_apply_blocker: true,
            live_sync_mute_remote_audio: true,
        })
        .await
        .unwrap();

    // 1. Emparejar con secreto incorrecto devuelve mensaje limpio y lo guarda en last_error
    let err = coord
        .pair_http_server(PairSyncServerCommand {
            server_url: server_url.clone(),
            fallback_server_url: None,
            pairing_secret: Some("incorrecto".to_string()),
            device_name: Some("Debian".to_string()),
        })
        .await
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("Secreto de emparejamiento incorrecto"),
        "unexpected error: {err}"
    );
    let status_after_fail = coord.status().await.unwrap();
    assert_eq!(status_after_fail.last_error.as_deref(), Some(err.as_str()));

    // 2. Emparejar con https:// contra servidor HTTP plano incluye sugerencia clara
    let https_err = coord
        .pair_http_server(PairSyncServerCommand {
            server_url: format!("https://{addr}"),
            fallback_server_url: None,
            pairing_secret: Some("secret-umbrel".to_string()),
            device_name: Some("Debian".to_string()),
        })
        .await
        .unwrap_err()
        .to_string();
    assert!(
        https_err.contains("HTTP plano") && https_err.contains("http://"),
        "missing https hint in: {https_err}"
    );

    // 3. Emparejar con secreto correcto cambia el modo de Folder a HttpServer y limpia last_error
    let paired_status = coord
        .pair_http_server(PairSyncServerCommand {
            server_url: server_url.clone(),
            fallback_server_url: None,
            pairing_secret: Some("secret-umbrel".to_string()),
            device_name: Some("Debian".to_string()),
        })
        .await
        .unwrap();
    assert_eq!(paired_status.mode, SyncTransportKind::HttpServer);
    assert!(paired_status.has_server_token);
    assert!(paired_status.last_error.is_none());

    // 4. sync_now() en modo HttpServer sin token persiste last_error
    let storage2 = Arc::new(SqliteStorage::connect_in_memory().await.unwrap());
    let coord2 = SyncCoordinator::new(
        storage2,
        Arc::new(InMemorySecretStore::default()),
        Arc::new(FixedClock(25_000)),
    );
    coord2
        .save_config(SaveSyncConfigCommand {
            device_name: "Debian 2".to_string(),
            mode: SyncTransportKind::HttpServer,
            folder_path: None,
            server_url: Some(server_url),
            fallback_server_url: None,
            e2ee_enabled: false,
            e2ee_passphrase: None,
            auto_sync_enabled: false,
            sync_interval_secs: 60,
            p2p_port: 47219,
            live_session_sync_enabled: false,
            live_sync_apply_blocker: true,
            live_sync_mute_remote_audio: true,
        })
        .await
        .unwrap();
    let missing_tok_err = coord2.sync_now().await.unwrap_err().to_string();
    assert!(missing_tok_err.contains("falta emparejar"));
    let st2 = coord2.status().await.unwrap();
    assert_eq!(
        st2.last_error.as_deref(),
        Some("falta emparejar este dispositivo con el servidor de sync")
    );
}

#[tokio::test]
async fn http_sync_falls_back_to_secondary_url_preserving_cursors() {
    let dir = tempfile::tempdir().unwrap();
    let server_db = dir.path().join("server.db");
    let pool = init_db(&server_db.to_string_lossy()).await.unwrap();
    let app = build_router(SyncServerState {
        pool,
        pairing_secret: Some("secret-umbrel".to_string()),
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let live_url = format!("http://{addr}");
    let dead_primary = "http://127.0.0.1:1".to_string();

    let pc_storage = Arc::new(SqliteStorage::connect_in_memory().await.unwrap());
    let laptop_storage = Arc::new(SqliteStorage::connect_in_memory().await.unwrap());

    let pc_coord = SyncCoordinator::new(
        pc_storage.clone(),
        Arc::new(InMemorySecretStore::default()),
        Arc::new(FixedClock(30_000)),
    );
    let laptop_coord = SyncCoordinator::new(
        laptop_storage.clone(),
        Arc::new(InMemorySecretStore::default()),
        Arc::new(FixedClock(31_000)),
    );

    pc_coord
        .pair_http_server(PairSyncServerCommand {
            server_url: live_url.clone(),
            fallback_server_url: None,
            pairing_secret: Some("secret-umbrel".to_string()),
            device_name: Some("PC".to_string()),
        })
        .await
        .unwrap();

    let cat_id = CategoryId(Uuid::now_v7());
    let cat = Category::new(cat_id, "Fallback Cat", "#3DA68A", 25, 0, 1_000).unwrap();
    CategoryRepository::upsert(&*pc_storage, &cat)
        .await
        .unwrap();
    pc_coord.sync_now().await.unwrap();

    laptop_coord
        .save_config(SaveSyncConfigCommand {
            device_name: "Portátil".to_string(),
            mode: SyncTransportKind::HttpServer,
            folder_path: None,
            server_url: Some(dead_primary.clone()),
            fallback_server_url: Some(live_url.clone()),
            e2ee_enabled: false,
            e2ee_passphrase: None,
            auto_sync_enabled: false,
            sync_interval_secs: 60,
            p2p_port: 47219,
            live_session_sync_enabled: false,
            live_sync_apply_blocker: true,
            live_sync_mute_remote_audio: true,
        })
        .await
        .unwrap();

    let paired = laptop_coord
        .pair_http_server(PairSyncServerCommand {
            server_url: dead_primary.clone(),
            fallback_server_url: Some(live_url.clone()),
            pairing_secret: Some("secret-umbrel".to_string()),
            device_name: Some("Portátil".to_string()),
        })
        .await
        .unwrap();
    assert_eq!(paired.server_url.as_deref(), Some(dead_primary.as_str()));
    assert_eq!(
        paired.fallback_server_url.as_deref(),
        Some(live_url.as_str())
    );

    let first_rep = laptop_coord.sync_now().await.unwrap();
    assert_eq!(first_rep.applied, 1);

    // Segunda ejecución no vuelve a aplicar ni hacer bootstrap aunque use el fallback
    let second_rep = laptop_coord.sync_now().await.unwrap();
    assert!(!second_rep.bootstrapped);
    assert_eq!(second_rep.applied, 0);
}
