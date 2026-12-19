//! Implementación del protocolo MCP (JSON-RPC 2.0 sobre stdio) con enrutamiento dual vivo/WAL.

use std::path::PathBuf;
use std::sync::Arc;

use pomodorum_app::AppService;
use pomodorum_calendar::{HttpCalendarConnector, LocalFileSecretStore};
use pomodorum_domain::Clock;
use pomodorum_platform::{HttpWebhookDispatcher, NoopPlatform, SystemClock, UuidV7Generator};
use pomodorum_storage::SqliteStorage;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::Mutex;

use crate::bridge::{try_call_http_bridge, try_call_live_bridge, HttpBridgeConfig};
use crate::error::McpError;
use crate::tools::{execute_tool, tool_definitions};

const DEFAULT_MCP_PROTOCOL_VERSION: &str = "2024-11-05";
const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &["2024-11-05", "2025-03-26", "2025-06-18"];

fn negotiate_protocol_version(params: &Value) -> &'static str {
    let requested = params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .unwrap_or(DEFAULT_MCP_PROTOCOL_VERSION);
    SUPPORTED_PROTOCOL_VERSIONS
        .iter()
        .copied()
        .find(|v| *v == requested)
        .unwrap_or(DEFAULT_MCP_PROTOCOL_VERSION)
}

/// Backend de ejecución para peticiones MCP.
pub enum McpBackend {
    /// Intenta reenviar al puente TCP de Tauri y cae de forma transparente a SQLite WAL si está cerrada.
    LiveOrFallback {
        data_dir: PathBuf,
        fallback: Mutex<Option<Arc<AppService>>>,
    },
    /// Intenta primero un puente HTTP (`pomodorum-web`), luego TCP local y finalmente SQLite WAL.
    RemoteOrFallback {
        data_dir: PathBuf,
        http_bridge: Option<HttpBridgeConfig>,
        fallback: Mutex<Option<Arc<AppService>>>,
    },
    /// Ejecución directa sobre un `AppService` en memoria (tests o servicio embebido).
    Direct {
        service: Arc<AppService>,
        is_live: bool,
    },
}

impl McpBackend {
    pub fn live_or_fallback(data_dir: PathBuf) -> Self {
        Self::LiveOrFallback {
            data_dir,
            fallback: Mutex::new(None),
        }
    }

    pub fn remote_or_fallback(data_dir: PathBuf, http_bridge: Option<HttpBridgeConfig>) -> Self {
        Self::RemoteOrFallback {
            data_dir,
            http_bridge,
            fallback: Mutex::new(None),
        }
    }

    pub fn direct(service: Arc<AppService>, is_live: bool) -> Self {
        Self::Direct { service, is_live }
    }

    async fn call_tool(&self, name: &str, arguments: Value) -> Result<Value, McpError> {
        match self {
            Self::Direct { service, is_live } => {
                execute_tool(service, name, arguments, *is_live).await
            }
            Self::LiveOrFallback { data_dir, fallback } => {
                if let Some(live_result) = try_call_live_bridge(data_dir, name, &arguments).await {
                    return live_result;
                }
                let service = get_or_init_fallback_service(data_dir, fallback).await?;
                execute_tool(&service, name, arguments, false).await
            }
            Self::RemoteOrFallback {
                data_dir,
                http_bridge,
                fallback,
            } => {
                if let Some(cfg) = http_bridge {
                    if let Some(http_res) = try_call_http_bridge(cfg, name, &arguments).await {
                        return http_res;
                    }
                }
                if let Some(live_result) = try_call_live_bridge(data_dir, name, &arguments).await {
                    return live_result;
                }
                let service = get_or_init_fallback_service(data_dir, fallback).await?;
                execute_tool(&service, name, arguments, false).await
            }
        }
    }
}

async fn get_or_init_fallback_service(
    data_dir: &PathBuf,
    slot: &Mutex<Option<Arc<AppService>>>,
) -> Result<Arc<AppService>, McpError> {
    let mut guard = slot.lock().await;
    if let Some(existing) = guard.as_ref() {
        return Ok(Arc::clone(existing));
    }

    std::fs::create_dir_all(data_dir)?;
    let db_path = data_dir.join("pomodorum.db");
    let clock = Arc::new(SystemClock::new());
    let storage = Arc::new(
        SqliteStorage::connect_file(&db_path)
            .await
            .map_err(|err| McpError::Bridge(format!("error abriendo SQLite WAL: {err}")))?,
    );
    storage
        .seed_default_categories_if_empty(clock.now_utc_ms())
        .await
        .map_err(|err| McpError::Bridge(format!("error inicializando categorías: {err}")))?;

    let service = Arc::new(
        AppService::new(
            clock,
            Arc::new(UuidV7Generator),
            storage.clone(),
            storage.clone(),
            storage.clone(),
            storage.clone(),
            storage.clone(),
            Arc::new(NoopPlatform),
        )
        .with_calendar(
            storage.clone(),
            Arc::new(HttpCalendarConnector::new()),
            Arc::new(LocalFileSecretStore::new(
                data_dir.join("calendar_secrets.json"),
            )),
        )
        .with_tasks(storage.clone())
        .with_agenda(storage.clone())
        .with_plan_imports(storage.clone())
        .with_backups(
            storage.clone(),
            data_dir.join("backups").to_string_lossy().to_string(),
        )
        .with_webhooks(storage, Arc::new(HttpWebhookDispatcher::new())),
    );

    *guard = Some(Arc::clone(&service));
    Ok(service)
}

#[derive(Deserialize)]
struct JsonRpcRequest {
    #[serde(default)]
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

/// Procesa una línea JSON-RPC 2.0 y devuelve la respuesta serializada (o `None` para notificaciones).
pub async fn handle_jsonrpc_line(backend: &McpBackend, line: &str) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }

    let req: JsonRpcRequest = match serde_json::from_str(trimmed) {
        Ok(parsed) => parsed,
        Err(err) => {
            let err_resp = json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": {
                    "code": -32700,
                    "message": format!("JSON inválido: {err}")
                }
            });
            return serde_json::to_string(&err_resp).ok();
        }
    };

    // Las notificaciones sin `id` no esperan respuesta JSON-RPC.
    let id = req.id.filter(|v| !v.is_null())?;

    let response = match req.method.as_str() {
        "initialize" => {
            let negotiated = negotiate_protocol_version(&req.params);
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": negotiated,
                    "capabilities": {
                        "tools": {
                            "listChanged": false
                        },
                        "resources": {
                            "listChanged": false
                        },
                        "prompts": {
                            "listChanged": false
                        }
                    },
                    "serverInfo": {
                        "name": "pomodorum-mcp",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }
            })
        }
        "ping" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {}
        }),
        "tools/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "tools": tool_definitions()
            }
        }),
        "tools/call" => handle_tools_call(backend, id, req.params).await,
        "resources/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "resources": resource_definitions()
            }
        }),
        "resources/read" => handle_resources_read(backend, id, req.params).await,
        "prompts/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "prompts": prompt_definitions()
            }
        }),
        "prompts/get" => handle_prompts_get(id, req.params),
        other => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {
                "code": -32601,
                "message": format!("Método JSON-RPC no soportado: {other}")
            }
        }),
    };

    serde_json::to_string(&response).ok()
}

async fn handle_tools_call(backend: &McpBackend, id: Value, params: Value) -> Value {
    #[derive(Deserialize)]
    struct CallParams {
        name: String,
        #[serde(default)]
        arguments: Value,
    }

    let parsed: CallParams = match serde_json::from_value(params) {
        Ok(v) => v,
        Err(err) => {
            return json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {
                    "code": -32602,
                    "message": format!("Parámetros de tools/call inválidos: {err}")
                }
            });
        }
    };

    match backend.call_tool(&parsed.name, parsed.arguments).await {
        Ok(result) => {
            let pretty = serde_json::to_string_pretty(&result).unwrap_or_else(|_| "{}".into());
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "content": [
                        {
                            "type": "text",
                            "text": pretty
                        }
                    ],
                    "structuredContent": result,
                    "isError": false
                }
            })
        }
        Err(err) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "content": [
                    {
                        "type": "text",
                        "text": err.to_string()
                    }
                ],
                "isError": true
            }
        }),
    }
}

/// Ejecuta el bucle MCP sobre `stdin` y `stdout`.
pub async fn run_stdio_server(data_dir: PathBuf) -> Result<(), McpError> {
    let backend = McpBackend::live_or_fallback(data_dir);
    let stdin = tokio::io::stdin();
    let mut stdout = tokio::io::stdout();
    let mut lines = BufReader::new(stdin).lines();

    while let Some(line) = lines.next_line().await? {
        if let Some(reply) = handle_jsonrpc_line(&backend, &line).await {
            stdout.write_all(reply.as_bytes()).await?;
            stdout.write_all(b"\n").await?;
            stdout.flush().await?;
        }
    }

    Ok(())
}

fn resource_definitions() -> Vec<Value> {
    vec![
        json!({
            "uri": "pomodorum://today",
            "name": "Contexto del día",
            "description": "Time Budget real, tareas fijadas, eventos, capturas en caliente y sesiones de hoy.",
            "mimeType": "application/json"
        }),
        json!({
            "uri": "pomodorum://tasks/active",
            "name": "Tareas activas",
            "description": "Listado de tareas pendientes o en progreso con sus tiempos acumulados.",
            "mimeType": "application/json"
        }),
        json!({
            "uri": "pomodorum://ppf/schema",
            "name": "Guía PPF v1",
            "description": "Esquema oficial pomodorum.plan/v1 y prompt de generación de planificaciones.",
            "mimeType": "application/json"
        }),
    ]
}

async fn handle_resources_read(backend: &McpBackend, id: Value, params: Value) -> Value {
    let Some(uri) = params.get("uri").and_then(Value::as_str) else {
        return json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32602, "message": "Falta el parámetro 'uri'" }
        });
    };

    let (tool_name, tool_args, filter_active) = match uri {
        "pomodorum://today" => ("get_daily_context", json!({}), false),
        "pomodorum://tasks/active" => ("list_tasks", json!({}), true),
        "pomodorum://ppf/schema" => ("get_ppf_schema_guide", json!({}), false),
        _ => {
            return json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32002, "message": format!("Recurso desconocido: {uri}") }
            });
        }
    };

    match backend.call_tool(tool_name, tool_args).await {
        Ok(mut payload) => {
            if filter_active {
                if let Some(tasks) = payload.get_mut("tasks").and_then(Value::as_array_mut) {
                    tasks.retain(|t| {
                        let status = t
                            .get("task")
                            .and_then(|x| x.get("status"))
                            .and_then(Value::as_str);
                        !matches!(status, Some("done" | "archived"))
                    });
                }
            }
            let text = serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".into());
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "contents": [
                        {
                            "uri": uri,
                            "mimeType": "application/json",
                            "text": text
                        }
                    ]
                }
            })
        }
        Err(err) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32000, "message": err.to_string() }
        }),
    }
}

fn prompt_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "plan_my_day",
            "description": "Analiza disponibilidad real (Time Budget), tareas pendientes y mejores horas de foco para proponer una planificación PPF v1.",
            "arguments": [
                {
                    "name": "date",
                    "description": "Fecha objetivo YYYY-MM-DD (por defecto hoy).",
                    "required": false
                }
            ]
        }),
        json!({
            "name": "daily_review",
            "description": "Revisa sesiones completadas, notas, capturas en caliente y tareas pendientes para cerrar la jornada.",
            "arguments": [
                {
                    "name": "date",
                    "description": "Fecha objetivo YYYY-MM-DD (por defecto hoy).",
                    "required": false
                }
            ]
        }),
    ]
}

fn handle_prompts_get(id: Value, params: Value) -> Value {
    let Some(name) = params.get("name").and_then(Value::as_str) else {
        return json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32602, "message": "Falta el parámetro 'name'" }
        });
    };
    let date = params
        .get("arguments")
        .and_then(|a| a.get("date"))
        .and_then(Value::as_str)
        .unwrap_or("hoy");

    match name {
        "plan_my_day" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "description": "Planificación diaria basada en Time Budget y analítica real de Pomodorum.",
                "messages": [
                    {
                        "role": "user",
                        "content": {
                            "type": "text",
                            "text": format!(
                                "Planifica mi jornada para '{date}' en Pomodorum siguiendo estos pasos:\n\
        1. Llama a `get_daily_context`, `list_tasks` y `get_focus_analytics` (range: '7d').\n\
        2. Respeta estrictamente el Time Budget libre y coloca los bloques profundos en mis mejores horas históricas.\n\
        3. Construye un documento `PPF v1` (`get_ppf_schema_guide`), valídalo primero con `preview_plan_ppf` y muéstrame el resumen antes de llamar a `apply_plan_ppf`."
                            )
                        }
                    }
                ]
            }
        }),
        "daily_review" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "description": "Revisión y cierre de jornada en Pomodorum.",
                "messages": [
                    {
                        "role": "user",
                        "content": {
                            "type": "text",
                            "text": format!(
                                "Ayúdame con el cierre del día '{date}' en Pomodorum:\n\
        1. Consulta `get_daily_context` y `list_sessions` para resumir qué sesiones completé, notas clave y cómo fue el foco.\n\
        2. Revisa las capturas en caliente pendientes (`agenda_items`) y propón cuáles promover a To-Do (`promote_agenda_item_to_task`), posponer (`snooze_agenda_item`) o descartar (`dismiss_agenda_item`)."
                            )
                        }
                    }
                ]
            }
        }),
        _ => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32602, "message": format!("Prompt desconocido: {name}") }
        }),
    }
}
