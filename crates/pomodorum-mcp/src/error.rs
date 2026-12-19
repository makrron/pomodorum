//! Errores tipados del servidor MCP y del puente local autenticado.

use pomodorum_app::AppError;
use thiserror::Error;

/// Errores expuestos por las herramientas MCP y su capa de transporte.
#[derive(Debug, Error)]
pub enum McpError {
    #[error("El servidor MCP local está desactivado en Ajustes -> Asistentes IA (MCP)")]
    Disabled,

    #[error("Acción bloqueada por guardrail: {0}")]
    PermissionDenied(String),

    #[error("La app de escritorio Pomodorum debe estar abierta para controlar el temporizador")]
    LiveAppRequired,

    #[error("Parámetros inválidos: {0}")]
    InvalidParams(String),

    #[error("Recurso no encontrado: {0}")]
    NotFound(String),

    #[error("Error de aplicación: {0}")]
    App(#[from] AppError),

    #[error("Error de comunicación con el puente local: {0}")]
    Bridge(String),

    #[error("Error de entrada/salida: {0}")]
    Io(#[from] std::io::Error),
}
