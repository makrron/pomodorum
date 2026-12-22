//! # `pomodorum-sync-client`
//!
//! Coordinador multi-transporte de sincronización para **Pomodorum**:
//! - **Carpeta *Append-Only*** (`FolderAppendOnlySync`)
//! - **Servidor HTTP Self-Hosted** (`HttpSyncTransport` -> `pomodorum-sync-server`)
//! - **P2P Directo** (`P2pSyncTransport` + `mDNS-SD` + `pomodorum-pair://v1/...`)

pub mod http_sync;
pub mod live_sync;
pub mod p2p_sync;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use pomodorum_domain::{Clock, DomainError, SecretStore};
use pomodorum_storage::folder_sync::FolderAppendOnlySync;
use pomodorum_storage::sync_store::PairedPeerRecord;
use pomodorum_storage::SqliteStorage;
use pomodorum_sync_protocol::P2pPairCode;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use uuid::Uuid;

pub use http_sync::HttpSyncTransport;
pub use live_sync::{
    create_live_sync_handle, derive_remote_snapshot, spawn_live_sync_loop, LiveSessionClient,
    LiveSyncConnectionState, LiveSyncHandle, LiveSyncStatus, LiveSyncWorkerChannels,
    LocalLiveState, OnDataUpdatedCallback, PutLiveOutcome,
};
pub use p2p_sync::{
    discover_lan_peers, start_p2p_listener, P2pListenerHandle, P2pReplyMetadata, P2pSyncTransport,
};
pub use pomodorum_sync_protocol::{DiscoveredLanPeer, LiveSessionPhase, SyncTransportKind};

const SECRET_E2EE_PASSPHRASE: &str = "sync:e2ee_passphrase";
const SECRET_HTTP_TOKEN: &str = "sync:http_token";

pub(crate) fn p2p_peer_token_key(peer_id: Uuid) -> String {
    format!("sync:p2p_peer:{peer_id}")
}

/// Estado visible de sincronización para UI/IPC.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncStatusSnapshot {
    pub device_id: Uuid,
    pub device_name: String,
    pub mode: SyncTransportKind,
    pub folder_path: Option<String>,
    pub server_url: Option<String>,
    pub fallback_server_url: Option<String>,
    pub e2ee_enabled: bool,
    pub has_e2ee_passphrase: bool,
    pub has_server_token: bool,
    pub auto_sync_enabled: bool,
    pub sync_interval_secs: u32,
    pub p2p_port: u16,
    pub p2p_listening_port: Option<u16>,
    pub live_session_sync_enabled: bool,
    pub live_sync_apply_blocker: bool,
    pub live_sync_mute_remote_audio: bool,
    pub pending_outbox_count: u64,
    pub last_sync_at_ms: Option<i64>,
    pub last_error: Option<String>,
    pub paired_peers: Vec<PairedPeerRecord>,
}

/// Código de emparejamiento P2P generado por este dispositivo.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct P2pPairCodeInfo {
    pub uri: String,
    pub host: String,
    pub port: u16,
    pub device_id: Uuid,
    pub device_name: String,
    pub e2ee_enabled: bool,
}

fn default_true() -> bool {
    true
}

/// Comando para guardar la configuración de sincronización.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveSyncConfigCommand {
    pub device_name: String,
    pub mode: SyncTransportKind,
    pub folder_path: Option<String>,
    pub server_url: Option<String>,
    #[serde(default)]
    pub fallback_server_url: Option<String>,
    pub e2ee_enabled: bool,
    pub e2ee_passphrase: Option<String>,
    pub auto_sync_enabled: bool,
    pub sync_interval_secs: u32,
    pub p2p_port: u16,
    #[serde(default)]
    pub live_session_sync_enabled: bool,
    #[serde(default = "default_true")]
    pub live_sync_apply_blocker: bool,
    #[serde(default = "default_true")]
    pub live_sync_mute_remote_audio: bool,
}

/// Comando para emparejar el dispositivo con un `pomodorum-sync-server`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairSyncServerCommand {
    pub server_url: String,
    #[serde(default)]
    pub fallback_server_url: Option<String>,
    pub pairing_secret: Option<String>,
    pub device_name: Option<String>,
}

/// Resultado unificado de una ejecución de sincronización.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncRunReport {
    pub mode: SyncTransportKind,
    pub pushed_ops: usize,
    pub pulled_batches: usize,
    pub applied: usize,
    pub skipped_duplicate: usize,
    pub skipped_stale: usize,
    pub bootstrapped: bool,
    pub compacted: bool,
    pub synced_at_ms: i64,
}

/// Contexto interno de configuración para Live Session Sync.
#[derive(Clone, Debug)]
pub struct LiveSyncContext {
    pub device_id: Uuid,
    pub device_name: String,
    pub mode: SyncTransportKind,
    pub server_url: Option<String>,
    pub fallback_server_url: Option<String>,
    pub http_token: Option<String>,
    pub e2ee_enabled: bool,
    pub passphrase: Option<String>,
    pub live_session_sync_enabled: bool,
    pub live_sync_apply_blocker: bool,
    pub live_sync_mute_remote_audio: bool,
}

/// Coordinador thread-safe para ejecutar sincronizaciones manuales o automáticas.
pub struct SyncCoordinator {
    storage: Arc<SqliteStorage>,
    secrets: Arc<dyn SecretStore>,
    clock: Arc<dyn Clock>,
    sync_lock: Mutex<()>,
    p2p_listener: Mutex<Option<P2pListenerHandle>>,
}

impl SyncCoordinator {
    pub fn new(
        storage: Arc<SqliteStorage>,
        secrets: Arc<dyn SecretStore>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            storage,
            secrets,
            clock,
            sync_lock: Mutex::new(()),
            p2p_listener: Mutex::new(None),
        }
    }

    /// Contexto interno de configuración y credenciales para Live Session Sync.
    pub async fn live_sync_context(&self) -> Result<Option<LiveSyncContext>, DomainError> {
        let now = self.clock.now_utc_ms();
        let cfg = self.storage.load_or_init_sync_config(now).await?;
        let http_token = self
            .secrets
            .get_secret(SECRET_HTTP_TOKEN)
            .ok()
            .flatten()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let passphrase = self
            .secrets
            .get_secret(SECRET_E2EE_PASSPHRASE)
            .ok()
            .flatten()
            .filter(|s| !s.is_empty());
        Ok(Some(LiveSyncContext {
            device_id: cfg.device_id,
            device_name: cfg.device_name,
            mode: cfg.mode,
            server_url: cfg.server_url,
            fallback_server_url: cfg.fallback_server_url,
            http_token,
            e2ee_enabled: cfg.e2ee_enabled,
            passphrase,
            live_session_sync_enabled: cfg.live_session_sync_enabled,
            live_sync_apply_blocker: cfg.live_sync_apply_blocker,
            live_sync_mute_remote_audio: cfg.live_sync_mute_remote_audio,
        }))
    }

    pub async fn status(&self) -> Result<SyncStatusSnapshot, DomainError> {
        let now = self.clock.now_utc_ms();
        let cfg = self.storage.load_or_init_sync_config(now).await?;
        let pending_outbox_count = self.storage.pending_outbox_count().await?;
        let paired_peers = self.storage.list_paired_peers().await?;
        let p2p_listening_port = self
            .p2p_listener
            .lock()
            .await
            .as_ref()
            .map(|h| h.bound_port);
        let has_e2ee_passphrase = self
            .secrets
            .get_secret(SECRET_E2EE_PASSPHRASE)
            .ok()
            .flatten()
            .is_some_and(|s| !s.is_empty());
        let has_server_token = self
            .secrets
            .get_secret(SECRET_HTTP_TOKEN)
            .ok()
            .flatten()
            .is_some_and(|s| !s.is_empty());

        Ok(SyncStatusSnapshot {
            device_id: cfg.device_id,
            device_name: cfg.device_name,
            mode: cfg.mode,
            folder_path: cfg.folder_path,
            server_url: cfg.server_url,
            fallback_server_url: cfg.fallback_server_url,
            e2ee_enabled: cfg.e2ee_enabled,
            has_e2ee_passphrase,
            has_server_token,
            auto_sync_enabled: cfg.auto_sync_enabled,
            sync_interval_secs: cfg.sync_interval_secs,
            p2p_port: cfg.p2p_port,
            p2p_listening_port,
            live_session_sync_enabled: cfg.live_session_sync_enabled,
            live_sync_apply_blocker: cfg.live_sync_apply_blocker,
            live_sync_mute_remote_audio: cfg.live_sync_mute_remote_audio,
            pending_outbox_count,
            last_sync_at_ms: cfg.last_sync_at_ms,
            last_error: cfg.last_error,
            paired_peers,
        })
    }

    pub async fn save_config(
        &self,
        cmd: SaveSyncConfigCommand,
    ) -> Result<SyncStatusSnapshot, DomainError> {
        let now = self.clock.now_utc_ms();
        let mut cfg = self.storage.load_or_init_sync_config(now).await?;

        let trimmed_name = cmd.device_name.trim();
        if !trimmed_name.is_empty() {
            cfg.device_name = trimmed_name.to_string();
        }
        cfg.mode = cmd.mode;
        cfg.folder_path = cmd
            .folder_path
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        cfg.server_url = cmd
            .server_url
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty());
        cfg.fallback_server_url = cmd
            .fallback_server_url
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty());
        cfg.e2ee_enabled = cmd.e2ee_enabled;
        cfg.auto_sync_enabled = cmd.auto_sync_enabled;
        cfg.sync_interval_secs = cmd.sync_interval_secs.clamp(5, 3600);
        cfg.p2p_port = if cmd.p2p_port == 0 {
            47219
        } else {
            cmd.p2p_port
        };
        cfg.live_session_sync_enabled = cmd.live_session_sync_enabled;
        cfg.live_sync_apply_blocker = cmd.live_sync_apply_blocker;
        cfg.live_sync_mute_remote_audio = cmd.live_sync_mute_remote_audio;
        cfg.last_error = None;
        cfg.updated_at_ms = now;

        if let Some(pass) = cmd
            .e2ee_passphrase
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.secrets.set_secret(SECRET_E2EE_PASSPHRASE, pass)?;
        }

        self.storage.save_sync_config(&cfg).await?;
        self.status().await
    }

    pub async fn pair_http_server(
        &self,
        cmd: PairSyncServerCommand,
    ) -> Result<SyncStatusSnapshot, DomainError> {
        let now = self.clock.now_utc_ms();
        let mut cfg = self.storage.load_or_init_sync_config(now).await?;
        if let Some(name) = cmd
            .device_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            cfg.device_name = name.to_string();
        }

        let fallback_candidate = cmd
            .fallback_server_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.trim_end_matches('/').to_string())
            .or_else(|| cfg.fallback_server_url.clone());

        let pair_res = HttpSyncTransport::pair(
            &cmd.server_url,
            cfg.device_id,
            &cfg.device_name,
            cmd.pairing_secret.as_deref(),
        )
        .await;

        let resp = match pair_res {
            Ok(resp) => resp,
            Err(primary_err) if http_sync::is_retryable_network_error(&primary_err) => {
                if let Some(fb) = fallback_candidate
                    .as_deref()
                    .filter(|s| *s != cmd.server_url.trim().trim_end_matches('/'))
                {
                    match HttpSyncTransport::pair(
                        fb,
                        cfg.device_id,
                        &cfg.device_name,
                        cmd.pairing_secret.as_deref(),
                    )
                    .await
                    {
                        Ok(resp) => resp,
                        Err(err) => {
                            let _ = self
                                .storage
                                .record_sync_outcome(now, Some(&err.to_string()))
                                .await;
                            return Err(err);
                        }
                    }
                } else {
                    let _ = self
                        .storage
                        .record_sync_outcome(now, Some(&primary_err.to_string()))
                        .await;
                    return Err(primary_err);
                }
            }
            Err(err) => {
                let _ = self
                    .storage
                    .record_sync_outcome(now, Some(&err.to_string()))
                    .await;
                return Err(err);
            }
        };

        if let Err(err) = self
            .secrets
            .set_secret(SECRET_HTTP_TOKEN, &resp.device_token)
        {
            let _ = self
                .storage
                .record_sync_outcome(now, Some(&err.to_string()))
                .await;
            return Err(err);
        }
        cfg.server_url = Some(cmd.server_url.trim().trim_end_matches('/').to_string());
        if let Some(fb) = cmd.fallback_server_url {
            let trimmed = fb.trim().trim_end_matches('/').to_string();
            cfg.fallback_server_url = (!trimmed.is_empty()).then_some(trimmed);
        }
        cfg.mode = SyncTransportKind::HttpServer;
        cfg.live_session_sync_enabled = true;
        cfg.last_error = None;
        cfg.updated_at_ms = now;
        self.storage.save_sync_config(&cfg).await?;
        self.status().await
    }

    /// Inicia el servidor P2P local (si aún no está escuchando) y devuelve el puerto activo.
    pub async fn ensure_p2p_listener(
        &self,
        bind_addr_override: Option<&str>,
        enable_mdns: bool,
        on_remote_applied: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<u16, DomainError> {
        let mut guard = self.p2p_listener.lock().await;
        if let Some(existing) = guard.as_ref() {
            return Ok(existing.bound_port);
        }

        let now = self.clock.now_utc_ms();
        let cfg = self.storage.load_or_init_sync_config(now).await?;
        let bind_addr = bind_addr_override
            .map(str::to_string)
            .unwrap_or_else(|| format!("0.0.0.0:{}", cfg.p2p_port));

        let handle = match start_p2p_listener(
            self.storage.clone(),
            self.secrets.clone(),
            self.clock.clone(),
            &bind_addr,
            enable_mdns,
            on_remote_applied.clone(),
        )
        .await
        {
            Ok(h) => h,
            Err(_) if bind_addr_override.is_none() => {
                start_p2p_listener(
                    self.storage.clone(),
                    self.secrets.clone(),
                    self.clock.clone(),
                    "0.0.0.0:0",
                    enable_mdns,
                    on_remote_applied,
                )
                .await?
            }
            Err(err) => return Err(err),
        };

        let port = handle.bound_port;
        *guard = Some(handle);
        Ok(port)
    }

    /// Detiene el receptor P2P local y desregistra mDNS.
    pub async fn stop_p2p_listener(&self) {
        let mut guard = self.p2p_listener.lock().await;
        guard.take();
    }

    /// Genera un código/URI de emparejamiento P2P (`pomodorum-pair://v1/...`) para compartir con otro equipo.
    pub async fn generate_p2p_pair_code(
        &self,
        host_override: Option<String>,
        on_remote_applied: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<P2pPairCodeInfo, DomainError> {
        let port = self
            .ensure_p2p_listener(None, true, on_remote_applied)
            .await?;
        let now = self.clock.now_utc_ms();
        let cfg = self.storage.load_or_init_sync_config(now).await?;
        let auth_token = self
            .secrets
            .get_secret(p2p_sync::SECRET_P2P_SELF_TOKEN)?
            .ok_or_else(|| DomainError::Storage("token P2P local no inicializado".to_string()))?;

        let host = host_override
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                self.p2p_listener
                    .try_lock()
                    .ok()
                    .and_then(|g| g.as_ref().map(|h| h.advertised_host.clone()))
                    .unwrap_or_else(p2p_sync::detect_local_lan_ip)
            });

        let code = P2pPairCode {
            device_id: cfg.device_id,
            device_name: cfg.device_name.clone(),
            host: host.clone(),
            port,
            auth_token,
            e2ee_enabled: cfg.e2ee_enabled,
        };
        let uri = code
            .encode_uri()
            .map_err(|e| DomainError::Storage(e.to_string()))?;

        Ok(P2pPairCodeInfo {
            uri,
            host,
            port,
            device_id: cfg.device_id,
            device_name: cfg.device_name,
            e2ee_enabled: cfg.e2ee_enabled,
        })
    }

    /// Vincula un par remoto a partir de su código `pomodorum-pair://v1/...`.
    pub async fn pair_p2p_peer(&self, pair_uri: &str) -> Result<SyncStatusSnapshot, DomainError> {
        let code =
            P2pPairCode::decode_uri(pair_uri).map_err(|e| DomainError::Storage(e.to_string()))?;
        let now = self.clock.now_utc_ms();
        let mut cfg = self.storage.load_or_init_sync_config(now).await?;
        if code.device_id == cfg.device_id {
            return Err(DomainError::Storage(
                "no puedes emparejar este dispositivo consigo mismo".to_string(),
            ));
        }

        self.secrets
            .set_secret(&p2p_peer_token_key(code.device_id), &code.auth_token)?;
        let peer = PairedPeerRecord {
            peer_id: code.device_id,
            name: code.device_name,
            address: format!("{}:{}", code.host, code.port),
            last_seen_ms: None,
            created_at_ms: now,
            updated_at_ms: now,
        };
        self.storage.upsert_paired_peer(&peer).await?;
        if cfg.mode == SyncTransportKind::Disabled {
            cfg.mode = SyncTransportKind::P2p;
            cfg.updated_at_ms = now;
            self.storage.save_sync_config(&cfg).await?;
        }
        self.status().await
    }

    /// Elimina un par P2P vinculado y su secreto asociado.
    pub async fn remove_p2p_peer(&self, peer_id: Uuid) -> Result<SyncStatusSnapshot, DomainError> {
        self.storage.delete_paired_peer(peer_id).await?;
        let _ = self.secrets.delete_secret(&p2p_peer_token_key(peer_id));
        self.status().await
    }

    /// Descubre clientes Pomodorum cercanos en la red local vía mDNS-SD.
    pub async fn discover_p2p_peers(
        &self,
        timeout_ms: u64,
    ) -> Result<Vec<DiscoveredLanPeer>, DomainError> {
        let now = self.clock.now_utc_ms();
        let cfg = self.storage.load_or_init_sync_config(now).await?;
        discover_lan_peers(cfg.device_id, timeout_ms).await
    }

    pub async fn sync_now(&self) -> Result<SyncRunReport, DomainError> {
        let _guard = self.sync_lock.lock().await;
        let now = self.clock.now_utc_ms();
        let cfg = self.storage.load_or_init_sync_config(now).await?;
        let passphrase = self
            .secrets
            .get_secret(SECRET_E2EE_PASSPHRASE)
            .ok()
            .flatten();

        match cfg.mode {
            SyncTransportKind::Disabled => Ok(SyncRunReport {
                mode: SyncTransportKind::Disabled,
                synced_at_ms: now,
                ..Default::default()
            }),
            SyncTransportKind::Folder => {
                let Some(folder) = cfg.folder_path.as_deref().filter(|s| !s.trim().is_empty())
                else {
                    let msg = "selecciona una carpeta de sincronización primero".to_string();
                    let _ = self.storage.record_sync_outcome(now, Some(&msg)).await;
                    return Err(DomainError::Storage(msg));
                };
                let rep = FolderAppendOnlySync::sync_once(
                    &self.storage,
                    &PathBuf::from(folder),
                    passphrase.as_deref(),
                    now,
                )
                .await?;
                Ok(SyncRunReport {
                    mode: SyncTransportKind::Folder,
                    pushed_ops: rep.pushed_ops,
                    pulled_batches: rep.pulled_files,
                    applied: rep.applied,
                    skipped_duplicate: rep.skipped_duplicate,
                    skipped_stale: rep.skipped_stale,
                    bootstrapped: rep.bootstrapped,
                    compacted: rep.compacted,
                    synced_at_ms: now,
                })
            }
            SyncTransportKind::HttpServer => {
                let Some(server_url) = cfg.server_url.as_deref().filter(|s| !s.trim().is_empty())
                else {
                    let msg = "configura la URL del servidor de sincronización primero".to_string();
                    let _ = self.storage.record_sync_outcome(now, Some(&msg)).await;
                    return Err(DomainError::Storage(msg));
                };
                let token = match self.secrets.get_secret(SECRET_HTTP_TOKEN) {
                    Ok(Some(t)) if !t.is_empty() => t,
                    Ok(_) => {
                        let msg =
                            "falta emparejar este dispositivo con el servidor de sync".to_string();
                        let _ = self.storage.record_sync_outcome(now, Some(&msg)).await;
                        return Err(DomainError::Storage(msg));
                    }
                    Err(err) => {
                        let _ = self
                            .storage
                            .record_sync_outcome(now, Some(&err.to_string()))
                            .await;
                        return Err(err);
                    }
                };
                HttpSyncTransport::sync_once_with_fallback(
                    &self.storage,
                    server_url,
                    cfg.fallback_server_url.as_deref(),
                    &token,
                    passphrase.as_deref(),
                    now,
                )
                .await
            }
            SyncTransportKind::P2p => {
                let peers = self.storage.list_paired_peers().await?;
                if peers.is_empty() {
                    let msg = "vincula al menos un dispositivo par P2P primero".to_string();
                    let _ = self.storage.record_sync_outcome(now, Some(&msg)).await;
                    return Err(DomainError::Storage(msg));
                }

                let pending_ids: Vec<Uuid> = self
                    .storage
                    .pending_outbox_entries(2_000)
                    .await?
                    .into_iter()
                    .map(|e| e.op_id)
                    .collect();

                let mut agg = SyncRunReport {
                    mode: SyncTransportKind::P2p,
                    synced_at_ms: now,
                    ..Default::default()
                };
                let mut any_ok = false;
                let mut last_err: Option<String> = None;

                // Asegurar listener local best-effort para anunciar puerto+token recíproco
                let _ = self.ensure_p2p_listener(None, false, Arc::new(|| {})).await;
                let reply_meta = {
                    let guard = self.p2p_listener.lock().await;
                    let self_tok = self
                        .secrets
                        .get_secret(p2p_sync::SECRET_P2P_SELF_TOKEN)
                        .ok()
                        .flatten()
                        .filter(|s| !s.trim().is_empty());
                    match (guard.as_ref(), self_tok) {
                        (Some(listener), Some(auth_token)) => Some(P2pReplyMetadata {
                            host: Some(listener.advertised_host.clone()),
                            port: listener.bound_port,
                            auth_token,
                        }),
                        _ => None,
                    }
                };

                for peer in &peers {
                    let Some(token) = self
                        .secrets
                        .get_secret(&p2p_peer_token_key(peer.peer_id))
                        .ok()
                        .flatten()
                        .filter(|s| !s.is_empty())
                    else {
                        last_err = Some(format!("token ausente para par {}", peer.name));
                        continue;
                    };
                    match P2pSyncTransport::exchange_with_peer(
                        &self.storage,
                        peer,
                        &token,
                        passphrase.as_deref(),
                        reply_meta.as_ref(),
                        now,
                    )
                    .await
                    {
                        Ok(rep) => {
                            any_ok = true;
                            agg.pushed_ops = agg.pushed_ops.max(rep.pushed_ops);
                            agg.pulled_batches += rep.pulled_batches;
                            agg.applied += rep.applied;
                            agg.skipped_duplicate += rep.skipped_duplicate;
                            agg.skipped_stale += rep.skipped_stale;
                            agg.bootstrapped = agg.bootstrapped || rep.bootstrapped;
                        }
                        Err(err) => {
                            last_err = Some(err.to_string());
                        }
                    }
                }

                if any_ok {
                    self.storage.mark_outbox_sent(&pending_ids, now).await?;
                    let _ = self
                        .storage
                        .record_sync_outcome(now, last_err.as_deref())
                        .await;
                    Ok(agg)
                } else {
                    let msg = last_err.unwrap_or_else(|| {
                        "ningún par P2P estuvo accesible en este momento".to_string()
                    });
                    let _ = self.storage.record_sync_outcome(now, Some(&msg)).await;
                    Err(DomainError::Storage(msg))
                }
            }
        }
    }
}

/// Lanza el worker periódico de sincronización automática en segundo plano.
pub fn spawn_sync_loop(
    coordinator: Arc<SyncCoordinator>,
    on_remote_applied: Arc<dyn Fn() + Send + Sync>,
) -> tokio::task::JoinHandle<()> {
    spawn_sync_loop_with_trigger(
        coordinator,
        Arc::new(tokio::sync::Notify::new()),
        on_remote_applied,
    )
}

/// Lanza el worker de sincronización automática despertable al instante vía `Notify` (SSE `data_updated`).
pub fn spawn_sync_loop_with_trigger(
    coordinator: Arc<SyncCoordinator>,
    trigger: Arc<tokio::sync::Notify>,
    on_remote_applied: Arc<dyn Fn() + Send + Sync>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(1500));
        let mut last_attempt_ms: i64 = 0;

        loop {
            let triggered = tokio::select! {
                _ = interval.tick() => false,
                _ = trigger.notified() => true,
            };
            let Ok(status) = coordinator.status().await else {
                continue;
            };
            if !status.auto_sync_enabled || status.mode == SyncTransportKind::Disabled {
                continue;
            }
            if status.mode == SyncTransportKind::P2p && status.paired_peers.is_empty() {
                continue;
            }
            let now = coordinator.clock.now_utc_ms();
            let interval_ms = i64::from(status.sync_interval_secs.max(5)) * 1_000;
            let has_pending = status.pending_outbox_count > 0;
            let interval_elapsed = now.saturating_sub(last_attempt_ms) >= interval_ms;
            if !triggered && !has_pending && !interval_elapsed {
                continue;
            }
            last_attempt_ms = now;
            match coordinator.sync_now().await {
                Ok(report) if report.applied > 0 => {
                    on_remote_applied();
                }
                Ok(_) => {}
                Err(err) => {
                    tracing::debug!(?err, "error en ciclo automático de sincronización");
                }
            }
        }
    })
}
