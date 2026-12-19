//! Transporte 2: Servidor HTTP Self-Hosted (`pomodorum-sync-server`).

use std::time::Duration;

use pomodorum_domain::DomainError;
use pomodorum_storage::SqliteStorage;
use pomodorum_sync_protocol::{
    PairDeviceRequest, PairDeviceResponse, SyncEnvelope, SyncOperation, SyncPullEnvelopesResponse,
    SyncPushEnvelopeRequest, SyncPushEnvelopeResponse, SyncTransportKind,
};
use reqwest::Client;
use uuid::Uuid;

use crate::SyncRunReport;

const BOOTSTRAP_PEER_KEY: &str = "_bootstrap";
const SEQ_PEER_KEY: &str = "_server_seq";

fn sync_err(e: impl std::fmt::Display) -> DomainError {
    DomainError::Storage(e.to_string())
}

pub(crate) fn format_error_chain(err: &(dyn std::error::Error + 'static)) -> String {
    let mut parts = vec![err.to_string()];
    let mut cur = err.source();
    while let Some(source) = cur {
        let s = source.to_string();
        if !s.is_empty() && parts.last().map(String::as_str) != Some(s.as_str()) {
            parts.push(s);
        }
        cur = source.source();
    }
    parts.join(": ")
}

pub(crate) fn reqwest_err(url: &str, err: reqwest::Error) -> DomainError {
    let is_connect = err.is_connect();
    let chain = format_error_chain(&err);
    let lower = chain.to_ascii_lowercase();
    let looks_like_tls = lower.contains("tls")
        || lower.contains("ssl")
        || lower.contains("handshake")
        || lower.contains("corrupt message")
        || lower.contains("record")
        || lower.contains("certificate")
        || lower.contains("unexpected eof");
    if url.starts_with("https://") && (looks_like_tls || is_connect) {
        DomainError::Storage(format!(
            "{chain} (sugerencia: pomodorum-sync-server suele escuchar en HTTP plano; usa http:// si no tienes TLS configurado)"
        ))
    } else {
        DomainError::Storage(chain)
    }
}

pub(crate) fn is_retryable_network_error(err: &DomainError) -> bool {
    let msg = err.to_string().to_ascii_lowercase();
    msg.contains("error sending request")
        || msg.contains("connection refused")
        || msg.contains("connect")
        || msg.contains("timed out")
        || msg.contains("timeout")
        || msg.contains("dns")
        || msg.contains("network")
        || msg.contains("unreachable")
        || msg.contains("broken pipe")
        || msg.contains("connection reset")
}

fn extract_server_error_text(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
        if let Some(msg) = val.get("error").and_then(serde_json::Value::as_str) {
            let msg = msg.trim();
            if !msg.is_empty() {
                return msg.to_string();
            }
        }
    }
    trimmed.to_string()
}

fn is_rfc1918_172(host: &str) -> bool {
    let Some(rest) = host.strip_prefix("172.") else {
        return false;
    };
    let Some(second) = rest.split('.').next() else {
        return false;
    };
    matches!(second.parse::<u8>(), Ok(16..=31))
}

pub(crate) fn is_local_or_tailscale_host(url: &str) -> bool {
    let without_scheme = url
        .trim()
        .strip_prefix("https://")
        .or_else(|| url.trim().strip_prefix("http://"))
        .unwrap_or(url.trim());
    let host_port = without_scheme.split('/').next().unwrap_or("");
    let host = if let Some(rest) = host_port.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    }
    .to_ascii_lowercase();

    host == "localhost"
        || host == "127.0.0.1"
        || host == "::1"
        || host.ends_with(".local")
        || host.ends_with(".ts.net")
        || host.starts_with("192.168.")
        || host.starts_with("10.")
        || host.starts_with("100.")
        || is_rfc1918_172(&host)
        || (!host.is_empty() && !host.contains('.'))
}

pub(crate) fn build_http_client(base_url: &str) -> Result<Client, DomainError> {
    let mut builder = Client::builder().timeout(Duration::from_secs(20));
    if is_local_or_tailscale_host(base_url) {
        builder = builder.no_proxy();
    }
    builder.build().map_err(sync_err)
}

pub(crate) fn normalize_server_url(raw: &str) -> Result<String, DomainError> {
    let trimmed = raw.trim().trim_end_matches('/');
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return Err(DomainError::Storage(
            "la URL del servidor de sync debe empezar por http:// o https://".to_string(),
        ));
    }
    Ok(trimmed.to_string())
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

/// Cliente HTTP para `pomodorum-sync-server`.
pub struct HttpSyncTransport;

impl HttpSyncTransport {
    /// Empareja este dispositivo con un `pomodorum-sync-server` y devuelve el token.
    pub async fn pair(
        server_url: &str,
        device_id: Uuid,
        device_name: &str,
        pairing_secret: Option<&str>,
    ) -> Result<PairDeviceResponse, DomainError> {
        let base = normalize_server_url(server_url)?;
        let client = build_http_client(&base)?;
        let req = PairDeviceRequest {
            device_id,
            device_name: device_name.to_string(),
            pairing_secret: pairing_secret
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
        };
        let body = serde_json::to_vec(&req).map_err(sync_err)?;
        let resp = client
            .post(format!("{base}/v1/pair"))
            .header("content-type", "application/json")
            .body(body)
            .send()
            .await
            .map_err(|e| reqwest_err(&base, e))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            let detail = extract_server_error_text(&text);
            return Err(DomainError::Storage(format!(
                "error emparejando con servidor ({status}): {detail}"
            )));
        }
        let bytes = resp.bytes().await.map_err(|e| reqwest_err(&base, e))?;
        serde_json::from_slice::<PairDeviceResponse>(&bytes).map_err(sync_err)
    }

    /// Ejecuta push + pull paginado contra `pomodorum-sync-server`.
    pub async fn sync_once(
        storage: &SqliteStorage,
        server_url: &str,
        bearer_token: &str,
        passphrase: Option<&str>,
        now_ms: i64,
    ) -> Result<SyncRunReport, DomainError> {
        Self::sync_once_with_fallback(storage, server_url, None, bearer_token, passphrase, now_ms)
            .await
    }

    /// Ejecuta push + pull paginado contra `pomodorum-sync-server`, con fallback automático a una URL secundaria ante fallos de red.
    pub async fn sync_once_with_fallback(
        storage: &SqliteStorage,
        server_url: &str,
        fallback_server_url: Option<&str>,
        bearer_token: &str,
        passphrase: Option<&str>,
        now_ms: i64,
    ) -> Result<SyncRunReport, DomainError> {
        let res = async {
            let primary_base = normalize_server_url(server_url)?;
            let token = bearer_token.trim();
            if token.is_empty() {
                return Err(DomainError::Storage(
                    "falta emparejar este dispositivo con el servidor de sync".to_string(),
                ));
            }

            let cfg = storage.load_or_init_sync_config(now_ms).await?;
            let transport_key = format!("http_server:{primary_base}");
            let client = build_http_client(&primary_base)?;

            let primary_res = Self::sync_inner(
                storage,
                &client,
                &primary_base,
                &transport_key,
                token,
                passphrase,
                now_ms,
                &cfg.device_id,
                &cfg.device_name,
                cfg.e2ee_enabled,
            )
            .await;

            match primary_res {
                Ok(report) => Ok(report),
                Err(primary_err) if is_retryable_network_error(&primary_err) => {
                    let Some(fallback_raw) =
                        fallback_server_url.map(str::trim).filter(|s| !s.is_empty())
                    else {
                        return Err(primary_err);
                    };
                    let fallback_base = match normalize_server_url(fallback_raw) {
                        Ok(url) if url != primary_base => url,
                        _ => return Err(primary_err),
                    };
                    let fallback_client = build_http_client(&fallback_base)?;
                    Self::sync_inner(
                        storage,
                        &fallback_client,
                        &fallback_base,
                        &transport_key,
                        token,
                        passphrase,
                        now_ms,
                        &cfg.device_id,
                        &cfg.device_name,
                        cfg.e2ee_enabled,
                    )
                    .await
                }
                Err(err) => Err(err),
            }
        }
        .await;

        match &res {
            Ok(_) => {
                let _ = storage.record_sync_outcome(now_ms, None).await;
            }
            Err(err) => {
                let _ = storage
                    .record_sync_outcome(now_ms, Some(&err.to_string()))
                    .await;
            }
        }
        res
    }

    #[allow(clippy::too_many_arguments)]
    async fn sync_inner(
        storage: &SqliteStorage,
        client: &Client,
        base: &str,
        transport_key: &str,
        token: &str,
        passphrase: Option<&str>,
        now_ms: i64,
        device_id: &Uuid,
        device_name: &str,
        e2ee_enabled: bool,
    ) -> Result<SyncRunReport, DomainError> {
        let mut report = SyncRunReport {
            mode: SyncTransportKind::HttpServer,
            synced_at_ms: now_ms,
            ..Default::default()
        };

        let bootstrapped = storage
            .get_peer_cursor(transport_key, BOOTSTRAP_PEER_KEY)
            .await?
            .is_some();

        if !bootstrapped {
            let snapshot_ops = storage.export_full_snapshot_operations(*device_id).await?;
            if !snapshot_ops.is_empty() {
                let env = build_envelope(
                    *device_id,
                    device_name,
                    now_ms,
                    true,
                    snapshot_ops.clone(),
                    e2ee_enabled,
                    passphrase,
                )?;
                let body = serde_json::to_vec(&SyncPushEnvelopeRequest { envelope: env })
                    .map_err(sync_err)?;
                let push_resp = client
                    .post(format!("{base}/v1/envelopes/push"))
                    .bearer_auth(token)
                    .header("content-type", "application/json")
                    .body(body)
                    .send()
                    .await
                    .map_err(|e| reqwest_err(base, e))?;
                if !push_resp.status().is_success() {
                    let status = push_resp.status();
                    let text = push_resp.text().await.unwrap_or_default();
                    let detail = extract_server_error_text(&text);
                    return Err(DomainError::Storage(format!(
                        "error subiendo bootstrap al servidor ({status}): {detail}"
                    )));
                }
                let push_bytes = push_resp.bytes().await.map_err(|e| reqwest_err(base, e))?;
                let _parsed: SyncPushEnvelopeResponse =
                    serde_json::from_slice(&push_bytes).map_err(sync_err)?;
                report.pushed_ops = snapshot_ops.len();
                report.bootstrapped = true;
            }
            storage.mark_all_pending_outbox_sent(now_ms).await?;
            storage
                .set_peer_cursor(transport_key, BOOTSTRAP_PEER_KEY, "done", now_ms)
                .await?;
        } else {
            let pending = storage.pending_outbox_entries(2_000).await?;
            if !pending.is_empty() {
                let mut ops = Vec::with_capacity(pending.len());
                let mut op_ids = Vec::with_capacity(pending.len());
                for entry in &pending {
                    ops.push(
                        SyncOperation::from_outbox_entry(entry, *device_id).map_err(sync_err)?,
                    );
                    op_ids.push(entry.op_id);
                }
                let env = build_envelope(
                    *device_id,
                    device_name,
                    now_ms,
                    false,
                    ops,
                    e2ee_enabled,
                    passphrase,
                )?;
                let body = serde_json::to_vec(&SyncPushEnvelopeRequest { envelope: env })
                    .map_err(sync_err)?;
                let push_resp = client
                    .post(format!("{base}/v1/envelopes/push"))
                    .bearer_auth(token)
                    .header("content-type", "application/json")
                    .body(body)
                    .send()
                    .await
                    .map_err(|e| reqwest_err(base, e))?;
                if !push_resp.status().is_success() {
                    let status = push_resp.status();
                    let text = push_resp.text().await.unwrap_or_default();
                    let detail = extract_server_error_text(&text);
                    return Err(DomainError::Storage(format!(
                        "error subiendo lote al servidor ({status}): {detail}"
                    )));
                }
                let push_bytes = push_resp.bytes().await.map_err(|e| reqwest_err(base, e))?;
                let _parsed: SyncPushEnvelopeResponse =
                    serde_json::from_slice(&push_bytes).map_err(sync_err)?;
                storage.mark_outbox_sent(&op_ids, now_ms).await?;
                report.pushed_ops = op_ids.len();
            }
        }

        // Pull paginado
        let mut since_seq: i64 = storage
            .get_peer_cursor(transport_key, SEQ_PEER_KEY)
            .await?
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);

        loop {
            let pull_resp = client
                .get(format!("{base}/v1/envelopes/pull"))
                .bearer_auth(token)
                .query(&[
                    ("since_seq", since_seq.to_string()),
                    ("limit", "50".to_string()),
                    ("exclude_device", device_id.to_string()),
                ])
                .send()
                .await
                .map_err(|e| reqwest_err(base, e))?;
            if !pull_resp.status().is_success() {
                let status = pull_resp.status();
                let text = pull_resp.text().await.unwrap_or_default();
                let detail = extract_server_error_text(&text);
                return Err(DomainError::Storage(format!(
                    "error descargando lotes del servidor ({status}): {detail}"
                )));
            }

            let pull_bytes = pull_resp.bytes().await.map_err(|e| reqwest_err(base, e))?;
            let page: SyncPullEnvelopesResponse =
                serde_json::from_slice(&pull_bytes).map_err(sync_err)?;
            for item in &page.envelopes {
                let ops = item
                    .envelope
                    .extract_operations(passphrase)
                    .map_err(sync_err)?;
                let apply_res = storage.apply_remote_operations(&ops, now_ms).await?;
                report.pulled_batches += 1;
                report.applied += apply_res.applied;
                report.skipped_duplicate += apply_res.skipped_duplicate;
                report.skipped_stale += apply_res.skipped_stale;
            }

            if page.latest_seq > since_seq {
                since_seq = page.latest_seq;
                storage
                    .set_peer_cursor(transport_key, SEQ_PEER_KEY, &since_seq.to_string(), now_ms)
                    .await?;
            }

            if !page.has_more {
                break;
            }
        }

        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_local_lan_and_tailscale_hosts() {
        assert!(is_local_or_tailscale_host("http://100.64.0.10:8787"));
        assert!(is_local_or_tailscale_host(
            "http://server.tail1234.ts.net:8787"
        ));
        assert!(is_local_or_tailscale_host("http://homeserver:8787"));
        assert!(is_local_or_tailscale_host("http://192.168.1.10:8787"));
        assert!(is_local_or_tailscale_host("http://[::1]:8787"));
        assert!(is_local_or_tailscale_host("http://172.20.0.10:8787"));
        assert!(!is_local_or_tailscale_host("https://sync.example.com"));
        assert!(!is_local_or_tailscale_host("https://172.32.0.1:8787"));
    }

    #[test]
    fn extracts_json_error_field_or_falls_back_to_raw() {
        assert_eq!(
            extract_server_error_text(r#"{"error":"Secreto de emparejamiento incorrecto"}"#),
            "Secreto de emparejamiento incorrecto"
        );
        assert_eq!(extract_server_error_text("  bad gateway  "), "bad gateway");
    }
}
