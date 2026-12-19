//! # `pomodorum-sync-server`
//!
//! Servidor ligero de sincronización delta self-hosted en Rust (`axum` + SQLite WAL)
//! pensado para desplegarse en Umbrel o cualquier VPS/Docker.

use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::path::Path;
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::extract::{ConnectInfo, Path as AxumPath, Query, Request, State};
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{Html, IntoResponse as _, Response};
use axum::routing::{delete, get, post};
use axum::{Extension, Json, Router};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use chacha20poly1305::aead::{rand_core::RngCore, OsRng};
use pomodorum_sync_protocol::{
    LiveBreakKind, LiveDataUpdatedEvent, LiveSessionDetailsPayload, LiveSessionPhase,
    LiveSessionServerResponse, LiveSessionState, LiveSessionSummary, PairDeviceRequest,
    PairDeviceResponse, PairedDeviceInfo, PutLiveSessionRequest, SyncBatchPayload, SyncEnvelope,
    SyncPullEnvelopesResponse, SyncPushEnvelopeRequest, SyncPushEnvelopeResponse,
    SYNC_PROTOCOL_VERSION,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use tokio::sync::{broadcast, mpsc};
use tokio_stream::wrappers::ReceiverStream;
use uuid::Uuid;

/// Configuración de arranque del servidor.
#[derive(Clone, Debug)]
pub struct ServerConfig {
    pub bind_addr: String,
    pub db_path: String,
    pub pairing_secret: Option<String>,
}

/// Estado compartido en Axum.
#[derive(Clone)]
pub struct SyncServerState {
    pub pool: SqlitePool,
    pub pairing_secret: Option<String>,
}

const AUTH_RATE_WINDOW_MS: i64 = 60_000;
const AUTH_MAX_FAILURES: u32 = 10;

#[derive(Clone, Default)]
struct AuthRateLimiter {
    buckets: Arc<Mutex<HashMap<String, (u32, i64)>>>,
}

impl AuthRateLimiter {
    fn check(&self, key: &str, now_ms: i64) -> Result<(), (StatusCode, Json<ErrorBody>)> {
        let Ok(mut guard) = self.buckets.lock() else {
            return Ok(());
        };
        if let Some(&(count, window_start)) = guard.get(key) {
            if now_ms.saturating_sub(window_start) < AUTH_RATE_WINDOW_MS {
                if count >= AUTH_MAX_FAILURES {
                    return Err((
                        StatusCode::TOO_MANY_REQUESTS,
                        Json(ErrorBody {
                            error: "Demasiados intentos fallidos; espera un minuto".to_string(),
                            auth_required: Some(true),
                        }),
                    ));
                }
            } else {
                guard.remove(key);
            }
        }
        Ok(())
    }

    fn record_failure(&self, key: &str, now_ms: i64) {
        let Ok(mut guard) = self.buckets.lock() else {
            return;
        };
        if guard.len() > 2_048 {
            guard.retain(|_, (_, ws)| now_ms.saturating_sub(*ws) < AUTH_RATE_WINDOW_MS);
        }
        match guard.get_mut(key) {
            Some((count, window_start))
                if now_ms.saturating_sub(*window_start) < AUTH_RATE_WINDOW_MS =>
            {
                *count = count.saturating_add(1);
            }
            _ => {
                guard.insert(key.to_string(), (1, now_ms));
            }
        }
    }

    fn clear(&self, key: &str) {
        if let Ok(mut guard) = self.buckets.lock() {
            guard.remove(key);
        }
    }
}

#[derive(Clone, Debug)]
enum SseHubEvent {
    State(Box<LiveSessionServerResponse>),
    DataUpdated(LiveDataUpdatedEvent),
}

#[derive(Clone)]
struct InternalServerState {
    pool: SqlitePool,
    pairing_secret: Option<String>,
    started_at_ms: i64,
    rate_limiter: AuthRateLimiter,
    live_tx: broadcast::Sender<SseHubEvent>,
}

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    protocol_version: u16,
    server_version: &'static str,
}

#[derive(Serialize)]
struct ErrorBody {
    error: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    auth_required: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DashboardServerInfo {
    pub version: String,
    pub protocol_version: u16,
    pub started_at_ms: i64,
    pub uptime_secs: u64,
    pub server_time_ms: i64,
    pub auth_protected: bool,
    pub db_size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DashboardSummary {
    pub total_devices: u64,
    pub online_devices_5m: u64,
    pub active_devices_24h: u64,
    pub total_envelopes: u64,
    pub latest_seq: i64,
    pub encrypted_envelopes: u64,
    pub plaintext_envelopes: u64,
    pub last_push_at_ms: Option<i64>,
    pub last_push_device_id: Option<Uuid>,
    pub last_push_device_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DashboardDeviceSummary {
    pub device_id: Uuid,
    pub device_name: String,
    pub created_at_ms: i64,
    pub last_seen_ms: Option<i64>,
    pub last_push_ms: Option<i64>,
    pub last_pull_ms: Option<i64>,
    pub last_pull_seq: i64,
    pub envelopes_pushed: u64,
    pub behind_by_seq: i64,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DashboardEntityCount {
    pub entity_type: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DashboardActivityItem {
    pub server_seq: i64,
    pub batch_id: Uuid,
    pub device_id: Uuid,
    pub device_name: String,
    pub created_at_ms: i64,
    pub payload_bytes: usize,
    pub is_checkpoint: bool,
    pub encrypted: bool,
    pub operations_count: Option<usize>,
    pub entity_summary: Vec<DashboardEntityCount>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct CompactRequest {
    pub keep_tail: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DashboardCompactResponse {
    pub deleted_envelopes: u64,
    pub remaining_envelopes: u64,
    pub pruned_up_to_seq: i64,
    pub min_device_pull_seq: i64,
    pub db_size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DashboardOverview {
    pub server: DashboardServerInfo,
    pub summary: DashboardSummary,
    pub devices: Vec<DashboardDeviceSummary>,
    pub recent_activity: Vec<DashboardActivityItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub live_session: Option<LiveSessionSummary>,
}

#[derive(Deserialize)]
pub struct PullQuery {
    #[serde(default)]
    pub since_seq: i64,
    #[serde(default = "default_pull_limit")]
    pub limit: i64,
    pub exclude_device: Option<Uuid>,
}

fn default_pull_limit() -> i64 {
    50
}

fn now_utc_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

fn generate_token() -> String {
    let mut buf = [0_u8; 32];
    OsRng.fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

fn api_error(status: StatusCode, msg: impl Into<String>) -> (StatusCode, Json<ErrorBody>) {
    let msg = msg.into();
    eprintln!("[pomodorum-sync-server] HTTP {}: {msg}", status.as_u16());
    (
        status,
        Json(ErrorBody {
            error: msg,
            auth_required: None,
        }),
    )
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0_u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Inicializa SQLite (en memoria si `db_path == ":memory:"` o archivo WAL) y crea tablas.
pub async fn init_db(db_path: &str) -> Result<SqlitePool, String> {
    let pool = if db_path == ":memory:" {
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")
            .map_err(|e| e.to_string())?
            .foreign_keys(true);
        SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await
            .map_err(|e| e.to_string())?
    } else {
        let path = Path::new(db_path);
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let opts = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .foreign_keys(true);
        SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(opts)
            .await
            .map_err(|e| e.to_string())?
    };

    sqlx::query(
        r#"
        CREATE TABLE IF NOT EXISTS paired_devices (
            device_id     TEXT PRIMARY KEY NOT NULL,
            device_name   TEXT NOT NULL,
            token_hash    TEXT NOT NULL UNIQUE,
            last_seen_ms  INTEGER NULL,
            last_push_ms  INTEGER NULL,
            last_pull_ms  INTEGER NULL,
            last_pull_seq INTEGER NOT NULL DEFAULT 0,
            created_at_ms INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS envelopes (
            server_seq    INTEGER PRIMARY KEY AUTOINCREMENT,
            batch_id      TEXT NOT NULL UNIQUE,
            device_id     TEXT NOT NULL,
            envelope_json TEXT NOT NULL,
            created_at_ms INTEGER NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_envelopes_seq_device
            ON envelopes (server_seq ASC, device_id);

        CREATE TABLE IF NOT EXISTS live_session_state (
            id                      INTEGER PRIMARY KEY CHECK (id = 1),
            revision                INTEGER NOT NULL DEFAULT 0,
            session_id              TEXT NULL,
            phase                   TEXT NOT NULL DEFAULT 'idle',
            break_kind              TEXT NULL,
            planned_duration_ms     INTEGER NOT NULL DEFAULT 0,
            remaining_at_anchor_ms  INTEGER NOT NULL DEFAULT 0,
            overtime_at_anchor_ms   INTEGER NOT NULL DEFAULT 0,
            paused_total_ms         INTEGER NOT NULL DEFAULT 0,
            anchor_server_ms        INTEGER NOT NULL DEFAULT 0,
            owner_device_id         TEXT NOT NULL DEFAULT '',
            owner_device_name       TEXT NOT NULL DEFAULT '',
            updated_by_device_id    TEXT NOT NULL DEFAULT '',
            details_json            TEXT NULL
        );

        INSERT OR IGNORE INTO live_session_state (id) VALUES (1);
        "#,
    )
    .execute(&pool)
    .await
    .map_err(|e| e.to_string())?;

    for alter_sql in [
        "ALTER TABLE paired_devices ADD COLUMN last_push_ms INTEGER NULL",
        "ALTER TABLE paired_devices ADD COLUMN last_pull_ms INTEGER NULL",
        "ALTER TABLE paired_devices ADD COLUMN last_pull_seq INTEGER NOT NULL DEFAULT 0",
    ] {
        let _ = sqlx::query(alter_sql).execute(&pool).await;
    }

    Ok(pool)
}

/// Construye el `Router` Axum de `pomodorum-sync-server`.
pub fn build_router(state: SyncServerState) -> Router {
    let (live_tx, _) = broadcast::channel(64);
    let internal = InternalServerState {
        pool: state.pool,
        pairing_secret: state.pairing_secret,
        started_at_ms: now_utc_ms(),
        rate_limiter: AuthRateLimiter::default(),
        live_tx,
    };
    Router::new()
        .route("/", get(dashboard_html_handler))
        .route("/dashboard", get(dashboard_html_handler))
        .route("/health", get(health_handler))
        .route("/v1/pair", post(pair_handler))
        .route("/v1/envelopes/push", post(push_handler))
        .route("/v1/envelopes/pull", get(pull_handler))
        .route("/v1/devices", get(list_devices_handler))
        .route("/v1/devices/{device_id}", delete(delete_device_handler))
        .route(
            "/v1/live-session",
            get(get_live_session_handler).put(put_live_session_handler),
        )
        .route("/v1/live-session/stream", get(stream_live_session_handler))
        .route("/v1/dashboard/overview", get(dashboard_overview_handler))
        .route("/v1/dashboard/compact", post(dashboard_compact_handler))
        .route(
            "/v1/dashboard/devices/{device_id}",
            delete(dashboard_delete_device_handler),
        )
        .layer(middleware::from_fn(security_headers_middleware))
        .layer(axum::extract::DefaultBodyLimit::max(16 * 1024 * 1024))
        .with_state(internal)
}

async fn security_headers_middleware(req: Request, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let is_html = resp
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|ct| ct.contains("text/html"));
    let headers = resp.headers_mut();
    headers.insert(
        HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        HeaderName::from_static("x-frame-options"),
        HeaderValue::from_static("DENY"),
    );
    headers.insert(
        HeaderName::from_static("referrer-policy"),
        HeaderValue::from_static("no-referrer"),
    );
    if is_html {
        headers.insert(
            HeaderName::from_static("content-security-policy"),
            HeaderValue::from_static(
                "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; form-action 'self'",
            ),
        );
    }
    resp
}

fn client_rate_limit_key(headers: &HeaderMap, peer_ip: Option<SocketAddr>) -> String {
    if let Some(xff) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()) {
        if let Some(first) = xff
            .split(',')
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return first.to_string();
        }
    }
    if let Some(real_ip) = headers
        .get("x-real-ip")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return real_ip.to_string();
    }
    if let Some(addr) = peer_ip {
        return addr.ip().to_string();
    }
    "direct".to_string()
}

async fn authenticate_device(
    pool: &SqlitePool,
    headers: &HeaderMap,
) -> Result<Uuid, (StatusCode, Json<ErrorBody>)> {
    let raw = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| api_error(StatusCode::UNAUTHORIZED, "Bearer token requerido"))?;

    let token_hash = hash_token(raw);
    let row = sqlx::query("SELECT device_id FROM paired_devices WHERE token_hash = ? LIMIT 1")
        .bind(&token_hash)
        .fetch_optional(pool)
        .await
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or_else(|| api_error(StatusCode::UNAUTHORIZED, "Token de dispositivo inválido"))?;

    let device_id_raw: String = row.get("device_id");
    Uuid::parse_str(&device_id_raw)
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

async fn health_handler() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        protocol_version: SYNC_PROTOCOL_VERSION,
        server_version: env!("CARGO_PKG_VERSION"),
    })
}

async fn pair_handler(
    State(state): State<InternalServerState>,
    headers: HeaderMap,
    peer_ip: Option<Extension<ConnectInfo<SocketAddr>>>,
    Json(req): Json<PairDeviceRequest>,
) -> Result<Json<PairDeviceResponse>, (StatusCode, Json<ErrorBody>)> {
    let now = now_utc_ms();
    let client_key = client_rate_limit_key(&headers, peer_ip.map(|Extension(c)| c.0));
    if let Some(expected) = state
        .pairing_secret
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        state.rate_limiter.check(&client_key, now)?;
        let provided = req.pairing_secret.as_deref().unwrap_or("");
        if !constant_time_eq(provided.as_bytes(), expected.as_bytes()) {
            state.rate_limiter.record_failure(&client_key, now);
            return Err(api_error(
                StatusCode::UNAUTHORIZED,
                "Secreto de emparejamiento incorrecto",
            ));
        }
        state.rate_limiter.clear(&client_key);
    }

    let token = generate_token();
    let token_hash = hash_token(&token);
    let now = now_utc_ms();
    let device_name = if req.device_name.trim().is_empty() {
        "Pomodorum Device".to_string()
    } else {
        req.device_name.trim().to_string()
    };

    sqlx::query(
        r#"
        INSERT INTO paired_devices (device_id, device_name, token_hash, last_seen_ms, created_at_ms)
        VALUES (?, ?, ?, ?, ?)
        ON CONFLICT(device_id) DO UPDATE SET
            device_name = excluded.device_name,
            token_hash = excluded.token_hash,
            last_seen_ms = excluded.last_seen_ms
        "#,
    )
    .bind(req.device_id.to_string())
    .bind(device_name)
    .bind(token_hash)
    .bind(now)
    .bind(now)
    .execute(&state.pool)
    .await
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(PairDeviceResponse {
        device_id: req.device_id,
        device_token: token,
        server_version: env!("CARGO_PKG_VERSION").to_string(),
    }))
}

async fn push_handler(
    State(state): State<InternalServerState>,
    headers: HeaderMap,
    Json(req): Json<SyncPushEnvelopeRequest>,
) -> Result<Json<SyncPushEnvelopeResponse>, (StatusCode, Json<ErrorBody>)> {
    let auth_device = authenticate_device(&state.pool, &headers).await?;
    if req.envelope.device_id != auth_device {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "device_id del lote no coincide con el token",
        ));
    }

    let batch_id_str = req.envelope.batch_id.to_string();
    if let Some(existing) =
        sqlx::query("SELECT server_seq FROM envelopes WHERE batch_id = ? LIMIT 1")
            .bind(&batch_id_str)
            .fetch_optional(&state.pool)
            .await
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    {
        let server_seq: i64 = existing.get("server_seq");
        return Ok(Json(SyncPushEnvelopeResponse {
            batch_id: req.envelope.batch_id,
            server_seq,
            already_existed: true,
        }));
    }

    let envelope_json = serde_json::to_string(&req.envelope)
        .map_err(|e| api_error(StatusCode::BAD_REQUEST, e.to_string()))?;
    let now = now_utc_ms();

    let res = sqlx::query(
        r#"
        INSERT INTO envelopes (batch_id, device_id, envelope_json, created_at_ms)
        VALUES (?, ?, ?, ?)
        "#,
    )
    .bind(&batch_id_str)
    .bind(auth_device.to_string())
    .bind(envelope_json)
    .bind(now)
    .execute(&state.pool)
    .await
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let server_seq = res.last_insert_rowid();
    let _ = sqlx::query(
        "UPDATE paired_devices SET last_seen_ms = ?, last_push_ms = ? WHERE device_id = ?",
    )
    .bind(now)
    .bind(now)
    .bind(auth_device.to_string())
    .execute(&state.pool)
    .await;

    let _ = state
        .live_tx
        .send(SseHubEvent::DataUpdated(LiveDataUpdatedEvent {
            latest_seq: server_seq,
            device_id: auth_device,
        }));

    Ok(Json(SyncPushEnvelopeResponse {
        batch_id: req.envelope.batch_id,
        server_seq,
        already_existed: false,
    }))
}

async fn pull_handler(
    State(state): State<InternalServerState>,
    headers: HeaderMap,
    Query(query): Query<PullQuery>,
) -> Result<Json<SyncPullEnvelopesResponse>, (StatusCode, Json<ErrorBody>)> {
    let auth_device = authenticate_device(&state.pool, &headers).await?;
    let limit = query.limit.clamp(1, 200);
    let fetch_limit = limit + 1;
    let exclude = query.exclude_device.map(|u| u.to_string());

    let rows = if let Some(excl) = exclude {
        sqlx::query(
            r#"
            SELECT server_seq, envelope_json
            FROM envelopes
            WHERE server_seq > ? AND device_id != ?
            ORDER BY server_seq ASC
            LIMIT ?
            "#,
        )
        .bind(query.since_seq)
        .bind(excl)
        .bind(fetch_limit)
        .fetch_all(&state.pool)
        .await
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    } else {
        sqlx::query(
            r#"
            SELECT server_seq, envelope_json
            FROM envelopes
            WHERE server_seq > ?
            ORDER BY server_seq ASC
            LIMIT ?
            "#,
        )
        .bind(query.since_seq)
        .bind(fetch_limit)
        .fetch_all(&state.pool)
        .await
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    };

    let has_more = i64::try_from(rows.len()).unwrap_or(0) > limit;
    let max_items = usize::try_from(limit).unwrap_or(50);

    let mut envelopes = Vec::with_capacity(rows.len().min(max_items));
    let mut latest_seq = query.since_seq;

    for row in rows.into_iter().take(max_items) {
        let seq: i64 = row.get("server_seq");
        let raw_json: String = row.get("envelope_json");
        let envelope: SyncEnvelope = serde_json::from_str(&raw_json)
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        latest_seq = latest_seq.max(seq);
        envelopes.push(pomodorum_sync_protocol::ServerEnvelopeItem {
            server_seq: seq,
            envelope,
        });
    }

    if envelopes.is_empty() {
        let max_row = sqlx::query("SELECT COALESCE(MAX(server_seq), 0) AS m FROM envelopes")
            .fetch_one(&state.pool)
            .await
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        let server_max: i64 = max_row.get("m");
        latest_seq = latest_seq.max(server_max);
    }

    let now = now_utc_ms();
    let _ = sqlx::query(
        "UPDATE paired_devices SET last_seen_ms = ?, last_pull_ms = ?, last_pull_seq = MAX(last_pull_seq, ?) WHERE device_id = ?",
    )
    .bind(now)
    .bind(now)
    .bind(latest_seq)
    .bind(auth_device.to_string())
    .execute(&state.pool)
    .await;

    Ok(Json(SyncPullEnvelopesResponse {
        latest_seq,
        has_more,
        envelopes,
    }))
}

async fn list_devices_handler(
    State(state): State<InternalServerState>,
    headers: HeaderMap,
) -> Result<Json<Vec<PairedDeviceInfo>>, (StatusCode, Json<ErrorBody>)> {
    let _auth_device = authenticate_device(&state.pool, &headers).await?;
    let rows = sqlx::query(
        "SELECT device_id, device_name, last_seen_ms FROM paired_devices ORDER BY created_at_ms ASC",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let id_raw: String = row.get("device_id");
        let device_id = Uuid::parse_str(&id_raw)
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        out.push(PairedDeviceInfo {
            device_id,
            device_name: row.get("device_name"),
            last_seen_ms: row.get("last_seen_ms"),
        });
    }
    Ok(Json(out))
}

async fn delete_device_handler(
    State(state): State<InternalServerState>,
    headers: HeaderMap,
    AxumPath(device_id): AxumPath<Uuid>,
) -> Result<StatusCode, (StatusCode, Json<ErrorBody>)> {
    let _auth_device = authenticate_device(&state.pool, &headers).await?;
    sqlx::query("DELETE FROM paired_devices WHERE device_id = ?")
        .bind(device_id.to_string())
        .execute(&state.pool)
        .await
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(StatusCode::NO_CONTENT)
}

async fn dashboard_html_handler() -> Html<&'static str> {
    Html(include_str!("dashboard.html"))
}

fn authenticate_dashboard(
    state: &InternalServerState,
    headers: &HeaderMap,
    peer_ip: Option<SocketAddr>,
) -> Result<(), (StatusCode, Json<ErrorBody>)> {
    let Some(expected) = state
        .pairing_secret
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Ok(());
    };

    let now = now_utc_ms();
    let client_key = client_rate_limit_key(headers, peer_ip);
    state.rate_limiter.check(&client_key, now)?;

    let provided = headers
        .get("x-pomodorum-secret")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            headers
                .get(axum::http::header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.strip_prefix("Bearer "))
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .unwrap_or("");

    if !constant_time_eq(provided.as_bytes(), expected.as_bytes()) {
        state.rate_limiter.record_failure(&client_key, now);
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(ErrorBody {
                error: "Secreto de emparejamiento requerido o incorrecto".to_string(),
                auth_required: Some(true),
            }),
        ));
    }
    state.rate_limiter.clear(&client_key);
    Ok(())
}

async fn query_db_size_bytes(pool: &SqlitePool) -> u64 {
    let page_count: i64 = sqlx::query("PRAGMA page_count")
        .fetch_one(pool)
        .await
        .map(|r| r.get::<i64, _>(0))
        .unwrap_or(0);
    let page_size: i64 = sqlx::query("PRAGMA page_size")
        .fetch_one(pool)
        .await
        .map(|r| r.get::<i64, _>(0))
        .unwrap_or(4096);
    u64::try_from(page_count.saturating_mul(page_size).max(0)).unwrap_or(0)
}

async fn dashboard_overview_handler(
    State(state): State<InternalServerState>,
    headers: HeaderMap,
    peer_ip: Option<Extension<ConnectInfo<SocketAddr>>>,
) -> Result<Json<DashboardOverview>, (StatusCode, Json<ErrorBody>)> {
    authenticate_dashboard(&state, &headers, peer_ip.map(|Extension(c)| c.0))?;
    let now = now_utc_ms();

    let latest_seq_row = sqlx::query(
        "SELECT COUNT(*) AS total_cnt, COALESCE(MAX(server_seq), 0) AS max_seq FROM envelopes",
    )
    .fetch_one(&state.pool)
    .await
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let total_envelopes = u64::try_from(latest_seq_row.get::<i64, _>("total_cnt")).unwrap_or(0);
    let latest_seq = latest_seq_row.get::<i64, _>("max_seq");
    let db_size_bytes = query_db_size_bytes(&state.pool).await;

    let counts_rows =
        sqlx::query("SELECT device_id, COUNT(*) AS cnt FROM envelopes GROUP BY device_id")
            .fetch_all(&state.pool)
            .await
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let mut pushed_by_device: BTreeMap<String, u64> = BTreeMap::new();
    for r in counts_rows {
        let did: String = r.get("device_id");
        let cnt = u64::try_from(r.get::<i64, _>("cnt")).unwrap_or(0);
        pushed_by_device.insert(did, cnt);
    }

    let dev_rows = sqlx::query(
        r#"
        SELECT device_id, device_name, created_at_ms, last_seen_ms, last_push_ms, last_pull_ms, last_pull_seq
        FROM paired_devices
        ORDER BY COALESCE(last_seen_ms, created_at_ms) DESC
        "#,
    )
    .fetch_all(&state.pool)
    .await
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let mut devices = Vec::with_capacity(dev_rows.len());
    let mut device_names: BTreeMap<String, String> = BTreeMap::new();
    let mut online_5m = 0_u64;
    let mut active_24h = 0_u64;

    for row in dev_rows {
        let id_raw: String = row.get("device_id");
        let device_id = Uuid::parse_str(&id_raw)
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        let device_name: String = row.get("device_name");
        device_names.insert(id_raw.clone(), device_name.clone());

        let created_at_ms: i64 = row.get("created_at_ms");
        let last_seen_ms: Option<i64> = row.get("last_seen_ms");
        let last_push_ms: Option<i64> = row.get("last_push_ms");
        let last_pull_ms: Option<i64> = row.get("last_pull_ms");
        let last_pull_seq: i64 = row.get("last_pull_seq");

        let age_ms = last_seen_ms.map(|ts| now.saturating_sub(ts));
        let status = match age_ms {
            Some(a) if a <= 5 * 60 * 1000 => {
                online_5m = online_5m.saturating_add(1);
                active_24h = active_24h.saturating_add(1);
                "online".to_string()
            }
            Some(a) if a <= 24 * 60 * 60 * 1000 => {
                active_24h = active_24h.saturating_add(1);
                "recent".to_string()
            }
            _ => "idle".to_string(),
        };

        let envelopes_pushed = pushed_by_device.get(&id_raw).copied().unwrap_or(0);
        let behind_by_seq = (latest_seq - last_pull_seq).max(0);

        devices.push(DashboardDeviceSummary {
            device_id,
            device_name,
            created_at_ms,
            last_seen_ms,
            last_push_ms,
            last_pull_ms,
            last_pull_seq,
            envelopes_pushed,
            behind_by_seq,
            status,
        });
    }

    let encrypted_envelopes = u64::try_from(
        sqlx::query("SELECT COUNT(*) FROM envelopes WHERE envelope_json LIKE '%xchacha20_poly1305_argon2id%'")
            .fetch_one(&state.pool)
            .await
            .map(|r| r.get::<i64, _>(0))
            .unwrap_or(0),
    )
    .unwrap_or(0);
    let plaintext_envelopes = total_envelopes.saturating_sub(encrypted_envelopes);

    let act_rows = sqlx::query(
        r#"
        SELECT server_seq, batch_id, device_id, envelope_json, created_at_ms
        FROM envelopes
        ORDER BY server_seq DESC
        LIMIT 25
        "#,
    )
    .fetch_all(&state.pool)
    .await
    .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let mut recent_activity = Vec::with_capacity(act_rows.len());
    for row in act_rows {
        let server_seq: i64 = row.get("server_seq");
        let batch_id_raw: String = row.get("batch_id");
        let device_id_raw: String = row.get("device_id");
        let raw_json: String = row.get("envelope_json");
        let created_at_ms: i64 = row.get("created_at_ms");
        let payload_bytes = raw_json.len();

        let batch_id = Uuid::parse_str(&batch_id_raw)
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        let device_id = Uuid::parse_str(&device_id_raw)
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

        let env: SyncEnvelope = serde_json::from_str(&raw_json)
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        let device_name = device_names
            .get(&device_id_raw)
            .cloned()
            .unwrap_or_else(|| env.device_name.clone());

        let (encrypted, operations_count, entity_summary) = match &env.payload {
            SyncBatchPayload::EncryptedXChaCha20 { .. } => (true, None, Vec::new()),
            SyncBatchPayload::Plaintext { operations } => {
                let mut counts: BTreeMap<String, usize> = BTreeMap::new();
                for op in operations {
                    *counts
                        .entry(op.entity_type.as_str().to_string())
                        .or_insert(0) += 1;
                }
                let summary = counts
                    .into_iter()
                    .map(|(entity_type, count)| DashboardEntityCount { entity_type, count })
                    .collect();
                (false, Some(operations.len()), summary)
            }
        };

        recent_activity.push(DashboardActivityItem {
            server_seq,
            batch_id,
            device_id,
            device_name,
            created_at_ms,
            payload_bytes,
            is_checkpoint: env.is_checkpoint,
            encrypted,
            operations_count,
            entity_summary,
        });
    }

    let (last_push_at_ms, last_push_device_id, last_push_device_name) =
        if let Some(first) = recent_activity.first() {
            (
                Some(first.created_at_ms),
                Some(first.device_id),
                Some(first.device_name.clone()),
            )
        } else {
            (None, None, None)
        };

    let uptime_secs =
        u64::try_from(now.saturating_sub(state.started_at_ms).max(0) / 1000).unwrap_or(0);
    let auth_protected = state
        .pairing_secret
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());

    let live_resp = load_live_state_with_ttl(&state.pool, Some(&state.live_tx), now)
        .await
        .ok();
    let live_session = live_resp.map(|resp| LiveSessionSummary {
        active: resp.state.phase != LiveSessionPhase::Idle,
        phase: resp.state.phase,
        owner_device_name: resp.state.owner_device_name,
        revision: resp.state.revision,
        updated_at_server_ms: resp.state.anchor_server_ms,
        encrypted: matches!(
            resp.state.details,
            Some(LiveSessionDetailsPayload::EncryptedXChaCha20 { .. })
        ),
    });

    Ok(Json(DashboardOverview {
        server: DashboardServerInfo {
            version: env!("CARGO_PKG_VERSION").to_string(),
            protocol_version: SYNC_PROTOCOL_VERSION,
            started_at_ms: state.started_at_ms,
            uptime_secs,
            server_time_ms: now,
            auth_protected,
            db_size_bytes,
        },
        summary: DashboardSummary {
            total_devices: u64::try_from(devices.len()).unwrap_or(0),
            online_devices_5m: online_5m,
            active_devices_24h: active_24h,
            total_envelopes,
            latest_seq,
            encrypted_envelopes,
            plaintext_envelopes,
            last_push_at_ms,
            last_push_device_id,
            last_push_device_name,
        },
        devices,
        recent_activity,
        live_session,
    }))
}

async fn dashboard_delete_device_handler(
    State(state): State<InternalServerState>,
    headers: HeaderMap,
    peer_ip: Option<Extension<ConnectInfo<SocketAddr>>>,
    AxumPath(device_id): AxumPath<Uuid>,
) -> Result<StatusCode, (StatusCode, Json<ErrorBody>)> {
    authenticate_dashboard(&state, &headers, peer_ip.map(|Extension(c)| c.0))?;
    sqlx::query("DELETE FROM paired_devices WHERE device_id = ?")
        .bind(device_id.to_string())
        .execute(&state.pool)
        .await
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(StatusCode::NO_CONTENT)
}

/// Compacta de forma segura sobres ya descargados por todos los dispositivos emparejados,
/// conservando al menos `keep_tail` sobres recientes y ejecutando `PRAGMA wal_checkpoint(TRUNCATE)` si hubo poda.
pub async fn compact_envelopes_safely(
    pool: &SqlitePool,
    keep_tail: i64,
) -> Result<DashboardCompactResponse, String> {
    let clamped_tail = keep_tail.clamp(10, 1_000);

    let latest_seq: i64 = sqlx::query("SELECT COALESCE(MAX(server_seq), 0) FROM envelopes")
        .fetch_one(pool)
        .await
        .map(|r| r.get::<i64, _>(0))
        .map_err(|e| e.to_string())?;

    let min_device_pull_seq: i64 =
        sqlx::query("SELECT COALESCE(MIN(last_pull_seq), ?) FROM paired_devices")
            .bind(latest_seq)
            .fetch_one(pool)
            .await
            .map(|r| r.get::<i64, _>(0))
            .map_err(|e| e.to_string())?;

    let tail_cutoff = latest_seq.saturating_sub(clamped_tail).max(0);
    let pruned_up_to_seq = min_device_pull_seq.min(tail_cutoff).max(0);

    let deleted_envelopes = if pruned_up_to_seq > 0 {
        let res = sqlx::query("DELETE FROM envelopes WHERE server_seq <= ?")
            .bind(pruned_up_to_seq)
            .execute(pool)
            .await
            .map_err(|e| e.to_string())?;
        let deleted = res.rows_affected();
        if deleted > 0 {
            let _ = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
                .execute(pool)
                .await;
        }
        deleted
    } else {
        0
    };

    let remaining_envelopes = u64::try_from(
        sqlx::query("SELECT COUNT(*) FROM envelopes")
            .fetch_one(pool)
            .await
            .map(|r| r.get::<i64, _>(0))
            .map_err(|e| e.to_string())?,
    )
    .unwrap_or(0);
    let db_size_bytes = query_db_size_bytes(pool).await;

    Ok(DashboardCompactResponse {
        deleted_envelopes,
        remaining_envelopes,
        pruned_up_to_seq,
        min_device_pull_seq,
        db_size_bytes,
    })
}

/// Ejecuta mantenimiento periódico 24/7 (compactación segura + `PRAGMA wal_checkpoint(TRUNCATE)`).
pub async fn run_server_maintenance(
    pool: &SqlitePool,
    keep_tail: i64,
) -> Result<DashboardCompactResponse, String> {
    let report = compact_envelopes_safely(pool, keep_tail).await?;
    sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok(report)
}

/// Arranca un bucle periódico en segundo plano para compactar sobres y truncar el WAL (RNF-12).
pub fn spawn_maintenance_loop(
    pool: SqlitePool,
    interval: std::time::Duration,
    keep_tail: i64,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(interval);
        ticker.tick().await;
        loop {
            ticker.tick().await;
            match run_server_maintenance(&pool, keep_tail).await {
                Ok(report) => {
                    if report.deleted_envelopes > 0 {
                        tracing::info!(
                            deleted = report.deleted_envelopes,
                            remaining = report.remaining_envelopes,
                            pruned_up_to_seq = report.pruned_up_to_seq,
                            "mantenimiento periódico sync-server completado"
                        );
                    }
                }
                Err(err) => {
                    tracing::warn!(%err, "error en mantenimiento periódico sync-server");
                }
            }
        }
    })
}

async fn dashboard_compact_handler(
    State(state): State<InternalServerState>,
    headers: HeaderMap,
    peer_ip: Option<Extension<ConnectInfo<SocketAddr>>>,
    req: Option<Json<CompactRequest>>,
) -> Result<Json<DashboardCompactResponse>, (StatusCode, Json<ErrorBody>)> {
    authenticate_dashboard(&state, &headers, peer_ip.map(|Extension(c)| c.0))?;
    let keep_tail = req
        .and_then(|j| j.0.keep_tail)
        .unwrap_or(50)
        .clamp(10, 1_000) as i64;

    compact_envelopes_safely(&state.pool, keep_tail)
        .await
        .map(Json)
        .map_err(|err| api_error(StatusCode::INTERNAL_SERVER_ERROR, err))
}

fn live_phase_str(phase: LiveSessionPhase) -> &'static str {
    match phase {
        LiveSessionPhase::Idle => "idle",
        LiveSessionPhase::Breathing => "breathing",
        LiveSessionPhase::Focusing => "focusing",
        LiveSessionPhase::Paused => "paused",
        LiveSessionPhase::FocusOverflow => "focus_overflow",
        LiveSessionPhase::OnBreak => "on_break",
        LiveSessionPhase::BreakOverflow => "break_overflow",
    }
}

fn parse_live_phase(raw: &str) -> LiveSessionPhase {
    match raw {
        "breathing" => LiveSessionPhase::Breathing,
        "focusing" => LiveSessionPhase::Focusing,
        "paused" => LiveSessionPhase::Paused,
        "focus_overflow" => LiveSessionPhase::FocusOverflow,
        "on_break" => LiveSessionPhase::OnBreak,
        "break_overflow" => LiveSessionPhase::BreakOverflow,
        _ => LiveSessionPhase::Idle,
    }
}

fn live_break_str(kind: LiveBreakKind) -> &'static str {
    match kind {
        LiveBreakKind::Short => "short",
        LiveBreakKind::Long => "long",
    }
}

fn parse_live_break(raw: Option<String>) -> Option<LiveBreakKind> {
    match raw.as_deref() {
        Some("short") => Some(LiveBreakKind::Short),
        Some("long") => Some(LiveBreakKind::Long),
        _ => None,
    }
}

fn live_ttl_ms(planned_duration_ms: u64) -> i64 {
    let raw = planned_duration_ms
        .saturating_add(4 * 3_600_000)
        .max(8 * 3_600_000);
    i64::try_from(raw).unwrap_or(i64::MAX)
}

fn row_to_live_state(row: &sqlx::sqlite::SqliteRow) -> LiveSessionState {
    let session_id: Option<String> = row.get("session_id");
    let phase_raw: String = row.get("phase");
    let break_raw: Option<String> = row.get("break_kind");
    let owner_raw: String = row.get("owner_device_id");
    let updated_by_raw: String = row.get("updated_by_device_id");
    let details_json: Option<String> = row.get("details_json");

    LiveSessionState {
        revision: row.get("revision"),
        session_id: session_id.and_then(|s| Uuid::parse_str(&s).ok()),
        phase: parse_live_phase(&phase_raw),
        break_kind: parse_live_break(break_raw),
        planned_duration_ms: u64::try_from(row.get::<i64, _>("planned_duration_ms").max(0))
            .unwrap_or(0),
        remaining_at_anchor_ms: u64::try_from(row.get::<i64, _>("remaining_at_anchor_ms").max(0))
            .unwrap_or(0),
        overtime_at_anchor_ms: u64::try_from(row.get::<i64, _>("overtime_at_anchor_ms").max(0))
            .unwrap_or(0),
        paused_total_ms: u64::try_from(row.get::<i64, _>("paused_total_ms").max(0)).unwrap_or(0),
        anchor_server_ms: row.get("anchor_server_ms"),
        owner_device_id: Uuid::parse_str(&owner_raw).unwrap_or_else(|_| Uuid::nil()),
        owner_device_name: row.get("owner_device_name"),
        updated_by_device_id: Uuid::parse_str(&updated_by_raw).unwrap_or_else(|_| Uuid::nil()),
        details: details_json
            .and_then(|raw| serde_json::from_str::<LiveSessionDetailsPayload>(&raw).ok()),
    }
}

async fn load_live_state_raw(pool: &SqlitePool) -> Result<LiveSessionState, String> {
    let row = sqlx::query(
        r#"
        SELECT revision, session_id, phase, break_kind, planned_duration_ms,
               remaining_at_anchor_ms, overtime_at_anchor_ms, paused_total_ms,
               anchor_server_ms, owner_device_id, owner_device_name,
               updated_by_device_id, details_json
        FROM live_session_state
        WHERE id = 1
        "#,
    )
    .fetch_one(pool)
    .await
    .map_err(|e| e.to_string())?;
    Ok(row_to_live_state(&row))
}

async fn load_live_state_with_ttl(
    pool: &SqlitePool,
    live_tx: Option<&broadcast::Sender<SseHubEvent>>,
    now_ms: i64,
) -> Result<LiveSessionServerResponse, String> {
    let current = load_live_state_raw(pool).await?;
    if current.phase != LiveSessionPhase::Idle
        && current.anchor_server_ms > 0
        && now_ms.saturating_sub(current.anchor_server_ms)
            > live_ttl_ms(current.planned_duration_ms)
    {
        let res = sqlx::query(
            r#"
            UPDATE live_session_state
            SET revision = revision + 1,
                session_id = NULL,
                phase = 'idle',
                break_kind = NULL,
                planned_duration_ms = 0,
                remaining_at_anchor_ms = 0,
                overtime_at_anchor_ms = 0,
                paused_total_ms = 0,
                anchor_server_ms = ?,
                owner_device_id = '',
                owner_device_name = '',
                updated_by_device_id = '',
                details_json = NULL
            WHERE id = 1 AND revision = ?
            "#,
        )
        .bind(now_ms)
        .bind(current.revision)
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;

        let next = load_live_state_raw(pool).await?;
        let resp = LiveSessionServerResponse {
            server_time_ms: now_ms,
            state: next,
        };
        if res.rows_affected() > 0 {
            if let Some(tx) = live_tx {
                let _ = tx.send(SseHubEvent::State(Box::new(resp.clone())));
            }
        }
        return Ok(resp);
    }

    Ok(LiveSessionServerResponse {
        server_time_ms: now_ms,
        state: current,
    })
}

async fn get_live_session_handler(
    State(state): State<InternalServerState>,
    headers: HeaderMap,
) -> Result<Json<LiveSessionServerResponse>, (StatusCode, Json<ErrorBody>)> {
    let _device_id = authenticate_device(&state.pool, &headers).await?;
    let now = now_utc_ms();
    let resp = load_live_state_with_ttl(&state.pool, Some(&state.live_tx), now)
        .await
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(resp))
}

async fn put_live_session_handler(
    State(state): State<InternalServerState>,
    headers: HeaderMap,
    Json(req): Json<PutLiveSessionRequest>,
) -> Response {
    let device_id = match authenticate_device(&state.pool, &headers).await {
        Ok(id) => id,
        Err(err) => return err.into_response(),
    };

    let now = now_utc_ms();
    let _ = load_live_state_with_ttl(&state.pool, Some(&state.live_tx), now).await;

    let details_json = req
        .details
        .as_ref()
        .and_then(|d| serde_json::to_string(d).ok());

    let planned = i64::try_from(req.planned_duration_ms).unwrap_or(i64::MAX);
    let remaining = i64::try_from(req.remaining_at_anchor_ms).unwrap_or(i64::MAX);
    let overtime = i64::try_from(req.overtime_at_anchor_ms).unwrap_or(i64::MAX);
    let paused = i64::try_from(req.paused_total_ms).unwrap_or(i64::MAX);

    let res = sqlx::query(
        r#"
        UPDATE live_session_state
        SET revision = revision + 1,
            session_id = ?,
            phase = ?,
            break_kind = ?,
            planned_duration_ms = ?,
            remaining_at_anchor_ms = ?,
            overtime_at_anchor_ms = ?,
            paused_total_ms = ?,
            anchor_server_ms = ?,
            owner_device_id = ?,
            owner_device_name = ?,
            updated_by_device_id = ?,
            details_json = ?
        WHERE id = 1 AND revision = ?
        "#,
    )
    .bind(req.session_id.map(|u| u.to_string()))
    .bind(live_phase_str(req.phase))
    .bind(req.break_kind.map(live_break_str))
    .bind(planned)
    .bind(remaining)
    .bind(overtime)
    .bind(paused)
    .bind(now)
    .bind(req.owner_device_id.to_string())
    .bind(&req.owner_device_name)
    .bind(device_id.to_string())
    .bind(details_json)
    .bind(req.expected_revision)
    .execute(&state.pool)
    .await;

    let rows_affected = match res {
        Ok(done) => done.rows_affected(),
        Err(_) => 0,
    };

    let latest = load_live_state_raw(&state.pool)
        .await
        .unwrap_or(LiveSessionState {
            revision: 0,
            session_id: None,
            phase: LiveSessionPhase::Idle,
            break_kind: None,
            planned_duration_ms: 0,
            remaining_at_anchor_ms: 0,
            overtime_at_anchor_ms: 0,
            paused_total_ms: 0,
            anchor_server_ms: 0,
            owner_device_id: Uuid::nil(),
            owner_device_name: String::new(),
            updated_by_device_id: Uuid::nil(),
            details: None,
        });

    let resp = LiveSessionServerResponse {
        server_time_ms: now,
        state: latest,
    };

    if rows_affected == 0 {
        return (StatusCode::CONFLICT, Json(resp)).into_response();
    }

    let _ = state
        .live_tx
        .send(SseHubEvent::State(Box::new(resp.clone())));
    Json(resp).into_response()
}

async fn stream_live_session_handler(
    State(state): State<InternalServerState>,
    headers: HeaderMap,
) -> Result<Response, (StatusCode, Json<ErrorBody>)> {
    let _device_id = authenticate_device(&state.pool, &headers).await?;
    let (tx, rx) = mpsc::channel::<Result<Event, std::convert::Infallible>>(32);
    let mut bcast_rx = state.live_tx.subscribe();
    let pool = state.pool.clone();
    let live_tx = state.live_tx.clone();

    tokio::spawn(async move {
        let now = now_utc_ms();
        if let Ok(initial) = load_live_state_with_ttl(&pool, Some(&live_tx), now).await {
            if let Ok(json) = serde_json::to_string(&initial) {
                let ev = Event::default().event("state").data(json);
                if tx.send(Ok(ev)).await.is_err() {
                    return;
                }
            }
        }

        loop {
            match bcast_rx.recv().await {
                Ok(SseHubEvent::State(msg)) => {
                    if let Ok(json) = serde_json::to_string(&msg) {
                        let ev = Event::default().event("state").data(json);
                        if tx.send(Ok(ev)).await.is_err() {
                            break;
                        }
                    }
                }
                Ok(SseHubEvent::DataUpdated(ev_payload)) => {
                    if let Ok(json) = serde_json::to_string(&ev_payload) {
                        let ev = Event::default().event("data_updated").data(json);
                        if tx.send(Ok(ev)).await.is_err() {
                            break;
                        }
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    let now = now_utc_ms();
                    if let Ok(latest) = load_live_state_with_ttl(&pool, None, now).await {
                        if let Ok(json) = serde_json::to_string(&latest) {
                            let ev = Event::default().event("state").data(json);
                            if tx.send(Ok(ev)).await.is_err() {
                                break;
                            }
                        }
                    }
                }
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    });

    let mut resp = Sse::new(ReceiverStream::new(rx))
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
        .into_response();
    let resp_headers = resp.headers_mut();
    resp_headers.insert(
        axum::http::header::CACHE_CONTROL,
        HeaderValue::from_static("no-cache, no-transform"),
    );
    resp_headers.insert(
        HeaderName::from_static("x-accel-buffering"),
        HeaderValue::from_static("no"),
    );
    Ok(resp)
}
