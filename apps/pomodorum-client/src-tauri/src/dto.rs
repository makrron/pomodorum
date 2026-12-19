use std::fmt;

use pomodorum_app::AppError;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct IpcError {
    pub message: String,
}

impl fmt::Display for IpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl From<AppError> for IpcError {
    fn from(err: AppError) -> Self {
        Self {
            message: err.to_string(),
        }
    }
}

impl From<String> for IpcError {
    fn from(message: String) -> Self {
        Self { message }
    }
}

#[derive(Debug, Serialize)]
pub struct McpStatusDto {
    pub bridge_active: bool,
    pub bridge_port: Option<u16>,
    pub binary_detected: bool,
    pub data_dir: String,
    pub recommended_config_json: String,
    pub recent_activity: Vec<pomodorum_mcp::McpActivityEntry>,
}
