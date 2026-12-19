use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use pomodorum_app::AppService;
use pomodorum_mcp::{build_http_router, McpBackend};
use pomodorum_platform::{NoopPlatform, SystemClock, UuidV7Generator};
use pomodorum_storage::SqliteStorage;
use serde_json::{json, Value};
use tower::ServiceExt;

async fn setup_mcp_http_router() -> axum::Router {
    let storage = Arc::new(
        SqliteStorage::connect_in_memory()
            .await
            .expect("in-memory sqlite"),
    );
    storage
        .seed_default_categories_if_empty(1_700_000_000_000)
        .await
        .expect("seed categories");

    let service = Arc::new(
        AppService::new(
            Arc::new(SystemClock::new()),
            Arc::new(UuidV7Generator),
            Arc::clone(&storage) as _,
            Arc::clone(&storage) as _,
            Arc::clone(&storage) as _,
            Arc::clone(&storage) as _,
            Arc::clone(&storage) as _,
            Arc::new(NoopPlatform),
        )
        .with_tasks(Arc::clone(&storage) as _)
        .with_agenda(Arc::clone(&storage) as _)
        .with_plan_imports(storage),
    );

    let backend = Arc::new(McpBackend::direct(service, true));
    build_http_router(backend, "mcp-test-token".to_string())
}

async fn read_body(resp: axum::response::Response) -> String {
    let bytes = to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .expect("read body");
    String::from_utf8_lossy(&bytes).to_string()
}

#[tokio::test]
async fn health_is_public_and_mcp_requires_valid_bearer() {
    let app = setup_mcp_http_router().await;

    let health = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(health.status(), StatusCode::OK);

    let missing_auth = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/mcp")
                .body(Body::from(
                    json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(missing_auth.status(), StatusCode::UNAUTHORIZED);

    let wrong_auth = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/mcp")
                .header(header::AUTHORIZATION, "Bearer wrong-token")
                .body(Body::from(
                    json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(wrong_auth.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn streamable_http_initialize_tools_notification_and_delete_work() {
    let app = setup_mcp_http_router().await;

    let init_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/mcp")
                .header(header::AUTHORIZATION, "Bearer mcp-test-token")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "jsonrpc": "2.0",
                        "id": 1,
                        "method": "initialize",
                        "params": { "protocolVersion": "2025-03-26" }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(init_resp.status(), StatusCode::OK);
    let session_id = init_resp
        .headers()
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .unwrap()
        .to_string();
    let init_json: Value = serde_json::from_str(&read_body(init_resp).await).unwrap();
    assert_eq!(init_json["result"]["protocolVersion"], "2025-03-26");

    let tools_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/mcp")
                .header(header::AUTHORIZATION, "Bearer mcp-test-token")
                .header("mcp-session-id", &session_id)
                .body(Body::from(
                    json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(tools_resp.status(), StatusCode::OK);
    let tools_json: Value = serde_json::from_str(&read_body(tools_resp).await).unwrap();
    assert!(tools_json["result"]["tools"].as_array().unwrap().len() >= 14);

    let notif_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/mcp")
                .header(header::AUTHORIZATION, "Bearer mcp-test-token")
                .header("mcp-session-id", &session_id)
                .body(Body::from(
                    json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(notif_resp.status(), StatusCode::ACCEPTED);

    let del_resp = app
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri("/mcp")
                .header(header::AUTHORIZATION, "Bearer mcp-test-token")
                .header("mcp-session-id", &session_id)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_resp.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn legacy_sse_emits_endpoint_and_unknown_session_returns_404() {
    let app = setup_mcp_http_router().await;

    let sse_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/sse")
                .header(header::AUTHORIZATION, "Bearer mcp-test-token")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(sse_resp.status(), StatusCode::OK);

    use tokio_stream::StreamExt;
    let mut stream = sse_resp.into_body().into_data_stream();
    let chunk = tokio::time::timeout(std::time::Duration::from_secs(2), stream.next())
        .await
        .expect("timeout SSE")
        .expect("item")
        .expect("bytes");
    let text = String::from_utf8_lossy(&chunk);
    assert!(text.contains("event: endpoint"));
    assert!(text.contains("/messages?sessionId="));

    let unknown_msg = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/messages?sessionId=does-not-exist")
                .header(header::AUTHORIZATION, "Bearer mcp-test-token")
                .body(Body::from(
                    json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unknown_msg.status(), StatusCode::NOT_FOUND);
}
