//! Transporte 3: P2P Directo (LAN mDNS-SD + código/URI QR + Tailscale).
//!
//! Cada dispositivo expone un receptor HTTP ligero (`GET /v1/p2p/ping` y
//! `POST /v1/p2p/exchange`) autenticado por token de par (`Bearer`), realizando
//! un intercambio bidireccional de `SyncEnvelope` en un único viaje de red.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use chacha20poly1305::aead::{rand_core::RngCore, OsRng};
use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use pomodorum_domain::{Clock, DomainError, SecretStore};
use pomodorum_storage::sync_store::PairedPeerRecord;
use pomodorum_storage::SqliteStorage;
use pomodorum_sync_protocol::{
    DiscoveredLanPeer, P2pExchangeRequest, P2pExchangeResponse, P2pPingResponse, SyncEnvelope,
    SyncOperation, SyncTransportKind, SYNC_PROTOCOL_VERSION,
};
use reqwest::Client;
use serde::Serialize;
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::SyncRunReport;

const TRANSPORT_KEY: &str = "p2p";
const MDNS_SERVICE_TYPE: &str = "_pomodorum-sync._tcp.local.";
const SECRET_E2EE_PASSPHRASE: &str = "sync:e2ee_passphrase";
pub(crate) const SECRET_P2P_SELF_TOKEN: &str = "sync:p2p_self_token";

fn sync_err(e: impl std::fmt::Display) -> DomainError {
    DomainError::Storage(e.to_string())
}

fn reqwest_err(err: reqwest::Error) -> DomainError {
    DomainError::Storage(crate::http_sync::format_error_chain(&err))
}

/// Detecta la IP LAN principal de salida (con fallback a `127.0.0.1`).
pub fn detect_local_lan_ip() -> String {
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("192.168.1.1:80").is_ok() || sock.connect("1.1.1.1:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                let ip = addr.ip();
                if !ip.is_loopback() && !ip.is_unspecified() {
                    return ip.to_string();
                }
            }
        }
    }
    "127.0.0.1".to_string()
}

pub(crate) fn generate_random_token() -> String {
    let mut buf = [0_u8; 32];
    OsRng.fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(buf)
}

#[derive(Clone)]
struct P2pServerState {
    storage: Arc<SqliteStorage>,
    secrets: Arc<dyn SecretStore>,
    clock: Arc<dyn Clock>,
    self_token: String,
    on_remote_applied: Arc<dyn Fn() + Send + Sync>,
}

#[derive(Serialize)]
struct ErrorBody {
    error: String,
}

fn api_error(status: StatusCode, msg: impl Into<String>) -> (StatusCode, Json<ErrorBody>) {
    (status, Json(ErrorBody { error: msg.into() }))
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

fn build_envelope(
    device_id: Uuid,
    device_name: &str,
    now_ms: i64,
    is_checkpoint: bool,
    ops: Vec<SyncOperation>,
    e2ee_enabled: bool,
    passphrase: Option<&str>,
) -> Result<SyncEnvelope, DomainError> {
    let batch_id = Uuid::now_v7();
    if e2ee_enabled {
        let pass = passphrase.filter(|p| !p.is_empty()).ok_or_else(|| {
            DomainError::Storage(
                "el cifrado E2EE está activo pero falta la frase de paso".to_string(),
            )
        })?;
        SyncEnvelope::new_encrypted(
            batch_id,
            device_id,
            device_name,
            now_ms,
            is_checkpoint,
            &ops,
            pass,
        )
        .map_err(sync_err)
    } else {
        let filtered = pomodorum_sync_protocol::filter_plaintext_operations(ops, false);
        Ok(SyncEnvelope::new_plaintext(
            batch_id,
            device_id,
            device_name,
            now_ms,
            is_checkpoint,
            filtered,
        ))
    }
}

/// Metadatos opcionales del emisor para habilitar emparejamiento P2P recíproco automático.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct P2pReplyMetadata {
    pub host: Option<String>,
    pub port: u16,
    pub auth_token: String,
}

fn format_reciprocal_address(
    remote_ip: IpAddr,
    advertised_host: Option<&str>,
    port: u16,
) -> String {
    let canonical = remote_ip.to_canonical();
    if !canonical.is_unspecified() {
        return match canonical {
            IpAddr::V4(v4) => format!("{v4}:{port}"),
            IpAddr::V6(v6) => format!("[{v6}]:{port}"),
        };
    }
    let host = advertised_host
        .map(str::trim)
        .filter(|h| !h.is_empty())
        .unwrap_or("127.0.0.1");
    format!("{host}:{port}")
}

/// Handle activo del servidor P2P local y anuncio mDNS opcional.
pub struct P2pListenerHandle {
    pub bound_port: u16,
    pub advertised_host: String,
    shutdown_tx: Option<oneshot::Sender<()>>,
    mdns_daemon: Option<ServiceDaemon>,
    mdns_fullname: Option<String>,
}

impl Drop for P2pListenerHandle {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let (Some(daemon), Some(fullname)) = (self.mdns_daemon.take(), self.mdns_fullname.take())
        {
            let _ = daemon.unregister(&fullname);
            let _ = daemon.shutdown();
        }
    }
}

/// Inicia el receptor P2P HTTP y opcionalmente lo anuncia por mDNS-SD en la LAN.
pub async fn start_p2p_listener(
    storage: Arc<SqliteStorage>,
    secrets: Arc<dyn SecretStore>,
    clock: Arc<dyn Clock>,
    bind_addr: &str,
    enable_mdns: bool,
    on_remote_applied: Arc<dyn Fn() + Send + Sync>,
) -> Result<P2pListenerHandle, DomainError> {
    let now = clock.now_utc_ms();
    let cfg = storage.load_or_init_sync_config(now).await?;
    let self_token = match secrets.get_secret(SECRET_P2P_SELF_TOKEN)? {
        Some(t) if !t.trim().is_empty() => t,
        _ => {
            let generated = generate_random_token();
            secrets.set_secret(SECRET_P2P_SELF_TOKEN, &generated)?;
            generated
        }
    };

    let listener = tokio::net::TcpListener::bind(bind_addr)
        .await
        .map_err(sync_err)?;
    let local_addr = listener.local_addr().map_err(sync_err)?;
    let bound_port = local_addr.port();

    let state = P2pServerState {
        storage,
        secrets,
        clock,
        self_token,
        on_remote_applied,
    };

    let router = Router::new()
        .route("/v1/p2p/ping", get(p2p_ping_handler))
        .route("/v1/p2p/exchange", post(p2p_exchange_handler))
        .layer(axum::extract::DefaultBodyLimit::max(16 * 1024 * 1024))
        .with_state(state);

    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    tokio::spawn(async move {
        let server = axum::serve(
            listener,
            router.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .with_graceful_shutdown(async {
            let _ = shutdown_rx.await;
        });
        if let Err(err) = server.await {
            tracing::debug!(?err, "servidor P2P detenido");
        }
    });

    let advertised_host = if local_addr.ip().is_loopback() {
        "127.0.0.1".to_string()
    } else {
        detect_local_lan_ip()
    };

    let mut mdns_daemon = None;
    let mut mdns_fullname = None;
    if enable_mdns {
        if let Ok(daemon) = ServiceDaemon::new() {
            let instance_name = format!("pomodorum-{}", &cfg.device_id.to_string()[..8]);
            let host_fqdn = format!("{instance_name}.local.");
            let mut props = HashMap::new();
            props.insert("device_id".to_string(), cfg.device_id.to_string());
            props.insert("device_name".to_string(), cfg.device_name.clone());
            props.insert(
                "e2ee".to_string(),
                if cfg.e2ee_enabled { "1" } else { "0" }.to_string(),
            );
            if let Ok(info) = ServiceInfo::new(
                MDNS_SERVICE_TYPE,
                &instance_name,
                &host_fqdn,
                advertised_host.as_str(),
                bound_port,
                props,
            ) {
                let fullname = info.get_fullname().to_string();
                if daemon.register(info).is_ok() {
                    mdns_daemon = Some(daemon);
                    mdns_fullname = Some(fullname);
                } else {
                    let _ = daemon.shutdown();
                }
            } else {
                let _ = daemon.shutdown();
            }
        }
    }

    Ok(P2pListenerHandle {
        bound_port,
        advertised_host,
        shutdown_tx: Some(shutdown_tx),
        mdns_daemon,
        mdns_fullname,
    })
}

async fn p2p_ping_handler(
    State(state): State<P2pServerState>,
) -> Result<Json<P2pPingResponse>, (StatusCode, Json<ErrorBody>)> {
    let now = state.clock.now_utc_ms();
    let cfg = state
        .storage
        .load_or_init_sync_config(now)
        .await
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    Ok(Json(P2pPingResponse {
        device_id: cfg.device_id,
        device_name: cfg.device_name,
        protocol_version: SYNC_PROTOCOL_VERSION,
        e2ee_enabled: cfg.e2ee_enabled,
    }))
}

async fn p2p_exchange_handler(
    State(state): State<P2pServerState>,
    ConnectInfo(remote_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(req): Json<P2pExchangeRequest>,
) -> Result<Json<P2pExchangeResponse>, (StatusCode, Json<ErrorBody>)> {
    let bearer = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(str::trim)
        .unwrap_or("");
    if !constant_time_eq(bearer.as_bytes(), state.self_token.as_bytes()) {
        return Err(api_error(StatusCode::UNAUTHORIZED, "Token P2P inválido"));
    }

    let now = state.clock.now_utc_ms();
    let cfg = state
        .storage
        .load_or_init_sync_config(now)
        .await
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    // Registro recíproco automático: si el par autenticado anuncia su puerto y token,
    // lo guardamos en `sync_paired_peers` para que este equipo también pueda iniciar sync.
    let mut reciprocal_updated = false;
    if req.sender_device_id != cfg.device_id {
        if let (Some(reply_port), Some(reply_token)) = (
            req.sender_reply_port.filter(|&p| p > 0),
            req.sender_auth_token
                .as_deref()
                .map(str::trim)
                .filter(|t| !t.is_empty()),
        ) {
            let address = format_reciprocal_address(
                remote_addr.ip(),
                req.sender_reply_host.as_deref(),
                reply_port,
            );
            let peer_name = if req.sender_device_name.trim().is_empty() {
                "Pomodorum Peer".to_string()
            } else {
                req.sender_device_name.trim().to_string()
            };
            if state
                .secrets
                .set_secret(
                    &crate::p2p_peer_token_key(req.sender_device_id),
                    reply_token,
                )
                .is_ok()
            {
                let record = PairedPeerRecord {
                    peer_id: req.sender_device_id,
                    name: peer_name,
                    address,
                    last_seen_ms: Some(now),
                    created_at_ms: now,
                    updated_at_ms: now,
                };
                if state.storage.upsert_paired_peer(&record).await.is_ok() {
                    reciprocal_updated = true;
                }
            }
        }
    }
    let passphrase = state
        .secrets
        .get_secret(SECRET_E2EE_PASSPHRASE)
        .ok()
        .flatten();

    let snapshot_ops = state
        .storage
        .export_full_snapshot_operations(cfg.device_id)
        .await
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let mut applied_ops = 0_usize;
    if let Some(env) = req.envelope {
        let ops = env
            .extract_operations(passphrase.as_deref())
            .map_err(|e| api_error(StatusCode::BAD_REQUEST, e.to_string()))?;
        let apply_res = state
            .storage
            .apply_remote_operations(&ops, now)
            .await
            .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        applied_ops = apply_res.applied;
    }

    let reply_envelope = if snapshot_ops.is_empty() {
        None
    } else {
        let env = build_envelope(
            cfg.device_id,
            &cfg.device_name,
            now,
            true,
            snapshot_ops,
            cfg.e2ee_enabled,
            passphrase.as_deref(),
        )
        .map_err(|e| api_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        let _ = state.storage.mark_all_pending_outbox_sent(now).await;
        Some(env)
    };

    if applied_ops > 0 || reciprocal_updated {
        (state.on_remote_applied)();
    }

    Ok(Json(P2pExchangeResponse {
        receiver_device_id: cfg.device_id,
        receiver_device_name: cfg.device_name,
        applied_ops,
        envelope: reply_envelope,
    }))
}

/// Descubre otros clientes Pomodorum en la red local mediante mDNS-SD.
pub async fn discover_lan_peers(
    self_device_id: Uuid,
    timeout_ms: u64,
) -> Result<Vec<DiscoveredLanPeer>, DomainError> {
    let wait = Duration::from_millis(timeout_ms.clamp(250, 3_000));
    tokio::task::spawn_blocking(move || {
        let daemon = ServiceDaemon::new().map_err(sync_err)?;
        let rx = daemon.browse(MDNS_SERVICE_TYPE).map_err(sync_err)?;
        let deadline = Instant::now() + wait;
        let mut peers: HashMap<Uuid, DiscoveredLanPeer> = HashMap::new();

        while Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let step = remaining.min(Duration::from_millis(120));
            match rx.recv_timeout(step) {
                Ok(ServiceEvent::ServiceResolved(info)) => {
                    let Some(dev_raw) = info.get_property_val_str("device_id") else {
                        continue;
                    };
                    let Ok(device_id) = Uuid::parse_str(dev_raw) else {
                        continue;
                    };
                    if device_id == self_device_id {
                        continue;
                    }
                    let device_name = info
                        .get_property_val_str("device_name")
                        .unwrap_or("Pomodorum Peer")
                        .to_string();
                    let e2ee_enabled = info.get_property_val_str("e2ee") == Some("1");
                    let host = info
                        .get_addresses_v4()
                        .into_iter()
                        .next()
                        .map(|ip| ip.to_string())
                        .or_else(|| info.get_addresses().iter().next().map(|ip| ip.to_string()))
                        .unwrap_or_else(|| info.get_hostname().trim_end_matches('.').to_string());
                    peers.insert(
                        device_id,
                        DiscoveredLanPeer {
                            device_id,
                            device_name,
                            host,
                            port: info.get_port(),
                            e2ee_enabled,
                        },
                    );
                }
                Ok(_) => {}
                Err(_) => continue,
            }
        }

        let _ = daemon.stop_browse(MDNS_SERVICE_TYPE);
        let _ = daemon.shutdown();

        let mut list: Vec<DiscoveredLanPeer> = peers.into_values().collect();
        list.sort_by(|a, b| a.device_name.cmp(&b.device_name));
        Ok(list)
    })
    .await
    .map_err(sync_err)?
}

/// Cliente P2P directo para intercambiar deltas con un par emparejado.
pub struct P2pSyncTransport;

impl P2pSyncTransport {
    pub async fn exchange_with_peer(
        storage: &SqliteStorage,
        peer: &PairedPeerRecord,
        peer_token: &str,
        passphrase: Option<&str>,
        reply_meta: Option<&P2pReplyMetadata>,
        now_ms: i64,
    ) -> Result<SyncRunReport, DomainError> {
        let cfg = storage.load_or_init_sync_config(now_ms).await?;
        let client = Client::builder()
            .timeout(Duration::from_secs(15))
            .no_proxy()
            .build()
            .map_err(sync_err)?;

        let peer_id_str = peer.peer_id.to_string();
        let bootstrapped = storage
            .get_peer_cursor(TRANSPORT_KEY, &peer_id_str)
            .await?
            .is_some();

        let pending = storage.pending_outbox_entries(2_000).await?;
        let mut pushed_ops = 0_usize;
        let outgoing_envelope = if !bootstrapped {
            let snapshot_ops = storage
                .export_full_snapshot_operations(cfg.device_id)
                .await?;
            if snapshot_ops.is_empty() {
                None
            } else {
                pushed_ops = snapshot_ops.len();
                Some(build_envelope(
                    cfg.device_id,
                    &cfg.device_name,
                    now_ms,
                    true,
                    snapshot_ops,
                    cfg.e2ee_enabled,
                    passphrase,
                )?)
            }
        } else if !pending.is_empty() {
            let mut ops = Vec::with_capacity(pending.len());
            for entry in &pending {
                ops.push(SyncOperation::from_outbox_entry(entry, cfg.device_id).map_err(sync_err)?);
            }
            pushed_ops = ops.len();
            Some(build_envelope(
                cfg.device_id,
                &cfg.device_name,
                now_ms,
                false,
                ops,
                cfg.e2ee_enabled,
                passphrase,
            )?)
        } else {
            None
        };

        let req = P2pExchangeRequest {
            sender_device_id: cfg.device_id,
            sender_device_name: cfg.device_name.clone(),
            envelope: outgoing_envelope,
            sender_reply_host: reply_meta.and_then(|m| m.host.clone()),
            sender_reply_port: reply_meta.map(|m| m.port),
            sender_auth_token: reply_meta.map(|m| m.auth_token.clone()),
        };
        let body = serde_json::to_vec(&req).map_err(sync_err)?;
        let resp = client
            .post(format!("http://{}/v1/p2p/exchange", peer.address))
            .bearer_auth(peer_token)
            .header("content-type", "application/json")
            .body(body)
            .send()
            .await
            .map_err(reqwest_err)?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(DomainError::Storage(format!(
                "error sincronizando con par P2P {} ({status}): {text}",
                peer.name
            )));
        }

        let bytes = resp.bytes().await.map_err(reqwest_err)?;
        let exchange: P2pExchangeResponse = serde_json::from_slice(&bytes).map_err(sync_err)?;

        let mut report = SyncRunReport {
            mode: SyncTransportKind::P2p,
            pushed_ops,
            bootstrapped: !bootstrapped && pushed_ops > 0,
            synced_at_ms: now_ms,
            ..Default::default()
        };

        if let Some(reply_env) = exchange.envelope {
            let ops = reply_env.extract_operations(passphrase).map_err(sync_err)?;
            let apply_res = storage.apply_remote_operations(&ops, now_ms).await?;
            report.pulled_batches = 1;
            report.applied = apply_res.applied;
            report.skipped_duplicate = apply_res.skipped_duplicate;
            report.skipped_stale = apply_res.skipped_stale;
        }

        storage
            .set_peer_cursor(TRANSPORT_KEY, &peer_id_str, "paired", now_ms)
            .await?;
        let mut updated_peer = peer.clone();
        updated_peer.name = exchange.receiver_device_name;
        updated_peer.last_seen_ms = Some(now_ms);
        updated_peer.updated_at_ms = now_ms;
        storage.upsert_paired_peer(&updated_peer).await?;

        Ok(report)
    }
}
