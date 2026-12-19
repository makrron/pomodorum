use std::path::PathBuf;
use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use pomodorum_storage::SqliteStorage;
use pomodorum_web::{build_router, build_services, WebAppState, WebConfig};
use serde_json::{json, Value};
use tempfile::TempDir;
use tower::ServiceExt;

async fn setup_test_app(mcp_token: Option<&str>) -> (axum::Router, TempDir, TempDir) {
    let data_dir = TempDir::new().expect("temp data_dir");
    let dist_dir = TempDir::new().expect("temp dist_dir");

    std::fs::write(
        dist_dir.path().join("index.html"),
        "<!doctype html><html><head><title>Pomodorum</title></head><body><div id=\"root\"></div></body></html>",
    )
    .expect("write index.html");
    std::fs::create_dir_all(dist_dir.path().join("assets")).expect("mkdir assets");
    std::fs::write(
        dist_dir.path().join("assets/app.js"),
        "console.log('pomodorum');",
    )
    .expect("write app.js");

    let config = WebConfig {
        bind_addr: "127.0.0.1:0".to_string(),
        data_dir: data_dir.path().to_path_buf(),
        dist_dir: dist_dir.path().to_path_buf(),
        sync_server_url: None,
        sync_pairing_secret: None,
        e2ee_passphrase: None,
        device_name: "Test Web".to_string(),
        releases_url: "https://example.com/releases".to_string(),
        extension_url: "https://example.com/extension".to_string(),
        mcp_bridge_token: mcp_token.map(ToString::to_string),
        mcp_public_url: Some("https://umbrel.example.com:8789/mcp".to_string()),
    };

    let storage = Arc::new(
        SqliteStorage::connect_in_memory()
            .await
            .expect("in-memory sqlite"),
    );
    storage
        .seed_default_categories_if_empty(1_700_000_000_000)
        .await
        .expect("seed categories");

    let (service, sync_coordinator, live_handle, _channels) =
        build_services(Arc::clone(&storage), &config);
    let state = Arc::new(WebAppState::new(
        config,
        service,
        storage,
        sync_coordinator,
        live_handle,
    ));
    (build_router(state), data_dir, dist_dir)
}

async fn body_string(resp: axum::response::Response) -> String {
    let bytes = to_bytes(resp.into_body(), 2 * 1024 * 1024)
        .await
        .expect("read body");
    String::from_utf8_lossy(&bytes).to_string()
}

#[tokio::test]
async fn health_and_public_config_endpoints_work() {
    let (app, _d, _dist) = setup_test_app(Some("secret-token")).await;

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let json: Value = serde_json::from_str(&body_string(resp).await).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["service"], "pomodorum-web");

    let cfg_resp = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/config")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(cfg_resp.status(), StatusCode::OK);
    let cfg_json: Value = serde_json::from_str(&body_string(cfg_resp).await).unwrap();
    assert_eq!(cfg_json["runtime"], "web");
    assert_eq!(cfg_json["mcp_configured"], true);
}

#[tokio::test]
async fn spa_fallback_injects_meta_and_api_unknown_returns_404_json() {
    let (app, _d, _dist) = setup_test_app(None).await;

    for path in ["/", "/analytics", "/../../etc/passwd"] {
        let resp = app
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "path={path}");
        let html = body_string(resp).await;
        assert!(html.contains(r#"<meta name="pomodorum-runtime" content="web" />"#));
        assert!(!html.contains("root:x:0:0"));
    }

    let asset_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/assets/app.js")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(asset_resp.status(), StatusCode::OK);
    assert_eq!(
        asset_resp.headers().get(header::CACHE_CONTROL).unwrap(),
        "public, max-age=31536000, immutable"
    );

    let api_404 = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/nonexistent")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(api_404.status(), StatusCode::NOT_FOUND);
    let err_json: Value = serde_json::from_str(&body_string(api_404).await).unwrap();
    assert!(err_json["message"].is_string());
}

#[tokio::test]
async fn downloads_endpoints_expose_configured_urls() {
    let (app, _d, _dist) = setup_test_app(None).await;

    let html_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/downloads")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(html_resp.status(), StatusCode::OK);
    let html = body_string(html_resp).await;
    assert!(html.contains("https://example.com/releases"));
    assert!(html.contains("https://example.com/extension"));

    let json_resp = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/downloads")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(json_resp.status(), StatusCode::OK);
    let body: Value = serde_json::from_str(&body_string(json_resp).await).unwrap();
    assert_eq!(body["releases_url"], "https://example.com/releases");
    assert_eq!(body["extension_url"], "https://example.com/extension");
}

#[tokio::test]
async fn rpc_timer_categories_and_platform_capabilities_work() {
    let (app, _d, _dist) = setup_test_app(None).await;

    let caps_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/invoke/platform_capabilities")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(caps_resp.status(), StatusCode::OK);
    let caps: Value = serde_json::from_str(&body_string(caps_resp).await).unwrap();
    assert_eq!(caps["tray_text"], false);
    assert_eq!(caps["floating_mini_timer"], false);
    assert_eq!(caps["app_blocker"], false);

    let create_cat = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/invoke/create_category")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "name": "Web Test",
                        "colorHex": "#3DA68A",
                        "defaultDurationMins": 30
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(create_cat.status(), StatusCode::OK);
    let cat: Value = serde_json::from_str(&body_string(create_cat).await).unwrap();
    assert_eq!(cat["name"], "Web Test");

    let start_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/invoke/start_focus")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "cmd": {
                            "category_id": null,
                            "task_id": null,
                            "intention": "Probar web bridge",
                            "notes": "",
                            "duration_mins_override": 25,
                            "skip_breathing": true
                        }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(start_resp.status(), StatusCode::OK);
    let snap: Value = serde_json::from_str(&body_string(start_resp).await).unwrap();
    assert_eq!(snap["phase"], "focusing");

    let pause_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/invoke/pause_session")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(pause_resp.status(), StatusCode::OK);
    let paused: Value = serde_json::from_str(&body_string(pause_resp).await).unwrap();
    assert_eq!(paused["phase"], "paused");

    let abandon_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/invoke/abandon_session")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(abandon_resp.status(), StatusCode::OK);
    let idle: Value = serde_json::from_str(&body_string(abandon_resp).await).unwrap();
    assert_eq!(idle["phase"], "idle");

    let unknown_resp = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/invoke/does_not_exist")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unknown_resp.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn sse_events_stream_emits_initial_timer_state() {
    let (app, _d, _dist) = setup_test_app(None).await;

    let resp = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/events")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let content_type = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(content_type.starts_with("text/event-stream"));

    use tokio_stream::StreamExt;
    let mut body_stream = resp.into_body().into_data_stream();
    let first_chunk = tokio::time::timeout(std::time::Duration::from_secs(2), body_stream.next())
        .await
        .expect("timeout waiting for initial SSE chunk")
        .expect("stream item")
        .expect("chunk bytes");
    let text = String::from_utf8_lossy(&first_chunk);
    assert!(text.contains("event: timer:state"));
    assert!(text.contains("\"phase\":\"idle\""));
}

#[tokio::test]
async fn internal_mcp_bridge_requires_bearer_and_executes_tool() {
    let (app, _d, _dist) = setup_test_app(Some("top-secret-mcp")).await;
    let _unused = PathBuf::new();

    let unauth = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/internal/mcp/call")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "name": "list_categories", "arguments": {} }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    let ok_resp = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/internal/mcp/call")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, "Bearer top-secret-mcp")
                .body(Body::from(
                    json!({ "name": "list_categories", "arguments": {} }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ok_resp.status(), StatusCode::OK);
    let body: Value = serde_json::from_str(&body_string(ok_resp).await).unwrap();
    assert_eq!(body["ok"], true);
    assert!(body["result"]["categories"].is_array());
}
