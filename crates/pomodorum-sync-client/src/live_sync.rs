//! Cliente SSE + REST optimista para Live Session Sync (Fase 6E).

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex as StdMutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pomodorum_domain::{
    BoxFuture, BreakKind, CategoryId, DomainError, RemoteLivePhase, RemoteLiveSnapshot, SessionId,
    TaskId,
};
use pomodorum_sync_protocol::{
    decrypt_live_details, encrypt_live_details, LiveBreakKind, LiveDataUpdatedEvent,
    LiveSessionDetails, LiveSessionDetailsPayload, LiveSessionPhase, LiveSessionServerResponse,
    PutLiveSessionRequest, SyncTransportKind,
};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, Mutex, Notify};
use uuid::Uuid;

use crate::http_sync::{
    is_local_or_tailscale_host, is_retryable_network_error, normalize_server_url, reqwest_err,
};
use crate::SyncCoordinator;

static API_CLIENT_NO_PROXY: OnceLock<Client> = OnceLock::new();
static API_CLIENT_DEFAULT: OnceLock<Client> = OnceLock::new();
static SSE_CLIENT_NO_PROXY: OnceLock<Client> = OnceLock::new();
static SSE_CLIENT_DEFAULT: OnceLock<Client> = OnceLock::new();

fn api_client_for(base_url: &str) -> Result<Client, DomainError> {
    let no_proxy = is_local_or_tailscale_host(base_url);
    let slot = if no_proxy {
        &API_CLIENT_NO_PROXY
    } else {
        &API_CLIENT_DEFAULT
    };
    if let Some(c) = slot.get() {
        return Ok(c.clone());
    }
    let mut builder = Client::builder()
        .tcp_nodelay(true)
        .connect_timeout(Duration::from_secs(2))
        .timeout(Duration::from_secs(5))
        .pool_idle_timeout(Duration::from_secs(90));
    if no_proxy {
        builder = builder.no_proxy();
    }
    let built = builder
        .build()
        .map_err(|e| DomainError::Storage(e.to_string()))?;
    let _ = slot.set(built.clone());
    Ok(built)
}

fn sse_client_for(base_url: &str) -> Result<Client, DomainError> {
    let no_proxy = is_local_or_tailscale_host(base_url);
    let slot = if no_proxy {
        &SSE_CLIENT_NO_PROXY
    } else {
        &SSE_CLIENT_DEFAULT
    };
    if let Some(c) = slot.get() {
        return Ok(c.clone());
    }
    let mut builder = Client::builder()
        .tcp_nodelay(true)
        .connect_timeout(Duration::from_secs(3));
    if no_proxy {
        builder = builder.no_proxy();
    }
    let built = builder
        .build()
        .map_err(|e| DomainError::Storage(e.to_string()))?;
    let _ = slot.set(built.clone());
    Ok(built)
}

fn now_utc_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

/// Estado de conexión del canal SSE de Live Session Sync.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveSyncConnectionState {
    #[default]
    Disabled,
    Unpaired,
    Connecting,
    Connected,
    Disconnected,
}

/// Telemetría en tiempo real del canal Live Session Sync para UI/IPC.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveSyncStatus {
    pub state: LiveSyncConnectionState,
    pub active_url: Option<String>,
    pub last_event_at_ms: Option<i64>,
    pub last_error: Option<String>,
    pub revision: i64,
}

/// Estado local del temporizador proyectado hacia `live_sync`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalLiveState {
    pub session_id: Option<SessionId>,
    pub phase: LiveSessionPhase,
    pub break_kind: Option<BreakKind>,
    pub planned_duration_ms: u64,
    pub remaining_ms: u64,
    pub overtime_ms: u64,
    pub paused_total_ms: u64,
    pub category_id: Option<CategoryId>,
    pub task_id: Option<TaskId>,
    pub intention: String,
}

/// Resultado de `PUT /v1/live-session`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PutLiveOutcome {
    Updated(LiveSessionServerResponse),
    Conflict(LiveSessionServerResponse),
}

enum LiveControlCommand {
    ForcePushLocal,
    AcceptPendingRemote,
}

/// Handle thread-safe para controlar el worker de Live Session Sync desde Tauri/UI.
#[derive(Clone)]
pub struct LiveSyncHandle {
    config_notify: Arc<Notify>,
    control_tx: mpsc::Sender<LiveControlCommand>,
    status: Arc<StdMutex<LiveSyncStatus>>,
    known_revision: Arc<AtomicI64>,
}

impl LiveSyncHandle {
    pub fn notify_config_changed(&self) {
        self.config_notify.notify_one();
    }

    pub fn set_initial_revision(&self, rev: i64) {
        self.known_revision.store(rev, Ordering::SeqCst);
        if let Ok(mut guard) = self.status.lock() {
            guard.revision = rev;
        }
    }

    pub fn status(&self) -> LiveSyncStatus {
        self.status.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub async fn force_push_current(&self) {
        let _ = self
            .control_tx
            .send(LiveControlCommand::ForcePushLocal)
            .await;
    }

    pub async fn accept_pending_remote(&self) {
        let _ = self
            .control_tx
            .send(LiveControlCommand::AcceptPendingRemote)
            .await;
    }
}

/// Crea un par `(LiveSyncHandle, Receiver)` para el worker de Live Session Sync.
pub fn create_live_sync_handle() -> (LiveSyncHandle, LiveSyncWorkerChannels) {
    let (control_tx, control_rx) = mpsc::channel(16);
    let config_notify = Arc::new(Notify::new());
    let pending_conflict = Arc::new(Mutex::new(None));
    let status = Arc::new(StdMutex::new(LiveSyncStatus::default()));
    let known_revision = Arc::new(AtomicI64::new(0));
    (
        LiveSyncHandle {
            config_notify: Arc::clone(&config_notify),
            control_tx,
            status: Arc::clone(&status),
            known_revision: Arc::clone(&known_revision),
        },
        LiveSyncWorkerChannels {
            config_notify,
            control_rx,
            pending_conflict,
            status,
            known_revision,
        },
    )
}

pub struct LiveSyncWorkerChannels {
    config_notify: Arc<Notify>,
    control_rx: mpsc::Receiver<LiveControlCommand>,
    pending_conflict: Arc<Mutex<Option<LiveSessionServerResponse>>>,
    status: Arc<StdMutex<LiveSyncStatus>>,
    known_revision: Arc<AtomicI64>,
}

/// Convierte una respuesta del servidor en `RemoteLiveSnapshot` compensando el reloj del servidor (§5.1).
pub fn derive_remote_snapshot(
    resp: &LiveSessionServerResponse,
    passphrase: Option<&str>,
    force_override: bool,
) -> RemoteLiveSnapshot {
    let state = &resp.state;
    let elapsed_ms =
        u64::try_from((resp.server_time_ms - state.anchor_server_ms).max(0)).unwrap_or(0);

    let (phase, remaining_ms, overtime_ms) = match state.phase {
        LiveSessionPhase::Idle => (RemoteLivePhase::Idle, 0, 0),
        LiveSessionPhase::Breathing => {
            if elapsed_ms < state.remaining_at_anchor_ms {
                (
                    RemoteLivePhase::Breathing,
                    state.remaining_at_anchor_ms - elapsed_ms,
                    0,
                )
            } else {
                let focus_elapsed = elapsed_ms - state.remaining_at_anchor_ms;
                if focus_elapsed < state.planned_duration_ms {
                    (
                        RemoteLivePhase::Focusing,
                        state.planned_duration_ms - focus_elapsed,
                        0,
                    )
                } else {
                    (
                        RemoteLivePhase::FocusOverflow,
                        0,
                        focus_elapsed - state.planned_duration_ms,
                    )
                }
            }
        }
        LiveSessionPhase::Focusing => {
            if elapsed_ms < state.remaining_at_anchor_ms {
                (
                    RemoteLivePhase::Focusing,
                    state.remaining_at_anchor_ms - elapsed_ms,
                    0,
                )
            } else {
                (
                    RemoteLivePhase::FocusOverflow,
                    0,
                    elapsed_ms - state.remaining_at_anchor_ms,
                )
            }
        }
        LiveSessionPhase::FocusOverflow => (
            RemoteLivePhase::FocusOverflow,
            0,
            state.overtime_at_anchor_ms.saturating_add(elapsed_ms),
        ),
        LiveSessionPhase::Paused => (RemoteLivePhase::Paused, state.remaining_at_anchor_ms, 0),
        LiveSessionPhase::OnBreak => {
            if elapsed_ms < state.remaining_at_anchor_ms {
                (
                    RemoteLivePhase::OnBreak,
                    state.remaining_at_anchor_ms - elapsed_ms,
                    0,
                )
            } else {
                (
                    RemoteLivePhase::BreakOverflow,
                    0,
                    elapsed_ms - state.remaining_at_anchor_ms,
                )
            }
        }
        LiveSessionPhase::BreakOverflow => (
            RemoteLivePhase::BreakOverflow,
            0,
            state.overtime_at_anchor_ms.saturating_add(elapsed_ms),
        ),
    };

    let (intention, category_id, task_id) = match &state.details {
        Some(payload) => match decrypt_live_details(payload, passphrase) {
            Ok(d) => (
                d.intention,
                d.category_id.map(CategoryId),
                d.task_id.map(TaskId),
            ),
            Err(_) => ("Sesión en vivo cifrada".to_string(), None, None),
        },
        None => (String::new(), None, None),
    };

    let break_kind = state.break_kind.map(|k| match k {
        LiveBreakKind::Short => BreakKind::Short,
        LiveBreakKind::Long => BreakKind::Long,
    });

    RemoteLiveSnapshot {
        revision: state.revision,
        session_id: state.session_id.map(SessionId),
        phase,
        break_kind,
        planned_duration_ms: state.planned_duration_ms,
        breathing_duration_ms: if phase == RemoteLivePhase::Breathing {
            Some(state.remaining_at_anchor_ms.max(remaining_ms).max(1))
        } else {
            None
        },
        remaining_ms,
        overtime_ms,
        paused_total_ms: state.paused_total_ms,
        category_id,
        task_id,
        intention,
        owner_device_id: state.owner_device_id.to_string(),
        owner_device_name: state.owner_device_name.clone(),
        force_override,
    }
}

async fn derive_remote_snapshot_async(
    resp: LiveSessionServerResponse,
    passphrase: Option<String>,
    force_override: bool,
) -> RemoteLiveSnapshot {
    let needs_kdf = matches!(
        resp.state.details,
        Some(LiveSessionDetailsPayload::EncryptedXChaCha20 { .. })
    );
    if needs_kdf {
        tokio::task::spawn_blocking(move || {
            derive_remote_snapshot(&resp, passphrase.as_deref(), force_override)
        })
        .await
        .unwrap_or_else(|_| RemoteLiveSnapshot {
            revision: 0,
            session_id: None,
            phase: RemoteLivePhase::Idle,
            break_kind: None,
            planned_duration_ms: 0,
            breathing_duration_ms: None,
            remaining_ms: 0,
            overtime_ms: 0,
            paused_total_ms: 0,
            category_id: None,
            task_id: None,
            intention: "Sesión en vivo cifrada".to_string(),
            owner_device_id: String::new(),
            owner_device_name: String::new(),
            force_override,
        })
    } else {
        derive_remote_snapshot(&resp, passphrase.as_deref(), force_override)
    }
}

fn candidate_urls(
    primary_url: &str,
    fallback_url: Option<&str>,
    preferred: Option<&str>,
) -> Result<Vec<String>, DomainError> {
    let primary = normalize_server_url(primary_url)?;
    let fallback = fallback_url
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(normalize_server_url)
        .transpose()?
        .filter(|fb| fb != &primary);

    let mut urls = Vec::with_capacity(2);
    if let Some(pref) = preferred {
        if fallback.as_deref() == Some(pref) {
            if let Some(fb) = fallback {
                urls.push(fb);
            }
            urls.push(primary);
            return Ok(urls);
        }
    }
    urls.push(primary);
    if let Some(fb) = fallback {
        urls.push(fb);
    }
    Ok(urls)
}

/// Cliente HTTP/SSE para `/v1/live-session`.
pub struct LiveSessionClient;

impl LiveSessionClient {
    pub async fn fetch_state(
        primary_url: &str,
        fallback_url: Option<&str>,
        token: &str,
    ) -> Result<LiveSessionServerResponse, DomainError> {
        let urls = candidate_urls(primary_url, fallback_url, None)?;
        let mut last_err = None;
        for url in urls {
            match Self::fetch_single(&url, token).await {
                Ok(resp) => return Ok(resp),
                Err(err) if is_retryable_network_error(&err) => {
                    last_err = Some(err);
                }
                Err(err) => return Err(err),
            }
        }
        Err(last_err.unwrap_or_else(|| DomainError::Storage("sin URL de sync".to_string())))
    }

    async fn fetch_single(
        base_url: &str,
        token: &str,
    ) -> Result<LiveSessionServerResponse, DomainError> {
        let client = api_client_for(base_url)?;
        let url = format!("{base_url}/v1/live-session");
        let resp = client
            .get(&url)
            .bearer_auth(token)
            .send()
            .await
            .map_err(|e| reqwest_err(&url, e))?;
        let status = resp.status();
        let bytes = resp.bytes().await.map_err(|e| reqwest_err(&url, e))?;
        if !status.is_success() {
            return Err(DomainError::Storage(format!(
                "GET /v1/live-session falló ({status})"
            )));
        }
        serde_json::from_slice(&bytes).map_err(|e| DomainError::Storage(e.to_string()))
    }

    pub async fn put_state(
        primary_url: &str,
        fallback_url: Option<&str>,
        token: &str,
        req: &PutLiveSessionRequest,
    ) -> Result<PutLiveOutcome, DomainError> {
        Self::put_state_with_preference(primary_url, fallback_url, None, token, req)
            .await
            .map(|(outcome, _)| outcome)
    }

    async fn put_state_with_preference(
        primary_url: &str,
        fallback_url: Option<&str>,
        preferred_url: Option<&str>,
        token: &str,
        req: &PutLiveSessionRequest,
    ) -> Result<(PutLiveOutcome, String), DomainError> {
        let urls = candidate_urls(primary_url, fallback_url, preferred_url)?;
        let mut last_err = None;
        for url in urls {
            match Self::put_single(&url, token, req).await {
                Ok(outcome) => return Ok((outcome, url)),
                Err(err) if is_retryable_network_error(&err) => {
                    last_err = Some(err);
                }
                Err(err) => return Err(err),
            }
        }
        Err(last_err.unwrap_or_else(|| DomainError::Storage("sin URL de sync".to_string())))
    }

    async fn put_single(
        base_url: &str,
        token: &str,
        req: &PutLiveSessionRequest,
    ) -> Result<PutLiveOutcome, DomainError> {
        let client = api_client_for(base_url)?;
        let url = format!("{base_url}/v1/live-session");
        let body = serde_json::to_vec(req).map_err(|e| DomainError::Storage(e.to_string()))?;
        let resp = client
            .put(&url)
            .bearer_auth(token)
            .header("content-type", "application/json")
            .body(body)
            .send()
            .await
            .map_err(|e| reqwest_err(&url, e))?;
        let status = resp.status();
        let bytes = resp.bytes().await.map_err(|e| reqwest_err(&url, e))?;
        if status == reqwest::StatusCode::CONFLICT {
            let current: LiveSessionServerResponse =
                serde_json::from_slice(&bytes).map_err(|e| DomainError::Storage(e.to_string()))?;
            return Ok(PutLiveOutcome::Conflict(current));
        }
        if !status.is_success() {
            return Err(DomainError::Storage(format!(
                "PUT /v1/live-session falló ({status})"
            )));
        }
        let updated: LiveSessionServerResponse =
            serde_json::from_slice(&bytes).map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(PutLiveOutcome::Updated(updated))
    }

    async fn connect_sse_stream(
        base_url: &str,
        token: &str,
    ) -> Result<reqwest::Response, DomainError> {
        let base = normalize_server_url(base_url)?;
        let client = sse_client_for(&base)?;
        let url = format!("{base}/v1/live-session/stream");
        let resp = client
            .get(&url)
            .bearer_auth(token)
            .header("accept", "text/event-stream")
            .send()
            .await
            .map_err(|e| reqwest_err(&url, e))?;
        if !resp.status().is_success() {
            return Err(DomainError::Storage(format!(
                "GET /v1/live-session/stream falló ({})",
                resp.status()
            )));
        }
        Ok(resp)
    }
}

async fn build_put_request(
    expected_revision: i64,
    device_id: Uuid,
    device_name: &str,
    local: &LocalLiveState,
    e2ee_enabled: bool,
    passphrase: Option<&str>,
) -> Result<PutLiveSessionRequest, DomainError> {
    let details = if local.phase == LiveSessionPhase::Idle {
        None
    } else {
        let raw = LiveSessionDetails {
            intention: local.intention.clone(),
            category_id: local.category_id.map(|c| c.0),
            task_id: local.task_id.map(|t| t.0),
        };
        if e2ee_enabled {
            let pass = passphrase
                .filter(|p| !p.is_empty())
                .ok_or_else(|| {
                    DomainError::Storage("E2EE activo sin frase de paso para Live Sync".to_string())
                })?
                .to_string();
            let encrypted = tokio::task::spawn_blocking(move || encrypt_live_details(&raw, &pass))
                .await
                .map_err(|e| DomainError::Storage(e.to_string()))?
                .map_err(|e| DomainError::Storage(e.to_string()))?;
            Some(encrypted)
        } else {
            Some(LiveSessionDetailsPayload::Plaintext { details: raw })
        }
    };

    Ok(PutLiveSessionRequest {
        expected_revision,
        session_id: local.session_id.map(|s| s.0),
        phase: local.phase,
        break_kind: local.break_kind.map(|b| match b {
            BreakKind::Short => LiveBreakKind::Short,
            BreakKind::Long => LiveBreakKind::Long,
        }),
        planned_duration_ms: local.planned_duration_ms,
        remaining_at_anchor_ms: local.remaining_ms,
        overtime_at_anchor_ms: local.overtime_ms,
        paused_total_ms: local.paused_total_ms,
        owner_device_id: device_id,
        owner_device_name: device_name.to_string(),
        details,
    })
}

fn update_status(
    status: &StdMutex<LiveSyncStatus>,
    state: LiveSyncConnectionState,
    active_url: Option<String>,
    last_event_at_ms: Option<i64>,
    last_error: Option<String>,
    revision: Option<i64>,
) {
    if let Ok(mut guard) = status.lock() {
        guard.state = state;
        if active_url.is_some() || state == LiveSyncConnectionState::Disabled {
            guard.active_url = active_url;
        }
        if let Some(ts) = last_event_at_ms {
            guard.last_event_at_ms = Some(ts);
        }
        guard.last_error = last_error;
        if let Some(rev) = revision {
            guard.revision = rev;
        }
    }
}

async fn push_local_state(
    coordinator: &SyncCoordinator,
    known_revision: &AtomicI64,
    pending_conflict: &Mutex<Option<LiveSessionServerResponse>>,
    status: &StdMutex<LiveSyncStatus>,
    active_base_url: &mut Option<String>,
    on_remote: &OnRemoteLiveCallback,
    local: &LocalLiveState,
) {
    let Ok(Some(ctx)) = coordinator.live_sync_context().await else {
        return;
    };
    if ctx.mode != SyncTransportKind::HttpServer || !ctx.live_session_sync_enabled {
        return;
    }
    let (Some(primary_url), Some(token)) = (ctx.server_url.as_deref(), ctx.http_token.as_deref())
    else {
        return;
    };

    let expected_rev = known_revision.load(Ordering::SeqCst);
    let Ok(req) = build_put_request(
        expected_rev,
        ctx.device_id,
        &ctx.device_name,
        local,
        ctx.e2ee_enabled,
        ctx.passphrase.as_deref(),
    )
    .await
    else {
        return;
    };

    match LiveSessionClient::put_state_with_preference(
        primary_url,
        ctx.fallback_server_url.as_deref(),
        active_base_url.as_deref(),
        token,
        &req,
    )
    .await
    {
        Ok((PutLiveOutcome::Updated(resp), used_url)) => {
            *active_base_url = Some(used_url);
            known_revision.store(resp.state.revision, Ordering::SeqCst);
            if let Ok(mut guard) = status.lock() {
                guard.revision = resp.state.revision;
                guard.last_event_at_ms = Some(now_utc_ms());
                guard.last_error = None;
            }
        }
        Ok((PutLiveOutcome::Conflict(current), used_url)) => {
            *active_base_url = Some(used_url);
            known_revision.store(current.state.revision, Ordering::SeqCst);
            let same_session_or_idle = current.state.session_id == req.session_id
                || current.state.phase == LiveSessionPhase::Idle;
            if same_session_or_idle {
                let Ok(retry_req) = build_put_request(
                    current.state.revision,
                    ctx.device_id,
                    &ctx.device_name,
                    local,
                    ctx.e2ee_enabled,
                    ctx.passphrase.as_deref(),
                )
                .await
                else {
                    return;
                };
                if let Ok((PutLiveOutcome::Updated(resp), used)) =
                    LiveSessionClient::put_state_with_preference(
                        primary_url,
                        ctx.fallback_server_url.as_deref(),
                        active_base_url.as_deref(),
                        token,
                        &retry_req,
                    )
                    .await
                {
                    *active_base_url = Some(used);
                    known_revision.store(resp.state.revision, Ordering::SeqCst);
                    if let Ok(mut guard) = status.lock() {
                        guard.revision = resp.state.revision;
                        guard.last_event_at_ms = Some(now_utc_ms());
                    }
                }
            } else {
                *pending_conflict.lock().await = Some(current.clone());
                let snap = derive_remote_snapshot_async(current, ctx.passphrase, false).await;
                let _ = on_remote(
                    snap,
                    ctx.live_sync_apply_blocker,
                    ctx.live_sync_mute_remote_audio,
                )
                .await;
            }
        }
        Err(err) => {
            tracing::debug!(?err, "Live Session Sync PUT falló (fail-open)");
        }
    }
}

pub type GetLocalLiveCallback = Arc<dyn Fn() -> BoxFuture<'static, LocalLiveState> + Send + Sync>;

pub type OnRemoteLiveCallback = Arc<
    dyn Fn(RemoteLiveSnapshot, bool, bool) -> BoxFuture<'static, Result<(), DomainError>>
        + Send
        + Sync,
>;

pub type OnDataUpdatedCallback = Arc<dyn Fn() + Send + Sync>;

/// Lanza el worker bidireccional de Live Session Sync (SSE + REST optimista).
pub fn spawn_live_sync_loop(
    coordinator: Arc<SyncCoordinator>,
    channels: LiveSyncWorkerChannels,
    mut outgoing_rx: mpsc::Receiver<LocalLiveState>,
    get_current: GetLocalLiveCallback,
    on_remote: OnRemoteLiveCallback,
    on_data_updated: OnDataUpdatedCallback,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let LiveSyncWorkerChannels {
            config_notify,
            mut control_rx,
            pending_conflict,
            status,
            known_revision,
        } = channels;
        let mut backoff_secs = 1_u64;
        let mut active_base_url: Option<String> = None;

        loop {
            let ctx_opt = coordinator.live_sync_context().await.ok().flatten();
            let Some(ctx) = ctx_opt else {
                update_status(
                    &status,
                    LiveSyncConnectionState::Disabled,
                    None,
                    None,
                    None,
                    None,
                );
                tokio::time::sleep(Duration::from_secs(2)).await;
                continue;
            };

            if ctx.mode != SyncTransportKind::HttpServer || !ctx.live_session_sync_enabled {
                active_base_url = None;
                update_status(
                    &status,
                    LiveSyncConnectionState::Disabled,
                    None,
                    None,
                    None,
                    None,
                );
                backoff_secs = 1;
                tokio::select! {
                    _ = config_notify.notified() => {}
                    maybe_local = outgoing_rx.recv() => {
                        if maybe_local.is_none() {
                            break;
                        }
                    }
                    maybe_ctrl = control_rx.recv() => {
                        if maybe_ctrl.is_none() {
                            break;
                        }
                    }
                }
                continue;
            }

            let (Some(primary_url), Some(token)) = (ctx.server_url.clone(), ctx.http_token.clone())
            else {
                active_base_url = None;
                update_status(
                    &status,
                    LiveSyncConnectionState::Unpaired,
                    None,
                    None,
                    None,
                    None,
                );
                backoff_secs = 1;
                tokio::select! {
                    _ = config_notify.notified() => {}
                    maybe_local = outgoing_rx.recv() => {
                        if maybe_local.is_none() {
                            break;
                        }
                    }
                    maybe_ctrl = control_rx.recv() => {
                        if maybe_ctrl.is_none() {
                            break;
                        }
                    }
                }
                continue;
            };

            let fallback_url = ctx.fallback_server_url.clone();
            update_status(
                &status,
                LiveSyncConnectionState::Connecting,
                active_base_url
                    .clone()
                    .or_else(|| Some(primary_url.clone())),
                None,
                None,
                None,
            );

            let urls = candidate_urls(
                &primary_url,
                fallback_url.as_deref(),
                active_base_url.as_deref(),
            )
            .unwrap_or_else(|_| vec![primary_url.clone()]);

            let mut connected: Option<(reqwest::Response, String)> = None;
            let mut last_connect_err: Option<String> = None;
            for url in urls {
                match LiveSessionClient::connect_sse_stream(&url, &token).await {
                    Ok(resp) => {
                        connected = Some((resp, url));
                        break;
                    }
                    Err(err) if is_retryable_network_error(&err) => {
                        last_connect_err = Some(err.to_string());
                    }
                    Err(err) => {
                        last_connect_err = Some(err.to_string());
                        break;
                    }
                }
            }

            let Some((mut sse_resp, connected_url)) = connected else {
                active_base_url = None;
                update_status(
                    &status,
                    LiveSyncConnectionState::Disconnected,
                    None,
                    None,
                    last_connect_err,
                    None,
                );
                let jitter_ms = (ctx.device_id.as_u128() % 500) as u64;
                let sleep_dur =
                    Duration::from_secs(backoff_secs) + Duration::from_millis(jitter_ms);
                backoff_secs = (backoff_secs * 2).min(30);
                tokio::select! {
                    _ = tokio::time::sleep(sleep_dur) => {}
                    _ = config_notify.notified() => {
                        backoff_secs = 1;
                    }
                    maybe_local = outgoing_rx.recv() => {
                        match maybe_local {
                            Some(local) => {
                                push_local_state(&coordinator, &known_revision, &pending_conflict, &status, &mut active_base_url, &on_remote, &local).await;
                            }
                            None => break,
                        }
                    }
                    maybe_ctrl = control_rx.recv() => {
                        match maybe_ctrl {
                            Some(LiveControlCommand::ForcePushLocal) => {
                                let local = get_current().await;
                                push_local_state(&coordinator, &known_revision, &pending_conflict, &status, &mut active_base_url, &on_remote, &local).await;
                            }
                            Some(LiveControlCommand::AcceptPendingRemote) => {
                                if let Some(resp) = pending_conflict.lock().await.take() {
                                    known_revision.store(resp.state.revision, Ordering::SeqCst);
                                    let snap = derive_remote_snapshot_async(resp, ctx.passphrase.clone(), true).await;
                                    let _ = on_remote(snap, ctx.live_sync_apply_blocker, ctx.live_sync_mute_remote_audio).await;
                                }
                            }
                            None => break,
                        }
                    }
                }
                continue;
            };

            backoff_secs = 1;
            active_base_url = Some(connected_url.clone());
            update_status(
                &status,
                LiveSyncConnectionState::Connected,
                Some(connected_url),
                Some(now_utc_ms()),
                None,
                None,
            );
            let mut sse_buf = String::new();
            let mut is_initial_event = true;

            loop {
                tokio::select! {
                    _ = config_notify.notified() => {
                        break;
                    }
                    maybe_local = outgoing_rx.recv() => {
                        match maybe_local {
                            Some(local) => {
                                push_local_state(&coordinator, &known_revision, &pending_conflict, &status, &mut active_base_url, &on_remote, &local).await;
                            }
                            None => return,
                        }
                    }
                    maybe_ctrl = control_rx.recv() => {
                        match maybe_ctrl {
                            Some(LiveControlCommand::ForcePushLocal) => {
                                let local = get_current().await;
                                let Some(latest_ctx) = coordinator.live_sync_context().await.ok().flatten() else {
                                    continue;
                                };
                                let (Some(p_url), Some(tok)) = (latest_ctx.server_url.as_deref(), latest_ctx.http_token.as_deref()) else {
                                    continue;
                                };
                                if let Ok(server_state) = LiveSessionClient::fetch_state(p_url, latest_ctx.fallback_server_url.as_deref(), tok).await {
                                    known_revision.store(server_state.state.revision, Ordering::SeqCst);
                                }
                                let _ = pending_conflict.lock().await.take();
                                push_local_state(&coordinator, &known_revision, &pending_conflict, &status, &mut active_base_url, &on_remote, &local).await;
                            }
                            Some(LiveControlCommand::AcceptPendingRemote) => {
                                if let Some(resp) = pending_conflict.lock().await.take() {
                                    known_revision.store(resp.state.revision, Ordering::SeqCst);
                                    let snap = derive_remote_snapshot_async(resp, ctx.passphrase.clone(), true).await;
                                    let _ = on_remote(snap, ctx.live_sync_apply_blocker, ctx.live_sync_mute_remote_audio).await;
                                }
                            }
                            None => return,
                        }
                    }
                    chunk_res = tokio::time::timeout(Duration::from_secs(45), sse_resp.chunk()) => {
                        match chunk_res {
                            Ok(Ok(Some(bytes))) => {
                                update_status(
                                    &status,
                                    LiveSyncConnectionState::Connected,
                                    None,
                                    Some(now_utc_ms()),
                                    None,
                                    None,
                                );
                                if let Ok(text) = std::str::from_utf8(&bytes) {
                                    sse_buf.push_str(&text.replace("\r\n", "\n"));
                                    while let Some(idx) = sse_buf.find("\n\n") {
                                        let raw_event = sse_buf[..idx].to_string();
                                        sse_buf.drain(..idx + 2);
                                        match parse_sse_event(&raw_event) {
                                            Some(ParsedSseEvent::State(resp)) => {
                                                let resp = *resp;
                                                let rev = resp.state.revision;
                                                known_revision.store(rev, Ordering::SeqCst);
                                                update_status(
                                                    &status,
                                                    LiveSyncConnectionState::Connected,
                                                    None,
                                                    Some(now_utc_ms()),
                                                    None,
                                                    Some(rev),
                                                );
                                                if is_initial_event {
                                                    is_initial_event = false;
                                                    if resp.state.phase == LiveSessionPhase::Idle {
                                                        let local = get_current().await;
                                                        if local.phase != LiveSessionPhase::Idle {
                                                            push_local_state(&coordinator, &known_revision, &pending_conflict, &status, &mut active_base_url, &on_remote, &local).await;
                                                            continue;
                                                        }
                                                    }
                                                }
                                                if resp.state.updated_by_device_id == ctx.device_id {
                                                    continue;
                                                }
                                                let latest_ctx = coordinator.live_sync_context().await.ok().flatten();
                                                let pass = latest_ctx.as_ref().and_then(|c| c.passphrase.clone());
                                                let apply_blocker = latest_ctx.as_ref().map_or(ctx.live_sync_apply_blocker, |c| c.live_sync_apply_blocker);
                                                let mute_audio = latest_ctx.as_ref().map_or(ctx.live_sync_mute_remote_audio, |c| c.live_sync_mute_remote_audio);
                                                *pending_conflict.lock().await = Some(resp.clone());
                                                let snap = derive_remote_snapshot_async(resp, pass, false).await;
                                                let _ = on_remote(snap, apply_blocker, mute_audio).await;
                                            }
                                            Some(ParsedSseEvent::DataUpdated(ev))
                                                if ev.device_id != ctx.device_id =>
                                            {
                                                on_data_updated();
                                            }
                                            _ => {}
                                        }
                                    }
                                }
                            }
                            Ok(Ok(None)) | Ok(Err(_)) | Err(_) => {
                                update_status(
                                    &status,
                                    LiveSyncConnectionState::Disconnected,
                                    None,
                                    None,
                                    Some("Stream SSE cerrado o sin respuesta; reconectando".to_string()),
                                    None,
                                );
                                break;
                            }
                        }
                    }
                }
            }
        }
    })
}

enum ParsedSseEvent {
    State(Box<LiveSessionServerResponse>),
    DataUpdated(LiveDataUpdatedEvent),
}

fn parse_sse_event(raw_event: &str) -> Option<ParsedSseEvent> {
    let mut event_name: Option<&str> = None;
    let mut data_lines: Vec<&str> = Vec::new();
    for line in raw_event.lines() {
        if let Some(ev) = line.strip_prefix("event:") {
            event_name = Some(ev.trim());
        } else if let Some(d) = line.strip_prefix("data:") {
            data_lines.push(d.trim_start());
        }
    }
    if data_lines.is_empty() {
        return None;
    }
    let joined = data_lines.join("\n");
    match event_name {
        None | Some("state") => serde_json::from_str::<LiveSessionServerResponse>(&joined)
            .ok()
            .map(|r| ParsedSseEvent::State(Box::new(r))),
        Some("data_updated") => serde_json::from_str::<LiveDataUpdatedEvent>(&joined)
            .ok()
            .map(ParsedSseEvent::DataUpdated),
        _ => None,
    }
}
