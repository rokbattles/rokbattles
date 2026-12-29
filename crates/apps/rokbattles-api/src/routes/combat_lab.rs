use std::{
    collections::BTreeMap,
    sync::{Arc, LazyLock},
    time::Duration,
};

use axum::{
    Json, Router,
    extract::{Query, State},
    http::StatusCode,
    middleware,
    response::IntoResponse,
    routing::get,
};
use futures::{TryStream, TryStreamExt};
use mongodb::bson::raw::RawArrayBuf;
use mongodb::{
    Collection,
    bson::{Bson, DateTime, Document, doc},
    options::FindOneOptions,
};
use rokbattles_bson::{bson_to_f64, bson_to_i64};
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize, Serializer, ser::SerializeSeq};

use crate::{
    db::ReportsStore,
    error::ApiError,
    rate_limit::{self, RateLimitMode, RateLimiter},
    state::AppState,
};

pub(super) fn router(mode: RateLimitMode) -> Router<Arc<AppState>> {
    let limiter = Arc::new(RateLimiter::new(mode, 2, Duration::from_millis(500)));

    Router::new()
        .route("/global/combat-lab", get(get_pairing))
        .route("/global/combat-lab/rankings", get(get_rankings))
        .route("/global/combat-lab/presoc", get(get_pairing_presoc))
        .route("/global/combat-lab/rankings/presoc", get(get_rankings_presoc))
        .route_layer(middleware::from_fn_with_state(limiter, rate_limit::enforce))
}

const ARMAMENTS_YAML: &str = include_str!("../../../../../datasets/armaments.yaml");
static ARMAMENT_MAXIMUMS: LazyLock<Option<BTreeMap<i64, f64>>> =
    LazyLock::new(|| read_armament_maximums().ok());

fn parse_required_i64(params: &FxHashMap<String, String>, key: &str) -> Result<i64, ApiError> {
    let Some(raw) = params.get(key).map(|value| value.trim()).filter(|value| !value.is_empty())
    else {
        return Err(ApiError::bad_request(format!("Missing {key}")));
    };
    let value =
        raw.parse::<i64>().map_err(|_error| ApiError::bad_request(format!("Invalid {key}")))?;
    if value <= 0 {
        return Err(ApiError::bad_request(format!("Invalid {key}")));
    }
    Ok(value)
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct DrastcScore {
    samples: i64,
    breakdown: DrastcCategories,
    overall: f64,
    confidence: DrastcConfidence,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all(deserialize = "snake_case", serialize = "camelCase"))]
struct DrastcConfidence {
    score: f64,
    unique_governors: i64,
    effective_governors: f64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct DrastcCategories {
    damage: CategoryScore,
    rage: CategoryScore,
    assist: CategoryScore,
    sustainability: CategoryScore,
    trade: CategoryScore,
    consistency: CategoryScore,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct CategoryScore {
    value: f64,
    p10: f64,
    p90: f64,
    score: f64,
}

struct CombatLabSeason<'a> {
    pairings: &'a Collection<Document>,
    rankings: &'a Collection<Document>,
    // DRASTC confidence is stored on a 0–10 scale.
    min_confidence: f64,
}

impl<'a> CombatLabSeason<'a> {
    fn soc(store: &'a ReportsStore) -> Self {
        Self {
            pairings: store.precomputed_commander_pairings_v2_collection(),
            rankings: store.precomputed_drastc_collection(),
            min_confidence: 4.0,
        }
    }

    fn pre_soc(store: &'a ReportsStore) -> Self {
        Self {
            pairings: store.precomputed_commander_pairings_v2_presoc_collection(),
            rankings: store.precomputed_drastc_presoc_collection(),
            min_confidence: 2.0,
        }
    }

    fn pairing_drastc(&self, root: &Document) -> Result<Option<DrastcScore>, ApiError> {
        let drastc = root.get("d").map(map_drastc).transpose()?;
        Ok(drastc.filter(|score| score.confidence.score >= self.min_confidence))
    }

    fn rankings_filter(&self) -> Document {
        doc! { "drastc.confidence.score": { "$gte": self.min_confidence } }
    }
}

/// Return one completed compact Combat Lab generation.
pub async fn get_pairing(
    State(state): State<Arc<AppState>>,
    Query(params): Query<FxHashMap<String, String>>,
) -> Result<impl IntoResponse, ApiError> {
    pairing_response(CombatLabSeason::soc(&state.reports_store), &params).await
}

/// Return one completed pre-SoC Combat Lab generation.
pub async fn get_pairing_presoc(
    State(state): State<Arc<AppState>>,
    Query(params): Query<FxHashMap<String, String>>,
) -> Result<impl IntoResponse, ApiError> {
    pairing_response(CombatLabSeason::pre_soc(&state.reports_store), &params).await
}

async fn pairing_response(
    season: CombatLabSeason<'_>,
    params: &FxHashMap<String, String>,
) -> Result<impl IntoResponse + use<>, ApiError> {
    let primary = parse_required_i64(params, "primary")?;
    let secondary = parse_required_i64(params, "secondary")?;
    if primary == secondary {
        return Err(ApiError::bad_request("Commanders must be different"));
    }

    let collection = season.pairings;
    let root_options =
        FindOneOptions::builder().projection(doc! { "_id": 0 }).sort(doc! { "g": -1 }).build();
    let Some(root) = collection
        .find_one(doc! { "k": 0_i64, "p": primary, "s": secondary })
        .with_options(root_options)
        .await
        .map_err(internal_mongo)?
    else {
        return Err(ApiError::not_found("pairing not found"));
    };
    let generation = root
        .get_datetime("g")
        .copied()
        .map_err(|error| ApiError::internal(format!("invalid Combat Lab generation: {error}")))?;
    let summaries = root
        .get_array("r")
        .cloned()
        .map_err(|error| ApiError::internal(format!("invalid Combat Lab summaries: {error}")))?;
    let drastc = season.pairing_drastc(&root)?;
    let armament_maximums = ARMAMENT_MAXIMUMS
        .as_ref()
        .ok_or_else(|| ApiError::internal("invalid embedded armament dataset"))?;

    let cursor = collection
        .clone_with_type::<PairingChunk>()
        .find(doc! {
            "k": { "$in": [1_i64, 2_i64] },
            "p": primary,
            "s": secondary,
            "g": generation,
        })
        .projection(doc! { "_id": 0, "k": 1, "v": 1 })
        .sort(doc! { "k": 1, "m": 1, "q": 1 })
        .await
        .map_err(internal_mongo)?;
    let chunks = PairingChunks::from_stream(cursor).await?;

    let response = CombatLabV2Response {
        generated_at_ms: generation.timestamp_millis(),
        pairing: Pairing { primary_commander_id: primary, secondary_commander_id: secondary },
        drastc,
        summaries,
        performance: chunks.performance,
        loadouts: chunks.loadouts,
        armament_maximums,
    };
    Ok((StatusCode::OK, [("Cache-Control", "public, max-age=3600")], Json(response)))
}

/// Return DRASTC rankings from the v2 materialized score collection.
pub async fn get_rankings(
    State(state): State<Arc<AppState>>,
    Query(params): Query<FxHashMap<String, String>>,
) -> Result<impl IntoResponse, ApiError> {
    rankings_response(CombatLabSeason::soc(&state.reports_store), &params).await
}

/// Return pre-SoC DRASTC rankings.
pub async fn get_rankings_presoc(
    State(state): State<Arc<AppState>>,
    Query(params): Query<FxHashMap<String, String>>,
) -> Result<impl IntoResponse, ApiError> {
    rankings_response(CombatLabSeason::pre_soc(&state.reports_store), &params).await
}

async fn rankings_response(
    season: CombatLabSeason<'_>,
    params: &FxHashMap<String, String>,
) -> Result<impl IntoResponse + use<>, ApiError> {
    let request = parse_rankings_request(params)?;
    let collection = season.rankings.clone_with_type::<RawCombatLabRankingDocument>();
    let cursor = collection
        .find(season.rankings_filter())
        .projection(rankings_projection())
        .await
        .map_err(internal_mongo)?;
    let mut documents: Vec<RawCombatLabRankingDocument> =
        cursor.try_collect().await.map_err(internal_mongo)?;
    request.sort(&mut documents);

    Ok((
        StatusCode::OK,
        [("Cache-Control", "public, max-age=3600")],
        Json(CombatLabRankingsResponse::from(documents)),
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RankingsRequest {
    sort_by: RankingsSort,
    direction: RankingsDirection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RankingsSort {
    Overall,
    Damage,
    Rage,
    Assist,
    Sustainability,
    Trade,
    Consistency,
}

impl RankingsSort {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "overall" => Some(Self::Overall),
            "damage" => Some(Self::Damage),
            "rage" => Some(Self::Rage),
            "assist" => Some(Self::Assist),
            "sustainability" => Some(Self::Sustainability),
            "trade" => Some(Self::Trade),
            "consistency" => Some(Self::Consistency),
            _ => None,
        }
    }

    fn score(self, score: &RawCombatLabRankingScore) -> f64 {
        match self {
            Self::Overall => score.overall,
            Self::Damage => score.breakdown.damage.score,
            Self::Rage => score.breakdown.rage.score,
            Self::Assist => score.breakdown.assist.score,
            Self::Sustainability => score.breakdown.sustainability.score,
            Self::Trade => score.breakdown.trade.score,
            Self::Consistency => score.breakdown.consistency.score,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RankingsDirection {
    Ascending,
    Descending,
}

impl RankingsDirection {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "asc" => Some(Self::Ascending),
            "desc" => Some(Self::Descending),
            _ => None,
        }
    }
}

impl RankingsRequest {
    // All rows are returned. Sorting the projected values in place avoids
    // buffering the larger score documents for a blocking sort in MongoDB.
    fn sort(self, documents: &mut [RawCombatLabRankingDocument]) {
        documents.sort_unstable_by(|left, right| {
            let a = self.sort_by.score(&left.drastc);
            let b = self.sort_by.score(&right.drastc);
            // As in MongoDB, NaN sorts before other numbers and signed zeros tie.
            let order = a.partial_cmp(&b).unwrap_or_else(|| b.is_nan().cmp(&a.is_nan()));
            let order = match self.direction {
                RankingsDirection::Ascending => order,
                RankingsDirection::Descending => order.reverse(),
            };
            order
                .then_with(|| left.primary_commander_id.cmp(&right.primary_commander_id))
                .then_with(|| left.secondary_commander_id.cmp(&right.secondary_commander_id))
        });
    }
}

fn parse_rankings_request(params: &FxHashMap<String, String>) -> Result<RankingsRequest, ApiError> {
    let sort_by = params.get("sort").map_or(Ok(RankingsSort::Overall), |value| {
        RankingsSort::parse(value.trim()).ok_or_else(|| ApiError::bad_request("Invalid sort"))
    })?;
    let direction = params.get("direction").map_or(Ok(RankingsDirection::Descending), |value| {
        RankingsDirection::parse(value.trim())
            .ok_or_else(|| ApiError::bad_request("Invalid direction"))
    })?;
    Ok(RankingsRequest { sort_by, direction })
}

fn rankings_projection() -> Document {
    doc! {
        "_id": 0,
        "primary_commander_id": 1,
        "secondary_commander_id": 1,
        "refreshed_at": 1,
        "drastc.overall": 1,
        "drastc.confidence": 1,
        "drastc.breakdown.damage.score": 1,
        "drastc.breakdown.rage.score": 1,
        "drastc.breakdown.assist.score": 1,
        "drastc.breakdown.sustainability.score": 1,
        "drastc.breakdown.trade.score": 1,
        "drastc.breakdown.consistency.score": 1,
    }
}

#[derive(Debug, Default)]
struct PairingChunks {
    performance: ChunkValues,
    loadouts: ChunkValues,
}

#[derive(Deserialize)]
struct PairingChunk {
    #[serde(rename = "k")]
    kind: Bson,
    #[serde(rename = "v")]
    values: RawArrayBuf,
}

/// Keep the compact tuples in BSON until JSON encoding. Flatten only the
/// outer chunk boundary, preserving the order and nesting of every row.
#[derive(Debug, Default)]
struct ChunkValues(Vec<RawArrayBuf>);

impl Serialize for ChunkValues {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut rows = serializer.serialize_seq(None)?;
        for chunk in &self.0 {
            for row in chunk {
                rows.serialize_element(&row.map_err(serde::ser::Error::custom)?)?;
            }
        }
        rows.end()
    }
}

impl PairingChunks {
    async fn from_stream<S>(mut chunks: S) -> Result<Self, ApiError>
    where
        S: TryStream<Ok = PairingChunk, Error = mongodb::error::Error> + Unpin,
    {
        let mut result = Self::default();
        while let Some(chunk) = chunks.try_next().await.map_err(internal_mongo)? {
            match bson_to_i64(&chunk.kind) {
                Some(1) => result.performance.0.push(chunk.values),
                Some(2) => result.loadouts.0.push(chunk.values),
                Some(_) => {}
                None => return Err(ApiError::internal("invalid compact Combat Lab chunk kind")),
            }
        }
        Ok(result)
    }
}

fn map_drastc(value: &Bson) -> Result<DrastcScore, ApiError> {
    let values = tuple(value, "DRASTC")?;
    let categories = values
        .get(5)
        .and_then(Bson::as_array)
        .ok_or_else(|| ApiError::internal("compact DRASTC categories are missing"))?;
    let category = |index| -> Result<CategoryScore, ApiError> {
        let values = categories
            .get(index)
            .ok_or_else(|| ApiError::internal("compact DRASTC category is missing"))?;
        let values = tuple(values, "DRASTC category")?;
        Ok(CategoryScore {
            value: tuple_f64(values, 0)?,
            p10: tuple_f64(values, 1)?,
            p90: tuple_f64(values, 2)?,
            score: tuple_f64(values, 3)?,
        })
    };

    Ok(DrastcScore {
        samples: tuple_i64(values, 0)?,
        overall: tuple_f64(values, 1)?,
        confidence: DrastcConfidence {
            score: tuple_f64(values, 2)?,
            unique_governors: tuple_i64(values, 3)?,
            effective_governors: tuple_f64(values, 4)?,
        },
        breakdown: DrastcCategories {
            damage: category(0)?,
            rage: category(1)?,
            assist: category(2)?,
            sustainability: category(3)?,
            trade: category(4)?,
            consistency: category(5)?,
        },
    })
}

fn tuple<'a>(value: &'a Bson, label: &str) -> Result<&'a [Bson], ApiError> {
    value
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| ApiError::internal(format!("compact {label} is not an array")))
}

fn tuple_i64(values: &[Bson], index: usize) -> Result<i64, ApiError> {
    values
        .get(index)
        .and_then(bson_to_i64)
        .ok_or_else(|| ApiError::internal(format!("compact tuple index {index} is not an integer")))
}

fn tuple_f64(values: &[Bson], index: usize) -> Result<f64, ApiError> {
    values
        .get(index)
        .and_then(bson_to_f64)
        .ok_or_else(|| ApiError::internal(format!("compact tuple index {index} is not numeric")))
}

fn internal_mongo(error: mongodb::error::Error) -> ApiError {
    ApiError::internal(error.to_string())
}

fn date_time_to_string(value: DateTime) -> String {
    value.try_to_rfc3339_string().unwrap_or_else(|_| value.timestamp_millis().to_string())
}

#[derive(Debug, Clone, Deserialize)]
struct RawCombatLabRankingDocument {
    primary_commander_id: i64,
    secondary_commander_id: i64,
    refreshed_at: DateTime,
    drastc: RawCombatLabRankingScore,
}

#[derive(Debug, Clone, Deserialize)]
struct RawCombatLabRankingScore {
    breakdown: RawCombatLabRankingBreakdown,
    overall: f64,
    confidence: DrastcConfidence,
}

#[derive(Debug, Clone, Deserialize)]
struct RawCombatLabRankingBreakdown {
    damage: RawCombatLabRankingCategory,
    rage: RawCombatLabRankingCategory,
    assist: RawCombatLabRankingCategory,
    sustainability: RawCombatLabRankingCategory,
    trade: RawCombatLabRankingCategory,
    consistency: RawCombatLabRankingCategory,
}

#[derive(Debug, Clone, Copy, Deserialize)]
struct RawCombatLabRankingCategory {
    score: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CombatLabRankingsResponse {
    items: Vec<CombatLabRankingDocument>,
    refreshed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CombatLabRankingDocument {
    primary_commander_id: i64,
    secondary_commander_id: i64,
    drastc: CombatLabRankingScore,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CombatLabRankingScore {
    breakdown: CombatLabRankingBreakdown,
    overall: f64,
    confidence: DrastcConfidence,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
struct CombatLabRankingBreakdown {
    damage: f64,
    rage: f64,
    assist: f64,
    sustainability: f64,
    trade: f64,
    consistency: f64,
}

impl From<RawCombatLabRankingDocument> for CombatLabRankingDocument {
    fn from(value: RawCombatLabRankingDocument) -> Self {
        let breakdown = value.drastc.breakdown;
        Self {
            primary_commander_id: value.primary_commander_id,
            secondary_commander_id: value.secondary_commander_id,
            drastc: CombatLabRankingScore {
                breakdown: CombatLabRankingBreakdown {
                    damage: breakdown.damage.score,
                    rage: breakdown.rage.score,
                    assist: breakdown.assist.score,
                    sustainability: breakdown.sustainability.score,
                    trade: breakdown.trade.score,
                    consistency: breakdown.consistency.score,
                },
                overall: value.drastc.overall,
                confidence: value.drastc.confidence,
            },
        }
    }
}

impl From<Vec<RawCombatLabRankingDocument>> for CombatLabRankingsResponse {
    fn from(documents: Vec<RawCombatLabRankingDocument>) -> Self {
        let refreshed_at =
            documents.iter().map(|document| document.refreshed_at).max().map(date_time_to_string);
        let items = documents.into_iter().map(Into::into).collect();
        Self { items, refreshed_at }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CombatLabV2Response<'a> {
    generated_at_ms: i64,
    pairing: Pairing,
    drastc: Option<DrastcScore>,
    summaries: Vec<Bson>,
    performance: ChunkValues,
    loadouts: ChunkValues,
    armament_maximums: &'a BTreeMap<i64, f64>,
}

fn read_armament_maximums() -> Result<BTreeMap<i64, f64>, yaml_serde::Error> {
    let dataset: ArmamentDataset = yaml_serde::from_str(ARMAMENTS_YAML)?;
    Ok(dataset
        .armaments
        .into_iter()
        .filter_map(|(id, definition)| {
            let maximum = definition.max_roll?;
            (id > 0 && maximum.is_finite() && maximum >= 0.0).then_some((id, maximum))
        })
        .collect())
}

#[derive(Deserialize)]
struct ArmamentDataset {
    armaments: BTreeMap<i64, ArmamentDefinition>,
}

#[derive(Deserialize)]
struct ArmamentDefinition {
    max_roll: Option<f64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Pairing {
    primary_commander_id: i64,
    secondary_commander_id: i64,
}

#[cfg(test)]
mod tests {
    use axum::{
        body::{Body, to_bytes},
        http::{Request, header},
        response::Response,
    };
    use serde_json::json;
    use tower::ServiceExt;

    use super::*;
    use crate::{
        build_router,
        db::{GameLocalizationStore, GameQueryStore, MongoAuthStore, TerritoryPlannerV2Store},
        state::DiscordOAuthConfig,
    };

    // Invalid pairing/ranking queries reach validation without accessing MongoDB.
    const INVALID_REQUESTS: [&str; 4] = [
        "/v2/global/combat-lab",
        "/v2/global/combat-lab/presoc",
        "/v2/global/combat-lab/rankings?sort=invalid",
        "/v2/global/combat-lab/rankings/presoc?sort=invalid",
    ];

    async fn test_router(mode: RateLimitMode) -> Router {
        let client = mongodb::Client::with_uri_str("mongodb://127.0.0.1:1")
            .await
            .expect("construct client without connecting");
        let database = client.database("unused");
        let state = Arc::new(AppState::new(
            Arc::new(MongoAuthStore::new(database.clone())),
            GameQueryStore::new(database.clone()),
            GameLocalizationStore::new(database.clone()),
            ReportsStore::new(database.clone()),
            TerritoryPlannerV2Store::new(database),
            DiscordOAuthConfig {
                client_id: String::new(),
                client_secret: String::new(),
                redirect_uri: String::new(),
            },
            None,
        ));

        // Any database lookup fails immediately without depending on a server timeout.
        client.shutdown().await;
        build_router(state, mode)
    }

    async fn request(app: &Router, uri: &str, ip: Option<&str>) -> Response {
        let mut request = Request::builder().uri(uri);
        if let Some(ip) = ip {
            request = request.header("cf-connecting-ip", ip);
        }

        app.clone().oneshot(request.body(Body::empty()).expect("request")).await.expect("response")
    }

    #[tokio::test]
    async fn combat_lab_routes_share_a_two_request_client_budget() {
        let app = test_router(RateLimitMode::Cloudflare).await;

        for uri in INVALID_REQUESTS {
            assert_eq!(request(&app, uri, None).await.status(), StatusCode::FORBIDDEN);
        }

        let ip = Some("192.0.2.1");
        for uri in &INVALID_REQUESTS[..2] {
            assert_eq!(request(&app, uri, ip).await.status(), StatusCode::BAD_REQUEST);
        }

        for uri in &INVALID_REQUESTS[2..] {
            let response = request(&app, uri, ip).await;
            assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
            assert_eq!(response.headers()[header::RETRY_AFTER], "1");
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        }

        assert_eq!(
            request(&app, INVALID_REQUESTS[2], Some("192.0.2.2")).await.status(),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(request(&app, "/health", None).await.status(), StatusCode::OK);

        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(request(&app, INVALID_REQUESTS[3], ip).await.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn combat_lab_local_mode_leaves_routes_unlimited() {
        let app = test_router(RateLimitMode::Local).await;

        for uri in INVALID_REQUESTS {
            assert_eq!(request(&app, uri, None).await.status(), StatusCode::BAD_REQUEST);
        }
    }

    #[tokio::test]
    async fn rankings_distinguish_invalid_queries_from_storage_failures() {
        let app = test_router(RateLimitMode::Local).await;
        for suffix in ["", "/presoc"] {
            for (query, status, error) in [
                ("sort=unknown", StatusCode::BAD_REQUEST, "Invalid sort"),
                ("sort=trade&direction=up", StatusCode::BAD_REQUEST, "Invalid direction"),
                (
                    "sort=trade&direction=asc",
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal-server-error",
                ),
            ] {
                let uri = format!("/v2/global/combat-lab/rankings{suffix}?{query}");
                let response = request(&app, &uri, None).await;
                assert_eq!(response.status(), status, "{uri}");
                assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
                let body = to_bytes(response.into_body(), 1024).await.expect("error body");
                let body: serde_json::Value = serde_json::from_slice(&body).expect("JSON error");
                assert_eq!(body, json!({ "error": error }), "{uri}");
            }
        }
    }

    fn ranking(primary: i64, millis: i64) -> RawCombatLabRankingDocument {
        mongodb::bson::from_document::<RawCombatLabRankingDocument>(doc! {
            "primary_commander_id": primary,
            "secondary_commander_id": 7,
            "refreshed_at": DateTime::from_millis(millis),
            "drastc": {
                "overall": 7.5,
                "confidence": { "score": 8.0, "unique_governors": 12, "effective_governors": 9.5 },
                "breakdown": {
                    "damage": { "score": 1.0 }, "rage": { "score": 2.0 },
                    "assist": { "score": 3.0 }, "sustainability": { "score": 4.0 },
                    "trade": { "score": 5.0 }, "consistency": { "score": 6.0 },
                },
            },
        })
        .expect("ranking document")
    }

    #[test]
    fn rankings_sort_by_requested_score_then_both_commander_ids() {
        let mut documents = [ranking(3, 0), ranking(2, 0), ranking(1, 0), ranking(1, 0)];
        documents[3].secondary_commander_id = 5;
        documents[0].drastc.overall = 9.0;
        let ids = |rows: &[RawCombatLabRankingDocument]| {
            rows.iter()
                .map(|row| (row.primary_commander_id, row.secondary_commander_id))
                .collect::<Vec<_>>()
        };
        parse_rankings_request(&FxHashMap::default())
            .expect("default ranking")
            .sort(&mut documents);
        assert_eq!(ids(&documents), [(3, 7), (1, 5), (1, 7), (2, 7)]);

        for (name, score) in [
            ("damage", 1.0),
            ("rage", 2.0),
            ("assist", 3.0),
            ("sustainability", 4.0),
            ("trade", 5.0),
            ("consistency", 6.0),
        ] {
            let params = FxHashMap::from_iter([
                ("sort".into(), name.into()),
                ("direction".into(), "asc".into()),
            ]);
            let request = parse_rankings_request(&params).expect("rankings query");
            assert!((request.sort_by.score(&documents[0].drastc) - score).abs() < 1e-9);
            assert_eq!(
                rankings_projection().get_i32(format!("drastc.breakdown.{name}.score")),
                Ok(1)
            );
            request.sort(&mut documents);
            assert_eq!(ids(&documents), [(1, 5), (1, 7), (2, 7), (3, 7)]);
        }
    }

    #[test]
    fn ascending_scores_order_nan_first_and_break_signed_zero_ties_by_id() {
        let mut documents = [ranking(2, 0), ranking(3, 0), ranking(1, 0), ranking(4, 0)];
        for (row, score) in documents.iter_mut().zip([-0.0, f64::NAN, 0.0, -1.0]) {
            row.drastc.breakdown.damage.score = score;
        }
        RankingsRequest { sort_by: RankingsSort::Damage, direction: RankingsDirection::Ascending }
            .sort(&mut documents);
        assert_eq!(documents.map(|row| row.primary_commander_id), [3, 4, 1, 2]);
    }

    #[test]
    fn rankings_preserve_sorted_order_and_report_the_latest_refresh() {
        let response = CombatLabRankingsResponse::from(vec![
            ranking(3, 1000),
            ranking(1, 3000),
            ranking(2, 2000),
        ]);
        let body = serde_json::to_value(response).expect("rankings JSON");
        assert_eq!(body["refreshedAt"], "1970-01-01T00:00:03Z");
        assert_eq!(
            body["items"][0],
            json!({
                "primaryCommanderId": 3, "secondaryCommanderId": 7,
                "drastc": {
                    "overall": 7.5,
                    "confidence": { "score": 8.0, "uniqueGovernors": 12, "effectiveGovernors": 9.5 },
                    "breakdown": {
                        "damage": 1.0, "rage": 2.0, "assist": 3.0,
                        "sustainability": 4.0, "trade": 5.0, "consistency": 6.0,
                    },
                },
            })
        );
        assert_eq!(body["items"][1]["primaryCommanderId"], 1);
        assert_eq!(body["items"][2]["primaryCommanderId"], 2);

        let empty = CombatLabRankingsResponse::from(Vec::new());
        assert_eq!(
            serde_json::to_value(empty).expect("empty rankings"),
            json!({"items": [], "refreshedAt": null})
        );
    }

    fn compact_drastc(confidence: f64) -> Bson {
        let category = Bson::Array(vec![1.0.into(), 2.0.into(), 3.0.into(), 4.0.into()]);
        Bson::Array(vec![
            10_i64.into(),
            8.0.into(),
            confidence.into(),
            20_i64.into(),
            12.5.into(),
            Bson::Array(vec![category; 6]),
        ])
    }

    #[test]
    fn compact_drastc_maps_fixed_category_order() {
        let score = map_drastc(&compact_drastc(9.5)).expect("DRASTC");

        assert_eq!(score.samples, 10);
        assert!((score.breakdown.consistency.score - 4.0).abs() < 1e-9);
        assert_eq!(score.confidence.unique_governors, 20);
    }

    #[tokio::test]
    async fn pairings_and_rankings_use_the_same_inclusive_season_thresholds() {
        let client = mongodb::Client::with_uri_str("mongodb://127.0.0.1:1")
            .await
            .expect("construct client without connecting");
        let store = ReportsStore::new(client.database("unused"));
        for (season, suffix, cutoff) in [
            (CombatLabSeason::soc(&store), "", 4.0_f64),
            (CombatLabSeason::pre_soc(&store), "_presoc", 2.0),
        ] {
            assert_eq!(season.pairings.name(), format!("g_rok_prec_cmdr_pairings_v2{suffix}"));
            assert_eq!(season.rankings.name(), format!("g_rok_prec_drastc{suffix}"));
            assert_eq!(
                season.rankings_filter(),
                doc! { "drastc.confidence.score": { "$gte": cutoff } }
            );

            let visible = |confidence| {
                let root = doc! { "d": compact_drastc(confidence) };
                season.pairing_drastc(&root).expect("DRASTC").is_some()
            };

            assert!(season.pairing_drastc(&doc! {}).expect("missing DRASTC").is_none());
            assert!(!visible(cutoff.next_down()));
            assert!(visible(cutoff));
            assert!(visible(cutoff.next_up()));
        }
    }

    #[test]
    fn armament_yaml_contains_expected_maximum_rolls() {
        let maximums = read_armament_maximums().expect("armament maximums");

        assert_eq!(maximums.get(&10_002), Some(&0.02));
    }

    fn chunk(document: Document) -> mongodb::error::Result<PairingChunk> {
        let bytes = mongodb::bson::to_vec(&document).map_err(mongodb::error::Error::custom)?;
        mongodb::bson::from_slice(&bytes).map_err(mongodb::error::Error::custom)
    }

    #[tokio::test]
    async fn loadout_chunks_preserve_additive_inner_tuple_kinds_and_order() {
        let chunks = futures::stream::iter([
            chunk(doc! { "k": 1_i64, "v": [42_i64] }),
            chunk(doc! { "k": 1_i64, "v": [] }),
            chunk(doc! { "k": 1_i64, "v": [43_i64] }),
            chunk(doc! { "k": 2_i64, "v": [[4_i64, 1_000_i64, 0_i64, [1, 2.5]]] }),
            chunk(doc! { "k": 2, "v": [44_i64] }),
        ]);
        let result = PairingChunks::from_stream(chunks).await.expect("valid chunks");

        assert_eq!(json!(result.performance), json!([42, 43]));
        assert_eq!(json!(result.loadouts), json!([[4, 1000, 0, [1, 2.5]], 44]));
        assert_eq!(json!(ChunkValues::default()), json!([]));
    }

    #[tokio::test]
    async fn chunk_stream_rejects_malformed_data_and_cursor_errors() {
        for invalid in [
            doc! { "v": [] },
            doc! { "k": "x", "v": [] },
            doc! { "k": 2_i64, "v": 1_i64 },
            doc! { "k": 2, "v": {} },
            doc! { "k": 1, "v": null },
        ] {
            let chunks =
                futures::stream::iter([chunk(doc! { "k": 1_i64, "v": [42_i64] }), chunk(invalid)]);
            assert!(matches!(PairingChunks::from_stream(chunks).await, Err(ApiError::Internal(_))));
        }

        let chunks = futures::stream::iter([
            chunk(doc! { "k": 1_i64, "v": [42_i64] }),
            Err(mongodb::error::Error::custom("cursor interrupted")),
        ]);
        assert!(matches!(PairingChunks::from_stream(chunks).await, Err(ApiError::Internal(_))));
    }
}
