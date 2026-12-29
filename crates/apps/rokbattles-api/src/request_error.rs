//! Client-facing request errors with a stable code and an actionable message.

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;

#[derive(Clone, Copy, Debug)]
pub struct RequestError {
    status: StatusCode,
    body: RequestErrorBody,
}

#[derive(Clone, Copy, Debug, Serialize)]
struct RequestErrorBody {
    code: &'static str,
    message: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    field: Option<&'static str>,
}

impl RequestError {
    pub(crate) const fn new(status: StatusCode, code: &'static str, message: &'static str) -> Self {
        Self { status, body: RequestErrorBody { code, message, field: None } }
    }

    pub(crate) const fn with_field(mut self, field: &'static str) -> Self {
        self.body.field = Some(field);
        self
    }
}

impl std::fmt::Display for RequestError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.body.message)
    }
}

impl IntoResponse for RequestError {
    fn into_response(self) -> Response {
        (self.status, Json(self.body)).into_response()
    }
}
