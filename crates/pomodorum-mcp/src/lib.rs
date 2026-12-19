//! # `pomodorum-mcp`
//!
//! Servidor **Model Context Protocol (MCP)** local (`stdio`) y puente autenticado
//! hacia la instancia Tauri abierta para asistentes de IA (*Fase 7D*).

pub mod bridge;
pub mod error;
pub mod http;
pub mod protocol;
pub mod tools;

pub use bridge::{
    default_data_dir, recommended_mcp_config_json, resolve_mcp_binary_path, spawn_live_bridge,
    try_call_http_bridge, try_call_live_bridge, HttpBridgeConfig, LiveBridgeHandle,
    McpActivityEntry,
};
pub use error::McpError;
pub use http::{build_http_router, run_http_server, McpHttpConfig};
pub use protocol::{handle_jsonrpc_line, run_stdio_server, McpBackend};
pub use tools::{execute_tool, is_mutating_tool, tool_definitions};
