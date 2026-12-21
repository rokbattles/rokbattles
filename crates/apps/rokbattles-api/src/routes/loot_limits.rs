use std::{sync::Arc, time::Duration};

use axum::{Router, middleware, routing::get};

use super::loot_explorer;
use crate::{
    rate_limit::{self, RateLimitMode, RateLimiter},
    state::AppState,
};

const LOOT_BURST: u32 = 10;
const LOOT_REFILL: Duration = Duration::from_millis(200);

/// Public loot categories share a budget even when callers alternate endpoints.
pub(super) fn router(mode: RateLimitMode) -> Router<Arc<AppState>> {
    let limiter = Arc::new(RateLimiter::new(mode, LOOT_BURST, LOOT_REFILL));

    Router::new()
        .route("/barbarians", get(loot_explorer::get_barbarians))
        .route("/barbarian-forts", get(loot_explorer::get_barbarian_forts))
        .route("/baulurs", get(loot_explorer::get_baulurs))
        .route("/karuak-ceremony", get(loot_explorer::get_karuak_ceremony))
        .route("/strange-incidents", get(loot_explorer::get_strange_incidents))
        .route("/lohars-trial", get(loot_explorer::get_lohar_trial))
        .route("/kahars-treasure", get(loot_explorer::get_kahar_treasure))
        .route_layer(middleware::from_fn_with_state(limiter, rate_limit::enforce))
}

#[cfg(test)]
mod rate_limit_tests {
    use axum::{
        body::Body,
        http::{Request, StatusCode, header},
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
