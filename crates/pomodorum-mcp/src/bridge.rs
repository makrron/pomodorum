//! Puente local autenticado entre el proceso `pomodorum-mcp` (`stdio`) y la app Tauri viva.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use pomodorum_app::AppService;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use uuid::Uuid;

use crate::error::McpError;
use crate::tools::{execute_tool, is_mutating_tool};

const BRIDGE_FILENAME: &str = "mcp-bridge.json";
const BRIDGE_TIMEOUT: Duration = Duration::from_millis(400);
const BRIDGE_READ_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_ACTIVITY_ENTRIES: usize = 15;

/// Registro reciente de una invocación atendida por el puente MCP en vivo.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpActivityEntry {
    pub timestamp_ms: i64,
    pub tool_name: String,
    pub ok: bool,
    pub error: Option<String>,
    pub duration_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct BridgeDescriptor {
    port: u16,
    token: String,
    pid: u32,
}

#[derive(Serialize, Deserialize)]
struct BridgeRequest {
    token: String,
    name: String,
    arguments: Value,
}

#[derive(Serialize, Deserialize)]
struct BridgeResponse {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

/// Handle activo del puente TCP local mientras Tauri está en ejecución.
pub struct LiveBridgeHandle {
    pub port: u16,
    pub bridge_file: PathBuf,
    task_handle: tokio::task::JoinHandle<()>,
    activity: Arc<Mutex<VecDeque<McpActivityEntry>>>,
}

impl LiveBridgeHandle {
    /// Devuelve las últimas llamadas recibidas por el puente (más reciente primero).
    pub fn recent_activity(&self) -> Vec<McpActivityEntry> {
        self.activity
            .lock()
            .map(|queue| queue.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Detiene el servidor TCP y elimina el archivo `mcp-bridge.json`.
    pub fn cleanup(&self) {
        self.task_handle.abort();
        let _ = std::fs::remove_file(&self.bridge_file);
    }
}

/// Devuelve el directorio estándar de datos de Pomodorum (`POMODORUM_DATA_DIR` o `app_data_dir` de Tauri).
pub fn default_data_dir() -> PathBuf {
    if let Ok(override_dir) = std::env::var("POMODORUM_DATA_DIR") {
        let trimmed = override_dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("io.github.makrron.pomodorum");
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("io.github.makrron.pomodorum");
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            let trimmed = xdg.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed).join("io.github.makrron.pomodorum");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("io.github.makrron.pomodorum");
        }
    }

    PathBuf::from(".pomodorum-data")
}

/// Busca el binario `pomodorum-mcp` junto al ejecutable actual o en `$CARGO_HOME/bin`.
pub fn resolve_mcp_binary_path() -> Option<PathBuf> {
    let file_name = if cfg!(windows) {
        "pomodorum-mcp.exe"
    } else {
        "pomodorum-mcp"
    };

    let sibling = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join(file_name)))
        .filter(|path| path.is_file());

    let cargo_bin = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo")))
        .map(|base| base.join("bin").join(file_name))
        .filter(|path| path.is_file());

    sibling.or(cargo_bin)
}

/// Genera un fragmento JSON listo para copiar en Claude Desktop, Cursor o Antigravity.
pub fn recommended_mcp_config_json(data_dir: &Path) -> String {
    let file_name = if cfg!(windows) {
        "pomodorum-mcp.exe"
    } else {
        "pomodorum-mcp"
    };

    let binary_path = resolve_mcp_binary_path()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| file_name.to_string());

    let snippet = serde_json::json!({
        "mcpServers": {
            "pomodorum": {
                "command": binary_path,
                "args": ["--data-dir", data_dir.to_string_lossy()]
            }
        }
    });
    serde_json::to_string_pretty(&snippet).unwrap_or_default()
}

/// Arranca el listener TCP en `127.0.0.1:0` y publica `<data_dir>/mcp-bridge.json` con token aleatorio.
pub async fn spawn_live_bridge(
    service: Arc<AppService>,
    data_dir: PathBuf,
    on_mutation: Arc<dyn Fn() + Send + Sync>,
) -> Result<LiveBridgeHandle, McpError> {
    std::fs::create_dir_all(&data_dir)?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());

    let bridge_file = data_dir.join(BRIDGE_FILENAME);
    let tmp_file = data_dir.join(format!("{BRIDGE_FILENAME}.tmp"));
    let descriptor = BridgeDescriptor {
        port,
        token: token.clone(),
        pid: std::process::id(),
    };
    let payload = serde_json::to_vec(&descriptor)
        .map_err(|err| McpError::Bridge(format!("error serializando bridge: {err}")))?;
    std::fs::write(&tmp_file, payload)?;
    set_owner_only_permissions(&tmp_file);
    std::fs::rename(&tmp_file, &bridge_file)?;
    set_owner_only_permissions(&bridge_file);

    let activity = Arc::new(Mutex::new(VecDeque::with_capacity(MAX_ACTIVITY_ENTRIES)));
    let activity_loop = Arc::clone(&activity);

    let task_handle = tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            let svc = Arc::clone(&service);
            let expected_token = token.clone();
            let cb = Arc::clone(&on_mutation);
            let act = Arc::clone(&activity_loop);
            tokio::spawn(async move {
                handle_bridge_connection(stream, svc, expected_token, cb, act).await;
            });
        }
    });

    Ok(LiveBridgeHandle {
        port,
        bridge_file,
        task_handle,
        activity,
    })
}

/// Intenta reenviar la herramienta al puente vivo de Tauri. Devuelve `None` si no está activo.
pub async fn try_call_live_bridge(
    data_dir: &Path,
    name: &str,
    arguments: &Value,
) -> Option<Result<Value, McpError>> {
    let bridge_file = data_dir.join(BRIDGE_FILENAME);
    let raw = tokio::fs::read(&bridge_file).await.ok()?;
    let descriptor: BridgeDescriptor = serde_json::from_slice(&raw).ok()?;

    let addr = format!("127.0.0.1:{}", descriptor.port);
    let connect_res = tokio::time::timeout(BRIDGE_TIMEOUT, TcpStream::connect(&addr)).await;
    let Ok(Ok(mut stream)) = connect_res else {
        return None;
    };

    let req = BridgeRequest {
        token: descriptor.token,
        name: name.to_string(),
        arguments: arguments.clone(),
    };
    let Ok(mut line) = serde_json::to_string(&req) else {
        return Some(Err(McpError::Bridge(
            "no se pudo serializar la petición al puente".into(),
        )));
    };
    line.push('\n');

    if let Err(err) = stream.write_all(line.as_bytes()).await {
        return Some(Err(McpError::Bridge(err.to_string())));
    }
    let _ = stream.flush().await;

    let mut reader = BufReader::new(stream);
    let mut resp_line = String::new();
    match tokio::time::timeout(BRIDGE_READ_TIMEOUT, reader.read_line(&mut resp_line)).await {
        Err(_) => Some(Err(McpError::Bridge(
            "tiempo de espera agotado esperando respuesta del puente".into(),
        ))),
        Ok(Ok(0)) => Some(Err(McpError::Bridge(
            "el puente cerró la conexión sin responder".into(),
        ))),
        Ok(Ok(_)) => match serde_json::from_str::<BridgeResponse>(resp_line.trim()) {
            Ok(resp) if resp.ok => Some(Ok(resp.result.unwrap_or(Value::Null))),
            Ok(resp) => Some(Err(McpError::Bridge(
                resp.error
                    .unwrap_or_else(|| "error desconocido en puente".into()),
            ))),
            Err(err) => Some(Err(McpError::Bridge(format!(
                "respuesta inválida del puente: {err}"
            )))),
        },
        Ok(Err(err)) => Some(Err(McpError::Bridge(err.to_string()))),
    }
}

async fn handle_bridge_connection(
    stream: TcpStream,
    service: Arc<AppService>,
    expected_token: String,
    on_mutation: Arc<dyn Fn() + Send + Sync>,
    activity: Arc<Mutex<VecDeque<McpActivityEntry>>>,
) {
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);
    let mut line = String::new();
    let Ok(bytes) = reader.read_line(&mut line).await else {
        return;
    };
    if bytes == 0 {
        return;
    }

    let response = match serde_json::from_str::<BridgeRequest>(line.trim()) {
        Ok(req) => {
            if !constant_time_eq(req.token.as_bytes(), expected_token.as_bytes()) {
                tracing::warn!("rechazada petición al puente MCP con token inválido");
                BridgeResponse {
                    ok: false,
                    result: None,
                    error: Some("Token de puente MCP inválido".into()),
                }
            } else {
                let started = Instant::now();
                let mutating = is_mutating_tool(&req.name);
                match execute_tool(&service, &req.name, req.arguments, true).await {
                    Ok(result) => {
                        record_activity(
                            &activity,
                            McpActivityEntry {
                                timestamp_ms: now_utc_ms(),
                                tool_name: req.name,
                                ok: true,
                                error: None,
                                duration_ms: started.elapsed().as_millis() as u64,
                            },
                        );
                        if mutating {
                            on_mutation();
                        }
                        BridgeResponse {
                            ok: true,
                            result: Some(result),
                            error: None,
                        }
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        record_activity(
                            &activity,
                            McpActivityEntry {
                                timestamp_ms: now_utc_ms(),
                                tool_name: req.name,
                                ok: false,
                                error: Some(msg.clone()),
                                duration_ms: started.elapsed().as_millis() as u64,
                            },
                        );
                        BridgeResponse {
                            ok: false,
                            result: None,
                            error: Some(msg),
                        }
                    }
                }
            }
        }
        Err(err) => BridgeResponse {
            ok: false,
            result: None,
            error: Some(format!("petición de puente malformada: {err}")),
        },
    };

    if let Ok(mut out) = serde_json::to_string(&response) {
        out.push('\n');
        let _ = write_half.write_all(out.as_bytes()).await;
        let _ = write_half.flush().await;
    }
}

fn record_activity(activity: &Mutex<VecDeque<McpActivityEntry>>, entry: McpActivityEntry) {
    if let Ok(mut queue) = activity.lock() {
        if queue.len() >= MAX_ACTIVITY_ENTRIES {
            queue.pop_back();
        }
        queue.push_front(entry);
    }
}

fn now_utc_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Configuración de puente HTTP autenticado hacia `pomodorum-web` (`/api/v1/internal/mcp/call`).
#[derive(Clone, Debug)]
pub struct HttpBridgeConfig {
    pub url: String,
    pub token: String,
}

/// Intenta invocar la herramienta sobre el puente HTTP de `pomodorum-web`.
/// Devuelve `None` si el puente no es alcanzable o está deshabilitado.
pub async fn try_call_http_bridge(
    cfg: &HttpBridgeConfig,
    name: &str,
    arguments: &Value,
) -> Option<Result<Value, McpError>> {
    #[derive(Serialize)]
    struct HttpBridgeReq<'a> {
        name: &'a str,
        arguments: &'a Value,
    }

    let payload = match serde_json::to_vec(&HttpBridgeReq { name, arguments }) {
        Ok(bytes) => bytes,
        Err(err) => return Some(Err(McpError::Bridge(err.to_string()))),
    };

    let client = reqwest::Client::builder()
        .no_proxy()
        .connect_timeout(Duration::from_millis(600))
        .timeout(BRIDGE_READ_TIMEOUT)
        .build()
        .ok()?;

    let resp = match client
        .post(&cfg.url)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .header(
            reqwest::header::AUTHORIZATION,
            format!("Bearer {}", cfg.token),
        )
        .body(payload)
        .send()
        .await
    {
        Ok(r) => r,
        Err(_) => return None,
    };

    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return None;
    }

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Some(Err(McpError::Bridge(format!(
            "puente HTTP devolvió {status}: {text}"
        ))));
    }

    let body_bytes = match resp.bytes().await {
        Ok(b) => b,
        Err(err) => return Some(Err(McpError::Bridge(err.to_string()))),
    };

    let parsed: BridgeResponse = match serde_json::from_slice(&body_bytes) {
        Ok(p) => p,
        Err(err) => {
            return Some(Err(McpError::Bridge(format!(
                "respuesta inválida del puente HTTP: {err}"
            ))));
        }
    };

    if parsed.ok {
        Some(Ok(parsed.result.unwrap_or(Value::Null)))
    } else {
        Some(Err(McpError::Bridge(parsed.error.unwrap_or_else(|| {
            "error desconocido en puente HTTP".into()
        }))))
    }
}

pub(crate) fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0_u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(unix)]
fn set_owner_only_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn set_owner_only_permissions(_path: &Path) {}
