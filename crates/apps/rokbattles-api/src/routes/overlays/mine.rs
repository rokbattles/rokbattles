//! Overlay reads for the signed-in account and for apps with `governor.overlay:read`.
//!
//! These routes never return the overlay URL or its token. Creating and revoking the
//! URL stays with the browser session routes.

use std::sync::Arc;

use axum::{
    Json,
    extract::{Path, Query, State},
};
use mongodb::bson::DateTime;
use rustc_hash::FxHashMap;
use serde::Serialize;

use super::{
    Settings,
    pairings::{PairingsResponse, load_pairings, parse_pairings_window},
    recent_battles,
};
use crate::{
    auth::Role,
    error::ApiError,
    routes::{
        governor::{bind::share_for, common::parse_governor_id_param},
        me::AccountAccess,
    },
    state::AppState,
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SettingsResponse {
    /// Whether the account may use the creator overlay.
    content_creator: bool,
    settings: Settings,
}

async fn membership_settings(
    state: &AppState,
    access: &AccountAccess,
    governor_id: i64,
) -> Result<Settings, ApiError> {
    let claim = access.governor_claim(state, governor_id).await?;

    // Share recipients have their own overlay settings.
    Settings::from_claim(share_for(&claim, access.account_id()).unwrap_or(&claim))
}

/// Returns the saved overlay settings for a governor the caller can read.
pub(crate) async fn settings(
    State(state): State<Arc<AppState>>,
    Path(governor_id): Path<String>,
    access: AccountAccess,
) -> Result<Json<SettingsResponse>, ApiError> {
    let governor_id = parse_governor_id_param(&governor_id)?;
    let settings = membership_settings(&state, &access, governor_id).await?;
    let content_creator = access.has_role(&state, Role::ContentCreator).await?;

    Ok(Json(SettingsResponse { content_creator, settings }))
}

/// Returns the battles shown by the creator overlay, with the same role requirement.
pub(crate) async fn battles(
    State(state): State<Arc<AppState>>,
    Path(governor_id): Path<String>,
    access: AccountAccess,
) -> Result<Json<serde_json::Value>, ApiError> {
    let governor_id = parse_governor_id_param(&governor_id)?;
    if !access.has_role(&state, Role::ContentCreator).await? {
        return Err(ApiError::Forbidden("insufficient-role".to_owned()));
    }
    let settings = membership_settings(&state, &access, governor_id).await?;

    recent_battles(&state, governor_id, &settings).await
}

/// Returns totals per commander pairing for battles received in a time window.
pub(crate) async fn pairings(
    State(state): State<Arc<AppState>>,
    Path(governor_id): Path<String>,
    Query(params): Query<FxHashMap<String, String>>,
    access: AccountAccess,
) -> Result<Json<PairingsResponse>, ApiError> {
    let governor_id = parse_governor_id_param(&governor_id)?;
    let window = parse_pairings_window(&params, DateTime::now().timestamp_millis())?;
    access.ensure_governor(&state, governor_id).await?;

    Ok(Json(load_pairings(&state, governor_id, window).await?))
}
