//! Cifrado E2EE opcional para lotes de sincronización (`Argon2id` + `HKDF-SHA256` + `XChaCha20-Poly1305`).

use std::sync::{Mutex, OnceLock};

use argon2::{Algorithm, Argon2, Params, Version};
use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use chacha20poly1305::aead::{rand_core::RngCore, Aead, KeyInit, OsRng};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use hkdf::Hkdf;
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::{LiveSessionDetails, LiveSessionDetailsPayload, SyncBatchPayload, SyncOperation};

pub const DEFAULT_ARGON2_M_KIB: u32 = 19_456;
pub const DEFAULT_ARGON2_T_COST: u32 = 2;
pub const DEFAULT_ARGON2_P_COST: u32 = 1;

const KEY_CACHE_CAPACITY: usize = 64;
const HKDF_INFO_SYNC_BATCH: &[u8] = b"pomodorum-sync-batch-v1";
const HKDF_INFO_LIVE_DETAILS: &[u8] = b"pomodorum-live-details-v1";

/// Errores del protocolo y cifrado E2EE de sincronización.
#[derive(Debug, Error)]
pub enum SyncProtocolError {
    #[error("error serializando lote de sincronización: {0}")]
    Serialization(String),
    #[error("error cifrando lote de sincronización")]
    Encryption,
    #[error("error descifrando lote de sincronización")]
    Decryption,
    #[error("se requiere una frase de paso E2EE para descifrar este lote")]
    MissingPassphrase,
    #[error("frase de paso E2EE vacía o inválida")]
    InvalidPassphrase,
    #[error("versión de protocolo no soportada: {0}")]
    UnsupportedVersion(u16),
    #[error("payload de sincronización corrupto o inválido: {0}")]
    InvalidPayload(String),
}

#[derive(Default)]
struct KeyCache {
    entries: Vec<([u8; 32], [u8; 32])>,
    hits: u64,
    misses: u64,
}

impl KeyCache {
    fn get(&mut self, id: &[u8; 32]) -> Option<[u8; 32]> {
        let Some(pos) = self.entries.iter().position(|(k, _)| k == id) else {
            self.misses = self.misses.saturating_add(1);
            return None;
        };
        let entry = self.entries.remove(pos);
        let key = entry.1;
        self.entries.push(entry);
        self.hits = self.hits.saturating_add(1);
        Some(key)
    }

    fn insert(&mut self, id: [u8; 32], key: [u8; 32]) {
        if let Some(pos) = self.entries.iter().position(|(k, _)| k == &id) {
            self.entries.remove(pos);
        } else if self.entries.len() >= KEY_CACHE_CAPACITY {
            self.entries.remove(0);
        }
        self.entries.push((id, key));
    }
}

static ARGON2_KEY_CACHE: OnceLock<Mutex<KeyCache>> = OnceLock::new();
static SESSION_ROOT_SALT: OnceLock<[u8; 16]> = OnceLock::new();

fn session_root_salt() -> [u8; 16] {
    *SESSION_ROOT_SALT.get_or_init(|| {
        let mut salt = [0_u8; 16];
        OsRng.fill_bytes(&mut salt);
        salt
    })
}

fn cache_digest(passphrase: &str, salt: &[u8], m_kib: u32, t_cost: u32, p_cost: u32) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"pomodorum-argon2-cache-v1");
    hasher.update((passphrase.len() as u64).to_le_bytes());
    hasher.update(passphrase.as_bytes());
    hasher.update((salt.len() as u64).to_le_bytes());
    hasher.update(salt);
    hasher.update(m_kib.to_le_bytes());
    hasher.update(t_cost.to_le_bytes());
    hasher.update(p_cost.to_le_bytes());
    hasher.finalize().into()
}

fn derive_key(
    passphrase: &str,
    salt: &[u8],
    m_kib: u32,
    t_cost: u32,
    p_cost: u32,
) -> Result<[u8; 32], SyncProtocolError> {
    let cache = ARGON2_KEY_CACHE.get_or_init(|| Mutex::new(KeyCache::default()));
    derive_key_with_cache(cache, passphrase, salt, m_kib, t_cost, p_cost)
}

fn derive_key_with_cache(
    cache_lock: &Mutex<KeyCache>,
    passphrase: &str,
    salt: &[u8],
    m_kib: u32,
    t_cost: u32,
    p_cost: u32,
) -> Result<[u8; 32], SyncProtocolError> {
    if passphrase.is_empty() {
        return Err(SyncProtocolError::InvalidPassphrase);
    }

    let cache_id = cache_digest(passphrase, salt, m_kib, t_cost, p_cost);
    {
        let mut cache = cache_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(cached) = cache.get(&cache_id) {
            return Ok(cached);
        }
    }

    let params = Params::new(m_kib, t_cost, p_cost, Some(32))
        .map_err(|e| SyncProtocolError::InvalidPayload(e.to_string()))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = [0_u8; 32];
    argon2
        .hash_password_into(passphrase.as_bytes(), salt, &mut key)
        .map_err(|_| SyncProtocolError::InvalidPassphrase)?;

    {
        let mut cache = cache_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        cache.insert(cache_id, key);
    }

    Ok(key)
}

fn derive_hkdf_key(
    root_key: &[u8; 32],
    hkdf_salt: &[u8],
    info: &[u8],
) -> Result<[u8; 32], SyncProtocolError> {
    let hk = Hkdf::<Sha256>::new(Some(hkdf_salt), root_key);
    let mut okm = [0_u8; 32];
    hk.expand(info, &mut okm)
        .map_err(|_| SyncProtocolError::Encryption)?;
    Ok(okm)
}

struct EncryptedBlob {
    salt_b64: String,
    hkdf_salt_b64: String,
    nonce_b64: String,
    ciphertext_b64: String,
}

fn encrypt_with_session_hkdf(
    plaintext: &[u8],
    passphrase: &str,
    hkdf_info: &[u8],
) -> Result<EncryptedBlob, SyncProtocolError> {
    let root_salt = session_root_salt();
    let root_key = derive_key(
        passphrase,
        &root_salt,
        DEFAULT_ARGON2_M_KIB,
        DEFAULT_ARGON2_T_COST,
        DEFAULT_ARGON2_P_COST,
    )?;

    let mut hkdf_salt = [0_u8; 16];
    let mut nonce_bytes = [0_u8; 24];
    OsRng.fill_bytes(&mut hkdf_salt);
    OsRng.fill_bytes(&mut nonce_bytes);

    let msg_key = derive_hkdf_key(&root_key, &hkdf_salt, hkdf_info)?;
    let cipher = XChaCha20Poly1305::new(Key::from_slice(&msg_key));
    let nonce = XNonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(nonce, plaintext)
        .map_err(|_| SyncProtocolError::Encryption)?;

    Ok(EncryptedBlob {
        salt_b64: STANDARD.encode(root_salt),
        hkdf_salt_b64: STANDARD.encode(hkdf_salt),
        nonce_b64: STANDARD.encode(nonce_bytes),
        ciphertext_b64: STANDARD.encode(ciphertext),
    })
}

#[allow(clippy::too_many_arguments)]
fn decrypt_with_optional_hkdf(
    salt_b64: &str,
    hkdf_salt_b64: Option<&str>,
    nonce_b64: &str,
    ciphertext_b64: &str,
    argon2_m_kib: u32,
    argon2_t_cost: u32,
    argon2_p_cost: u32,
    passphrase: Option<&str>,
    hkdf_info: &[u8],
) -> Result<Vec<u8>, SyncProtocolError> {
    let pass = passphrase
        .filter(|p| !p.is_empty())
        .ok_or(SyncProtocolError::MissingPassphrase)?;

    let salt = STANDARD
        .decode(salt_b64)
        .map_err(|e| SyncProtocolError::InvalidPayload(format!("salt base64: {e}")))?;
    let nonce_bytes = STANDARD
        .decode(nonce_b64)
        .map_err(|e| SyncProtocolError::InvalidPayload(format!("nonce base64: {e}")))?;
    if nonce_bytes.len() != 24 {
        return Err(SyncProtocolError::InvalidPayload(
            "nonce XChaCha20 debe medir 24 bytes".to_string(),
        ));
    }
    let ciphertext = STANDARD
        .decode(ciphertext_b64)
        .map_err(|e| SyncProtocolError::InvalidPayload(format!("ciphertext base64: {e}")))?;

    let root_key = derive_key(pass, &salt, argon2_m_kib, argon2_t_cost, argon2_p_cost)?;
    let key_bytes = match hkdf_salt_b64 {
        Some(hkdf_b64) => {
            let hkdf_salt = STANDARD
                .decode(hkdf_b64)
                .map_err(|e| SyncProtocolError::InvalidPayload(format!("hkdf_salt base64: {e}")))?;
            if hkdf_salt.is_empty() {
                return Err(SyncProtocolError::InvalidPayload(
                    "hkdf_salt vacío".to_string(),
                ));
            }
            derive_hkdf_key(&root_key, &hkdf_salt, hkdf_info)?
        }
        None => root_key,
    };

    let cipher = XChaCha20Poly1305::new(Key::from_slice(&key_bytes));
    let nonce = XNonce::from_slice(&nonce_bytes);
    cipher
        .decrypt(nonce, ciphertext.as_slice())
        .map_err(|_| SyncProtocolError::Decryption)
}

/// Cifra un lote de operaciones usando `Argon2id` (clave raíz cacheada) + `HKDF-SHA256` + `XChaCha20-Poly1305`.
pub fn encrypt_operations(
    ops: &[SyncOperation],
    passphrase: &str,
) -> Result<SyncBatchPayload, SyncProtocolError> {
    let plaintext =
        serde_json::to_vec(ops).map_err(|e| SyncProtocolError::Serialization(e.to_string()))?;
    let blob = encrypt_with_session_hkdf(&plaintext, passphrase, HKDF_INFO_SYNC_BATCH)?;

    Ok(SyncBatchPayload::EncryptedXChaCha20 {
        salt_b64: blob.salt_b64,
        hkdf_salt_b64: Some(blob.hkdf_salt_b64),
        nonce_b64: blob.nonce_b64,
        ciphertext_b64: blob.ciphertext_b64,
        argon2_m_kib: DEFAULT_ARGON2_M_KIB,
        argon2_t_cost: DEFAULT_ARGON2_T_COST,
        argon2_p_cost: DEFAULT_ARGON2_P_COST,
    })
}

/// Descifra (o extrae en claro) las operaciones de un `SyncBatchPayload`.
pub fn decrypt_operations(
    payload: &SyncBatchPayload,
    passphrase: Option<&str>,
) -> Result<Vec<SyncOperation>, SyncProtocolError> {
    match payload {
        SyncBatchPayload::Plaintext { operations } => Ok(operations.clone()),
        SyncBatchPayload::EncryptedXChaCha20 {
            salt_b64,
            hkdf_salt_b64,
            nonce_b64,
            ciphertext_b64,
            argon2_m_kib,
            argon2_t_cost,
            argon2_p_cost,
        } => {
            let plaintext = decrypt_with_optional_hkdf(
                salt_b64,
                hkdf_salt_b64.as_deref(),
                nonce_b64,
                ciphertext_b64,
                *argon2_m_kib,
                *argon2_t_cost,
                *argon2_p_cost,
                passphrase,
                HKDF_INFO_SYNC_BATCH,
            )?;

            serde_json::from_slice(&plaintext)
                .map_err(|e| SyncProtocolError::InvalidPayload(format!("json descifrado: {e}")))
        }
    }
}

/// Cifra los detalles sensibles de una sesión en vivo (`Argon2id` + `HKDF-SHA256` + `XChaCha20-Poly1305`).
pub fn encrypt_live_details(
    details: &LiveSessionDetails,
    passphrase: &str,
) -> Result<LiveSessionDetailsPayload, SyncProtocolError> {
    let plaintext =
        serde_json::to_vec(details).map_err(|e| SyncProtocolError::Serialization(e.to_string()))?;
    let blob = encrypt_with_session_hkdf(&plaintext, passphrase, HKDF_INFO_LIVE_DETAILS)?;

    Ok(LiveSessionDetailsPayload::EncryptedXChaCha20 {
        salt_b64: blob.salt_b64,
        hkdf_salt_b64: Some(blob.hkdf_salt_b64),
        nonce_b64: blob.nonce_b64,
        ciphertext_b64: blob.ciphertext_b64,
        argon2_m_kib: DEFAULT_ARGON2_M_KIB,
        argon2_t_cost: DEFAULT_ARGON2_T_COST,
        argon2_p_cost: DEFAULT_ARGON2_P_COST,
    })
}

/// Descifra (o extrae en claro) los detalles de una sesión en vivo.
pub fn decrypt_live_details(
    payload: &LiveSessionDetailsPayload,
    passphrase: Option<&str>,
) -> Result<LiveSessionDetails, SyncProtocolError> {
    match payload {
        LiveSessionDetailsPayload::Plaintext { details } => Ok(details.clone()),
        LiveSessionDetailsPayload::EncryptedXChaCha20 {
            salt_b64,
            hkdf_salt_b64,
            nonce_b64,
            ciphertext_b64,
            argon2_m_kib,
            argon2_t_cost,
            argon2_p_cost,
        } => {
            let plaintext = decrypt_with_optional_hkdf(
                salt_b64,
                hkdf_salt_b64.as_deref(),
                nonce_b64,
                ciphertext_b64,
                *argon2_m_kib,
                *argon2_t_cost,
                *argon2_p_cost,
                passphrase,
                HKDF_INFO_LIVE_DETAILS,
            )?;

            serde_json::from_slice(&plaintext)
                .map_err(|e| SyncProtocolError::InvalidPayload(format!("json descifrado: {e}")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SyncEntityType, SyncOpKind};
    use uuid::Uuid;

    fn stats(cache: &Mutex<KeyCache>) -> (usize, u64, u64) {
        let guard = cache.lock().unwrap_or_else(|p| p.into_inner());
        (guard.entries.len(), guard.hits, guard.misses)
    }

    #[test]
    fn live_details_e2ee_roundtrip_and_guards() {
        let details = LiveSessionDetails {
            intention: "Proyecto confidencial".to_string(),
            category_id: Some(Uuid::now_v7()),
            task_id: Some(Uuid::now_v7()),
        };

        let encrypted = encrypt_live_details(&details, "clave-segura-123").unwrap();
        let json = serde_json::to_string(&encrypted).unwrap();
        assert!(!json.contains("Proyecto confidencial"));
        assert!(json.contains("hkdf_salt_b64"));

        assert!(matches!(
            decrypt_live_details(&encrypted, None),
            Err(SyncProtocolError::MissingPassphrase)
        ));
        assert!(matches!(
            decrypt_live_details(&encrypted, Some("otra-clave")),
            Err(SyncProtocolError::Decryption)
        ));

        let decoded = decrypt_live_details(&encrypted, Some("clave-segura-123")).unwrap();
        assert_eq!(decoded, details);
    }

    #[test]
    fn argon2_cache_hits_misses_and_isolation() {
        let local_cache = Mutex::new(KeyCache::default());
        let salt_a = b"salt-isolation-a";
        let salt_b = b"salt-isolation-b";

        let k1 = derive_key_with_cache(&local_cache, "pass-cache-1", salt_a, 1024, 1, 1).unwrap();
        assert_eq!(stats(&local_cache), (1, 0, 1));

        // Misma passphrase + salt + params -> cache hit
        let k1_again =
            derive_key_with_cache(&local_cache, "pass-cache-1", salt_a, 1024, 1, 1).unwrap();
        assert_eq!(k1, k1_again);
        assert_eq!(stats(&local_cache), (1, 1, 1));

        // Distinta passphrase -> miss y clave distinta
        let k2 = derive_key_with_cache(&local_cache, "pass-cache-2", salt_a, 1024, 1, 1).unwrap();
        assert_ne!(k1, k2);
        assert_eq!(stats(&local_cache), (2, 1, 2));

        // Distinto salt -> miss y clave distinta
        let k3 = derive_key_with_cache(&local_cache, "pass-cache-1", salt_b, 1024, 1, 1).unwrap();
        assert_ne!(k1, k3);
        assert_eq!(stats(&local_cache), (3, 1, 3));

        // Distintos params -> miss y clave distinta
        let k4 = derive_key_with_cache(&local_cache, "pass-cache-1", salt_a, 2048, 1, 1).unwrap();
        assert_ne!(k1, k4);
        assert_eq!(stats(&local_cache), (4, 1, 4));
    }

    #[test]
    fn key_cache_evicts_lru_when_full() {
        let mut cache = KeyCache::default();
        for i in 0..KEY_CACHE_CAPACITY {
            let mut id = [0_u8; 32];
            id[0] = i as u8;
            cache.insert(id, [i as u8; 32]);
        }
        assert_eq!(cache.entries.len(), KEY_CACHE_CAPACITY);

        // Tocar la entrada 0 para que pase a ser MRU; la entrada 1 pasa a ser LRU.
        let id0 = [0_u8; 32];
        assert_eq!(cache.get(&id0), Some([0_u8; 32]));

        let mut id_new = [0_u8; 32];
        id_new[0] = 200;
        cache.insert(id_new, [200_u8; 32]);

        assert_eq!(cache.entries.len(), KEY_CACHE_CAPACITY);
        assert!(cache.get(&id0).is_some());
        let mut id1 = [0_u8; 32];
        id1[0] = 1;
        assert!(cache.get(&id1).is_none());
    }

    #[test]
    fn legacy_payloads_without_hkdf_salt_remain_decryptable() {
        let pass = "legacy-compat-pass";
        let salt = [7_u8; 16];
        let nonce_bytes = [9_u8; 24];
        let legacy_key = derive_key(
            pass,
            &salt,
            DEFAULT_ARGON2_M_KIB,
            DEFAULT_ARGON2_T_COST,
            DEFAULT_ARGON2_P_COST,
        )
        .unwrap();
        let cipher = XChaCha20Poly1305::new(Key::from_slice(&legacy_key));
        let nonce = XNonce::from_slice(&nonce_bytes);

        // 1. Legacy SyncBatchPayload (sin campo hkdf_salt_b64 en JSON)
        let ops = vec![SyncOperation {
            op_id: Uuid::now_v7(),
            device_id: Uuid::now_v7(),
            seq: 42,
            entity_type: SyncEntityType::Session,
            entity_id: Uuid::now_v7().to_string(),
            op_kind: SyncOpKind::Upsert,
            payload_json: r#"{"intention":"Legacy batch"}"#.to_string(),
            updated_at_ms: 1_734_260_000_000,
        }];
        let ops_ct = cipher
            .encrypt(nonce, serde_json::to_vec(&ops).unwrap().as_slice())
            .unwrap();
        let legacy_batch_json = serde_json::json!({
            "encoding": "xchacha20_poly1305_argon2id",
            "salt_b64": STANDARD.encode(salt),
            "nonce_b64": STANDARD.encode(nonce_bytes),
            "ciphertext_b64": STANDARD.encode(&ops_ct),
            "argon2_m_kib": DEFAULT_ARGON2_M_KIB,
            "argon2_t_cost": DEFAULT_ARGON2_T_COST,
            "argon2_p_cost": DEFAULT_ARGON2_P_COST,
        });
        let legacy_batch: SyncBatchPayload = serde_json::from_value(legacy_batch_json).unwrap();
        let decoded_ops = decrypt_operations(&legacy_batch, Some(pass)).unwrap();
        assert_eq!(decoded_ops, ops);

        // 2. Legacy LiveSessionDetailsPayload (sin campo hkdf_salt_b64 en JSON)
        let details = LiveSessionDetails {
            intention: "Legacy live".to_string(),
            category_id: None,
            task_id: None,
        };
        let details_ct = cipher
            .encrypt(nonce, serde_json::to_vec(&details).unwrap().as_slice())
            .unwrap();
        let legacy_live_json = serde_json::json!({
            "encryption": "encrypted_x_cha_cha20",
            "salt_b64": STANDARD.encode(salt),
            "nonce_b64": STANDARD.encode(nonce_bytes),
            "ciphertext_b64": STANDARD.encode(&details_ct),
        });
        let legacy_live: LiveSessionDetailsPayload =
            serde_json::from_value(legacy_live_json).unwrap();
        let decoded_details = decrypt_live_details(&legacy_live, Some(pass)).unwrap();
        assert_eq!(decoded_details, details);
    }

    #[test]
    fn concurrent_encrypt_decrypt_burst_is_thread_safe() {
        let handles: Vec<_> = (0..8)
            .map(|idx| {
                std::thread::spawn(move || {
                    let pass = format!("concurrent-pass-{}", idx % 2);
                    for iter in 0..5 {
                        let details = LiveSessionDetails {
                            intention: format!("Task {idx}-{iter}"),
                            category_id: None,
                            task_id: None,
                        };
                        let enc = encrypt_live_details(&details, &pass).unwrap();
                        let dec = decrypt_live_details(&enc, Some(&pass)).unwrap();
                        assert_eq!(dec, details);
                    }
                })
            })
            .collect();

        for h in handles {
            h.join().unwrap();
        }
    }
}
