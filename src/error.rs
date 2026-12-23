//! The one error type of the app and how it looks to the browser.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::json;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("nenalezeno")]
    NotFound,
    /// The message is shown to the user as it is.
    #[error("{0}")]
    Invalid(String),
    /// The page is out of date: the browser reloads it and shows the message.
    #[error("{0}")]
    Conflict(String),
    #[error("databáze: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("vnitřní chyba: {0}")]
    Internal(String),
}

impl AppError {
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::Invalid(message.into())
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::Conflict(message.into())
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, message) = match &self {
            Self::NotFound => (
                StatusCode::NOT_FOUND,
                "Tohle už v aplikaci není.".to_owned(),
            ),
            Self::Invalid(message) => (StatusCode::UNPROCESSABLE_ENTITY, message.clone()),
            Self::Conflict(message) => (StatusCode::CONFLICT, message.clone()),
            Self::Db(_) | Self::Internal(_) => {
                tracing::error!(error = %self, "request failed");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Na serveru se něco pokazilo. Podrobnosti jsou v logu.".to_owned(),
                )
            }
        };
        (status, Json(json!({ "message": message }))).into_response()
    }
}
