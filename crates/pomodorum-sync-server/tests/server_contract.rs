use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use pomodorum_sync_protocol::{
    encrypt_live_details, LiveBreakKind, LiveSessionDetails, LiveSessionDetailsPayload,
    LiveSessionPhase, LiveSessionServerResponse, PairDeviceRequest, PairDeviceResponse,
    PairedDeviceInfo, PutLiveSessionRequest, SyncEntityType, SyncEnvelope, SyncOpKind,
    SyncOperation, SyncPullEnvelopesResponse, SyncPushEnvelopeRequest, SyncPushEnvelopeResponse,
};
use pomodorum_sync_server::{
    build_router, init_db, run_server_maintenance, DashboardCompactResponse, DashboardOverview,
    SyncServerState,
};
use tower::ServiceExt;
use uuid::Uuid;

async fn test_router(secret: Option<&str>) -> axum::Router {
    let pool = init_db(":memory:").await.unwrap();
    build_router(SyncServerState {
        pool,
        pairing_secret: secret.map(str::to_string),
    })
}

async fn json_body<T: serde::de::DeserializeOwned>(resp: axum::response::Response) -> T {
    let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn health_pair_push_idempotency_pull_and_revoke() {
    let app = test_router(Some("umbrel-secret")).await;

    // 1. Health
    let health_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(health_resp.status(), StatusCode::OK);

    // 2. Pair rechazado con secreto incorrecto
    let dev1 = Uuid::now_v7();
    let bad_pair = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/pair")
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::to_vec(&PairDeviceRequest {
                        device_id: dev1,
                        device_name: "PC Casa".to_string(),
                        pairing_secret: Some("wrong".to_string()),
                    })
                    .unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_pair.status(), StatusCode::UNAUTHORIZED);

    // 3. Pair correcto de dev1 y dev2
    let pair1: PairDeviceResponse = json_body(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/pair")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::to_vec(&PairDeviceRequest {
                            device_id: dev1,
                            device_name: "PC Casa".to_string(),
                            pairing_secret: Some("umbrel-secret".to_string()),
                        })
                        .unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;

    let dev2 = Uuid::now_v7();
    let pair2: PairDeviceResponse = json_body(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/pair")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::to_vec(&PairDeviceRequest {
                            device_id: dev2,
                            device_name: "Portátil".to_string(),
                            pairing_secret: Some("umbrel-secret".to_string()),
                        })
                        .unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;

    // 4. Push sin auth -> 401
    let env = SyncEnvelope::new_plaintext(
        Uuid::now_v7(),
        dev1,
        "PC Casa",
        10_000,
        false,
        vec![SyncOperation {
            op_id: Uuid::now_v7(),
            device_id: dev1,
            seq: 1,
            entity_type: SyncEntityType::Category,
            entity_id: Uuid::now_v7().to_string(),
            op_kind: SyncOpKind::Upsert,
            payload_json: "{}".to_string(),
            updated_at_ms: 10_000,
        }],
    );
    let unauth_push = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/envelopes/push")
                .header("content-type", "application/json")
                .body(Body::from(
                    serde_json::to_vec(&SyncPushEnvelopeRequest {
                        envelope: env.clone(),
                    })
                    .unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth_push.status(), StatusCode::UNAUTHORIZED);

    // 5. Push idempotente
    let push1: SyncPushEnvelopeResponse = json_body(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/envelopes/push")
                    .header("content-type", "application/json")
                    .header("authorization", format!("Bearer {}", pair1.device_token))
                    .body(Body::from(
                        serde_json::to_vec(&SyncPushEnvelopeRequest {
                            envelope: env.clone(),
                        })
                        .unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert!(!push1.already_existed);

    let push1_dup: SyncPushEnvelopeResponse = json_body(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/envelopes/push")
                    .header("content-type", "application/json")
                    .header("authorization", format!("Bearer {}", pair1.device_token))
                    .body(Body::from(
                        serde_json::to_vec(&SyncPushEnvelopeRequest { envelope: env }).unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert!(push1_dup.already_existed);
    assert_eq!(push1_dup.server_seq, push1.server_seq);

    // 6. Pull desde dev2 excluyendo dev2 recibe el lote; pull excluyendo dev1 devuelve vacío
    let pull2: SyncPullEnvelopesResponse = json_body(
        app.clone()
            .oneshot(
                Request::builder()
                    .uri(format!(
                        "/v1/envelopes/pull?since_seq=0&exclude_device={dev2}"
                    ))
                    .header("authorization", format!("Bearer {}", pair2.device_token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(pull2.envelopes.len(), 1);
    assert!(!pull2.has_more);

    // 7. Listar dispositivos y revocar dev2
    let devices: Vec<PairedDeviceInfo> = json_body(
        app.clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/devices")
                    .header("authorization", format!("Bearer {}", pair1.device_token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(devices.len(), 2);

    let del_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/v1/devices/{dev2}"))
                .header("authorization", format!("Bearer {}", pair1.device_token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_resp.status(), StatusCode::NO_CONTENT);

    let revoked_pull = app
        .oneshot(
            Request::builder()
                .uri("/v1/envelopes/pull?since_seq=0")
                .header("authorization", format!("Bearer {}", pair2.device_token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(revoked_pull.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn dashboard_serves_html_overview_respects_e2ee_and_auth() {
    let app = test_router(Some("dash-secret")).await;

    // 1. HTML autocontenido en GET /
    let html_resp = app
        .clone()
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(html_resp.status(), StatusCode::OK);
    let html_bytes = to_bytes(html_resp.into_body(), 1024 * 1024).await.unwrap();
    let html_text = String::from_utf8(html_bytes.to_vec()).unwrap();
    assert!(html_text.contains("Pomodorum Sync Server"));

    // 2. Sin secreto -> 401
    let unauth = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/v1/dashboard/overview")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    // 3. Emparejar 2 dispositivos y enviar un lote plaintext + un lote E2EE
    let dev_pc = Uuid::now_v7();
    let dev_mobile = Uuid::now_v7();
    let pair_pc: PairDeviceResponse = json_body(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/pair")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::to_vec(&PairDeviceRequest {
                            device_id: dev_pc,
                            device_name: "PC Oficina".to_string(),
                            pairing_secret: Some("dash-secret".to_string()),
                        })
                        .unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    let pair_mobile: PairDeviceResponse = json_body(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/pair")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::to_vec(&PairDeviceRequest {
                            device_id: dev_mobile,
                            device_name: "Móvil".to_string(),
                            pairing_secret: Some("dash-secret".to_string()),
                        })
                        .unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;

    let env_plain = SyncEnvelope::new_plaintext(
        Uuid::now_v7(),
        dev_pc,
        "PC Oficina",
        20_000,
        false,
        vec![SyncOperation {
            op_id: Uuid::now_v7(),
            device_id: dev_pc,
            seq: 1,
            entity_type: SyncEntityType::Task,
            entity_id: Uuid::now_v7().to_string(),
            op_kind: SyncOpKind::Upsert,
            payload_json: "{}".to_string(),
            updated_at_ms: 20_000,
        }],
    );
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/envelopes/push")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {}", pair_pc.device_token))
                .body(Body::from(
                    serde_json::to_vec(&SyncPushEnvelopeRequest {
                        envelope: env_plain,
                    })
                    .unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    let env_e2ee = SyncEnvelope::new_encrypted(
        Uuid::now_v7(),
        dev_mobile,
        "Móvil",
        21_000,
        false,
        &[SyncOperation {
            op_id: Uuid::now_v7(),
            device_id: dev_mobile,
            seq: 1,
            entity_type: SyncEntityType::Session,
            entity_id: Uuid::now_v7().to_string(),
            op_kind: SyncOpKind::Upsert,
            payload_json: "{}".to_string(),
            updated_at_ms: 21_000,
        }],
        "clave-e2ee-test",
    )
    .unwrap();
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/envelopes/push")
                .header("content-type", "application/json")
                .header(
                    "authorization",
                    format!("Bearer {}", pair_mobile.device_token),
                )
                .body(Body::from(
                    serde_json::to_vec(&SyncPushEnvelopeRequest { envelope: env_e2ee }).unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    // Pull de dev_pc para actualizar last_pull_seq
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/v1/envelopes/pull?since_seq=0&exclude_device={dev_pc}"
                ))
                .header("authorization", format!("Bearer {}", pair_pc.device_token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    // 4. Overview autenticado con X-Pomodorum-Secret
    let overview: DashboardOverview = json_body(
        app.clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/dashboard/overview")
                    .header("x-pomodorum-secret", "dash-secret")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;

    assert!(overview.server.auth_protected);
    assert_eq!(overview.summary.total_devices, 2);
    assert_eq!(overview.summary.total_envelopes, 2);
    assert_eq!(overview.summary.encrypted_envelopes, 1);
    assert_eq!(overview.summary.plaintext_envelopes, 1);
    assert_eq!(overview.summary.last_push_device_id, Some(dev_mobile));
    assert_eq!(
        overview.summary.last_push_device_name.as_deref(),
        Some("Móvil")
    );

    let pc_row = overview
        .devices
        .iter()
        .find(|d| d.device_id == dev_pc)
        .unwrap();
    assert!(pc_row.last_push_ms.is_some());
    assert!(pc_row.last_pull_ms.is_some());
    assert_eq!(pc_row.last_pull_seq, 2);
    assert_eq!(pc_row.behind_by_seq, 0);
    assert_eq!(pc_row.envelopes_pushed, 1);
    assert_eq!(pc_row.status, "online");

    assert_eq!(overview.recent_activity.len(), 2);
    let newest = &overview.recent_activity[0];
    assert!(newest.encrypted);
    assert!(newest.operations_count.is_none());
    assert!(newest.entity_summary.is_empty());

    let older = &overview.recent_activity[1];
    assert!(!older.encrypted);
    assert_eq!(older.operations_count, Some(1));
    assert_eq!(older.entity_summary[0].entity_type, "task");
    assert_eq!(older.entity_summary[0].count, 1);

    // 5. Revocar desde el dashboard
    let del_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/v1/dashboard/devices/{dev_mobile}"))
                .header("x-pomodorum-secret", "dash-secret")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_resp.status(), StatusCode::NO_CONTENT);

    // 6. Modo sin secreto permite acceso directo al overview
    let open_app = test_router(None).await;
    let open_overview: DashboardOverview = json_body(
        open_app
            .oneshot(
                Request::builder()
                    .uri("/v1/dashboard/overview")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert!(!open_overview.server.auth_protected);
}

#[tokio::test]
async fn dashboard_and_api_emit_security_headers() {
    let app = test_router(None).await;

    let html_resp = app
        .clone()
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(html_resp.status(), StatusCode::OK);
    assert_eq!(html_resp.headers().get("x-frame-options").unwrap(), "DENY");
    assert_eq!(
        html_resp.headers().get("x-content-type-options").unwrap(),
        "nosniff"
    );
    assert_eq!(
        html_resp.headers().get("referrer-policy").unwrap(),
        "no-referrer"
    );
    let csp = html_resp
        .headers()
        .get("content-security-policy")
        .unwrap()
        .to_str()
        .unwrap();
    assert!(csp.contains("default-src 'none'"));
    assert!(csp.contains("frame-ancestors 'none'"));

    let health_resp = app
        .oneshot(
            Request::builder()
                .uri("/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(health_resp.status(), StatusCode::OK);
    assert_eq!(
        health_resp.headers().get("x-frame-options").unwrap(),
        "DENY"
    );
    assert!(health_resp
        .headers()
        .get("content-security-policy")
        .is_none());
}

#[tokio::test]
async fn auth_rate_limiter_blocks_repeated_bad_secrets() {
    let app = test_router(Some("real-secret")).await;

    for i in 0..10 {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/dashboard/overview")
                    .header("x-forwarded-for", "10.0.0.42")
                    .header("x-pomodorum-secret", format!("wrong-{i}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }

    let throttled_dash = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/v1/dashboard/overview")
                .header("x-forwarded-for", "10.0.0.42")
                .header("x-pomodorum-secret", "real-secret")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(throttled_dash.status(), StatusCode::TOO_MANY_REQUESTS);

    // Otro cliente IP no se ve afectado y /v1/pair también aplica rate-limit por IP
    for i in 0..10 {
        let pair_req = PairDeviceRequest {
            device_id: Uuid::now_v7(),
            device_name: "Bad".to_string(),
            pairing_secret: Some(format!("bad-{i}")),
        };
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/pair")
                    .header("content-type", "application/json")
                    .header("x-forwarded-for", "10.0.0.99")
                    .body(Body::from(serde_json::to_vec(&pair_req).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }

    let pair_req = PairDeviceRequest {
        device_id: Uuid::now_v7(),
        device_name: "Blocked".to_string(),
        pairing_secret: Some("real-secret".to_string()),
    };
    let throttled_pair = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/pair")
                .header("content-type", "application/json")
                .header("x-forwarded-for", "10.0.0.99")
                .body(Body::from(serde_json::to_vec(&pair_req).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(throttled_pair.status(), StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn dashboard_compact_respects_min_device_pull_seq_and_tail() {
    let app = test_router(None).await;
    let dev1 = Uuid::now_v7();
    let dev2 = Uuid::now_v7();

    let pair1: PairDeviceResponse = json_body(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/pair")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::to_vec(&PairDeviceRequest {
                            device_id: dev1,
                            device_name: "PC".to_string(),
                            pairing_secret: None,
                        })
                        .unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;

    let pair2: PairDeviceResponse = json_body(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/pair")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::to_vec(&PairDeviceRequest {
                            device_id: dev2,
                            device_name: "Portátil".to_string(),
                            pairing_secret: None,
                        })
                        .unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;

    for i in 0..15 {
        let env = SyncEnvelope::new_plaintext(
            Uuid::now_v7(),
            dev1,
            "PC",
            1_000 + i,
            false,
            vec![SyncOperation {
                op_id: Uuid::now_v7(),
                device_id: dev1,
                seq: i + 1,
                entity_type: SyncEntityType::Task,
                entity_id: Uuid::now_v7().to_string(),
                op_kind: SyncOpKind::Upsert,
                payload_json: format!(r#"{{"title":"T{i}"}}"#),
                updated_at_ms: 1_000 + i,
            }],
        );
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/envelopes/push")
                    .header("content-type", "application/json")
                    .header("authorization", format!("Bearer {}", pair1.device_token))
                    .body(Body::from(
                        serde_json::to_vec(&SyncPushEnvelopeRequest { envelope: env }).unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    // dev1 solo ha hecho push (last_pull_seq=0) y dev2 aún no ha hecho pull -> no borra nada
    let before_pull: DashboardCompactResponse = json_body(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/dashboard/compact")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"keep_tail":10}"#))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(before_pull.deleted_envelopes, 0);
    assert_eq!(before_pull.remaining_envelopes, 15);

    // Ambos dispositivos hacen pull hasta el final (seq=15)
    for tok in [&pair1.device_token, &pair2.device_token] {
        let pull_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/envelopes/pull?since_seq=0")
                    .header("authorization", format!("Bearer {tok}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(pull_resp.status(), StatusCode::OK);
    }

    // Ahora sí puede podar los primeros 5 sobres manteniendo keep_tail=10
    let after_pull: DashboardCompactResponse = json_body(
        app.oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/dashboard/compact")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"keep_tail":10}"#))
                .unwrap(),
        )
        .await
        .unwrap(),
    )
    .await;
    assert_eq!(after_pull.deleted_envelopes, 5);
    assert_eq!(after_pull.remaining_envelopes, 10);
    assert_eq!(after_pull.pruned_up_to_seq, 5);
}

#[tokio::test]
async fn live_session_get_put_409_conflict_sse_headers_and_dashboard_e2ee() {
    let app = test_router(None).await;
    let dev1 = Uuid::now_v7();
    let dev2 = Uuid::now_v7();

    let pair1: PairDeviceResponse = json_body(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/pair")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::to_vec(&PairDeviceRequest {
                            device_id: dev1,
                            device_name: "PC Casa".to_string(),
                            pairing_secret: None,
                        })
                        .unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;

    let pair2: PairDeviceResponse = json_body(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/pair")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::to_vec(&PairDeviceRequest {
                            device_id: dev2,
                            device_name: "Portátil".to_string(),
                            pairing_secret: None,
                        })
                        .unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;

    // 1. GET inicial -> idle, revision 0
    let initial: LiveSessionServerResponse = json_body(
        app.clone()
            .oneshot(
                Request::builder()
                    .uri("/v1/live-session")
                    .header("authorization", format!("Bearer {}", pair1.device_token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(initial.state.revision, 0);
    assert_eq!(initial.state.phase, LiveSessionPhase::Idle);

    // 2. PUT desde dev1 con detalles E2EE
    let session_id = Uuid::now_v7();
    let encrypted_details = encrypt_live_details(
        &LiveSessionDetails {
            intention: "Proyecto confidencial".to_string(),
            category_id: None,
            task_id: None,
        },
        "frase-e2ee-test",
    )
    .unwrap();

    let put_ok: LiveSessionServerResponse = json_body(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri("/v1/live-session")
                    .header("content-type", "application/json")
                    .header("authorization", format!("Bearer {}", pair1.device_token))
                    .body(Body::from(
                        serde_json::to_vec(&PutLiveSessionRequest {
                            expected_revision: 0,
                            session_id: Some(session_id),
                            phase: LiveSessionPhase::Focusing,
                            break_kind: Some(LiveBreakKind::Short),
                            planned_duration_ms: 1_500_000,
                            remaining_at_anchor_ms: 1_500_000,
                            overtime_at_anchor_ms: 0,
                            paused_total_ms: 0,
                            owner_device_id: dev1,
                            owner_device_name: "PC Casa".to_string(),
                            details: Some(encrypted_details.clone()),
                        })
                        .unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(put_ok.state.revision, 1);
    assert_eq!(put_ok.state.phase, LiveSessionPhase::Focusing);
    assert_eq!(put_ok.state.updated_by_device_id, dev1);

    // 3. PUT obsoleto desde dev2 con expected_revision=0 -> 409 Conflict con estado vigente
    let conflict_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/v1/live-session")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {}", pair2.device_token))
                .body(Body::from(
                    serde_json::to_vec(&PutLiveSessionRequest {
                        expected_revision: 0,
                        session_id: Some(Uuid::now_v7()),
                        phase: LiveSessionPhase::Paused,
                        break_kind: None,
                        planned_duration_ms: 1_500_000,
                        remaining_at_anchor_ms: 1_000_000,
                        overtime_at_anchor_ms: 0,
                        paused_total_ms: 0,
                        owner_device_id: dev2,
                        owner_device_name: "Portátil".to_string(),
                        details: Some(LiveSessionDetailsPayload::Plaintext {
                            details: LiveSessionDetails {
                                intention: "Otra".to_string(),
                                category_id: None,
                                task_id: None,
                            },
                        }),
                    })
                    .unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(conflict_resp.status(), StatusCode::CONFLICT);
    let conflict_body: LiveSessionServerResponse = json_body(conflict_resp).await;
    assert_eq!(conflict_body.state.revision, 1);
    assert_eq!(conflict_body.state.session_id, Some(session_id));

    // 4. Dashboard overview expone live_session zero-knowledge sin filtrar texto E2EE
    let overview_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/v1/dashboard/overview")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(overview_resp.status(), StatusCode::OK);
    let overview_bytes = to_bytes(overview_resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let overview_text = String::from_utf8(overview_bytes.to_vec()).unwrap();
    assert!(!overview_text.contains("Proyecto confidencial"));
    let overview: DashboardOverview = serde_json::from_slice(&overview_bytes).unwrap();
    let summary = overview.live_session.expect("live_session summary");
    assert!(summary.active);
    assert_eq!(summary.phase, LiveSessionPhase::Focusing);
    assert_eq!(summary.owner_device_name, "PC Casa");
    assert!(summary.encrypted);

    // 5. SSE stream devuelve 200 text/event-stream con auth válida y 401 sin auth
    let unauth_sse = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/v1/live-session/stream")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth_sse.status(), StatusCode::UNAUTHORIZED);

    let sse_resp = app
        .oneshot(
            Request::builder()
                .uri("/v1/live-session/stream")
                .header("authorization", format!("Bearer {}", pair2.device_token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(sse_resp.status(), StatusCode::OK);
    let ct = sse_resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(ct.contains("text/event-stream"));
    let x_accel = sse_resp
        .headers()
        .get("x-accel-buffering")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert_eq!(x_accel, "no");
}

#[tokio::test]
async fn live_session_ttl_expires_orphaned_session() {
    let pool = init_db(":memory:").await.unwrap();
    let app = build_router(SyncServerState {
        pool: pool.clone(),
        pairing_secret: None,
    });

    let dev1 = Uuid::now_v7();
    let pair1: PairDeviceResponse = json_body(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/pair")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::to_vec(&PairDeviceRequest {
                            device_id: dev1,
                            device_name: "PC Casa".to_string(),
                            pairing_secret: None,
                        })
                        .unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;

    // Simular una sesión huérfana anclada hace 9 horas (> min TTL 8h)
    let nine_hours_ago_ms = 1_000_000_i64;
    sqlx::query(
        r#"
        UPDATE live_session_state
        SET revision = 3,
            session_id = ?,
            phase = 'focusing',
            planned_duration_ms = 1500000,
            remaining_at_anchor_ms = 1500000,
            anchor_server_ms = ?,
            owner_device_id = ?,
            owner_device_name = 'PC Casa',
            updated_by_device_id = ?
        WHERE id = 1
        "#,
    )
    .bind(Uuid::now_v7().to_string())
    .bind(nine_hours_ago_ms)
    .bind(dev1.to_string())
    .bind(dev1.to_string())
    .execute(&pool)
    .await
    .unwrap();

    let fetched: LiveSessionServerResponse = json_body(
        app.oneshot(
            Request::builder()
                .uri("/v1/live-session")
                .header("authorization", format!("Bearer {}", pair1.device_token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap(),
    )
    .await;

    assert_eq!(fetched.state.phase, LiveSessionPhase::Idle);
    assert_eq!(fetched.state.revision, 4);
    assert!(fetched.state.session_id.is_none());
}

#[tokio::test]
async fn server_maintenance_prunes_pulled_envelopes_respecting_tail_and_checkpoints_wal() {
    let pool = init_db(":memory:").await.unwrap();
    let app = build_router(SyncServerState {
        pool: pool.clone(),
        pairing_secret: None,
    });

    let dev1 = Uuid::now_v7();
    let pair1: PairDeviceResponse = json_body(
        app.clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/pair")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::to_vec(&PairDeviceRequest {
                            device_id: dev1,
                            device_name: "Web".to_string(),
                            pairing_secret: None,
                        })
                        .unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap(),
    )
    .await;

    for idx in 1..=15_i64 {
        let env = SyncEnvelope::new_plaintext(
            Uuid::now_v7(),
            dev1,
            "Web",
            10_000 + idx,
            false,
            vec![SyncOperation {
                op_id: Uuid::now_v7(),
                device_id: dev1,
                seq: idx,
                entity_type: SyncEntityType::Task,
                entity_id: Uuid::now_v7().to_string(),
                op_kind: SyncOpKind::Upsert,
                payload_json: "{}".to_string(),
                updated_at_ms: 10_000 + idx,
            }],
        );
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/v1/envelopes/push")
                    .header("content-type", "application/json")
                    .header("authorization", format!("Bearer {}", pair1.device_token))
                    .body(Body::from(
                        serde_json::to_vec(&SyncPushEnvelopeRequest { envelope: env }).unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    // Marcar dev1 como al día hasta seq 15
    let _ = app
        .oneshot(
            Request::builder()
                .uri("/v1/envelopes/pull?since_seq=0&limit=50")
                .header("authorization", format!("Bearer {}", pair1.device_token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    // Con keep_tail=10 y 15 sobres, poda los 5 más antiguos (1..=5) y conserva 10
    let report = run_server_maintenance(&pool, 10).await.unwrap();
    assert_eq!(report.deleted_envelopes, 5);
    assert_eq!(report.remaining_envelopes, 10);
    assert_eq!(report.pruned_up_to_seq, 5);
}
