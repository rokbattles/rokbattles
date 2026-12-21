//! API error types and their HTTP mapping.

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;

/// Errors returned by route handlers.
#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("{0}")]
    BadRequest(String),
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    NotFound(String),
    #[error("unauthorized")]
    Unauthorized,
    #[error("{0}")]
    Forbidden(String),
    #[error("{0}")]
    Gone(String),
    #[error("internal error: {0}")]
    Internal(String),
}

impl ApiError {
    /// Create a `400 Bad Request` error.
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::BadRequest(message.into())
    }

    /// Create a `409 Conflict` error.
    pub fn conflict(message: impl Into<String>) -> Self {
        Self::Conflict(message.into())
    }

    /// Create a `404 Not Found` error.
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::NotFound(message.into())
    }

    /// Create a `401 Unauthorized` error.
    pub fn unauthorized() -> Self {
        Self::Unauthorized
    }

    /// Create a `500 Internal Server Error`.
    pub fn internal(message: impl Into<String>) -> Self {
        Self::Internal(message.into())
    }

    fn status_code(&self) -> StatusCode {
        match self {
            ApiError::BadRequest(_) => StatusCode::BAD_REQUEST,
            ApiError::Conflict(_) => StatusCode::CONFLICT,
            ApiError::NotFound(_) => StatusCode::NOT_FOUND,
            ApiError::Unauthorized => StatusCode::UNAUTHORIZED,
            ApiError::Forbidden(_) => StatusCode::FORBIDDEN,
            ApiError::Gone(_) => StatusCode::GONE,
            ApiError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    fn into_body(self) -> ErrorResponse {
        let error = match self {
            ApiError::BadRequest(message)
            | ApiError::Conflict(message)
            | ApiError::NotFound(message)
            | ApiError::Forbidden(message)
            | ApiError::Gone(message) => message,
            ApiError::Unauthorized => "unauthorized".to_string(),
            ApiError::Internal(_) => "internal-server-error".to_string(),
        };

        ErrorResponse { error }
    }
}

#[derive(Debug, Serialize)]
struct ErrorResponse {
    error: String,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = self.status_code();
        let body = Json(self.into_body());
        (status, body).into_response()
    }
}

#[cfg(test)]
mod tests {
    use axum::body::to_bytes;
    use serde_json::json;

    use super::*;

    #[tokio::test]
    async fn error_responses_keep_status_and_json_contract() {
        let cases = [
            (ApiError::bad_request("bad input"), StatusCode::BAD_REQUEST, "bad input"),
            (ApiError::conflict("duplicate"), StatusCode::CONFLICT, "duplicate"),
            (ApiError::not_found("missing"), StatusCode::NOT_FOUND, "missing"),
            (ApiError::unauthorized(), StatusCode::UNAUTHORIZED, "unauthorized"),
            (ApiError::Forbidden("denied".into()), StatusCode::FORBIDDEN, "denied"),
            (ApiError::Gone("gone".into()), StatusCode::GONE, "gone"),
            (
                ApiError::internal("internal-only diagnostic"),
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal-server-error",
            ),
        ];

        for (error, expected_status, expected_message) in cases {
            let response = error.into_response();
            assert_eq!(response.status(), expected_status);
            assert_eq!(response.headers()["content-type"], "application/json");

            let bytes = to_bytes(response.into_body(), 1024).await.expect("response body");
            let body: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON response");
            assert_eq!(body, json!({ "error": expected_message }));
        }
    }
}
