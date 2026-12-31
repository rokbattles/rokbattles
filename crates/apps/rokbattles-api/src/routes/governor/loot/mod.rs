use std::sync::Arc;

use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
};
use rustc_hash::FxHashMap;

use self::{
    aggregate::{
        aggregate_personal_barbarian_loot, aggregate_personal_baulur_loot,
        aggregate_personal_fort_loot, aggregate_personal_kahar_treasure_loot,
        aggregate_personal_karuak_ceremony_loot, aggregate_personal_lohar_trial_loot,
    },
    query::{
        parse_barbarian_loot_request, parse_baulur_loot_request, parse_fort_loot_request,
        parse_kahar_treasure_loot_request, parse_karuak_ceremony_loot_request,
        parse_lohar_trial_loot_request,
    },
    store::{
        fetch_battle_loot, fetch_fort_mails, fetch_kahar_treasure_mails,
        fetch_karuak_ceremony_mails, fetch_npc_mails,
    },
    types::PersonalLootResponse,
};
use crate::{
    error::ApiError,
    routes::{governor::common::parse_governor_id_param, me::AccountAccess},
    state::AppState,
};

mod aggregate;
mod query;
mod store;
mod types;

/// Returns personal barbarian or marauder loot aggregates for a claimed governor.
pub async fn get_barbarians(
    State(state): State<Arc<AppState>>,
    Path(governor_id_raw): Path<String>,
    Query(params): Query<FxHashMap<String, String>>,
    access: AccountAccess,
) -> Result<impl IntoResponse, ApiError> {
    let governor_id = parse_governor_id_param(&governor_id_raw)?;
    let request = parse_barbarian_loot_request(&params)?;

    access.ensure_governor(&state, governor_id).await?;

    let time_match = request.range.build_raw_mail_time_match();
    let mails = fetch_battle_loot(
        &state.reports_store,
        &format!("player_{governor_id}"),
        &time_match,
        request.npc,
    )
    .await?;
    let groups = aggregate_personal_barbarian_loot(mails, &request);
    let response = PersonalLootResponse::new(request.range.start, request.range.end, groups);

    Ok((StatusCode::OK, [("Cache-Control", "no-store")], Json(response)))
}

/// Returns personal Kahar treasure loot aggregates for a claimed governor.
pub async fn get_kahars_treasure(
    State(state): State<Arc<AppState>>,
    Path(governor_id_raw): Path<String>,
    Query(params): Query<FxHashMap<String, String>>,
    access: AccountAccess,
) -> Result<impl IntoResponse, ApiError> {
    let governor_id = parse_governor_id_param(&governor_id_raw)?;
    let request = parse_kahar_treasure_loot_request(&params)?;

    access.ensure_governor(&state, governor_id).await?;

    let time_match = request.range.build_raw_mail_time_match();
    let mails = fetch_kahar_treasure_mails(&state.reports_store, governor_id, &time_match).await?;
    let groups = aggregate_personal_kahar_treasure_loot(mails, &request.range);
    let response = PersonalLootResponse::new(request.range.start, request.range.end, groups);

    Ok((StatusCode::OK, [("Cache-Control", "no-store")], Json(response)))
}

/// Returns personal Karuak Ceremony loot aggregates for a claimed governor.
pub async fn get_karuak_ceremony(
    State(state): State<Arc<AppState>>,
    Path(governor_id_raw): Path<String>,
    Query(params): Query<FxHashMap<String, String>>,
    access: AccountAccess,
) -> Result<impl IntoResponse, ApiError> {
    let governor_id = parse_governor_id_param(&governor_id_raw)?;
    let request = parse_karuak_ceremony_loot_request(&params)?;

    access.ensure_governor(&state, governor_id).await?;

    let time_match = request.range.build_raw_mail_time_match();
    let mails = fetch_karuak_ceremony_mails(
        &state.reports_store,
        governor_id,
        request.boss_id,
        &time_match,
    )
    .await?;
    let groups = aggregate_personal_karuak_ceremony_loot(mails, governor_id, &request.range);
    let response = PersonalLootResponse::new(request.range.start, request.range.end, groups);

    Ok((StatusCode::OK, [("Cache-Control", "no-store")], Json(response)))
}

/// Returns personal barbarian fort or marauder encampment loot aggregates.
pub async fn get_barbarian_forts(
    State(state): State<Arc<AppState>>,
    Path(governor_id_raw): Path<String>,
    Query(params): Query<FxHashMap<String, String>>,
    access: AccountAccess,
) -> Result<impl IntoResponse, ApiError> {
    let governor_id = parse_governor_id_param(&governor_id_raw)?;
    let request = parse_fort_loot_request(&params)?;

    access.ensure_governor(&state, governor_id).await?;

    let time_match = request.range.build_raw_mail_time_match();
    let mails =
        fetch_fort_mails(&state.reports_store, governor_id, &time_match, request.npc).await?;
    let groups = aggregate_personal_fort_loot(mails, &request);
    let response = PersonalLootResponse::new(request.range.start, request.range.end, groups);

    Ok((StatusCode::OK, [("Cache-Control", "no-store")], Json(response)))
}

/// Returns personal Baulur loot aggregates for a claimed governor.
pub async fn get_baulurs(
    State(state): State<Arc<AppState>>,
    Path(governor_id_raw): Path<String>,
    Query(params): Query<FxHashMap<String, String>>,
    access: AccountAccess,
) -> Result<impl IntoResponse, ApiError> {
    let governor_id = parse_governor_id_param(&governor_id_raw)?;
    let request = parse_baulur_loot_request(&params)?;

    access.ensure_governor(&state, governor_id).await?;

    let time_match = request.range.build_raw_mail_time_match();
    let npc_type = match request.npc {
        query::BaulurLootNpc::IronhandBaulur => 102_000_055,
        query::BaulurLootNpc::MiserKhaolak => 102_000_063,
    };
    let mails = fetch_npc_mails(
        state.reports_store.barcanyonkillboss_collection(),
        governor_id,
        npc_type,
        &time_match,
    )
    .await?;
    let groups = aggregate_personal_baulur_loot(mails, governor_id, request.npc, &request.range);
    let response = PersonalLootResponse::new(request.range.start, request.range.end, groups);

    Ok((StatusCode::OK, [("Cache-Control", "no-store")], Json(response)))
}

pub async fn get_lohars_trial(
    State(state): State<Arc<AppState>>,
    Path(governor_id_raw): Path<String>,
    Query(params): Query<FxHashMap<String, String>>,
    access: AccountAccess,
) -> Result<impl IntoResponse, ApiError> {
    let governor_id = parse_governor_id_param(&governor_id_raw)?;
    let request = parse_lohar_trial_loot_request(&params)?;

    access.ensure_governor(&state, governor_id).await?;

    let time_match = request.range.build_raw_mail_time_match();
    let mails = fetch_npc_mails(
        state.reports_store.kill_elite_bar_report_collection(),
        governor_id,
        request.npc_id,
        &time_match,
    )
    .await?;

    let groups = aggregate_personal_lohar_trial_loot(mails, governor_id, &request);
    let response = PersonalLootResponse::new(request.range.start, request.range.end, groups);

    Ok((StatusCode::OK, [("Cache-Control", "no-store")], Json(response)))
}
