//! Errores tipados HTTP de `pomodorum-web`.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use pomodorum_app::AppError;
use serde::Serialize;
use thiserror::Error;

/// Errores devueltos por los endpoints HTTP de `pomodorum-web`.
#[derive(Debug, Error)]
pub enum WebError {
    #[error("{0}")]
    BadRequest(String),

    #[error("{0}")]
    NotFound(String),

    #[error("{0}")]
    Unauthorized(String),

    #[error("{0}")]
    Internal(String),

    #[error(transparent)]
    App(#[from] AppError),
}

#[derive(Serialize)]
struct ErrorBody {
    message: String,
}

impl IntoResponse for WebError {
    fn into_response(self) -> Response {
        let status = match &self {
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::Unauthorized(_) => StatusCode::UNAUTHORIZED,
            Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Self::App(app_err) => match app_err {
                AppError::Domain(pomodorum_domain::DomainError::NotFound { .. }) => {
                    StatusCode::NOT_FOUND
                }
                AppError::Domain(_) => StatusCode::BAD_REQUEST,
            },
        };
        let body = Json(ErrorBody {
            message: self.to_string(),
        });
        (status, body).into_response()
    }
}
