use std::{sync::Arc, time::Duration};

use axum::{
    Json, Router,
    extract::{Query, State},
    http::StatusCode,
    middleware,
    response::IntoResponse,
    routing::get,
};
use futures::StreamExt;
use mongodb::{
    Collection,
    bson::{DateTime, Document, doc, from_document},
    options::FindOptions,
};
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};

use crate::{
    error::ApiError,
    rate_limit::{self, RateLimitMode, RateLimiter},
    state::AppState,
};

const LOOT_BURST: u32 = 10;
const LOOT_REFILL: Duration = Duration::from_millis(200);

/// Public loot categories share a budget even when callers alternate endpoints.
pub(super) fn router(mode: RateLimitMode) -> Router<Arc<AppState>> {
    let limiter = Arc::new(RateLimiter::new(mode, LOOT_BURST, LOOT_REFILL));

    Router::new()
        .route("/barbarians", get(get_barbarians))
        .route("/barbarian-forts", get(get_barbarian_forts))
        .route("/baulurs", get(get_baulurs))
        .route("/karuak-ceremony", get(get_karuak_ceremony))
        .route("/strange-incidents", get(get_strange_incidents))
        .route("/lohars-trial", get(get_lohar_trial))
        .route("/kahars-treasure", get(get_kahar_treasure))
        .route_layer(middleware::from_fn_with_state(limiter, rate_limit::enforce))
}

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

async fn fetch_documents<Raw, Output>(
    collection: &Collection<Document>,
    filter: Document,
    sort: Document,
) -> Result<Vec<Output>, ApiError>
where
    Raw: for<'de> Deserialize<'de> + Into<Output>,
{
    let options = FindOptions::builder().projection(doc! { "_id": 0 }).sort(sort).build();
    let mut cursor = collection
        .find(filter)
        .with_options(options)
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?;
    let mut items = Vec::new();

    while let Some(next) = cursor.next().await {
        let document = next.map_err(|error| ApiError::internal(error.to_string()))?;
        let item = from_document::<Raw>(document)
            .map_err(|error| {
                ApiError::internal(format!("invalid loot explorer document: {error}"))
            })?
            .into();
        items.push(item);
    }

    Ok(items)
}

async fn fetch_document<Raw, Output>(
    collection: &Collection<Document>,
    filter: Document,
) -> Result<Option<Output>, ApiError>
where
    Raw: for<'de> Deserialize<'de> + Into<Output>,
{
    let document = collection
        .find_one(filter)
        .projection(doc! { "_id": 0 })
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?;

    document
        .map(from_document::<Raw>)
        .transpose()
        .map_err(|error| ApiError::internal(format!("invalid loot explorer document: {error}")))
        .map(|document| document.map(Into::into))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LevelRequest {
    kind: Option<i32>,
    levels: Option<Vec<i32>>,
}

impl LevelRequest {
    fn filter(&self) -> Document {
        let mut filter = Document::new();
        if let Some(kind) = self.kind {
            filter.insert("kind", kind);
        }
        if let Some(levels) = &self.levels {
            filter.insert("level", doc! { "$in": levels });
        }

        filter
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct KindRequest {
    kind: Option<i32>,
}

impl KindRequest {
    fn filter(&self) -> Document {
        self.kind.map(|kind| doc! { "kind": kind }).unwrap_or_default()
    }
}

fn parse_level_request(params: &FxHashMap<String, String>) -> Result<LevelRequest, ApiError> {
    Ok(LevelRequest {
        kind: parse_optional_i32(params, "kind")?,
        levels: parse_optional_i32_list(params, "level")?,
    })
}

fn parse_kind_request(params: &FxHashMap<String, String>) -> Result<KindRequest, ApiError> {
    Ok(KindRequest { kind: parse_optional_i32(params, "kind")? })
}

fn parse_optional_i32(
    params: &FxHashMap<String, String>,
    key: &str,
) -> Result<Option<i32>, ApiError> {
    let Some(raw) = params.get(key).map(|value| value.trim()).filter(|value| !value.is_empty())
    else {
        return Ok(None);
    };

    raw.parse::<i32>().map(Some).map_err(|_error| ApiError::bad_request(format!("Invalid {key}")))
}

fn parse_optional_i32_list(
    params: &FxHashMap<String, String>,
    key: &str,
) -> Result<Option<Vec<i32>>, ApiError> {
    let Some(raw) = params.get(key).map(|value| value.trim()).filter(|value| !value.is_empty())
    else {
        return Ok(None);
    };

    let mut parsed = Vec::new();
    for value in raw.split(',').map(str::trim).filter(|value| !value.is_empty()) {
        let parsed_value = value
            .parse::<i32>()
            .map_err(|_error| ApiError::bad_request(format!("Invalid {key}")))?;
        if !parsed.contains(&parsed_value) {
            parsed.push(parsed_value);
        }
    }

    if parsed.is_empty() {
        return Err(ApiError::bad_request(format!("Invalid {key}")));
    }

    Ok(Some(parsed))
}

fn date_time_to_string(value: DateTime) -> String {
    value.try_to_rfc3339_string().unwrap_or_else(|_| value.timestamp_millis().to_string())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct BarbarianResponse {
    items: Vec<BarbarianDocument>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct BarbarianFortResponse {
    items: Vec<BarbarianFortDocument>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct BaulurResponse {
    items: Vec<BaulurDocument>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct KaruakCeremonyResponse {
    items: Vec<KaruakCeremonyDocument>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LoharTrialResponse {
    items: Vec<LoharTrialDocument>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct StrangeIncidentsResponse {
    items: Vec<StrangeIncidentsDocument>,
}

#[derive(Debug, Clone, Deserialize)]
struct RawBarbarianDocument {
    kind: i32,
    level: i32,
    loot: Vec<LootDrop>,
    data: BarbarianData,
    totals: BarbarianTotals,
    refreshed_at: DateTime,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct BarbarianDocument {
    kind: i32,
    level: i32,
    loot: Vec<LootDrop>,
    data: BarbarianData,
    totals: BarbarianTotals,
    refreshed_at: String,
}

impl From<RawBarbarianDocument> for BarbarianDocument {
    fn from(value: RawBarbarianDocument) -> Self {
        Self {
            kind: value.kind,
            level: value.level,
            loot: value.loot,
            data: value.data,
            totals: value.totals,
            refreshed_at: date_time_to_string(value.refreshed_at),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
struct RawBarbarianFortDocument {
    kind: i32,
    level: i32,
    reward_tiers: Vec<RewardTier>,
    data: FortData,
    totals: FortTotals,
    refreshed_at: DateTime,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct BarbarianFortDocument {
    kind: i32,
    level: i32,
    reward_tiers: Vec<RewardTier>,
    data: FortData,
    totals: FortTotals,
    refreshed_at: String,
}

impl From<RawBarbarianFortDocument> for BarbarianFortDocument {
    fn from(value: RawBarbarianFortDocument) -> Self {
        Self {
            kind: value.kind,
            level: value.level,
            reward_tiers: value.reward_tiers,
            data: value.data,
            totals: value.totals,
            refreshed_at: date_time_to_string(value.refreshed_at),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
struct RawBaulurDocument {
    kind: i32,
    resource_pool: BaulurResourcePool,
    roll_pool: BaulurRollPool,
    totals: BaulurTotals,
    refreshed_at: DateTime,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct BaulurDocument {
    kind: i32,
    resource_pool: BaulurResourcePool,
    roll_pool: BaulurRollPool,
    totals: BaulurTotals,
    refreshed_at: String,
}

impl From<RawBaulurDocument> for BaulurDocument {
    fn from(value: RawBaulurDocument) -> Self {
        Self {
            kind: value.kind,
            resource_pool: value.resource_pool,
            roll_pool: value.roll_pool,
            totals: value.totals,
            refreshed_at: date_time_to_string(value.refreshed_at),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
struct RawKaruakCeremonyDocument {
    kind: i32,
    slots: Vec<KaruakCeremonySlot>,
    totals: KaruakCeremonyTotals,
    refreshed_at: DateTime,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct KaruakCeremonyDocument {
    kind: i32,
    slots: Vec<KaruakCeremonySlot>,
    totals: KaruakCeremonyTotals,
    refreshed_at: String,
}

impl From<RawKaruakCeremonyDocument> for KaruakCeremonyDocument {
    fn from(value: RawKaruakCeremonyDocument) -> Self {
        Self {
            kind: value.kind,
            slots: value.slots,
            totals: value.totals,
            refreshed_at: date_time_to_string(value.refreshed_at),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
struct RawLoharTrialDocument {
    kind: i32,
    slots: Vec<BaulurRollSlot>,
    totals: LoharTrialTotals,
    refreshed_at: DateTime,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LoharTrialDocument {
    kind: i32,
    slots: Vec<BaulurRollSlot>,
    totals: LoharTrialTotals,
    refreshed_at: String,
}

impl From<RawLoharTrialDocument> for LoharTrialDocument {
    fn from(value: RawLoharTrialDocument) -> Self {
        Self {
            kind: value.kind,
            slots: value.slots,
            totals: value.totals,
            refreshed_at: date_time_to_string(value.refreshed_at),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
struct RawStrangeIncidentsDocument {
    kind: i32,
    slots: Vec<BaulurRollSlot>,
    totals: StrangeIncidentsTotals,
    refreshed_at: DateTime,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct StrangeIncidentsDocument {
    kind: i32,
    slots: Vec<BaulurRollSlot>,
    totals: StrangeIncidentsTotals,
    refreshed_at: String,
}

impl From<RawStrangeIncidentsDocument> for StrangeIncidentsDocument {
    fn from(value: RawStrangeIncidentsDocument) -> Self {
        Self {
            kind: value.kind,
            slots: value.slots,
            totals: value.totals,
            refreshed_at: date_time_to_string(value.refreshed_at),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
struct RawKaharTreasureDocument {
    kind: String,
    slots: Vec<KaharTreasureSlot>,
    totals: KaharTreasureTotals,
    refreshed_at: DateTime,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct KaharTreasureDocument {
    kind: String,
    slots: Vec<KaharTreasureSlot>,
    totals: KaharTreasureTotals,
    refreshed_at: String,
}

impl From<RawKaharTreasureDocument> for KaharTreasureDocument {
    fn from(value: RawKaharTreasureDocument) -> Self {
        Self {
            kind: value.kind,
            slots: value.slots,
            totals: value.totals,
            refreshed_at: date_time_to_string(value.refreshed_at),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase", deserialize = "snake_case"))]
struct BarbarianData {
    b_type: i32,
    ap_cost: i32,
    honor_points: i32,
    base_xp: i32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase", deserialize = "snake_case"))]
struct FortData {
    ap_cost: i32,
    honor_points: i32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase", deserialize = "snake_case"))]
struct BarbarianTotals {
    results: i64,
    ap_used: i64,
    honor_points_gained: i64,
    xp_gained: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase", deserialize = "snake_case"))]
struct FortTotals {
    results: i64,
    ap_used: i64,
    honor_points_gained: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase", deserialize = "snake_case"))]
struct BaulurTotals {
    results: i64,
    reports: i64,
    duplicate_reports: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase", deserialize = "snake_case"))]
struct KaruakCeremonyTotals {
    results: i64,
    reports: i64,
    duplicate_reports: i64,
    empty_results: i64,
    unmatched_results: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase", deserialize = "snake_case"))]
struct LoharTrialTotals {
    results: i64,
    matched_results: i64,
    ap_used: i64,
    reports: i64,
    duplicate_reports: i64,
    empty_results: i64,
    unmatched_results: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase", deserialize = "snake_case"))]
struct StrangeIncidentsTotals {
    results: i64,
    matched_results: i64,
    reports: i64,
    duplicate_reports: i64,
    empty_results: i64,
    unmatched_results: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase", deserialize = "snake_case"))]
struct KaruakCeremonySlot {
    slot: i32,
    results: i64,
    loot: Vec<LootDrop>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase", deserialize = "snake_case"))]
struct KaharTreasureTotals {
    results: i64,
    ap_used: i64,
    empty_results: i64,
    unmatched_results: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase", deserialize = "snake_case"))]
struct KaharTreasureSlot {
    slot: i32,
    results: i64,
    loot: Vec<LootDrop>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase", deserialize = "snake_case"))]
struct RewardTier {
    tier: i32,
    results: i64,
    receive_rate: f64,
    damage_percentage: NumericRange,
    loot: Vec<LootDrop>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase", deserialize = "snake_case"))]
struct BaulurResourcePool {
    results: i64,
    damage_factor: NumericRange,
    loot: Vec<LootDrop>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase", deserialize = "snake_case"))]
struct BaulurRollPool {
    results: i64,
    matched_results: i64,
    unmatched_results: i64,
    damage_factor: NumericRange,
    slots: Vec<BaulurRollSlot>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase", deserialize = "snake_case"))]
struct BaulurRollSlot {
    slot: i32,
    results: i64,
    no_item_results: i64,
    no_item_rate: f64,
    loot: Vec<LootDrop>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase", deserialize = "snake_case"))]
struct LootDrop {
    #[serde(rename = "type")]
    reward_type: i32,
    sub_type: i32,
    results: i64,
    drop_rate: f64,
    quantity: QuantityRange,
    total_quantity: i64,
    average_quantity: f64,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase", deserialize = "snake_case"))]
struct QuantityRange {
    min: i64,
    max: i64,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase", deserialize = "snake_case"))]
struct NumericRange {
    min: Option<f64>,
    max: Option<f64>,
}

#[cfg(test)]
mod tests {
    use mongodb::bson::{DateTime, doc, from_document};
    use rustc_hash::FxHashMap;

    use super::{
        BaulurDocument, KaharTreasureDocument, KaruakCeremonyDocument, RawBaulurDocument,
        RawKaharTreasureDocument, RawKaruakCeremonyDocument, RawStrangeIncidentsDocument,
        StrangeIncidentsDocument, parse_kind_request, parse_level_request,
    };

    #[test]
    fn strange_incidents_document_serializes_six_optional_slots() {
        let raw = from_document::<RawStrangeIncidentsDocument>(doc! {
            "kind": 70_005,
            "slots": (1..=6).map(|slot| doc! {
                "slot": slot, "results": 2_i64,
                "no_item_results": 1_i64, "no_item_rate": 0.5,
                "loot": [{ "type": 2, "sub_type": 8450, "results": 1_i64,
                    "drop_rate": 0.5, "quantity": { "min": 2_i64, "max": 2_i64 },
                    "total_quantity": 2_i64, "average_quantity": 2.0 }],
            }).collect::<Vec<_>>(),
            "totals": { "results": 3_i64, "matched_results": 2_i64,
                "reports": 2_i64, "duplicate_reports": 0_i64,
                "empty_results": 0_i64, "unmatched_results": 1_i64 },
            "refreshed_at": DateTime::from_millis(1_783_480_000_000),
        })
        .expect("raw Strange Incidents document");
        let json = serde_json::to_value(StrangeIncidentsDocument::from(raw)).expect("API JSON");
        assert_eq!(json["kind"], 70_005);
        assert_eq!(json["slots"].as_array().expect("slots").len(), 6);
        assert_eq!(json["slots"][0]["noItemRate"], 0.5);
        assert_eq!(json["slots"][0]["loot"][0]["subType"], 8450);
        assert_eq!(json["totals"]["matchedResults"], 2);
        assert_eq!(json["totals"]["unmatchedResults"], 1);
        assert!(json["refreshedAt"].as_str().is_some_and(|date| date.starts_with("2026-07-08T")));
    }

    #[test]
    fn parse_level_request_accepts_kind_and_comma_separated_levels() {
        let params = FxHashMap::from_iter([
            ("kind".to_string(), "38".to_string()),
            ("level".to_string(), "38, 39,38".to_string()),
        ]);

        let request = parse_level_request(&params).expect("request should parse");

        assert_eq!(request.kind, Some(38));
        assert_eq!(request.levels, Some(vec![38, 39]));
    }

    #[test]
    fn parse_kind_request_rejects_invalid_kind() {
        let params = FxHashMap::from_iter([("kind".to_string(), "abc".to_string())]);

        parse_kind_request(&params).expect_err("input should be rejected");
    }

    #[test]
    fn kahar_treasure_document_serializes_five_slots_in_camel_case() {
        let raw = from_document::<RawKaharTreasureDocument>(doc! {
            "kind": "all",
            "slots": (1..=5).map(|slot| doc! {
                "slot": slot,
                "results": 16_i64,
                "loot": [{
                    "type": 2,
                    "sub_type": 74,
                    "results": 12_i64,
                    "drop_rate": 0.75,
                    "quantity": { "min": 1_i64, "max": 1_i64 },
                    "total_quantity": 12_i64,
                    "average_quantity": 1.0,
                }],
            }).collect::<Vec<_>>(),
            "totals": {
                "results": 16_i64, "ap_used": 3_200_i64,
                "empty_results": 1_i64, "unmatched_results": 2_i64,
            },
            "refreshed_at": DateTime::from_millis(1_783_480_000_000),
        })
        .expect("raw Kahar treasure document");

        let json = serde_json::to_value(KaharTreasureDocument::from(raw)).expect("API JSON");

        assert_eq!(json["kind"], "all");
        assert_eq!(json["totals"]["results"], 16);
        assert_eq!(json["totals"]["apUsed"], 3_200);
        assert_eq!(json["totals"]["emptyResults"], 1);
        assert_eq!(json["totals"]["unmatchedResults"], 2);

        assert!(json["refreshedAt"].as_str().expect("timestamp").starts_with("2026-07-08T"));
        assert!(json.get("loot").is_none());

        let slots = json["slots"].as_array().expect("slots");

        assert_eq!(slots.len(), 5);

        for (index, slot) in slots.iter().enumerate() {
            assert_eq!(slot["slot"], index + 1);
            assert_eq!(slot["results"], 16);

            let reward = &slot["loot"][0];

            assert_eq!(reward["subType"], 74);
            assert_eq!(reward["results"], 12);
            assert_eq!(reward["dropRate"], 0.75);
            assert_eq!(reward["totalQuantity"], 12);
            assert_eq!(reward["averageQuantity"], 1.0);
        }
    }

    #[test]
    fn baulur_document_serializes_five_rolls_in_camel_case() {
        let raw = from_document::<RawBaulurDocument>(doc! {
            "kind": 102_000_055,
            "resource_pool": {
                "results": 1_i64,
                "damage_factor": { "min": 1.0, "max": 1.0 },
                "loot": [],
            },
            "roll_pool": {
                "results": 10_i64, "matched_results": 9_i64, "unmatched_results": 1_i64,
                "damage_factor": { "min": 1.01, "max": 100.0 },
                "slots": (1..=5).map(|slot| doc! {
                    "slot": slot, "results": 3_i64,
                    "no_item_results": 6_i64, "no_item_rate": 2.0 / 3.0, "loot": [],
                }).collect::<Vec<_>>(),
            },
            "totals": { "results": 11_i64, "reports": 2_i64, "duplicate_reports": 1_i64 },
            "refreshed_at": DateTime::from_millis(1_783_480_000_000),
        })
        .expect("raw Baulur document");
        let json = serde_json::to_value(BaulurDocument::from(raw)).expect("API JSON");
        let roll = json.get("rollPool").expect("roll pool");
        assert_eq!(roll.get("slots").and_then(serde_json::Value::as_array).map(Vec::len), Some(5));
        assert_eq!(roll.get("matchedResults"), Some(&serde_json::json!(9)));
        let slot = roll
            .get("slots")
            .and_then(serde_json::Value::as_array)
            .and_then(|slots| slots.first())
            .expect("slot");
        assert_eq!(slot.get("noItemResults"), Some(&serde_json::json!(6)));
        assert!(roll.get("itemCounts").is_none());
        assert!(slot.get("receiveRate").is_none());
        assert!(json.get("resourcePool").is_some());
        assert!(json.get("lootPools").is_none());
    }

    #[test]
    fn lohar_document_serializes_optional_slots_and_ap_totals() {
        let raw = from_document::<super::RawLoharTrialDocument>(doc! {
            "kind": 111_i64,
            "slots": [{
                "slot": 3, "results": 2_i64,
                "no_item_results": 1_i64, "no_item_rate": 0.5,
                "loot": [{
                    "type": 2, "sub_type": 10370, "results": 1_i64, "drop_rate": 0.5,
                    "quantity": { "min": 3_i64, "max": 3_i64 },
                    "total_quantity": 3_i64, "average_quantity": 3.0,
                }],
            }],
            "totals": {
                "results": 3_i64, "matched_results": 2_i64, "ap_used": 450_i64,
                "reports": 2_i64, "duplicate_reports": 1_i64,
                "empty_results": 0_i64, "unmatched_results": 1_i64,
            },
            "refreshed_at": mongodb::bson::DateTime::from_millis(0),
        })
        .expect("stored Lohar data");
        let json = serde_json::to_value(super::LoharTrialDocument::from(raw)).expect("API JSON");
        assert_eq!(json["kind"], 111);
        assert_eq!(json["totals"]["apUsed"], 450);
        assert_eq!(json["totals"]["matchedResults"], 2);
        assert_eq!(json["totals"]["unmatchedResults"], 1);
        assert_eq!(json["slots"][0]["noItemRate"], 0.5);
        assert_eq!(json["slots"][0]["loot"][0]["subType"], 10370);
        assert!(json["refreshedAt"].is_string());
    }

    #[test]
    fn karuak_document_serializes_slots_and_excluded_result_counts() {
        let raw = from_document::<RawKaruakCeremonyDocument>(doc! {
            "kind": 30_005,
            "slots": (1..=5).map(|slot| doc! {
                "slot": slot, "results": 2_i64,
                "loot": [{
                    "type": 2, "sub_type": 147,
                    "results": 2_i64, "drop_rate": 1.0,
                    "quantity": { "min": 30_i64, "max": 30_i64 },
                    "total_quantity": 60_i64, "average_quantity": 30.0,
                }],
            }).collect::<Vec<_>>(),
            "totals": {
                "results": 2_i64, "reports": 3_i64, "duplicate_reports": 1_i64,
                "empty_results": 1_i64, "unmatched_results": 0_i64,
            },
            "refreshed_at": DateTime::from_millis(1_783_480_000_000),
        })
        .expect("raw Karuak document");

        let json = serde_json::to_value(KaruakCeremonyDocument::from(raw)).expect("API JSON");
        let slots = json.get("slots").and_then(serde_json::Value::as_array).expect("slots");

        assert_eq!(slots.len(), 5);

        for (index, slot) in slots.iter().enumerate() {
            assert_eq!(slot.get("slot"), Some(&serde_json::json!(index + 1)));
            assert_eq!(slot.get("results"), Some(&serde_json::json!(2)));

            let loot = slot.get("loot").and_then(serde_json::Value::as_array).expect("loot");
            let item = loot.first().expect("item");

            assert_eq!(item.get("subType"), Some(&serde_json::json!(147)));
            assert_eq!(item.get("dropRate"), Some(&serde_json::json!(1.0)));
            assert_eq!(item.get("totalQuantity"), Some(&serde_json::json!(60)));
            assert!(slot.get("noItemRate").is_none());
        }

        let totals = json.get("totals").expect("totals");
        assert_eq!(totals.get("duplicateReports"), Some(&serde_json::json!(1)));
        assert_eq!(totals.get("emptyResults"), Some(&serde_json::json!(1)));
        assert_eq!(totals.get("unmatchedResults"), Some(&serde_json::json!(0)));

        assert!(json.get("loot").is_none());
        assert!(
            json.get("refreshedAt")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|date| date.starts_with("2026-07-08T"))
        );
    }
}

#[cfg(test)]
mod rate_limit_tests {
    use axum::{
        body::Body,
        http::{Request, header},
    };
    use futures::future::join_all;
    use tower::ServiceExt;

    use super::*;
    use crate::{
        build_router,
        db::{
            GameLocalizationStore, GameQueryStore, MongoAuthStore, ReportsStore,
            TerritoryPlannerV2Store,
        },
        state::DiscordOAuthConfig,
    };

    async fn app(mode: RateLimitMode) -> Router {
        // Use invalid queries to exercise real routing without database access.
        let database = mongodb::Client::with_uri_str("mongodb://127.0.0.1:1")
            .await
            .expect("construct client")
            .database("unused");
        let state = AppState::new(
            Arc::new(MongoAuthStore::new(database.clone())),
            GameQueryStore::new(database.clone()),
            GameLocalizationStore::new(database.clone()),
            ReportsStore::new(database.clone()),
            TerritoryPlannerV2Store::new(database),
            DiscordOAuthConfig {
                client_id: "unused".into(),
                client_secret: "unused".into(),
                redirect_uri: "https://example.com/callback".into(),
            },
            None,
        );

        build_router(Arc::new(state), mode)
    }

    async fn request(app: &Router, path: &str, ip: Option<&str>) -> axum::response::Response {
        let mut request = Request::builder().uri(path);

        if let Some(ip) = ip {
            request = request.header("cf-connecting-ip", ip);
        }

        app.clone().oneshot(request.body(Body::empty()).expect("request")).await.expect("response")
    }

    #[tokio::test]
    async fn public_loot_routes_require_cloudflare_identity() {
        let app = app(RateLimitMode::Cloudflare).await;
        for endpoint in [
            "barbarians",
            "barbarian-forts",
            "baulurs",
            "karuak-ceremony",
            "strange-incidents",
            "lohars-trial",
            "kahars-treasure",
        ] {
            let path = format!("/v1/global/loot-explorer/{endpoint}");
            assert_eq!(
                request(&app, &path, None).await.status(),
                StatusCode::FORBIDDEN,
                "{endpoint}"
            );
        }

        assert_eq!(request(&app, "/health", None).await.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn loot_categories_share_a_budget_and_local_mode_bypasses_it() {
        let cloudflare = app(RateLimitMode::Cloudflare).await;
        let local = app(RateLimitMode::Local).await;
        let paths = [
            "/v1/global/loot-explorer/barbarians?kind=invalid",
            "/v1/global/loot-explorer/baulurs?kind=invalid",
        ];

        for response in
            join_all((0..LOOT_BURST * 2).map(|i| request(&local, paths[i as usize % 2], None)))
                .await
        {
            assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        }

        let responses = join_all(
            (0..LOOT_BURST * 2)
                .map(|i| request(&cloudflare, paths[i as usize % 2], Some("192.0.2.1"))),
        )
        .await;
        assert!(responses.iter().all(|response| matches!(
            response.status(),
            StatusCode::BAD_REQUEST | StatusCode::TOO_MANY_REQUESTS
        )));
        let rejected = responses
            .iter()
            .find(|response| response.status() == StatusCode::TOO_MANY_REQUESTS)
            .expect("shared loot budget");
        assert_eq!(rejected.headers()[header::CACHE_CONTROL], "no-store");
        assert!(rejected.headers().contains_key(header::RETRY_AFTER));
        assert_eq!(
            request(&cloudflare, paths[0], Some("192.0.2.2")).await.status(),
            StatusCode::BAD_REQUEST
        );
    }
}
