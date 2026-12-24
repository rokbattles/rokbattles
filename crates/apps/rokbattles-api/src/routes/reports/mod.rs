//! Report list and detail endpoints grouped by type.

use std::{sync::Arc, time::Duration};

use axum::{
    Router, middleware,
    routing::{MethodRouter, get},
};

use crate::{
    rate_limit::{self, RateLimitMode, RateLimiter},
    state::AppState,
};

#[cfg(test)]
mod rate_limit_tests;

const LIST_BURST: u32 = 3;
// Round the refill interval up so the sustained rate does not exceed 3/s.
const LIST_REFILL: Duration = Duration::from_nanos(333_333_334);
const DETAIL_BURST: u32 = 5;
const DETAIL_REFILL: Duration = Duration::from_millis(200);

pub fn router(mode: RateLimitMode) -> Router<Arc<AppState>> {
    limited_routes(
        mode,
        get(battle::get),
        get(duelbattle2::get),
        get(battle::get_by_id),
        get(duelbattle2::get_by_id),
    )
}

fn limited_routes<S: Clone + Send + Sync + 'static>(
    mode: RateLimitMode,
    battle_list: MethodRouter<S>,
    duel_list: MethodRouter<S>,
    battle_detail: MethodRouter<S>,
    duel_detail: MethodRouter<S>,
) -> Router<S> {
    let lists = RateLimiter::new(mode, LIST_BURST, LIST_REFILL);
    let details = RateLimiter::new(mode, DETAIL_BURST, DETAIL_REFILL);
    #[cfg(debug_assertions)]
    let (lists, details) = (lists.with_minute_stats("list"), details.with_minute_stats("detail"));
    let (lists, details) = (Arc::new(lists), Arc::new(details));

    Router::new()
        .route("/reports/battle", battle_list)
        .route("/reports/duelbattle2", duel_list)
        .route_layer(middleware::from_fn_with_state(lists, rate_limit::enforce))
        .merge(
            Router::new()
                .route("/report/battle/{id}", battle_detail)
                .route("/report/duelbattle2/{id}", duel_detail)
                .route_layer(middleware::from_fn_with_state(details, rate_limit::enforce)),
        )
}

pub mod battle;
pub(crate) mod common;
pub mod duelbattle2;

const PAGE_SIZE: usize = 25;
const FETCH_LIMIT: i64 = PAGE_SIZE as i64 + 1;

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use axum::{
        Router,
        body::{Body, to_bytes},
        http::{Request, StatusCode, header},
    };
    use mongodb::Client;
    use serde_json::Value;
    use tower::ServiceExt;

    use crate::{
        build_router,
        db::{
            GameLocalizationStore, GameQueryStore, MongoAuthStore, ReportsStore,
            TerritoryPlannerV2Store,
        },
        rate_limit::RateLimitMode,
        state::{AppState, DiscordOAuthConfig},
    };

    async fn report_router() -> Router {
        let db = Client::with_uri_str("mongodb://127.0.0.1:1/?serverSelectionTimeoutMS=100")
            .await
            .expect("construct fixture client")
            .database("unused");
        let state = AppState::new(
            Arc::new(MongoAuthStore::new(db.clone())),
            GameQueryStore::new(db.clone()),
            GameLocalizationStore::new(db.clone()),
            ReportsStore::new(db.clone()),
            TerritoryPlannerV2Store::new(db),
            DiscordOAuthConfig {
                client_id: "unused".into(),
                client_secret: "unused".into(),
                redirect_uri: "http://localhost/unused".into(),
            },
            None,
        );
        build_router(Arc::new(state), RateLimitMode::Local)
    }

    async fn assert_invalid_query(router: &Router, uri: &str, error: &str) {
        let response = router
            .clone()
            .oneshot(Request::builder().uri(uri).body(Body::empty()).expect("fixture request"))
            .await
            .expect("route response");
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{uri}");
        assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json", "{uri}");
        let bytes = to_bytes(response.into_body(), 1024).await.expect("error body");
        let body: Value = serde_json::from_slice(&bytes).expect("error JSON");
        assert_eq!(body["error"], error, "{uri}");
    }

    #[tokio::test]
    async fn report_list_rejects_invalid_cursors_and_ids_before_accessing_the_database() {
        let router = report_router().await;
        for (path, invalid_governor) in [
            ("/v1/reports/battle", "Invalid governor id"),
            ("/v1/reports/duelbattle2", "Invalid governorId"),
        ] {
            for (query, error) in [
                ("before=invalid-input", "Invalid before cursor"),
                ("after=9223372036854775808", "Invalid after cursor"),
                // The valid before cursor takes precedence even if after is malformed.
                ("before=100&after=invalid-input&pc=invalid-input", "Invalid primary commander id"),
                ("sc=invalid-input", "Invalid secondary commander id"),
                ("pc=0", "Invalid commander id"),
                ("pc=103&sc=103", "Choose two different commanders"),
                ("pid=0", invalid_governor),
                ("pid=-1", invalid_governor),
                ("pid=invalid-input", invalid_governor),
            ] {
                assert_invalid_query(&router, &format!("{path}?{query}"), error).await;
            }
        }
    }

    #[tokio::test]
    async fn battle_list_rejects_incompatible_filters_before_accessing_the_database() {
        let router = report_router().await;
        for (query, code, message, field) in [
            (
                "type=home&subtype=invalid-input",
                "report_subtype_invalid",
                "Choose a subtype available for the selected report type, or clear the subtype filter.",
                Some("subtype"),
            ),
            (
                "rs=sender&gs=sender",
                "report_filters_conflict",
                "Choose different sides for rally and garrison, or remove one of those filters.",
                None,
            ),
            (
                "of=1&gs=sender",
                "report_filters_conflict",
                "Turn off Open Field before applying rally or garrison filters.",
                None,
            ),
            (
                "kind=rally",
                "report_filter_requires_receiver",
                "Select a governor before choosing a personal battle type.",
                Some("receiver"),
            ),
            (
                "kind=swarming&receiver=123&rs=both",
                "report_filters_conflict",
                "Clear the Open Field, rally, and garrison filters to use a personal battle type.",
                None,
            ),
        ] {
            let response = router
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(format!("/v1/reports/battle?{query}"))
                        .body(Body::empty())
                        .expect("fixture request"),
                )
                .await
                .expect("route response");

            assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{query}");
            assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
            let bytes = to_bytes(response.into_body(), 1024).await.expect("error body");
            let body: Value = serde_json::from_slice(&bytes).expect("error JSON");
            let mut expected = serde_json::json!({ "code": code, "message": message });
            if let Some(field) = field {
                expected["field"] = serde_json::json!(field);
            }
            assert_eq!(body, expected, "{query}");
        }

        assert_invalid_query(
            &router,
            "/v1/reports/battle?receiver=-1",
            "Invalid receiver governor id",
        )
        .await;
    }
}
