use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use pomodorum_calendar::InMemorySecretStore;
use pomodorum_domain::{
    Category, CategoryId, CategoryRepository, Clock, Task, TaskId, TaskPriority, TaskRepository,
    TaskStatus,
};
use pomodorum_storage::SqliteStorage;
use pomodorum_sync_client::{SaveSyncConfigCommand, SyncCoordinator};
use pomodorum_sync_protocol::{P2pPairCode, SyncTransportKind};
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
async fn p2p_bidirectional_e2ee_exchange_converges_in_single_sync() {
    let pc_storage = Arc::new(SqliteStorage::connect_in_memory().await.unwrap());
    let mobile_storage = Arc::new(SqliteStorage::connect_in_memory().await.unwrap());

    let pc_coord = SyncCoordinator::new(
        pc_storage.clone(),
        Arc::new(InMemorySecretStore::default()),
        Arc::new(FixedClock(20_000)),
    );
    let mobile_coord = SyncCoordinator::new(
        mobile_storage.clone(),
        Arc::new(InMemorySecretStore::default()),
        Arc::new(FixedClock(21_000)),
    );

    pc_coord
        .save_config(SaveSyncConfigCommand {
            device_name: "PC Casa".to_string(),
            mode: SyncTransportKind::P2p,
            folder_path: None,
            server_url: None,
            fallback_server_url: None,
            e2ee_enabled: true,
            e2ee_passphrase: Some("clave-p2p-segura".to_string()),
            auto_sync_enabled: false,
            sync_interval_secs: 60,
            p2p_port: 0,
            live_session_sync_enabled: false,
            live_sync_apply_blocker: true,
            live_sync_mute_remote_audio: true,
        })
        .await
        .unwrap();

    mobile_coord
        .save_config(SaveSyncConfigCommand {
            device_name: "Móvil".to_string(),
            mode: SyncTransportKind::P2p,
            folder_path: None,
            server_url: None,
            fallback_server_url: None,
            e2ee_enabled: true,
            e2ee_passphrase: Some("clave-p2p-segura".to_string()),
            auto_sync_enabled: false,
            sync_interval_secs: 60,
            p2p_port: 0,
            live_session_sync_enabled: false,
            live_sync_apply_blocker: true,
            live_sync_mute_remote_audio: true,
        })
        .await
        .unwrap();

    let pc_applied_hits = Arc::new(AtomicUsize::new(0));
    let pc_hits_clone = pc_applied_hits.clone();
    pc_coord
        .ensure_p2p_listener(
            Some("127.0.0.1:0"),
            false,
            Arc::new(move || {
                pc_hits_clone.fetch_add(1, Ordering::SeqCst);
            }),
        )
        .await
        .unwrap();

    let pair_info = pc_coord
        .generate_p2p_pair_code(Some("127.0.0.1".to_string()), Arc::new(|| {}))
        .await
        .unwrap();

    let mobile_status = mobile_coord.pair_p2p_peer(&pair_info.uri).await.unwrap();
    assert_eq!(mobile_status.paired_peers.len(), 1);

    // PC crea una categoría y Móvil crea otra tarea distinta offline
    let cat = Category::new(
        CategoryId(Uuid::now_v7()),
        "Desde PC P2P",
        "#DF4848",
        25,
        0,
        1_000,
    )
    .unwrap();
    CategoryRepository::upsert(&*pc_storage, &cat)
        .await
        .unwrap();

    let mobile_task = Task {
        id: TaskId(Uuid::now_v7()),
        title: "Desde Móvil P2P".to_string(),
        description: String::new(),
        category_id: None,
        status: TaskStatus::Todo,
        priority: TaskPriority::Medium,
        estimated_mins: Some(20),
        due_at_ms: None,
        pinned_for_date: None,
        recurrence_rule: None,
        source_plan_id: None,
        external_key: None,
        sort_order: 0,
        completed_at_ms: None,
        created_at_ms: 1_500,
        updated_at_ms: 1_500,
        deleted_at_ms: None,
    };
    TaskRepository::upsert(&*mobile_storage, &mobile_task)
        .await
        .unwrap();

    // Un único sync_now() en Móvil envía su tarea al PC y recibe la categoría del PC
    let report = mobile_coord.sync_now().await.unwrap();
    assert_eq!(report.pushed_ops, 1);
    assert_eq!(report.applied, 1);
    assert_eq!(pc_applied_hits.load(Ordering::SeqCst), 1);

    let pc_tasks = TaskRepository::list_all(&*pc_storage).await.unwrap();
    assert_eq!(pc_tasks.len(), 1);
    assert_eq!(pc_tasks[0].title, "Desde Móvil P2P");

    let mobile_cats = CategoryRepository::list_active(&*mobile_storage)
        .await
        .unwrap();
    assert_eq!(mobile_cats.len(), 1);
    assert_eq!(mobile_cats[0].name, "Desde PC P2P");

    // Registro recíproco (#19): el equipo generador del código (PC) ahora conoce al Móvil
    // y puede iniciar sync_now() directamente sin tener que pegar un segundo código.
    let pc_status = pc_coord.status().await.unwrap();
    assert_eq!(pc_status.paired_peers.len(), 1);
    assert_eq!(pc_status.paired_peers[0].name, "Móvil");

    let second_cat = Category::new(
        CategoryId(Uuid::now_v7()),
        "Iniciado desde PC generador",
        "#10B981",
        30,
        1,
        2_000,
    )
    .unwrap();
    CategoryRepository::upsert(&*pc_storage, &second_cat)
        .await
        .unwrap();

    let pc_report = pc_coord.sync_now().await.unwrap();
    assert!(pc_report.pushed_ops >= 1);

    let mobile_cats_after = CategoryRepository::list_active(&*mobile_storage)
        .await
        .unwrap();
    assert!(mobile_cats_after
        .iter()
        .any(|c| c.name == "Iniciado desde PC generador"));
}

#[tokio::test]
async fn p2p_rejects_unauthorized_token_and_removes_peer() {
    let pc_storage = Arc::new(SqliteStorage::connect_in_memory().await.unwrap());
    let rogue_storage = Arc::new(SqliteStorage::connect_in_memory().await.unwrap());

    let pc_coord = SyncCoordinator::new(
        pc_storage,
        Arc::new(InMemorySecretStore::default()),
        Arc::new(FixedClock(20_000)),
    );
    let rogue_coord = SyncCoordinator::new(
        rogue_storage,
        Arc::new(InMemorySecretStore::default()),
        Arc::new(FixedClock(21_000)),
    );

    rogue_coord
        .save_config(SaveSyncConfigCommand {
            device_name: "Intruder".to_string(),
            mode: SyncTransportKind::P2p,
            folder_path: None,
            server_url: None,
            fallback_server_url: None,
            e2ee_enabled: false,
            e2ee_passphrase: None,
            auto_sync_enabled: false,
            sync_interval_secs: 60,
            p2p_port: 0,
            live_session_sync_enabled: false,
            live_sync_apply_blocker: true,
            live_sync_mute_remote_audio: true,
        })
        .await
        .unwrap();

    let port = pc_coord
        .ensure_p2p_listener(Some("127.0.0.1:0"), false, Arc::new(|| {}))
        .await
        .unwrap();
    let pc_status = pc_coord.status().await.unwrap();

    let forged_uri = P2pPairCode {
        device_id: pc_status.device_id,
        device_name: "PC".to_string(),
        host: "127.0.0.1".to_string(),
        port,
        auth_token: "forged-bad-token".to_string(),
        e2ee_enabled: false,
    }
    .encode_uri()
    .unwrap();

    rogue_coord.pair_p2p_peer(&forged_uri).await.unwrap();
    let err = rogue_coord.sync_now().await.unwrap_err();
    assert!(err.to_string().contains("401"));

    let after_rm = rogue_coord
        .remove_p2p_peer(pc_status.device_id)
        .await
        .unwrap();
    assert!(after_rm.paired_peers.is_empty());
}
