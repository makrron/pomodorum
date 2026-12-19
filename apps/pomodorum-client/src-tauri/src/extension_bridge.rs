//! Bridge HTTP local autenticado en `127.0.0.1` para la extensión WebExtension MV3.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::{DefaultBodyLimit, State};
use axum::http::header::{AUTHORIZATION, ORIGIN};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, options, post};
use axum::{Json, Router};
use pomodorum_app::AppService;
use pomodorum_domain::{ExtensionBridgeStatus, ExtensionSyncSummary, ExtensionTodaySummary};
use pomodorum_sync_client::SyncCoordinator;
use serde::{Deserialize, Serialize};
use tokio::net::TcpListener;
use uuid::Uuid;

pub const DEFAULT_EXTENSION_BRIDGE_PORT: u16 = 47821;
const TOKEN_FILENAME: &str = "extension-bridge.json";
const MAX_BODY_BYTES: usize = 64 * 1024;
const EXTENSION_TOKEN_HEADER: &str = "x-pomodorum-token";

#[derive(Clone, Serialize, Deserialize)]
struct PersistedBridgeToken {
    token: String,
}

#[derive(Deserialize)]
struct QuickBlockRequest {
    pattern: String,
    #[serde(default)]
    use_active_category: bool,
}

#[derive(Serialize)]
struct ErrorBody {
    error: String,
}

#[derive(Clone)]
struct BridgeRouterState {
    service: Arc<AppService>,
    sync_coordinator: Arc<SyncCoordinator>,
    sync_in_progress: Arc<AtomicBool>,
    token: Arc<RwLock<String>>,
    last_heartbeat_ms: Arc<AtomicI64>,
    on_mutation: Arc<dyn Fn() + Send + Sync>,
    on_focus_window: Arc<dyn Fn() + Send + Sync>,
}

struct SyncFlagGuard<'a>(&'a AtomicBool);

impl Drop for SyncFlagGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

/// Estado gestionado en Tauri del bridge local para la extensión WebExtension MV3.
pub struct ExtensionBridgeState {
    pub port: Option<u16>,
    data_dir: PathBuf,
    token: Arc<RwLock<String>>,
    last_heartbeat_ms: Arc<AtomicI64>,
    task_handle: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl ExtensionBridgeState {
    pub fn disabled(data_dir: PathBuf) -> Self {
        Self {
            port: None,
            data_dir,
            token: Arc::new(RwLock::new(String::new())),
            last_heartbeat_ms: Arc::new(AtomicI64::new(0)),
            task_handle: Mutex::new(None),
        }
    }

    pub fn current_token(&self) -> Option<String> {
        self.token
            .read()
            .ok()
            .map(|g| g.clone())
            .filter(|t| !t.is_empty())
    }

    pub fn rotate_token(&self) -> Result<String, String> {
        let next = generate_token();
        let token_path = self.data_dir.join(TOKEN_FILENAME);
        persist_token(&token_path, &next).map_err(|e| e.to_string())?;
        if let Ok(mut guard) = self.token.write() {
            *guard = next.clone();
        }
        self.last_heartbeat_ms.store(0, Ordering::Relaxed);
        Ok(next)
    }

    pub async fn status(&self, service: &AppService) -> ExtensionBridgeStatus {
        let _ = service;
        let hb = self.last_heartbeat_ms.load(Ordering::Relaxed);
        let token = self.current_token();
        let pairing_uri = match (self.port, token.as_deref()) {
            (Some(port), Some(tok)) => Some(build_pairing_uri(port, tok)),
            _ => None,
        };
        ExtensionBridgeStatus {
            running: self.port.is_some() && token.is_some(),
            port: self.port,
            token,
            pairing_uri,
            last_heartbeat_ms: (hb > 0).then_some(hb),
        }
    }

    pub fn cleanup(&self) {
        if let Ok(mut guard) = self.task_handle.lock() {
            if let Some(handle) = guard.take() {
                handle.abort();
            }
        }
    }
}

/// Construye el URI de emparejamiento rápido para la extensión WebExtension.
pub fn build_pairing_uri(port: u16, token: &str) -> String {
    format!("pomodorum-ext://127.0.0.1:{port}?token={token}")
}

/// Comprueba si la cabecera `Origin` pertenece a una extensión de navegador permitida o está ausente.
pub fn is_allowed_extension_origin(origin: Option<&str>) -> bool {
    let Some(raw) = origin else {
        return true;
    };
    let lower = raw.trim().to_ascii_lowercase();
    lower.starts_with("chrome-extension://")
        || lower.starts_with("moz-extension://")
        || lower.starts_with("safari-web-extension://")
}

/// Comparación en tiempo constante para tokens locales.
pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let a_bytes = a.as_bytes();
    let b_bytes = b.as_bytes();
    if a_bytes.len() != b_bytes.len() {
        return false;
    }
    let mut diff = 0_u8;
    for (x, y) in a_bytes.iter().zip(b_bytes.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn generate_token() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

fn load_or_create_token(path: &Path) -> std::io::Result<String> {
    if let Ok(raw) = std::fs::read_to_string(path) {
        if let Ok(parsed) = serde_json::from_str::<PersistedBridgeToken>(&raw) {
            let trimmed = parsed.token.trim();
            if trimmed.len() >= 32 {
                return Ok(trimmed.to_string());
            }
        }
    }
    let token = generate_token();
    persist_token(path, &token)?;
    Ok(token)
}

fn persist_token(path: &Path, token: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let payload = serde_json::to_string_pretty(&PersistedBridgeToken {
        token: token.to_string(),
    })
    .unwrap_or_default();
    std::fs::write(path, payload)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn now_utc_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

fn extract_request_token(headers: &HeaderMap) -> Option<String> {
    if let Some(val) = headers
        .get(EXTENSION_TOKEN_HEADER)
        .and_then(|v| v.to_str().ok())
    {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    if let Some(auth) = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        if let Some(bearer) = auth
            .trim()
            .strip_prefix("Bearer ")
            .or_else(|| auth.trim().strip_prefix("bearer "))
        {
            let trimmed = bearer.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn attach_cors_headers(resp: &mut Response, origin: Option<&str>) {
    let headers = resp.headers_mut();
    if let Some(orig) = origin {
        if is_allowed_extension_origin(Some(orig)) {
            if let Ok(val) = HeaderValue::from_str(orig.trim()) {
                headers.insert("access-control-allow-origin", val);
            }
        }
    }
    headers.insert(
        "access-control-allow-methods",
        HeaderValue::from_static("GET, POST, OPTIONS"),
    );
    headers.insert(
        "access-control-allow-headers",
        HeaderValue::from_static("Content-Type, Authorization, X-Pomodorum-Token"),
    );
    headers.insert(
        HeaderName::from_static("vary"),
        HeaderValue::from_static("Origin"),
    );
}

fn validate_origin_and_token(
    headers: &HeaderMap,
    state: &BridgeRouterState,
) -> Result<Option<String>, Response> {
    let origin = headers
        .get(ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string());

    if !is_allowed_extension_origin(origin.as_deref()) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(ErrorBody {
                error: "Origen no autorizado para el bridge de extensión".to_string(),
            }),
        )
            .into_response());
    }

    let expected = state.token.read().map(|g| g.clone()).unwrap_or_default();
    let provided = extract_request_token(headers).unwrap_or_default();
    if expected.is_empty() || !constant_time_eq(&provided, &expected) {
        let mut resp = (
            StatusCode::UNAUTHORIZED,
            Json(ErrorBody {
                error: "Token de extensión inválido o ausente".to_string(),
            }),
        )
            .into_response();
        attach_cors_headers(&mut resp, origin.as_deref());
        return Err(resp);
    }

    Ok(origin)
}

async fn preflight_handler(headers: HeaderMap) -> Response {
    let origin = headers
        .get(ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string());
    if !is_allowed_extension_origin(origin.as_deref()) {
        return (
            StatusCode::FORBIDDEN,
            Json(ErrorBody {
                error: "Origen no autorizado".to_string(),
            }),
        )
            .into_response();
    }
    let mut resp = StatusCode::NO_CONTENT.into_response();
    attach_cors_headers(&mut resp, origin.as_deref());
    resp
}

async fn get_state_handler(State(state): State<BridgeRouterState>, headers: HeaderMap) -> Response {
    let origin = match validate_origin_and_token(&headers, &state) {
        Ok(o) => o,
        Err(resp) => return resp,
    };
    state
        .last_heartbeat_ms
        .store(now_utc_ms(), Ordering::Relaxed);

    let mut resp = match state.service.extension_blocker_state().await {
        Ok(mut payload) => {
            let syncing = state.sync_in_progress.load(Ordering::Relaxed);
            if let Ok(sync_st) = state.sync_coordinator.status().await {
                payload.sync = Some(ExtensionSyncSummary {
                    mode: sync_st.mode.as_str().to_string(),
                    device_name: sync_st.device_name,
                    e2ee_enabled: sync_st.e2ee_enabled,
                    auto_sync_enabled: sync_st.auto_sync_enabled,
                    pending_outbox_count: sync_st.pending_outbox_count,
                    last_sync_at_ms: sync_st.last_sync_at_ms,
                    last_error: sync_st.last_error,
                    syncing,
                });
            }
            if let (Ok(summary), Ok(prefs)) = (
                state.service.today_summary().await,
                state.service.get_preferences().await,
            ) {
                payload.today = Some(ExtensionTodaySummary {
                    completed_focus_sessions: summary.completed_focus_sessions,
                    total_focus_mins: summary.total_focus_ms / 60_000,
                    daily_goal_sessions: prefs.daily_goal_sessions,
                });
            }
            if let Ok(rules) = state.service.list_block_rules().await {
                payload.blocked_rules_count =
                    u32::try_from(rules.iter().filter(|r| r.enabled).count()).unwrap_or(0);
            }
            (StatusCode::OK, Json(payload)).into_response()
        }
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorBody {
                error: err.to_string(),
            }),
        )
            .into_response(),
    };
    attach_cors_headers(&mut resp, origin.as_deref());
    resp
}

async fn post_quick_block_handler(
    State(state): State<BridgeRouterState>,
    headers: HeaderMap,
    Json(body): Json<QuickBlockRequest>,
) -> Response {
    let origin = match validate_origin_and_token(&headers, &state) {
        Ok(o) => o,
        Err(resp) => return resp,
    };
    state
        .last_heartbeat_ms
        .store(now_utc_ms(), Ordering::Relaxed);

    let mut resp = match state
        .service
        .quick_block_website_from_extension(body.pattern, body.use_active_category)
        .await
    {
        Ok(rule) => {
            (state.on_mutation)();
            (StatusCode::OK, Json(rule)).into_response()
        }
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(ErrorBody {
                error: err.to_string(),
            }),
        )
            .into_response(),
    };
    attach_cors_headers(&mut resp, origin.as_deref());
    resp
}

async fn post_focus_window_handler(
    State(state): State<BridgeRouterState>,
    headers: HeaderMap,
) -> Response {
    let origin = match validate_origin_and_token(&headers, &state) {
        Ok(o) => o,
        Err(resp) => return resp,
    };
    state
        .last_heartbeat_ms
        .store(now_utc_ms(), Ordering::Relaxed);
    (state.on_focus_window)();
    let mut resp = (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response();
    attach_cors_headers(&mut resp, origin.as_deref());
    resp
}

async fn post_blocked_alert_handler(
    State(state): State<BridgeRouterState>,
    headers: HeaderMap,
) -> Response {
    let origin = match validate_origin_and_token(&headers, &state) {
        Ok(o) => o,
        Err(resp) => return resp,
    };
    state
        .last_heartbeat_ms
        .store(now_utc_ms(), Ordering::Relaxed);

    let mut resp = match state.service.play_distraction_blocked_sound().await {
        Ok(played) => (
            StatusCode::OK,
            Json(serde_json::json!({ "played": played })),
        )
            .into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorBody {
                error: err.to_string(),
            }),
        )
            .into_response(),
    };
    attach_cors_headers(&mut resp, origin.as_deref());
    resp
}

async fn post_sync_now_handler(
    State(state): State<BridgeRouterState>,
    headers: HeaderMap,
) -> Response {
    let origin = match validate_origin_and_token(&headers, &state) {
        Ok(o) => o,
        Err(resp) => return resp,
    };
    state
        .last_heartbeat_ms
        .store(now_utc_ms(), Ordering::Relaxed);

    state.sync_in_progress.store(true, Ordering::Relaxed);
    let _guard = SyncFlagGuard(&state.sync_in_progress);

    let mut resp = match state.sync_coordinator.sync_now().await {
        Ok(report) => {
            if report.applied > 0 {
                state.service.sync_platform_block_rules().await;
            }
            (state.on_mutation)();
            (StatusCode::OK, Json(report)).into_response()
        }
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(ErrorBody {
                error: err.to_string(),
            }),
        )
            .into_response(),
    };
    attach_cors_headers(&mut resp, origin.as_deref());
    resp
}

/// Arranca el bridge HTTP local en `127.0.0.1:47821` (con fallback a `:0`) y devuelve su estado gestionado.
pub async fn spawn_extension_bridge(
    service: Arc<AppService>,
    sync_coordinator: Arc<SyncCoordinator>,
    data_dir: PathBuf,
    on_mutation: Arc<dyn Fn() + Send + Sync>,
    on_focus_window: Arc<dyn Fn() + Send + Sync>,
) -> Result<ExtensionBridgeState, String> {
    let token_path = data_dir.join(TOKEN_FILENAME);
    let initial_token = load_or_create_token(&token_path).map_err(|e| e.to_string())?;
    let token = Arc::new(RwLock::new(initial_token));
    let last_heartbeat_ms = Arc::new(AtomicI64::new(0));
    let sync_in_progress = Arc::new(AtomicBool::new(false));

    let preferred_addr = SocketAddr::from(([127, 0, 0, 1], DEFAULT_EXTENSION_BRIDGE_PORT));
    let listener = match TcpListener::bind(preferred_addr).await {
        Ok(l) => l,
        Err(_) => TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| e.to_string())?,
    };
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();

    let router_state = BridgeRouterState {
        service,
        sync_coordinator,
        sync_in_progress,
        token: Arc::clone(&token),
        last_heartbeat_ms: Arc::clone(&last_heartbeat_ms),
        on_mutation,
        on_focus_window,
    };

    let app = Router::new()
        .route(
            "/v1/state",
            get(get_state_handler).options(preflight_handler),
        )
        .route(
            "/v1/rules/quick-block",
            post(post_quick_block_handler).options(preflight_handler),
        )
        .route(
            "/v1/focus-window",
            post(post_focus_window_handler).options(preflight_handler),
        )
        .route(
            "/v1/blocked-alert",
            post(post_blocked_alert_handler).options(preflight_handler),
        )
        .route(
            "/v1/sync/now",
            post(post_sync_now_handler).options(preflight_handler),
        )
        .route("/v1/health", options(preflight_handler))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .with_state(router_state);

    let task_handle = tokio::spawn(async move {
        if let Err(err) = axum::serve(listener, app).await {
            tracing::warn!(?err, "extension bridge server finalizado con error");
        }
    });

    Ok(ExtensionBridgeState {
        port: Some(port),
        data_dir,
        token,
        last_heartbeat_ms,
        task_handle: Mutex::new(Some(task_handle)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_only_extension_origins_or_missing_origin() {
        assert!(is_allowed_extension_origin(None));
        assert!(is_allowed_extension_origin(Some(
            "chrome-extension://abcdefghijklmnop"
        )));
        assert!(is_allowed_extension_origin(Some(
            "MOZ-EXTENSION://1234-5678"
        )));
        assert!(is_allowed_extension_origin(Some(
            "safari-web-extension://uuid-here"
        )));
        assert!(!is_allowed_extension_origin(Some("https://evil.com")));
        assert!(!is_allowed_extension_origin(Some("http://localhost:1420")));
    }

    #[test]
    fn constant_time_eq_and_pairing_uri_work() {
        assert!(constant_time_eq("abc123", "abc123"));
        assert!(!constant_time_eq("abc123", "abc124"));
        assert!(!constant_time_eq("abc", "abcd"));
        assert_eq!(
            build_pairing_uri(47821, "tok999"),
            "pomodorum-ext://127.0.0.1:47821?token=tok999"
        );
    }

    #[test]
    fn persists_and_rotates_bridge_token() {
        let dir = std::env::temp_dir().join(format!("pomodorum-ext-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let token_path = dir.join(TOKEN_FILENAME);

        let tok1 = load_or_create_token(&token_path).unwrap();
        let tok2 = load_or_create_token(&token_path).unwrap();
        assert_eq!(tok1, tok2);
        assert!(tok1.len() >= 32);

        let state = ExtensionBridgeState {
            port: Some(47821),
            data_dir: dir.clone(),
            token: Arc::new(RwLock::new(tok1.clone())),
            last_heartbeat_ms: Arc::new(AtomicI64::new(0)),
            task_handle: Mutex::new(None),
        };
        let rotated = state.rotate_token().unwrap();
        assert_ne!(rotated, tok1);
        let reloaded = load_or_create_token(&token_path).unwrap();
        assert_eq!(reloaded, rotated);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
