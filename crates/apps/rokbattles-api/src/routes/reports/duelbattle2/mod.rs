use std::sync::Arc;

use axum::{
    Json,
    extract::{Path, Query, State},
    response::IntoResponse,
};
use futures::StreamExt;
use mongodb::{
    bson::doc,
    options::{AggregateOptions, FindOptions},
};
use rustc_hash::FxHashMap;

use self::{
    detail_mapper::{
        build_duelbattle2_detail_filter, build_duelbattle2_detail_projection,
        map_duelbattle2_detail_document,
    },
    list_mapper::{build_duelbattle2_list_pipeline, map_duelbattle2_list_document},
    query::{DuelBattle2Request, parse_duelbattle2_request},
    types::{DuelBattle2DetailResponse, DuelBattle2Response, DuelBattle2RowWithCursor},
};
use crate::{
    error::ApiError,
    routes::{
        governor::common::parse_governor_id_param, me::AccountAccess,
        reports::common::pagination::paginate_cursor_rows,
    },
    state::AppState,
};

mod detail_mapper;
mod list_mapper;
mod query;
mod types;

const PAGE_SIZE: usize = 100;
const FETCH_LIMIT: i64 = PAGE_SIZE as i64 + 1;
// 1 month
const REPORT_DETAIL_CACHE_CONTROL: &str = "public, max-age=2592000";

async fn authorized_receiver(
    state: &AppState,
    access: &AccountAccess,
    governor_id: &str,
) -> Result<String, ApiError> {
    let governor_id = parse_governor_id_param(governor_id)?;
    access.ensure_governor(state, governor_id).await?;
    Ok(format!("player_{governor_id}"))
}

/// Return a paginated list of Olympian Arena duels.
pub async fn get(
    State(state): State<Arc<AppState>>,
    Query(params): Query<FxHashMap<String, String>>,
) -> Result<impl IntoResponse, ApiError> {
    let request = parse_duelbattle2_request(&params)?;
    Ok(([("Cache-Control", "no-store")], Json(load_duels(&state, request, None).await?)))
}

pub(crate) async fn get_mine(
    State(state): State<Arc<AppState>>,
    Path(governor_id): Path<String>,
    Query(params): Query<FxHashMap<String, String>>,
    access: AccountAccess,
) -> Result<Json<DuelBattle2Response>, ApiError> {
    let receiver = authorized_receiver(&state, &access, &governor_id).await?;
    let request = parse_duelbattle2_request(&params)?;
    Ok(Json(load_duels(&state, request, Some(&receiver)).await?))
}

async fn load_duels(
    state: &AppState,
    request: DuelBattle2Request,
    receiver: Option<&str>,
) -> Result<DuelBattle2Response, ApiError> {
    let pipeline = build_duelbattle2_list_pipeline(&request, receiver, FETCH_LIMIT);
    let aggregate_options = AggregateOptions::builder().allow_disk_use(true).build();

    let mut cursor = state
        .reports_store
        .duelbattle2_collection()
        .aggregate(pipeline)
        .with_options(aggregate_options)
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?;

    let mut fetched_documents = 0usize;
    let mut rows: Vec<DuelBattle2RowWithCursor> = Vec::new();
    while let Some(next) = cursor.next().await {
        fetched_documents += 1;
        let document = next.map_err(|error| ApiError::internal(error.to_string()))?;
        if let Some(row) = map_duelbattle2_list_document(&document) {
            rows.push(row);
        }
    }

    let mut paged_rows = paginate_cursor_rows(
        rows,
        fetched_documents,
        PAGE_SIZE,
        request.before_cursor,
        request.after_cursor,
        |row: &DuelBattle2RowWithCursor| row.latest_mail_time,
    );

    let snapshots = super::common::map_context::load_map_snapshots(
        &state.reports_store,
        paged_rows.items.iter().map(|row| row.map_context),
    )
    .await?;
    for row in &mut paged_rows.items {
        (row.item.kvk_mapcode, row.item.kvk_banner) = row.map_context.resolve(&snapshots);
    }

    Ok(DuelBattle2Response {
        items: paged_rows.items.into_iter().map(|row| row.item).collect(),
        next_after: paged_rows.next_after,
        previous_before: paged_rows.previous_before,
    })
}

/// Return all report entries for one Olympian Arena duel team.
pub async fn get_by_id(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let duel_id = parse_duelbattle2_id(&id)?;
    let response = load_duel(&state, duel_id, None).await?;
    Ok(([("Cache-Control", REPORT_DETAIL_CACHE_CONTROL)], Json(response)))
}

pub(crate) async fn get_my_duel(
    State(state): State<Arc<AppState>>,
    Path((governor_id, id)): Path<(String, String)>,
    access: AccountAccess,
) -> Result<Json<DuelBattle2DetailResponse>, ApiError> {
    let receiver = authorized_receiver(&state, &access, &governor_id).await?;
    let duel_id = parse_duelbattle2_id(&id)?;
    Ok(Json(load_duel(&state, duel_id, Some(&receiver)).await?))
}

async fn load_duel(
    state: &AppState,
    duel_id: i64,
    receiver: Option<&str>,
) -> Result<DuelBattle2DetailResponse, ApiError> {
    let options = FindOptions::builder()
        .sort(doc! { "metadata.mail_time": 1 })
        .projection(build_duelbattle2_detail_projection())
        .build();

    let mut cursor = state
        .reports_store
        .duelbattle2_collection()
        .find(build_duelbattle2_detail_filter(duel_id, receiver))
        .with_options(options)
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?;

    let mut items = Vec::new();
    while let Some(next) = cursor.next().await {
        let document = next.map_err(|error| ApiError::internal(error.to_string()))?;
        if let Some(item) = map_duelbattle2_detail_document(&document) {
            items.push(item);
        }
    }

    Ok(DuelBattle2DetailResponse { items })
}

fn parse_duelbattle2_id(raw_id: &str) -> Result<i64, ApiError> {
    raw_id.trim().parse::<i64>().map_err(|_error| ApiError::bad_request("Invalid duel id"))
}

#[cfg(test)]
mod tests {
    use super::parse_duelbattle2_id;

    #[test]
    fn parses_numeric_duel_id() {
        let parsed = parse_duelbattle2_id("42").expect("id should parse");
        assert_eq!(parsed, 42);
    }

    #[test]
    fn trims_duel_id_before_parsing() {
        let parsed = parse_duelbattle2_id("  42  ").expect("id should parse");
        assert_eq!(parsed, 42);
    }

    #[test]
    fn rejects_non_numeric_duel_id() {
        let parsed = parse_duelbattle2_id("abc");
        parsed.expect_err("input should be rejected");
    }
}
