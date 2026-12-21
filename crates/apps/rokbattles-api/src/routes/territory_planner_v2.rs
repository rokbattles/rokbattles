//! Public Territory Planner v2 catalog and immutable sharing endpoints.
//!
//! Catalog routes expose bounded rendering metadata and redirect approved binary
//! categories to a fixed CDN origin. Share creation accepts a closed, size-limited
//! schema, validates all references against private catalog sites, and always
//! inserts a new snapshot. There are no update, delete, or account-linkage routes.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderValue, StatusCode, header::LOCATION},
    response::IntoResponse,
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use mongodb::{
    bson::DateTime,
    error::{ErrorKind, WriteFailure},
};
use rand::RngExt;
use serde::Serialize;
use tracing::error;

use crate::{
    db::{TerritoryMapCatalog, TerritoryMapSummary, TerritoryPlanSnapshot},
    error::ApiError,
    state::AppState,
};

mod types;
mod validation;

pub use types::TerritoryPlan;
use validation::{validate_plan, validate_stored_plan, validate_token};

const CDN_BASE: &str = "https://cdn.rokbattles.com/game/territory";
const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;
// Revalidate catalog metadata while allowing intermediaries to retain a cached copy.
const CACHE_CONTROL: [(&str, &str); 1] = [("Cache-Control", "public, no-cache")];

/// Builds the versioned catalog, asset redirect, and share routes.
///
/// The body limit is local to share creation; catalog and share reads have no
/// request body.
pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/list", get(list))
        .route("/map/{map}", get(get_map))
        .route("/map/{map}/bin/{category}", get(get_bin))
        .route("/share", post(share).layer(DefaultBodyLimit::max(MAX_BODY_BYTES)))
        .route("/share/{id}", get(get_share))
}

#[derive(Serialize)]
struct ListResponse {
    maps: Vec<TerritoryMapSummary>,
}

#[derive(Serialize)]
struct ShareCreated {
    id: String,
}

#[derive(Serialize)]
struct ShareResponse {
    id: String,
    plan: TerritoryPlan,
}

// List responses contain picker metadata only; private site records never enter
// the response shape.
async fn list(State(state): State<Arc<AppState>>) -> Result<impl IntoResponse, ApiError> {
    let maps = state.territory_planner_v2.list_maps().await.map_err(internal_mongo)?;
    let maps = maps
        .into_iter()
        .map(|map| TerritoryMapSummary {
            overview_url: format!("{CDN_BASE}/{}/overview.webp", map.map),
            map: map.map,
            name: map.name,
            season: map.season,
            order: map.order,
            categories: map.categories,
        })
        .collect();
    Ok((StatusCode::OK, CACHE_CONTROL, Json(ListResponse { maps })))
}

// The stored catalog includes private validation sites. Clear them before serde
// observes the value so the public contract contains metadata only.
async fn get_map(
    State(state): State<Arc<AppState>>,
    Path(map): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    validate_token(&map, "map")?;
    let mut map = load_map(&state, &map).await?;
    map.sites.clear();
    Ok((StatusCode::OK, CACHE_CONTROL, Json(map)))
}

// Redirect only categories declared by the catalog. The origin is constant, and
// both path components are restricted tokens rather than caller-provided URLs.
async fn get_bin(
    State(state): State<Arc<AppState>>,
    Path((map, category)): Path<(String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    validate_token(&map, "map")?;
    validate_token(&category, "category")?;
    let catalog = load_map(&state, &map).await?;
    let filename = format!("{category}.bin");
    if !catalog.categories.iter().any(|candidate| candidate == &category)
        || !catalog.assets.contains_key(&filename)
    {
        return Err(ApiError::not_found("territory planner asset not found"));
    }
    let location =
        HeaderValue::from_str(&format!("{CDN_BASE}/{map}/{filename}")).map_err(|header_error| {
            error!(error = %header_error, "catalog produced an invalid asset location");
            ApiError::internal("invalid catalog asset location")
        })?;
    Ok((StatusCode::TEMPORARY_REDIRECT, [(LOCATION, location)]))
}

// Validate the plan before assigning a cryptographically random share ID.
// Duplicate keys are retried with a fresh ID, never replaced.
async fn share(
    State(state): State<Arc<AppState>>,
    Json(plan): Json<TerritoryPlan>,
) -> Result<impl IntoResponse, ApiError> {
    validate_token(&plan.map, "map")?;
    let catalog = load_map(&state, &plan.map).await?;
    validate_plan(&plan, &catalog)?;

    for _ in 0..3 {
        let id = random_id();
        let snapshot = TerritoryPlanSnapshot {
            id: id.clone(),
            plan: plan.clone(),
            created_at: DateTime::now(),
        };
        match state.territory_planner_v2.insert_plan(snapshot).await {
            Ok(()) => return Ok((StatusCode::CREATED, Json(ShareCreated { id }))),
            Err(error) if is_duplicate_key(&error) => continue,
            Err(error) => return Err(internal_mongo(error)),
        }
    }
    Err(ApiError::internal("could not allocate plan identifier"))
}

// Reads validate both the share ID and the stored plan. Invalid,
// corrupt, and missing snapshots deliberately share the same not-found response.
async fn get_share(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    if !is_share_id(&id) {
        return Err(ApiError::not_found("territory plan not found"));
    }
    let snapshot = state
        .territory_planner_v2
        .find_plan(&id)
        .await
        .map_err(internal_mongo)?
        .ok_or_else(|| ApiError::not_found("territory plan not found"))?;
    if validate_token(&snapshot.plan.map, "map").is_err() {
        error!(plan_id = %snapshot.id, "stored territory plan has an invalid map identifier");
        return Err(ApiError::not_found("territory plan not found"));
    }
    let Some(catalog) =
        state.territory_planner_v2.find_map(&snapshot.plan.map).await.map_err(internal_mongo)?
    else {
        error!(plan_id = %snapshot.id, "stored territory plan references a missing map");
        return Err(ApiError::not_found("territory plan not found"));
    };
    if validate_stored_plan(&snapshot.plan, &catalog).is_err() {
        error!(plan_id = %snapshot.id, "stored territory plan failed current validation");
        return Err(ApiError::not_found("territory plan not found"));
    }
    Ok((StatusCode::OK, Json(ShareResponse { id: snapshot.id, plan: snapshot.plan })))
}

async fn load_map(state: &AppState, map: &str) -> Result<TerritoryMapCatalog, ApiError> {
    state
        .territory_planner_v2
        .find_map(map)
        .await
        .map_err(internal_mongo)?
        .ok_or_else(|| ApiError::not_found("territory planner map not found"))
}

fn random_id() -> String {
    let mut bytes = [0_u8; 24];
    rand::rng().fill(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn is_share_id(id: &str) -> bool {
    id.len() == 32
        && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn is_duplicate_key(error: &mongodb::error::Error) -> bool {
    matches!(
        error.kind.as_ref(),
        ErrorKind::Write(WriteFailure::WriteError(write_error)) if write_error.code == 11000
    )
}

fn internal_mongo(error_value: mongodb::error::Error) -> ApiError {
    error!(error = %error_value, "territory planner database operation failed");
    ApiError::internal("territory planner database operation failed")
}

#[cfg(test)]
mod tests {
    use super::*;

    // Build the same router as the service. These rejected inputs never need
    // MongoDB; the local client exists only to construct the real app state.
    #[tokio::test]
    async fn planner_routes_should_reject_invalid_inputs_before_database_access() {
        use axum::{
            body::{Body, to_bytes},
            http::{Method, Request, header},
        };
        use tower::ServiceExt;

        use crate::{
            db::{
                GameLocalizationStore, GameQueryStore, MongoAuthStore, ReportsStore,
                TerritoryPlannerV2Store,
            },
            rate_limit::RateLimitMode,
            state::DiscordOAuthConfig,
        };

        let database = mongodb::Client::with_uri_str("mongodb://127.0.0.1:1")
            .await
            .expect("test client")
            .database("unused");
        let state = Arc::new(AppState::new(
            Arc::new(MongoAuthStore::new(database.clone())),
            GameQueryStore::new(database.clone()),
            GameLocalizationStore::new(database.clone()),
            ReportsStore::new(database.clone()),
            TerritoryPlannerV2Store::new(database),
            DiscordOAuthConfig {
                client_id: "unused".into(),
                client_secret: "unused".into(),
                redirect_uri: "https://example.test/callback".into(),
            },
            None,
        ));
        let app = crate::build_router(state, RateLimitMode::Local);
        for (path, status, error) in [
            ("/v2/global/territory-planner/map/bad.map", StatusCode::BAD_REQUEST, "invalid map"),
            (
                "/v2/global/territory-planner/map/ark/bin/bad.bin",
                StatusCode::BAD_REQUEST,
                "invalid category",
            ),
            (
                "/v2/global/territory-planner/share/short",
                StatusCode::NOT_FOUND,
                "territory plan not found",
            ),
        ] {
            let response = app
                .clone()
                .oneshot(Request::get(path).body(Body::empty()).expect("request"))
                .await
                .expect("response");
            assert_eq!(response.status(), status);
            let bytes = to_bytes(response.into_body(), 1024).await.expect("response body");
            let body: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON");
            assert_eq!(body["error"], error);
        }

        let response = app.oneshot(
            Request::builder().method(Method::POST).uri("/v2/global/territory-planner/share")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"version":2,"map":"ark","mode":"territory","alliances":[],"annotations":[],"buildings":[],"routes":[],"metadata":null}"#))
                .expect("request"),
        ).await.expect("response");
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[test]
    fn share_ids_should_be_url_safe_and_unguessable_length() {
        let id = random_id();
        assert!(is_share_id(&id));
        assert_ne!(id, random_id());
    }
}
