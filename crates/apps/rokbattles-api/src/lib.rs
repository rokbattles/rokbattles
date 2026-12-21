#![forbid(unsafe_code)]
//! ROK Battles API service.

pub mod auth;
pub mod config;
pub mod db;
pub mod error;
mod observability;
pub mod oidc;
pub mod rate_limit;
mod request_error;
pub mod routes;
pub mod state;
pub(crate) mod time_utils;
pub mod turnstile;

use std::sync::Arc;

use axum::{Router, middleware};

use crate::{rate_limit::RateLimitMode, state::AppState};

pub fn build_router(state: Arc<AppState>, rate_limit_mode: RateLimitMode) -> Router {
    routes::router(rate_limit_mode)
        .layer(middleware::from_fn(observability::observe_request))
        .with_state(state)
}
