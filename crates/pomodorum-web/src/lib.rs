//! # `pomodorum-web`
//!
//! Servidor web self-hosted (Axum + SSE) para **Pomodorum**.
//! Envuelve `AppService`, `SqliteStorage` y `pomodorum-sync-client` sin contaminar
//! `pomodorum-domain`, `pomodorum-app` ni `src-tauri` (**RNF-11**).

pub mod config;
pub mod error;
pub mod events;
pub mod platform;
pub mod rpc;
pub mod static_files;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::DefaultBodyLimit;
use axum::http::{header, HeaderValue, Request};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use pomodorum_app::{
    spawn_calendar_sync_loop, spawn_daily_backup_loop, spawn_event_reminder_loop, spawn_tick_loop,
    AppService, TimerPhase, TimerSnapshot,
};
use pomodorum_calendar::{HttpCalendarConnector, LocalFileSecretStore};
use pomodorum_domain::Clock;
use pomodorum_mcp::{LiveBridgeHandle, McpActivityEntry};
use pomodorum_platform::{HttpWebhookDispatcher, SystemClock, UuidV7Generator};
use pomodorum_storage::SqliteStorage;
use pomodorum_sync_client::{
    create_live_sync_handle, derive_remote_snapshot, spawn_live_sync_loop,
    spawn_sync_loop_with_trigger, LiveSessionClient, LiveSessionPhase, LiveSyncHandle,
    LiveSyncWorkerChannels, LocalLiveState, PairSyncServerCommand, SaveSyncConfigCommand,
    SyncCoordinator, SyncTransportKind,
};
use serde::Serialize;
use tokio::sync::{broadcast, Notify};

pub use config::WebConfig;
pub use events::{LiveSyncConflictPayload, WebEvent};
pub use platform::WebPlatformAdapter;

const MAX_HTTP_BODY_BYTES: usize = 16 * 1024 * 1024;
const WAL_CHECKPOINT_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

/// Estado compartido del servidor HTTP/SSE de `pomodorum-web`.
pub struct WebAppState {
    pub config: WebConfig,
    pub service: Arc<AppService>,
    pub storage: Arc<SqliteStorage>,
    pub sync_coordinator: Arc<SyncCoordinator>,
    pub live_handle: LiveSyncHandle,
    pub events_tx: broadcast::Sender<WebEvent>,
    pub mcp_bridge: Mutex<Option<LiveBridgeHandle>>,
    pub http_mcp_activity: Mutex<VecDeque<McpActivityEntry>>,
}

impl WebAppState {
    /// Construye el estado de aplicación reutilizable (útil tanto en `main` como en tests).
    pub fn new(
        config: WebConfig,
        service: Arc<AppService>,
        storage: Arc<SqliteStorage>,
        sync_coordinator: Arc<SyncCoordinator>,
        live_handle: LiveSyncHandle,
    ) -> Self {
        let (events_tx, _) = broadcast::channel(128);
        Self {
            config,
            service,
            storage,
            sync_coordinator,
            live_handle,
            events_tx,
            mcp_bridge: Mutex::new(None),
            http_mcp_activity: Mutex::new(VecDeque::with_capacity(16)),
        }
    }
}

/// Construye `AppService`, `SyncCoordinator` y `LiveSyncHandle` sobre un `SqliteStorage` dado.
pub fn build_services(
    storage: Arc<SqliteStorage>,
    config: &WebConfig,
) -> (
    Arc<AppService>,
    Arc<SyncCoordinator>,
    LiveSyncHandle,
    LiveSyncWorkerChannels,
) {
    let clock: Arc<dyn Clock> = Arc::new(SystemClock::new());
    let platform = Arc::new(WebPlatformAdapter);

    let service = Arc::new(
        AppService::new(
            Arc::clone(&clock),
            Arc::new(UuidV7Generator),
            Arc::clone(&storage) as _,
            Arc::clone(&storage) as _,
            Arc::clone(&storage) as _,
            Arc::clone(&storage) as _,
            Arc::clone(&storage) as _,
            platform,
        )
        .with_calendar(
            Arc::clone(&storage) as _,
            Arc::new(HttpCalendarConnector::new()),
            Arc::new(LocalFileSecretStore::new(
                config.data_dir.join("calendar_secrets.json"),
            )),
        )
        .with_tasks(Arc::clone(&storage) as _)
        .with_agenda(Arc::clone(&storage) as _)
        .with_plan_imports(Arc::clone(&storage) as _)
        .with_backups(
            Arc::clone(&storage) as _,
            config
                .data_dir
                .join("backups")
                .to_string_lossy()
                .to_string(),
        )
        .with_webhooks(
            Arc::clone(&storage) as _,
            Arc::new(HttpWebhookDispatcher::new()),
        ),
    );

    let sync_coordinator = Arc::new(SyncCoordinator::new(
        storage,
        Arc::new(LocalFileSecretStore::new(
            config.data_dir.join("sync_secrets.json"),
        )),
        clock,
    ));
    let (live_handle, live_channels) = create_live_sync_handle();

    (service, sync_coordinator, live_handle, live_channels)
}

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    service: &'static str,
    version: &'static str,
}

#[derive(Serialize)]
struct PublicConfigResponse {
    runtime: &'static str,
    version: &'static str,
    releases_url: String,
    extension_url: String,
    mcp_configured: bool,
    sync_configured: bool,
}

async fn health_handler() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        service: "pomodorum-web",
        version: env!("CARGO_PKG_VERSION"),
    })
}

async fn public_config_handler(
    axum::extract::State(state): axum::extract::State<Arc<WebAppState>>,
) -> Json<PublicConfigResponse> {
    Json(PublicConfigResponse {
        runtime: "web",
        version: env!("CARGO_PKG_VERSION"),
        releases_url: state.config.releases_url.clone(),
        extension_url: state.config.extension_url.clone(),
        mcp_configured: state.config.mcp_bridge_token.is_some(),
        sync_configured: state.config.sync_server_url.is_some(),
    })
}

async fn security_headers_middleware(req: Request<axum::body::Body>, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    resp
}

/// Construye el `Router` Axum de `pomodorum-web`.
pub fn build_router(state: Arc<WebAppState>) -> Router {
    Router::new()
        .route("/api/v1/health", get(health_handler))
        .route("/api/v1/config", get(public_config_handler))
        .route(
            "/api/v1/downloads",
            get(static_files::downloads_json_handler),
        )
        .route("/api/v1/events", get(events::events_stream_handler))
        .route(
            "/api/v1/invoke/{command}",
            post(rpc::invoke_command_handler),
        )
        .route(
            "/api/v1/internal/mcp/call",
            post(rpc::internal_mcp_call_handler),
        )
        .route("/downloads", get(static_files::downloads_page_handler))
        .fallback(static_files::spa_fallback_handler)
        .layer(DefaultBodyLimit::max(MAX_HTTP_BODY_BYTES))
        .layer(middleware::from_fn(security_headers_middleware))
        .with_state(state)
}

/// Aplica de forma idempotente la configuración inicial de sync/E2EE desde variables de entorno.
pub async fn bootstrap_sync_from_env(sync_coordinator: &SyncCoordinator, config: &WebConfig) {
    let Ok(current) = sync_coordinator.status().await else {
        return;
    };

    let needs_initial_url = current.server_url.is_none() && config.sync_server_url.is_some();
    let needs_initial_e2ee = !current.has_e2ee_passphrase && config.e2ee_passphrase.is_some();

    if needs_initial_url || needs_initial_e2ee {
        let target_mode = if config.sync_server_url.is_some() || current.server_url.is_some() {
            SyncTransportKind::HttpServer
        } else {
            current.mode
        };
        let cmd = SaveSyncConfigCommand {
            device_name: if current.device_name.trim().is_empty() {
                config.device_name.clone()
            } else {
                current.device_name.clone()
            },
            mode: target_mode,
            folder_path: current.folder_path.clone(),
            server_url: current
                .server_url
                .clone()
                .or_else(|| config.sync_server_url.clone()),
            fallback_server_url: current.fallback_server_url.clone(),
            e2ee_enabled: current.e2ee_enabled || config.e2ee_passphrase.is_some(),
            e2ee_passphrase: config.e2ee_passphrase.clone(),
            auto_sync_enabled: true,
            sync_interval_secs: current.sync_interval_secs.max(15),
            p2p_port: current.p2p_port,
            live_session_sync_enabled: current.live_session_sync_enabled
                || config.sync_server_url.is_some(),
            live_sync_apply_blocker: current.live_sync_apply_blocker,
            live_sync_mute_remote_audio: current.live_sync_mute_remote_audio,
        };
        if let Err(err) = sync_coordinator.save_config(cmd).await {
            tracing::warn!(
                ?err,
                "no se pudo aplicar configuración inicial de sync desde env"
            );
        }
    }

    if let Some(server_url) = config.sync_server_url.as_deref() {
        let status_after = sync_coordinator.status().await.ok();
        let has_token = status_after.as_ref().is_some_and(|s| s.has_server_token);
        if !has_token {
            let pair_cmd = PairSyncServerCommand {
                server_url: server_url.to_string(),
                fallback_server_url: None,
                pairing_secret: config.sync_pairing_secret.clone(),
                device_name: Some(config.device_name.clone()),
            };
            if let Err(err) = sync_coordinator.pair_http_server(pair_cmd).await {
                tracing::warn!(
                    ?err,
                    "no se pudo emparejar automáticamente con sync-server al arrancar (se reintentará desde UI)"
                );
            }
        }
    }
}

/// Restaura sesión en vivo si existe o ejecuta `recover_after_crash`.
pub async fn recover_initial_state(state: &WebAppState) {
    let mut live_restored = false;
    if let Ok(Some(ctx)) = state.sync_coordinator.live_sync_context().await {
        if ctx.mode == SyncTransportKind::HttpServer && ctx.live_session_sync_enabled {
            if let (Some(p_url), Some(tok)) = (ctx.server_url.as_deref(), ctx.http_token.as_deref())
            {
                let fetch_res = tokio::time::timeout(
                    Duration::from_secs(3),
                    LiveSessionClient::fetch_state(p_url, ctx.fallback_server_url.as_deref(), tok),
                )
                .await;
                if let Ok(Ok(resp)) = fetch_res {
                    state.live_handle.set_initial_revision(resp.state.revision);
                    if resp.state.phase != LiveSessionPhase::Idle {
                        let remote = derive_remote_snapshot(&resp, ctx.passphrase.as_deref(), true);
                        if state
                            .service
                            .apply_remote_live_snapshot(
                                remote,
                                ctx.live_sync_apply_blocker,
                                ctx.live_sync_mute_remote_audio,
                            )
                            .await
                            .is_ok()
                        {
                            live_restored = true;
                        }
                    }
                }
            }
        }
    }

    if !live_restored {
        if let Err(err) = state.service.recover_after_crash().await {
            tracing::warn!(?err, "error en crash recovery al iniciar pomodorum-web");
        }
    }
}

/// Inicia los bucles de fondo (tick, calendarios, avisos, sync, live sync, MCP local, WAL checkpoint).
pub async fn spawn_background_tasks(
    state: Arc<WebAppState>,
    live_channels: LiveSyncWorkerChannels,
) {
    let sync_trigger = Arc::new(Notify::new());
    let loop_trigger = Arc::clone(&sync_trigger);
    let live_trigger = Arc::clone(&sync_trigger);

    let sync_coord_for_loop = Arc::clone(&state.sync_coordinator);
    let events_for_sync = state.events_tx.clone();
    tokio::spawn(async move {
        spawn_sync_loop_with_trigger(
            sync_coord_for_loop,
            loop_trigger,
            Arc::new(move || {
                let _ = events_for_sync.send(WebEvent::SyncDataChanged);
            }),
        );
    });

    let (live_out_tx, live_out_rx) = tokio::sync::mpsc::channel::<LocalLiveState>(32);
    let mut app_live_rx = state.service.subscribe_live_outgoing();
    tokio::spawn(async move {
        loop {
            match app_live_rx.recv().await {
                Ok(snap) => {
                    if live_out_tx
                        .send(snapshot_to_local_live(&snap))
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    });

    let live_coord = Arc::clone(&state.sync_coordinator);
    let get_current_svc = Arc::clone(&state.service);
    let on_remote_svc = Arc::clone(&state.service);
    tokio::spawn(async move {
        spawn_live_sync_loop(
            live_coord,
            live_channels,
            live_out_rx,
            Arc::new(move || {
                let svc = Arc::clone(&get_current_svc);
                Box::pin(async move {
                    let snap = svc.snapshot().await;
                    snapshot_to_local_live(&snap)
                })
            }),
            Arc::new(move |remote, apply_blocker, mute_audio| {
                let svc = Arc::clone(&on_remote_svc);
                Box::pin(async move {
                    svc.apply_remote_live_snapshot(remote, apply_blocker, mute_audio)
                        .await
                        .map(|_| ())
                        .map_err(|e| pomodorum_domain::DomainError::Storage(e.to_string()))
                })
            }),
            Arc::new(move || {
                live_trigger.notify_one();
            }),
        );
    });

    // Reenvío de eventos internos de AppService hacia SSE
    let mut snap_rx = state.service.subscribe();
    let snap_events = state.events_tx.clone();
    tokio::spawn(async move {
        loop {
            match snap_rx.recv().await {
                Ok(snapshot) => {
                    let _ = snap_events.send(WebEvent::TimerState(Box::new(snapshot)));
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    });

    let mut reminder_rx = state.service.subscribe_reminders();
    let reminder_events = state.events_tx.clone();
    tokio::spawn(async move {
        while let Ok(reminder) = reminder_rx.recv().await {
            let _ = reminder_events.send(WebEvent::UpcomingReminder(Box::new(reminder)));
        }
    });

    let mut conflict_rx = state.service.subscribe_live_conflicts();
    let conflict_events = state.events_tx.clone();
    tokio::spawn(async move {
        loop {
            match conflict_rx.recv().await {
                Ok(remote) => {
                    let payload = LiveSyncConflictPayload {
                        remote_session_id: remote.session_id.map(|s| s.0.to_string()),
                        owner_device_name: remote.owner_device_name,
                        phase: format!("{:?}", remote.phase),
                        intention: remote.intention,
                        remaining_ms: remote.remaining_ms,
                    };
                    let _ = conflict_events.send(WebEvent::LiveConflict(Box::new(payload)));
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    });

    spawn_tick_loop(Arc::clone(&state.service));
    spawn_calendar_sync_loop(Arc::clone(&state.service));
    spawn_event_reminder_loop(Arc::clone(&state.service));
    spawn_daily_backup_loop(Arc::clone(&state.service));

    let mcp_events = state.events_tx.clone();
    match pomodorum_mcp::spawn_live_bridge(
        Arc::clone(&state.service),
        state.config.data_dir.clone(),
        Arc::new(move || {
            let _ = mcp_events.send(WebEvent::McpDataChanged);
        }),
    )
    .await
    {
        Ok(handle) => {
            if let Ok(mut guard) = state.mcp_bridge.lock() {
                *guard = Some(handle);
            }
        }
        Err(err) => {
            tracing::warn!(
                ?err,
                "no se pudo iniciar el puente TCP local MCP en pomodorum-web"
            );
        }
    }

    // Mantenimiento WAL + poda de outbox enviado periódico para operación 24/7 en Umbrel (RNF-12)
    let wal_storage = Arc::clone(&state.storage);
    tokio::spawn(async move {
        const OUTBOX_RETENTION_MS: i64 = 7 * 24 * 60 * 60 * 1_000;
        const OUTBOX_KEEP_RECENT: u32 = 100;
        let mut interval = tokio::time::interval(WAL_CHECKPOINT_INTERVAL);
        interval.tick().await;
        loop {
            interval.tick().await;
            let now_ms = SystemClock::new().now_utc_ms();
            if let Err(err) = wal_storage
                .run_maintenance(now_ms, OUTBOX_RETENTION_MS, OUTBOX_KEEP_RECENT)
                .await
            {
                tracing::warn!(?err, "error ejecutando mantenimiento periódico SQLite/WAL");
            }
        }
    });
}

fn snapshot_to_local_live(s: &TimerSnapshot) -> LocalLiveState {
    let phase = match s.phase {
        TimerPhase::Idle | TimerPhase::Reflecting => LiveSessionPhase::Idle,
        TimerPhase::Breathing => LiveSessionPhase::Breathing,
        TimerPhase::Focusing => LiveSessionPhase::Focusing,
        TimerPhase::Paused => LiveSessionPhase::Paused,
        TimerPhase::FocusOverflow => LiveSessionPhase::FocusOverflow,
        TimerPhase::OnBreak => LiveSessionPhase::OnBreak,
        TimerPhase::BreakOverflow => LiveSessionPhase::BreakOverflow,
    };
    LocalLiveState {
        session_id: s.session_id,
        phase,
        break_kind: s.active_break_kind,
        planned_duration_ms: s.planned_duration_ms,
        remaining_ms: s.remaining_ms,
        overtime_ms: s.overtime_ms,
        paused_total_ms: s.paused_total_ms,
        category_id: s.category_id,
        task_id: s.task_id,
        intention: s.intention.clone(),
    }
}
