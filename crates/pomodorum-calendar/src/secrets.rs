//! Almacén seguro de credenciales de calendario fuera de SQLite y del outbox.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use pomodorum_domain::{DomainError, SecretStore};

/// Almacén de secretos en memoria para pruebas y vista previa.
#[derive(Debug, Default)]
pub struct InMemorySecretStore {
    entries: Mutex<HashMap<String, String>>,
}

impl InMemorySecretStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SecretStore for InMemorySecretStore {
    fn set_secret(&self, key: &str, value: &str) -> Result<(), DomainError> {
        let mut guard = self
            .entries
            .lock()
            .map_err(|e| DomainError::Storage(format!("secret lock error: {e}")))?;
        guard.insert(key.to_string(), value.to_string());
        Ok(())
    }

    fn get_secret(&self, key: &str) -> Result<Option<String>, DomainError> {
        let guard = self
            .entries
            .lock()
            .map_err(|e| DomainError::Storage(format!("secret lock error: {e}")))?;
        Ok(guard.get(key).cloned())
    }

    fn delete_secret(&self, key: &str) -> Result<(), DomainError> {
        let mut guard = self
            .entries
            .lock()
            .map_err(|e| DomainError::Storage(format!("secret lock error: {e}")))?;
        guard.remove(key);
        Ok(())
    }
}

/// Almacén local de secretos en archivo JSON aislado (con permisos `0600` en Unix).
#[derive(Debug)]
pub struct LocalFileSecretStore {
    path: PathBuf,
    lock: Mutex<()>,
}

impl LocalFileSecretStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            lock: Mutex::new(()),
        }
    }

    fn read_map(&self) -> Result<HashMap<String, String>, DomainError> {
        if !self.path.exists() {
            return Ok(HashMap::new());
        }
        let raw = fs::read_to_string(&self.path)
            .map_err(|e| DomainError::Storage(format!("error leyendo secretos: {e}")))?;
        if raw.trim().is_empty() {
            return Ok(HashMap::new());
        }
        serde_json::from_str(&raw)
            .map_err(|e| DomainError::Storage(format!("error parseando secretos: {e}")))
    }

    fn write_map(&self, map: &HashMap<String, String>) -> Result<(), DomainError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| DomainError::Storage(format!("error creando directorio: {e}")))?;
        }
        let body = serde_json::to_string_pretty(map)
            .map_err(|e| DomainError::Storage(format!("error serializando secretos: {e}")))?;
        fs::write(&self.path, body)
            .map_err(|e| DomainError::Storage(format!("error guardando secretos: {e}")))?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let perms = fs::Permissions::from_mode(0o600);
            let _ = fs::set_permissions(&self.path, perms);
        }
        Ok(())
    }
}

impl SecretStore for LocalFileSecretStore {
    fn set_secret(&self, key: &str, value: &str) -> Result<(), DomainError> {
        let _guard = self
            .lock
            .lock()
            .map_err(|e| DomainError::Storage(format!("secret lock error: {e}")))?;
        let mut map = self.read_map()?;
        map.insert(key.to_string(), value.to_string());
        self.write_map(&map)
    }

    fn get_secret(&self, key: &str) -> Result<Option<String>, DomainError> {
        let _guard = self
            .lock
            .lock()
            .map_err(|e| DomainError::Storage(format!("secret lock error: {e}")))?;
        let map = self.read_map()?;
        Ok(map.get(key).cloned())
    }

    fn delete_secret(&self, key: &str) -> Result<(), DomainError> {
        let _guard = self
            .lock
            .lock()
            .map_err(|e| DomainError::Storage(format!("secret lock error: {e}")))?;
        let mut map = self.read_map()?;
        if map.remove(key).is_some() {
            self.write_map(&map)?;
        }
        Ok(())
    }
}
