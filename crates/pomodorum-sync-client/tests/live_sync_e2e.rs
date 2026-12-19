use std::sync::Arc;
use std::time::Duration;

use pomodorum_calendar::InMemorySecretStore;
use pomodorum_domain::{Clock, RemoteLivePhase, RemoteLiveSnapshot, SessionId};
use pomodorum_storage::SqliteStorage;
use pomodorum_sync_client::{
    create_live_sync_handle, derive_remote_snapshot, spawn_live_sync_loop, LiveSessionPhase,
    LiveSyncConnectionState, LocalLiveState, PairSyncServerCommand, SaveSyncConfigCommand,
    SyncCoordinator, SyncTransportKind,
};
use pomodorum_sync_protocol::{
    encrypt_live_details, LiveBreakKind, LiveSessionDetails, LiveSessionServerResponse,
    LiveSessionState,
};
use pomodorum_sync_server::{build_router, init_db, SyncServerState};
use tokio::sync::{mpsc, Mutex};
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

#[test]
fn derive_remote_snapshot_compensates_clock_skew_overflow_and_missing_passphrase() {
    let sid = Uuid::now_v7();
    let dev = Uuid::now_v7();
    let encrypted = encrypt_live_details(
        &LiveSessionDetails {
            intention: "Secreto".to_string(),
            category_id: None,
            task_id: None,
        },
        "mi-clave",
    )
    .unwrap();

    // 1. Focusing con 5 min transcurridos en servidor -> 20 min restantes
    let resp = LiveSessionServerResponse {
        server_time_ms: 1_300_000,
        state: LiveSessionState {
            revision: 2,
            session_id: Some(sid),
            phase: LiveSessionPhase::Focusing,
            break_kind: Some(LiveBreakKind::Short),
            planned_duration_ms: 1_500_000,
            remaining_at_anchor_ms: 1_500_000,
            overtime_at_anchor_ms: 0,
            paused_total_ms: 0,
            anchor_server_ms: 1_000_000,
            owner_device_id: dev,
            owner_device_name: "PC Casa".to_string(),
            updated_by_device_id: dev,
            details: Some(encrypted.clone()),
        },
    };
    let with_pass = derive_remote_snapshot(&resp, Some("mi-clave"), false);
    assert_eq!(with_pass.phase, RemoteLivePhase::Focusing);
    assert_eq!(with_pass.remaining_ms, 1_200_000);
    assert_eq!(with_pass.intention, "Secreto");

    let without_pass = derive_remote_snapshot(&resp, None, false);
    assert_eq!(without_pass.intention, "Sesión en vivo cifrada");

    // 2. Si ya venció el remaining_at_anchor_ms, deriva FocusOverflow con overtime exacto
    let overflow_resp = LiveSessionServerResponse {
        server_time_ms: 2_545_000,
        ..resp
    };
    let overflow = derive_remote_snapshot(&overflow_resp, Some("mi-clave"), false);
    assert_eq!(overflow.phase, RemoteLivePhase::FocusOverflow);
    assert_eq!(overflow.overtime_ms, 45_000);
}

#[tokio::test]
async fn live_sync_e2e_sse_propagates_focus_pause_and_idle_between_two_devices() {
    let dir = tempfile::tempdir().unwrap();
    let server_db = dir.path().join("server.db");
    let pool = init_db(&server_db.to_string_lossy()).await.unwrap();
    let app = build_router(SyncServerState {
        pool,
        pairing_secret: Some("secret-live".to_string()),
    });

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let server_url = format!("http://{addr}");

    let clock = Arc::new(FixedClock(1_734_260_000_000));

    let dev_a_storage = Arc::new(SqliteStorage::connect_in_memory().await.unwrap());
    let dev_a = Arc::new(SyncCoordinator::new(
        dev_a_storage,
        Arc::new(InMemorySecretStore::default()),
        clock.clone(),
    ));
    let dev_b_storage = Arc::new(SqliteStorage::connect_in_memory().await.unwrap());
    let dev_b = Arc::new(SyncCoordinator::new(
        dev_b_storage,
        Arc::new(InMemorySecretStore::default()),
        clock,
    ));

    for (dev, name) in [(&dev_a, "PC Casa"), (&dev_b, "Portátil")] {
        dev.pair_http_server(PairSyncServerCommand {
            server_url: server_url.clone(),
            fallback_server_url: None,
            pairing_secret: Some("secret-live".to_string()),
            device_name: Some(name.to_string()),
        })
        .await
        .unwrap();
        dev.save_config(SaveSyncConfigCommand {
            device_name: name.to_string(),
            mode: SyncTransportKind::HttpServer,
            folder_path: None,
            server_url: Some(server_url.clone()),
            fallback_server_url: None,
            e2ee_enabled: true,
            e2ee_passphrase: Some("e2ee-live-pass".to_string()),
            auto_sync_enabled: true,
            sync_interval_secs: 60,
            p2p_port: 47219,
            live_session_sync_enabled: true,
            live_sync_apply_blocker: true,
            live_sync_mute_remote_audio: true,
        })
        .await
        .unwrap();
    }

    let (handle_a, ch_a) = create_live_sync_handle();
    let (handle_b, ch_b) = create_live_sync_handle();
    let (tx_a, rx_a) = mpsc::channel::<LocalLiveState>(16);
    let (tx_b, rx_b) = mpsc::channel::<LocalLiveState>(16);

    let received_by_a: Arc<Mutex<Vec<RemoteLiveSnapshot>>> = Arc::new(Mutex::new(Vec::new()));
    let received_by_b: Arc<Mutex<Vec<RemoteLiveSnapshot>>> = Arc::new(Mutex::new(Vec::new()));
    let rec_a_clone = Arc::clone(&received_by_a);
    let rec_b_clone = Arc::clone(&received_by_b);

    let idle_fn: Arc<
        dyn Fn() -> pomodorum_domain::BoxFuture<'static, LocalLiveState> + Send + Sync,
    > = Arc::new(|| {
        Box::pin(async {
            LocalLiveState {
                session_id: None,
                phase: LiveSessionPhase::Idle,
                break_kind: None,
                planned_duration_ms: 0,
                remaining_ms: 0,
                overtime_ms: 0,
                paused_total_ms: 0,
                category_id: None,
                task_id: None,
                intention: String::new(),
            }
        }) as pomodorum_domain::BoxFuture<'static, LocalLiveState>
    });

    let _loop_a = spawn_live_sync_loop(
        Arc::clone(&dev_a),
        ch_a,
        rx_a,
        Arc::clone(&idle_fn),
        Arc::new(move |snap, _, _| {
            let list = Arc::clone(&rec_a_clone);
            Box::pin(async move {
                list.lock().await.push(snap);
                Ok(())
            })
        }),
        Arc::new(|| {}),
    );

    let _loop_b = spawn_live_sync_loop(
        Arc::clone(&dev_b),
        ch_b,
        rx_b,
        idle_fn,
        Arc::new(move |snap, _, _| {
            let list = Arc::clone(&rec_b_clone);
            Box::pin(async move {
                list.lock().await.push(snap);
                Ok(())
            })
        }),
        Arc::new(|| {}),
    );

    // Esperar a que ambos streams SSE conecten y reciban el estado inicial (Idle)
    for _ in 0..400 {
        let a_ready = handle_a.status().state == LiveSyncConnectionState::Connected
            && !received_by_a.lock().await.is_empty();
        let b_ready = handle_b.status().state == LiveSyncConnectionState::Connected
            && !received_by_b.lock().await.is_empty();
        if a_ready && b_ready {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(
        handle_a.status().state,
        LiveSyncConnectionState::Connected,
        "handle_a not connected: a={:?}, b={:?}",
        handle_a.status(),
        handle_b.status()
    );
    assert_eq!(
        handle_b.status().state,
        LiveSyncConnectionState::Connected,
        "handle_b not connected: a={:?}, b={:?}",
        handle_a.status(),
        handle_b.status()
    );
    received_by_a.lock().await.clear();
    received_by_b.lock().await.clear();

    // PC Casa inicia Focus
    let s1 = SessionId(Uuid::now_v7());
    tx_a.send(LocalLiveState {
        session_id: Some(s1),
        phase: LiveSessionPhase::Focusing,
        break_kind: None,
        planned_duration_ms: 1_500_000,
        remaining_ms: 1_500_000,
        overtime_ms: 0,
        paused_total_ms: 0,
        category_id: None,
        task_id: None,
        intention: "Implementar Fase 6E".to_string(),
    })
    .await
    .unwrap();

    // Portátil debe recibir Focusing por SSE y PC Casa NO debe recibir eco
    for _ in 0..200 {
        if !received_by_b.lock().await.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let b_events = received_by_b.lock().await.clone();
    assert_eq!(
        b_events.len(),
        1,
        "expected 1 Focusing event on dev_b, status a={:?}, b={:?}",
        handle_a.status(),
        handle_b.status()
    );
    assert_eq!(b_events[0].phase, RemoteLivePhase::Focusing);
    assert_eq!(b_events[0].session_id, Some(s1));
    assert_eq!(b_events[0].intention, "Implementar Fase 6E");
    assert!(received_by_a.lock().await.is_empty());

    // Portátil pausa la sesión -> PC Casa recibe Paused
    tx_b.send(LocalLiveState {
        session_id: Some(s1),
        phase: LiveSessionPhase::Paused,
        break_kind: None,
        planned_duration_ms: 1_500_000,
        remaining_ms: 1_200_000,
        overtime_ms: 0,
        paused_total_ms: 0,
        category_id: None,
        task_id: None,
        intention: "Implementar Fase 6E".to_string(),
    })
    .await
    .unwrap();

    for _ in 0..200 {
        if !received_by_a.lock().await.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let a_events = received_by_a.lock().await.clone();
    assert_eq!(
        a_events.len(),
        1,
        "expected 1 Paused event on dev_a, status a={:?}, b={:?}",
        handle_a.status(),
        handle_b.status()
    );
    assert_eq!(a_events[0].phase, RemoteLivePhase::Paused);
    assert_eq!(a_events[0].remaining_ms, 1_200_000);

    drop(handle_a);
    drop(handle_b);
}
