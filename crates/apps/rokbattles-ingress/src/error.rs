//! API error mapping for HTTP responses.

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use mongodb::error::ErrorKind;
use serde::Serialize;

/// Driver messages can include connection details, key values or server replies.
/// Keep only application-defined labels for startup diagnostics and request logs.
#[derive(Debug, thiserror::Error)]
#[error("MongoDB {operation} failed ({category})")]
pub(crate) struct DatabaseFailure {
    operation: &'static str,
    category: &'static str,
}

impl DatabaseFailure {
    pub(crate) fn new(operation: &'static str, error: mongodb::error::Error) -> Self {
        let category = match error.kind.as_ref() {
            ErrorKind::InvalidArgument { .. } => "invalid argument",
            ErrorKind::Authentication { .. } => "authentication",
            ErrorKind::DnsResolve { .. } => "DNS",
            ErrorKind::InvalidTlsConfig { .. } => "TLS configuration",
            ErrorKind::ServerSelection { .. } => "server selection",
            ErrorKind::Io(_) => "I/O",
            ErrorKind::Command(_) => "command",
            ErrorKind::Write(_) => "write",
            _ => "other",
        };
        Self { operation, category }
    }
}

/// Errors returned by API handlers.
///
/// Request-level errors become JSON responses with an `error` field containing
/// the display message. Axum extractor rejections bypass this conversion. Relay
/// entry errors use the message in the batch result without changing its HTTP status.
#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("upload timed out")]
    Timeout,
    #[error("{0}")]
    BadRequest(String),
    #[error("decompressed mail exceeds the upload size limit")]
    PayloadTooLarge,
    #[error("unsupported mail type: {0}")]
    UnsupportedType(String),
    #[error("decode failed: {0}")]
    DecodeFailed(String),
    #[error("database error")]
    Database,
    #[error("internal error: {0}")]
    Internal(String),
    #[error("relay authentication failed")]
    Unauthorized,
}

impl ApiError {
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::BadRequest(message.into())
    }

    pub fn unsupported_type(value: impl Into<String>) -> Self {
        Self::UnsupportedType(value.into())
    }

    pub fn decode_failed(message: impl Into<String>) -> Self {
        Self::DecodeFailed(message.into())
    }

    pub fn database(operation: &'static str, error: mongodb::error::Error) -> Self {
        let failure = DatabaseFailure::new(operation, error);
        tracing::error!(operation, category = failure.category, "MongoDB upload operation failed");
        Self::Database
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::Internal(message.into())
    }

    fn status_code(&self) -> StatusCode {
        match self {
            ApiError::Timeout => StatusCode::SERVICE_UNAVAILABLE,
            ApiError::BadRequest(_) => StatusCode::BAD_REQUEST,
            ApiError::PayloadTooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            ApiError::UnsupportedType(_) => StatusCode::UNPROCESSABLE_ENTITY,
            ApiError::DecodeFailed(_) => StatusCode::BAD_REQUEST,
            ApiError::Unauthorized => StatusCode::UNAUTHORIZED,
            ApiError::Database | ApiError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

#[derive(Debug, Serialize)]
struct ErrorResponse {
    error: String,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = self.status_code();
        let body = Json(ErrorResponse { error: self.to_string() });
        (status, body).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn driver_messages_are_private_on_startup_and_both_upload_paths() {
        let driver_error = || mongodb::error::Error::from(std::io::Error::other("private value"));
        let failure = DatabaseFailure::new("index setup", driver_error());
        assert_eq!(failure.to_string(), "MongoDB index setup failed (I/O)");
        assert!(!format!("{failure:?}").contains("private value"));

        let error = ApiError::database("insert", driver_error());
        // Relay reports the display message in its per-entry result.
        assert_eq!(error.to_string(), "database error");
        let response = error.into_response();
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let body = axum::body::to_bytes(response.into_body(), 1024).await.expect("response");
        assert_eq!(body, r#"{"error":"database error"}"#);
    }
}
