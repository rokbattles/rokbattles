use std::sync::Arc;

use axum::{
    Json,
    extract::{Query, State},
    http::StatusCode,
    response::IntoResponse,
};
use mongodb::bson::doc;
use rustc_hash::FxHashMap;

use crate::{error::ApiError, state::AppState};

mod documents;
mod query;
mod store;

use documents::{
    BarbarianDocument, BarbarianFortDocument, BarbarianFortResponse, BarbarianResponse,
    BaulurDocument, BaulurResponse, KaharTreasureDocument, KaruakCeremonyDocument,
    KaruakCeremonyResponse, LoharTrialDocument, LoharTrialResponse, RawBarbarianDocument,
    RawBarbarianFortDocument, RawBaulurDocument, RawKaharTreasureDocument,
    RawKaruakCeremonyDocument, RawLoharTrialDocument, RawStrangeIncidentsDocument,
    StrangeIncidentsDocument, StrangeIncidentsResponse,
};
use query::{parse_kind_request, parse_level_request};
use store::{fetch_document, fetch_documents};

/// Returns precomputed barbarian loot documents.
pub async fn get_barbarians(
    State(state): State<Arc<AppState>>,
    Query(params): Query<FxHashMap<String, String>>,
) -> Result<impl IntoResponse, ApiError> {
    let request = parse_level_request(&params)?;
    let items = fetch_documents::<RawBarbarianDocument, BarbarianDocument>(
        state.reports_store.precomputed_barbarian_collection(),
        request.filter(),
        doc! { "kind": 1, "level": 1 },
    )
    .await?;

    Ok((
        StatusCode::OK,
        [("Cache-Control", "public, max-age=3600")],
        Json(BarbarianResponse { items }),
    ))
}

/// Returns precomputed barbarian fort loot documents.
pub async fn get_barbarian_forts(
    State(state): State<Arc<AppState>>,
    Query(params): Query<FxHashMap<String, String>>,
) -> Result<impl IntoResponse, ApiError> {
    let request = parse_level_request(&params)?;
    let items = fetch_documents::<RawBarbarianFortDocument, BarbarianFortDocument>(
        state.reports_store.precomputed_barbarian_fort_collection(),
        request.filter(),
        doc! { "kind": 1, "level": 1 },
    )
    .await?;

    Ok((
        StatusCode::OK,
        [("Cache-Control", "public, max-age=3600")],
        Json(BarbarianFortResponse { items }),
    ))
}

/// Returns precomputed Baulur loot documents.
pub async fn get_baulurs(
    State(state): State<Arc<AppState>>,
    Query(params): Query<FxHashMap<String, String>>,
) -> Result<impl IntoResponse, ApiError> {
    let request = parse_kind_request(&params)?;
    let items = fetch_documents::<RawBaulurDocument, BaulurDocument>(
        state.reports_store.precomputed_baulur_collection(),
        request.filter(),
        doc! { "kind": 1 },
    )
    .await?;

    Ok((
        StatusCode::OK,
        [("Cache-Control", "public, max-age=3600")],
        Json(BaulurResponse { items }),
    ))
}

/// Returns precomputed Karuak Ceremony boss loot documents.
pub async fn get_karuak_ceremony(
    State(state): State<Arc<AppState>>,
    Query(params): Query<FxHashMap<String, String>>,
) -> Result<impl IntoResponse, ApiError> {
    let request = parse_kind_request(&params)?;
    let items = fetch_documents::<RawKaruakCeremonyDocument, KaruakCeremonyDocument>(
        state.reports_store.precomputed_karuak_ceremony_collection(),
        request.filter(),
        doc! { "kind": 1 },
    )
    .await?;

    Ok((
        StatusCode::OK,
        [("Cache-Control", "public, max-age=3600")],
        Json(KaruakCeremonyResponse { items }),
    ))
}

/// Returns precomputed Lohar's Trial loot documents.
pub async fn get_lohar_trial(
    State(state): State<Arc<AppState>>,
    Query(params): Query<FxHashMap<String, String>>,
) -> Result<impl IntoResponse, ApiError> {
    let request = parse_kind_request(&params)?;
    let items = fetch_documents::<RawLoharTrialDocument, LoharTrialDocument>(
        state.reports_store.precomputed_lohar_trial_collection(),
        request.filter(),
        doc! { "kind": 1 },
    )
    .await?;

    Ok((
        StatusCode::OK,
        [("Cache-Control", "public, max-age=3600")],
        Json(LoharTrialResponse { items }),
    ))
}

/// Returns precomputed Strange Incidents loot statistics for NPC 70005.
pub async fn get_strange_incidents(
    State(state): State<Arc<AppState>>,
    Query(params): Query<FxHashMap<String, String>>,
) -> Result<impl IntoResponse, ApiError> {
    let request = parse_kind_request(&params)?;
    let items = fetch_documents::<RawStrangeIncidentsDocument, StrangeIncidentsDocument>(
        state.reports_store.precomputed_strange_incidents_collection(),
        doc! { "$and": [{ "kind": 70_005 }, request.filter()] },
        doc! { "kind": 1 },
    )
    .await?;

    Ok((
        StatusCode::OK,
        [("Cache-Control", "public, max-age=3600")],
        Json(StrangeIncidentsResponse { items }),
    ))
}

/// Returns precomputed Kahar treasure loot.
pub async fn get_kahar_treasure(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    let item = fetch_document::<RawKaharTreasureDocument, KaharTreasureDocument>(
        state.reports_store.precomputed_kahar_treasure_collection(),
        doc! { "kind": "all" },
    )
    .await?
    .ok_or_else(|| ApiError::not_found("Kahar treasure data not found"))?;

    Ok((StatusCode::OK, [("Cache-Control", "public, max-age=3600")], Json(item)))
}
