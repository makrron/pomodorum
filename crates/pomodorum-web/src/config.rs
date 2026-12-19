//! Configuración cargada desde variables de entorno para `pomodorum-web`.

use std::path::PathBuf;

/// Parámetros de arranque y despliegue de `pomodorum-web`.
#[derive(Clone, Debug)]
pub struct WebConfig {
    pub bind_addr: String,
    pub data_dir: PathBuf,
    pub dist_dir: PathBuf,
    pub sync_server_url: Option<String>,
    pub sync_pairing_secret: Option<String>,
    pub e2ee_passphrase: Option<String>,
    pub device_name: String,
    pub releases_url: String,
    pub extension_url: String,
    pub mcp_bridge_token: Option<String>,
    pub mcp_public_url: Option<String>,
}

fn non_empty_env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

impl WebConfig {
    /// Carga la configuración desde variables de entorno con valores por defecto seguros.
    pub fn from_env() -> Self {
        let bind_addr =
            non_empty_env("WEB_BIND_ADDR").unwrap_or_else(|| "0.0.0.0:8788".to_string());
        let data_dir =
            PathBuf::from(non_empty_env("WEB_DATA_DIR").unwrap_or_else(|| "/data/web".to_string()));
        let dist_dir =
            PathBuf::from(non_empty_env("WEB_DIST_DIR").unwrap_or_else(|| "/app/dist".to_string()));
        let sync_server_url = non_empty_env("WEB_SYNC_SERVER_URL");
        let sync_pairing_secret = non_empty_env("WEB_SYNC_PAIRING_SECRET")
            .or_else(|| non_empty_env("SYNC_PAIRING_SECRET"));
        let e2ee_passphrase = non_empty_env("WEB_E2EE_PASSPHRASE");
        let device_name =
            non_empty_env("WEB_DEVICE_NAME").unwrap_or_else(|| "Pomodorum Web".to_string());
        let releases_url = non_empty_env("WEB_RELEASES_URL")
            .unwrap_or_else(|| "https://github.com/makrron/pomodorum/releases".to_string());
        let extension_url = non_empty_env("WEB_EXTENSION_URL")
            .unwrap_or_else(|| "https://github.com/makrron/pomodorum/releases".to_string());
        let mcp_bridge_token =
            non_empty_env("POMODORUM_MCP_BRIDGE_TOKEN").or_else(|| non_empty_env("MCP_AUTH_TOKEN"));
        let mcp_public_url = non_empty_env("WEB_MCP_PUBLIC_URL");

        Self {
            bind_addr,
            data_dir,
            dist_dir,
            sync_server_url,
            sync_pairing_secret,
            e2ee_passphrase,
            device_name,
            releases_url,
            extension_url,
            mcp_bridge_token,
            mcp_public_url,
        }
    }
}
