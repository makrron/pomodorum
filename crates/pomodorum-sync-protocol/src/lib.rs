//! # `pomodorum-sync-protocol`
//!
//! Contratos de datos, envelopes delta y cifrado E2EE opcional compartidos entre
//! el cliente local-first (`pomodorum-storage`), el transporte por carpeta,
//! el servidor self-hosted (`pomodorum-sync-server`) y el modo P2P directo.

pub mod crypto;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
pub use crypto::{
    decrypt_live_details, decrypt_operations, encrypt_live_details, encrypt_operations,
    SyncProtocolError,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Versión actual del protocolo de sincronización.
pub const SYNC_PROTOCOL_VERSION: u16 = 1;

/// Modo de transporte elegido por el usuario.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncTransportKind {
    #[default]
    Disabled,
    Folder,
    HttpServer,
    P2p,
}

impl SyncTransportKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Folder => "folder",
            Self::HttpServer => "http_server",
            Self::P2p => "p2p",
        }
    }

    pub fn from_str_name(raw: &str) -> Option<Self> {
        match raw.trim() {
            "disabled" => Some(Self::Disabled),
            "folder" => Some(Self::Folder),
            "http_server" => Some(Self::HttpServer),
            "p2p" => Some(Self::P2p),
            _ => None,
        }
    }
}

/// Entidad sincronizable registrada en `sync_outbox`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncEntityType {
    Category,
    Session,
    SessionEvent,
    Reflection,
    BlockRule,
    Preferences,
    Task,
    Webhook,
    AgendaItem,
    AgendaEvent,
    PlanTemplate,
    PlanImport,
    CalendarAccount,
    SessionCalendarExport,
}

impl SyncEntityType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Category => "category",
            Self::Session => "session",
            Self::SessionEvent => "session_event",
            Self::Reflection => "reflection",
            Self::BlockRule => "block_rule",
            Self::Preferences => "preferences",
            Self::Task => "task",
            Self::Webhook => "webhook",
            Self::AgendaItem => "agenda_item",
            Self::AgendaEvent => "agenda_event",
            Self::PlanTemplate => "plan_template",
            Self::PlanImport => "plan_import",
            Self::CalendarAccount => "calendar_account",
            Self::SessionCalendarExport => "session_calendar_export",
        }
    }

    pub fn from_str_name(raw: &str) -> Option<Self> {
        match raw.trim() {
            "category" => Some(Self::Category),
            "session" => Some(Self::Session),
            "session_event" => Some(Self::SessionEvent),
            "reflection" => Some(Self::Reflection),
            "block_rule" => Some(Self::BlockRule),
            "preferences" => Some(Self::Preferences),
            "task" => Some(Self::Task),
            "webhook" => Some(Self::Webhook),
            "agenda_item" => Some(Self::AgendaItem),
            "agenda_event" => Some(Self::AgendaEvent),
            "plan_template" => Some(Self::PlanTemplate),
            "plan_import" => Some(Self::PlanImport),
            "calendar_account" => Some(Self::CalendarAccount),
            "session_calendar_export" => Some(Self::SessionCalendarExport),
            _ => None,
        }
    }
}

/// Filtra operaciones sensibles cuando E2EE está desactivado (`!e2ee_enabled`).
///
/// Omite `CalendarAccount` con `username` no vacío o `endpoint_url` con `@` o `?`
/// para evitar exponer credenciales o tokens embebidos en URLs en texto plano,
/// así como los `SessionCalendarExport` asociados a esas cuentas omitidas para
/// preservar la integridad referencial en SQLite.
pub fn filter_plaintext_operations(
    ops: Vec<SyncOperation>,
    e2ee_enabled: bool,
) -> Vec<SyncOperation> {
    if e2ee_enabled {
        return ops;
    }
    let mut omitted_account_ids = std::collections::HashSet::new();
    let mut kept = Vec::with_capacity(ops.len());
    for op in ops {
        if op.entity_type == SyncEntityType::CalendarAccount && op.op_kind != SyncOpKind::Delete {
            let is_sensitive = serde_json::from_str::<serde_json::Value>(&op.payload_json)
                .map(|val| {
                    let has_username = val
                        .get("username")
                        .and_then(|v| v.as_str())
                        .is_some_and(|s| !s.trim().is_empty());
                    let has_sensitive_url = val
                        .get("endpoint_url")
                        .and_then(|v| v.as_str())
                        .is_some_and(|u| u.contains('@') || u.contains('?'));
                    has_username || has_sensitive_url
                })
                .unwrap_or(true);
            if is_sensitive {
                omitted_account_ids.insert(op.entity_id.clone());
                continue;
            }
        }
        kept.push(op);
    }

    if omitted_account_ids.is_empty() {
        return kept;
    }

    kept.into_iter()
        .filter(|op| {
            if op.entity_type != SyncEntityType::SessionCalendarExport {
                return true;
            }
            let Some((_, aid)) = op.entity_id.split_once(':') else {
                return true;
            };
            !omitted_account_ids.contains(aid)
        })
        .collect()
}

/// Tipo de operación delta.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncOpKind {
    Upsert,
    Delete,
}

impl SyncOpKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Upsert => "upsert",
            Self::Delete => "delete",
        }
    }

    pub fn from_str_name(raw: &str) -> Option<Self> {
        match raw.trim() {
            "upsert" => Some(Self::Upsert),
            "delete" => Some(Self::Delete),
            _ => None,
        }
    }
}

/// Registro local en `sync_outbox` pendiente de envío.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutboxEntry {
    pub seq: i64,
    pub op_id: Uuid,
    pub entity_type: String,
    pub entity_id: String,
    pub op_kind: String,
    pub payload_json: String,
    pub created_at_ms: i64,
}

/// Operación delta normalizada dentro de un `SyncEnvelope`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncOperation {
    pub op_id: Uuid,
    pub device_id: Uuid,
    pub seq: i64,
    pub entity_type: SyncEntityType,
    pub entity_id: String,
    pub op_kind: SyncOpKind,
    pub payload_json: String,
    pub updated_at_ms: i64,
}

impl SyncOperation {
    /// Convierte una entrada local de `sync_outbox` en `SyncOperation`.
    pub fn from_outbox_entry(
        entry: &OutboxEntry,
        device_id: Uuid,
    ) -> Result<Self, SyncProtocolError> {
        let entity_type = SyncEntityType::from_str_name(&entry.entity_type).ok_or_else(|| {
            SyncProtocolError::InvalidPayload(format!(
                "entity_type desconocido: {}",
                entry.entity_type
            ))
        })?;
        let op_kind = SyncOpKind::from_str_name(&entry.op_kind).ok_or_else(|| {
            SyncProtocolError::InvalidPayload(format!("op_kind desconocido: {}", entry.op_kind))
        })?;
        Ok(Self {
            op_id: entry.op_id,
            device_id,
            seq: entry.seq,
            entity_type,
            entity_id: entry.entity_id.clone(),
            op_kind,
            payload_json: entry.payload_json.clone(),
            updated_at_ms: entry.created_at_ms,
        })
    }
}

/// Carga de operaciones (en claro o cifrada E2EE con `XChaCha20-Poly1305`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "encoding", rename_all = "snake_case")]
pub enum SyncBatchPayload {
    Plaintext {
        operations: Vec<SyncOperation>,
    },
    #[serde(rename = "xchacha20_poly1305_argon2id")]
    EncryptedXChaCha20 {
        salt_b64: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hkdf_salt_b64: Option<String>,
        nonce_b64: String,
        ciphertext_b64: String,
        argon2_m_kib: u32,
        argon2_t_cost: u32,
        argon2_p_cost: u32,
    },
}

/// Lote auto-contenido e inmutable intercambiable entre los 3 transportes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncEnvelope {
    pub protocol_version: u16,
    pub batch_id: Uuid,
    pub device_id: Uuid,
    pub device_name: String,
    pub created_at_ms: i64,
    pub min_seq: i64,
    pub max_seq: i64,
    pub is_checkpoint: bool,
    pub payload: SyncBatchPayload,
}

impl SyncEnvelope {
    pub fn new_plaintext(
        batch_id: Uuid,
        device_id: Uuid,
        device_name: impl Into<String>,
        created_at_ms: i64,
        is_checkpoint: bool,
        operations: Vec<SyncOperation>,
    ) -> Self {
        let min_seq = operations.iter().map(|o| o.seq).min().unwrap_or(0);
        let max_seq = operations.iter().map(|o| o.seq).max().unwrap_or(0);
        Self {
            protocol_version: SYNC_PROTOCOL_VERSION,
            batch_id,
            device_id,
            device_name: device_name.into(),
            created_at_ms,
            min_seq,
            max_seq,
            is_checkpoint,
            payload: SyncBatchPayload::Plaintext { operations },
        }
    }

    pub fn new_encrypted(
        batch_id: Uuid,
        device_id: Uuid,
        device_name: impl Into<String>,
        created_at_ms: i64,
        is_checkpoint: bool,
        operations: &[SyncOperation],
        passphrase: &str,
    ) -> Result<Self, SyncProtocolError> {
        let min_seq = operations.iter().map(|o| o.seq).min().unwrap_or(0);
        let max_seq = operations.iter().map(|o| o.seq).max().unwrap_or(0);
        let payload = encrypt_operations(operations, passphrase)?;
        Ok(Self {
            protocol_version: SYNC_PROTOCOL_VERSION,
            batch_id,
            device_id,
            device_name: device_name.into(),
            created_at_ms,
            min_seq,
            max_seq,
            is_checkpoint,
            payload,
        })
    }

    pub fn extract_operations(
        &self,
        passphrase: Option<&str>,
    ) -> Result<Vec<SyncOperation>, SyncProtocolError> {
        if self.protocol_version != SYNC_PROTOCOL_VERSION {
            return Err(SyncProtocolError::UnsupportedVersion(self.protocol_version));
        }
        decrypt_operations(&self.payload, passphrase)
    }
}

/// Petición `POST /v1/sync/push` (compatibilidad v1 legacy).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncPushRequest {
    pub device_id: Uuid,
    pub operations: Vec<OutboxEntry>,
}

/// Respuesta `POST /v1/sync/push` (compatibilidad v1 legacy).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncPushResponse {
    pub accepted_op_ids: Vec<Uuid>,
    pub server_seq: i64,
}

/// Respuesta `GET /v1/sync/pull` (compatibilidad v1 legacy).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncPullResponse {
    pub server_seq: i64,
    pub has_more: bool,
    pub operations: Vec<OutboxEntry>,
}

/// Petición de emparejamiento de dispositivo (`POST /v1/pair`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairDeviceRequest {
    pub device_id: Uuid,
    pub device_name: String,
    pub pairing_secret: Option<String>,
}

/// Respuesta de emparejamiento de dispositivo (`POST /v1/pair`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairDeviceResponse {
    pub device_id: Uuid,
    pub device_token: String,
    pub server_version: String,
}

/// Información resumida de un dispositivo emparejado.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedDeviceInfo {
    pub device_id: Uuid,
    pub device_name: String,
    pub last_seen_ms: Option<i64>,
}

/// Petición `POST /v1/envelopes/push`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncPushEnvelopeRequest {
    pub envelope: SyncEnvelope,
}

/// Respuesta `POST /v1/envelopes/push`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncPushEnvelopeResponse {
    pub batch_id: Uuid,
    pub server_seq: i64,
    pub already_existed: bool,
}

/// Elemento almacenado en servidor para pull paginado.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerEnvelopeItem {
    pub server_seq: i64,
    pub envelope: SyncEnvelope,
}

/// Respuesta `GET /v1/envelopes/pull`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncPullEnvelopesResponse {
    pub latest_seq: i64,
    pub has_more: bool,
    pub envelopes: Vec<ServerEnvelopeItem>,
}

/// Código / URI compacto para emparejamiento rápido P2P (QR o copiar/pegar).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct P2pPairCode {
    pub device_id: Uuid,
    pub device_name: String,
    pub host: String,
    pub port: u16,
    pub auth_token: String,
    pub e2ee_enabled: bool,
}

impl P2pPairCode {
    const PREFIX: &'static str = "pomodorum-pair://v1/";

    pub fn encode_uri(&self) -> Result<String, SyncProtocolError> {
        let json = serde_json::to_vec(self)
            .map_err(|e| SyncProtocolError::Serialization(e.to_string()))?;
        Ok(format!("{}{}", Self::PREFIX, URL_SAFE_NO_PAD.encode(json)))
    }

    pub fn decode_uri(uri: &str) -> Result<Self, SyncProtocolError> {
        let trimmed = uri.trim();
        let encoded = trimmed.strip_prefix(Self::PREFIX).ok_or_else(|| {
            SyncProtocolError::InvalidPayload("prefijo pomodorum-pair://v1/ ausente".to_string())
        })?;
        let raw = URL_SAFE_NO_PAD
            .decode(encoded)
            .map_err(|e| SyncProtocolError::InvalidPayload(format!("base64url inválido: {e}")))?;
        serde_json::from_slice(&raw).map_err(|e| {
            SyncProtocolError::InvalidPayload(format!("JSON de pairing inválido: {e}"))
        })
    }
}

/// Respuesta `GET /v1/p2p/ping`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct P2pPingResponse {
    pub device_id: Uuid,
    pub device_name: String,
    pub protocol_version: u16,
    pub e2ee_enabled: bool,
}

/// Petición `POST /v1/p2p/exchange` para sincronización P2P bidireccional en 1 viaje.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct P2pExchangeRequest {
    pub sender_device_id: Uuid,
    pub sender_device_name: String,
    pub envelope: Option<SyncEnvelope>,
    #[serde(default)]
    pub sender_reply_host: Option<String>,
    #[serde(default)]
    pub sender_reply_port: Option<u16>,
    #[serde(default)]
    pub sender_auth_token: Option<String>,
}

/// Respuesta `POST /v1/p2p/exchange`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct P2pExchangeResponse {
    pub receiver_device_id: Uuid,
    pub receiver_device_name: String,
    pub applied_ops: usize,
    pub envelope: Option<SyncEnvelope>,
}

/// Dispositivo descubierto automáticamente en la red local vía mDNS-SD.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredLanPeer {
    pub device_id: Uuid,
    pub device_name: String,
    pub host: String,
    pub port: u16,
    pub e2ee_enabled: bool,
}

/// Tipo de descanso en sesión en vivo (`LiveSessionState`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveBreakKind {
    Short,
    Long,
}

/// Fase de la sesión activa en vivo (`docs/13-live-session-sync.md`).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveSessionPhase {
    #[default]
    Idle,
    Breathing,
    Focusing,
    Paused,
    FocusOverflow,
    OnBreak,
    BreakOverflow,
}

/// Detalles sensibles de la sesión en vivo (cifrables E2EE).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveSessionDetails {
    pub intention: String,
    pub category_id: Option<Uuid>,
    pub task_id: Option<Uuid>,
}

fn default_argon2_m() -> u32 {
    crypto::DEFAULT_ARGON2_M_KIB
}

fn default_argon2_t() -> u32 {
    crypto::DEFAULT_ARGON2_T_COST
}

fn default_argon2_p() -> u32 {
    crypto::DEFAULT_ARGON2_P_COST
}

/// Carga de detalles de sesión en vivo (en claro o cifrada E2EE híbrido).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "encryption", rename_all = "snake_case")]
pub enum LiveSessionDetailsPayload {
    Plaintext {
        details: LiveSessionDetails,
    },
    EncryptedXChaCha20 {
        salt_b64: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hkdf_salt_b64: Option<String>,
        nonce_b64: String,
        ciphertext_b64: String,
        #[serde(default = "default_argon2_m")]
        argon2_m_kib: u32,
        #[serde(default = "default_argon2_t")]
        argon2_t_cost: u32,
        #[serde(default = "default_argon2_p")]
        argon2_p_cost: u32,
    },
}

/// Estado singleton de sesión activa en vivo persistido en `pomodorum-sync-server`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveSessionState {
    pub revision: i64,
    pub session_id: Option<Uuid>,
    pub phase: LiveSessionPhase,
    pub break_kind: Option<LiveBreakKind>,
    pub planned_duration_ms: u64,
    pub remaining_at_anchor_ms: u64,
    pub overtime_at_anchor_ms: u64,
    pub paused_total_ms: u64,
    pub anchor_server_ms: i64,
    pub owner_device_id: Uuid,
    pub owner_device_name: String,
    pub updated_by_device_id: Uuid,
    pub details: Option<LiveSessionDetailsPayload>,
}

/// Petición `PUT /v1/live-session` con control de concurrencia optimista.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PutLiveSessionRequest {
    pub expected_revision: i64,
    pub session_id: Option<Uuid>,
    pub phase: LiveSessionPhase,
    pub break_kind: Option<LiveBreakKind>,
    pub planned_duration_ms: u64,
    pub remaining_at_anchor_ms: u64,
    pub overtime_at_anchor_ms: u64,
    pub paused_total_ms: u64,
    pub owner_device_id: Uuid,
    pub owner_device_name: String,
    pub details: Option<LiveSessionDetailsPayload>,
}

/// Respuesta de servidor para `GET/PUT /v1/live-session` y eventos SSE `state`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveSessionServerResponse {
    pub server_time_ms: i64,
    pub state: LiveSessionState,
}

/// Metadatos operativos (zero-knowledge) de sesión en vivo para `GET /v1/dashboard/overview`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveSessionSummary {
    pub active: bool,
    pub phase: LiveSessionPhase,
    pub owner_device_name: String,
    pub revision: i64,
    pub updated_at_server_ms: i64,
    pub encrypted: bool,
}

/// Evento SSE `data_updated` emitido tras `POST /v1/envelopes/push` para disparar pull inmediato.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveDataUpdatedEvent {
    pub latest_seq: i64,
    pub device_id: Uuid,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_ops(device_id: Uuid) -> Vec<SyncOperation> {
        vec![SyncOperation {
            op_id: Uuid::now_v7(),
            device_id,
            seq: 1,
            entity_type: SyncEntityType::Session,
            entity_id: Uuid::now_v7().to_string(),
            op_kind: SyncOpKind::Upsert,
            payload_json: r#"{"intention":"Deep Rust E2EE"}"#.to_string(),
            updated_at_ms: 1_734_260_000_000,
        }]
    }

    #[test]
    fn plaintext_envelope_roundtrip() {
        let dev = Uuid::now_v7();
        let ops = sample_ops(dev);
        let env = SyncEnvelope::new_plaintext(
            Uuid::now_v7(),
            dev,
            "PC Casa",
            1_734_260_000_500,
            false,
            ops.clone(),
        );
        let json = serde_json::to_string(&env).unwrap();
        let decoded: SyncEnvelope = serde_json::from_str(&json).unwrap();
        let extracted = decoded.extract_operations(None).unwrap();
        assert_eq!(extracted, ops);
    }

    #[test]
    fn encrypted_envelope_roundtrip_and_guards() {
        let dev = Uuid::now_v7();
        let ops = sample_ops(dev);
        let env = SyncEnvelope::new_encrypted(
            Uuid::now_v7(),
            dev,
            "Portátil",
            1_734_260_000_500,
            false,
            &ops,
            "frase-secreta-super-larga",
        )
        .unwrap();

        let serialized = serde_json::to_string(&env).unwrap();
        assert!(!serialized.contains("Deep Rust E2EE"));

        let missing = env.extract_operations(None);
        assert!(matches!(missing, Err(SyncProtocolError::MissingPassphrase)));

        let wrong = env.extract_operations(Some("clave-incorrecta"));
        assert!(matches!(wrong, Err(SyncProtocolError::Decryption)));

        let ok = env
            .extract_operations(Some("frase-secreta-super-larga"))
            .unwrap();
        assert_eq!(ok, ops);
    }

    #[test]
    fn p2p_pair_code_encode_decode_roundtrip() {
        let code = P2pPairCode {
            device_id: Uuid::now_v7(),
            device_name: "Pixel 9".to_string(),
            host: "192.168.10.42".to_string(),
            port: 47219,
            auth_token: "tok_abc123".to_string(),
            e2ee_enabled: true,
        };
        let uri = code.encode_uri().unwrap();
        assert!(uri.starts_with("pomodorum-pair://v1/"));
        let decoded = P2pPairCode::decode_uri(&uri).unwrap();
        assert_eq!(decoded, code);
    }

    #[test]
    fn filter_plaintext_operations_omits_sensitive_calendar_accounts() {
        let dev = Uuid::now_v7();
        let make_cal = |username: Option<&str>, url: &str| SyncOperation {
            op_id: Uuid::now_v7(),
            device_id: dev,
            seq: 1,
            entity_type: SyncEntityType::CalendarAccount,
            entity_id: Uuid::now_v7().to_string(),
            op_kind: SyncOpKind::Upsert,
            payload_json: serde_json::json!({
                "username": username,
                "endpoint_url": url,
            })
            .to_string(),
            updated_at_ms: 1_000,
        };

        let public_ics = make_cal(None, "https://calendar.example.com/public.ics");
        let with_user = make_cal(Some("alice@icloud.com"), "https://caldav.icloud.com");
        let with_token_url = make_cal(None, "https://calendar.example.com/feed.ics?token=abc");

        let filtered_plain = filter_plaintext_operations(
            vec![
                public_ics.clone(),
                with_user.clone(),
                with_token_url.clone(),
            ],
            false,
        );
        assert_eq!(filtered_plain.len(), 1);
        assert_eq!(filtered_plain[0].op_id, public_ics.op_id);

        let unfiltered_e2ee =
            filter_plaintext_operations(vec![public_ics, with_user, with_token_url], true);
        assert_eq!(unfiltered_e2ee.len(), 3);
    }
}
