//! Transporte remoto MCP Streamable HTTP y SSE autenticado por Bearer token (`:8789`).

use std::collections::HashMap;
use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, Request, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, Mutex};
use tokio_stream::wrappers::ReceiverStream;
use uuid::Uuid;

use crate::bridge::{constant_time_eq, HttpBridgeConfig};
use crate::error::McpError;
use crate::protocol::{handle_jsonrpc_line, McpBackend};

const MAX_MCP_BODY_BYTES: usize = 4 * 1024 * 1024;
const HEADER_MCP_SESSION_ID: &str = "mcp-session-id";

/// Configuración del servidor HTTP/SSE remoto de `pomodorum-mcp`.
#[derive(Clone, Debug)]
pub struct McpHttpConfig {
    pub bind_addr: String,
    pub auth_token: String,
}

#[derive(Clone)]
struct McpHttpState {
    backend: Arc<McpBackend>,
    auth_token: String,
    sessions: Arc<Mutex<HashMap<String, mpsc::Sender<Event>>>>,
}

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    service: &'static str,
    version: &'static str,
}

#[derive(Serialize)]
struct ErrorBody {
    error: &'static str,
    message: String,
}

fn unauthorized_response(msg: &str) -> Response {
    let body = Json(ErrorBody {
        error: "unauthorized",
        message: msg.to_string(),
    });
    (StatusCode::UNAUTHORIZED, body).into_response()
}

fn verify_bearer(headers: &HeaderMap, expected: &str) -> bool {
    let provided = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|raw| raw.strip_prefix("Bearer "))
        .map(str::trim)
        .unwrap_or("");
    !expected.is_empty() && constant_time_eq(provided.as_bytes(), expected.as_bytes())
}

async fn security_headers_middleware(req: Request<Body>, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

async fn health_handler() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        service: "pomodorum-mcp",
        version: env!("CARGO_PKG_VERSION"),
    })
}

async fn mcp_post_handler(
    State(state): State<McpHttpState>,
    headers: HeaderMap,
    body: String,
) -> Response {
    if !verify_bearer(&headers, &state.auth_token) {
        return unauthorized_response("Token Bearer ausente o inválido");
    }

    let session_id = headers
        .get(HEADER_MCP_SESSION_ID)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    let reply = handle_jsonrpc_line(&state.backend, &body).await;
    match reply {
        Some(json_str) => {
            let mut resp = Response::new(Body::from(json_str));
            *resp.status_mut() = StatusCode::OK;
            resp.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/json; charset=utf-8"),
            );
            if let Ok(hv) = HeaderValue::from_str(&session_id) {
                resp.headers_mut().insert(HEADER_MCP_SESSION_ID, hv);
            }
            resp
        }
        None => {
            let mut resp = Response::new(Body::empty());
            *resp.status_mut() = StatusCode::ACCEPTED;
            if let Ok(hv) = HeaderValue::from_str(&session_id) {
                resp.headers_mut().insert(HEADER_MCP_SESSION_ID, hv);
            }
            resp
        }
    }
}

async fn mcp_get_handler(State(state): State<McpHttpState>, headers: HeaderMap) -> Response {
    if !verify_bearer(&headers, &state.auth_token) {
        return unauthorized_response("Token Bearer ausente o inválido");
    }

    let session_id = headers
        .get(HEADER_MCP_SESSION_ID)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    let (tx, rx) = mpsc::channel::<Event>(32);
    {
        let mut sessions = state.sessions.lock().await;
        sessions.insert(session_id.clone(), tx);
    }

    let stream = ReceiverStream::new(rx);
    let mapped = tokio_stream::StreamExt::map(stream, Ok::<Event, Infallible>);
    let sse = Sse::new(mapped).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keep-alive"),
    );

    let mut resp = sse.into_response();
    if let Ok(hv) = HeaderValue::from_str(&session_id) {
        resp.headers_mut().insert(HEADER_MCP_SESSION_ID, hv);
    }
    resp
}

async fn mcp_delete_handler(State(state): State<McpHttpState>, headers: HeaderMap) -> Response {
    if !verify_bearer(&headers, &state.auth_token) {
        return unauthorized_response("Token Bearer ausente o inválido");
    }

    if let Some(session_id) = headers
        .get(HEADER_MCP_SESSION_ID)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let mut sessions = state.sessions.lock().await;
        sessions.remove(session_id);
    }

    StatusCode::NO_CONTENT.into_response()
}

async fn legacy_sse_handler(State(state): State<McpHttpState>, headers: HeaderMap) -> Response {
    if !verify_bearer(&headers, &state.auth_token) {
        return unauthorized_response("Token Bearer ausente o inválido");
    }

    let session_id = Uuid::new_v4().to_string();
    let (tx, rx) = mpsc::channel::<Event>(32);
    let endpoint_event = Event::default()
        .event("endpoint")
        .data(format!("/messages?sessionId={session_id}"));
    let _ = tx.send(endpoint_event).await;

    {
        let mut sessions = state.sessions.lock().await;
        sessions.insert(session_id, tx);
    }

    let stream = ReceiverStream::new(rx);
    let mapped = tokio_stream::StreamExt::map(stream, Ok::<Event, Infallible>);
    Sse::new(mapped)
        .keep_alive(
            KeepAlive::new()
                .interval(Duration::from_secs(15))
                .text("keep-alive"),
        )
        .into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MessagesQuery {
    session_id: String,
}

async fn legacy_messages_handler(
    State(state): State<McpHttpState>,
    headers: HeaderMap,
    Query(query): Query<MessagesQuery>,
    body: String,
) -> Response {
    if !verify_bearer(&headers, &state.auth_token) {
        return unauthorized_response("Token Bearer ausente o inválido");
    }

    let tx_opt = {
        let sessions = state.sessions.lock().await;
        sessions.get(&query.session_id).cloned()
    };

    let Some(tx) = tx_opt else {
        return (
            StatusCode::NOT_FOUND,
            Json(ErrorBody {
                error: "session_not_found",
                message: format!("Sesión SSE desconocida: {}", query.session_id),
            }),
        )
            .into_response();
    };

    if let Some(reply) = handle_jsonrpc_line(&state.backend, &body).await {
        let ev = Event::default().event("message").data(reply);
        if tx.send(ev).await.is_err() {
            let mut sessions = state.sessions.lock().await;
            sessions.remove(&query.session_id);
            return (
                StatusCode::GONE,
                Json(ErrorBody {
                    error: "session_closed",
                    message: "El cliente SSE cerró la conexión".to_string(),
                }),
            )
                .into_response();
        }
    }

    StatusCode::ACCEPTED.into_response()
}

/// Construye el `Router` Axum de `pomodorum-mcp` (`Streamable HTTP` + `SSE` legacy).
pub fn build_http_router(backend: Arc<McpBackend>, auth_token: String) -> Router {
    let state = McpHttpState {
        backend,
        auth_token,
        sessions: Arc::new(Mutex::new(HashMap::new())),
    };

    Router::new()
        .route("/health", get(health_handler))
        .route(
            "/mcp",
            post(mcp_post_handler)
                .get(mcp_get_handler)
                .delete(mcp_delete_handler),
        )
        .route("/sse", get(legacy_sse_handler))
        .route("/messages", post(legacy_messages_handler))
        .layer(DefaultBodyLimit::max(MAX_MCP_BODY_BYTES))
        .layer(middleware::from_fn(security_headers_middleware))
        .with_state(state)
}

/// Ejecuta el servidor remoto MCP sobre HTTP/SSE autenticado por Bearer token.
pub async fn run_http_server(
    data_dir: PathBuf,
    http_cfg: McpHttpConfig,
    http_bridge: Option<HttpBridgeConfig>,
) -> Result<(), McpError> {
    if http_cfg.auth_token.trim().is_empty() {
        return Err(McpError::InvalidParams(
            "El modo --http requiere --auth-token o MCP_AUTH_TOKEN no vacío".to_string(),
        ));
    }

    let backend = Arc::new(McpBackend::remote_or_fallback(data_dir, http_bridge));
    let router = build_http_router(backend, http_cfg.auth_token);
    let listener = tokio::net::TcpListener::bind(&http_cfg.bind_addr).await?;

    eprintln!(
        "pomodorum-mcp v{} (HTTP/SSE) escuchando en {}",
        env!("CARGO_PKG_VERSION"),
        http_cfg.bind_addr
    );

    axum::serve(listener, router).await?;
    Ok(())
}
