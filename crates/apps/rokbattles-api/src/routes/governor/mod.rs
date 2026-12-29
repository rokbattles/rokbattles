use std::{sync::Arc, time::Duration};

use axum::{
    Router, middleware,
    routing::{get, patch, post},
};

use crate::{
    rate_limit::{self, RateLimitMode, RateLimiter},
    state::AppState,
};

pub mod ark;
pub mod bind;
pub(crate) mod common;
pub(crate) mod date_range;
pub mod loot;
pub mod pairings;
pub mod resources;
pub(crate) mod snapshot;
pub(crate) mod store_utils;

// Allow simultaneous account-page requests and users sharing a network.
const READ_BURST: u32 = 30;
const READ_REFILL: Duration = Duration::from_millis(100);
const WRITE_BURST: u32 = 10;
const WRITE_REFILL: Duration = Duration::from_secs(1);

pub fn router(mode: RateLimitMode) -> Router<Arc<AppState>> {
    let reads = Arc::new(RateLimiter::new(mode, READ_BURST, READ_REFILL));
    let writes = Arc::new(RateLimiter::new(mode, WRITE_BURST, WRITE_REFILL));

    Router::new()
        .route("/{governor_id}/ark", get(ark::get))
        .route("/{governor_id}/ark/{match_id}", get(ark::get_by_id))
        .route("/{governor_id}/ark/{match_id}/reports", get(ark::reports::get))
        .route("/{governor_id}/loot/barbarians", get(loot::get_barbarians))
        .route("/{governor_id}/loot/barbarian-forts", get(loot::get_barbarian_forts))
        .route("/{governor_id}/loot/baulurs", get(loot::get_baulurs))
        .route("/{governor_id}/loot/lohars-trial", get(loot::get_lohars_trial))
        .route("/{governor_id}/loot/karuak-ceremony", get(loot::get_karuak_ceremony))
        .route("/{governor_id}/loot/kahars-treasure", get(loot::get_kahars_treasure))
        .route("/{governor_id}/resources", get(resources::get))
        .route("/{governor_id}/resources/carriage", get(resources::carriage::get))
        .route("/{governor_id}/pairings", get(pairings::get))
        .route("/{governor_id}/pairings/detail", get(pairings::get_detail))
        .route("/{governor_id}/pairings/matchups", get(pairings::get_matchups))
        .route("/{governor_id}/pairings/performance", get(pairings::get_performance))
        .route_layer(middleware::from_fn_with_state(reads, rate_limit::enforce))
        .merge(
            Router::new()
                .route("/{governor_id}/bind", post(bind::post).delete(bind::delete))
                .route("/{governor_id}/bind/default", patch(bind::patch_default))
                .route_layer(middleware::from_fn_with_state(writes, rate_limit::enforce)),
        )
}

#[cfg(test)]
mod tests {
    use axum::{
        body::Body,
        http::{Method, Request, StatusCode, header},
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
        // The requests have no session, so the real authentication extractor
        // rejects them without querying any of these stores.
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

    async fn request(
        app: &Router,
        method: Method,
        path: &str,
        ip: Option<&str>,
    ) -> axum::response::Response {
        let mut request = Request::builder().method(method).uri(path);

        if let Some(ip) = ip {
            request = request.header("cf-connecting-ip", ip);
        }

        app.clone().oneshot(request.body(Body::empty()).expect("request")).await.expect("response")
    }

    #[tokio::test]
    async fn governor_routes_require_cloudflare_identity_but_not_in_local_mode() {
        let cloudflare = app(RateLimitMode::Cloudflare).await;
        let local = app(RateLimitMode::Local).await;
        let reads = [
            "/v1/governor/1/ark",
            "/v1/governor/1/ark/1",
            "/v1/governor/1/ark/1/reports",
            "/v1/governor/1/loot/barbarians",
            "/v1/governor/1/loot/barbarian-forts",
            "/v1/governor/1/loot/baulurs",
            "/v1/governor/1/loot/lohars-trial",
            "/v1/governor/1/loot/karuak-ceremony",
            "/v1/governor/1/loot/kahars-treasure",
            "/v1/governor/1/resources",
            "/v1/governor/1/resources/carriage",
            "/v1/governor/1/pairings",
            "/v1/governor/1/pairings/detail",
            "/v1/governor/1/pairings/matchups",
            "/v1/governor/1/pairings/performance",
        ];
        let writes = [
            (Method::POST, "/v1/governor/1/bind"),
            (Method::DELETE, "/v1/governor/1/bind"),
            (Method::PATCH, "/v1/governor/1/bind/default"),
        ];

        for (method, path) in reads.into_iter().map(|path| (Method::GET, path)).chain(writes) {
            assert_eq!(
                request(&cloudflare, method.clone(), path, None).await.status(),
                StatusCode::FORBIDDEN,
                "{method} {path}"
            );
            assert_eq!(
                request(&local, method.clone(), path, None).await.status(),
                StatusCode::UNAUTHORIZED,
                "{method} {path}"
            );
        }
    }

    #[tokio::test]
    async fn governor_read_and_write_budgets_are_shared_separately_by_network() {
        let app = app(RateLimitMode::Cloudflare).await;
        let ip = Some("192.0.2.1");
        let reads = join_all((0..READ_BURST * 2).map(|i| {
            let path =
                if i % 2 == 0 { "/v1/governor/1/pairings" } else { "/v1/governor/2/resources" };
            request(&app, Method::GET, path, ip)
        }))
        .await;

        assert!(reads.iter().all(|response| matches!(
            response.status(),
            StatusCode::UNAUTHORIZED | StatusCode::TOO_MANY_REQUESTS
        )));
        let rejected = reads
            .iter()
            .find(|response| response.status() == StatusCode::TOO_MANY_REQUESTS)
            .expect("read burst enforced");
        assert_eq!(rejected.headers()[header::CACHE_CONTROL], "no-store");
        assert!(rejected.headers().contains_key(header::RETRY_AFTER));

        // Saturated reads do not prevent a bind, and a separate network can read.
        assert_eq!(
            request(&app, Method::POST, "/v1/governor/1/bind", ip).await.status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            request(&app, Method::GET, "/v1/governor/1/pairings", Some("192.0.2.2")).await.status(),
            StatusCode::UNAUTHORIZED
        );

        let writes = join_all((0..WRITE_BURST * 2).map(|i| {
            let (method, path) = if i % 2 == 0 {
                (Method::PATCH, "/v1/governor/1/bind/default")
            } else {
                (Method::DELETE, "/v1/governor/2/bind")
            };
            request(&app, method, path, ip)
        }))
        .await;
        assert!(writes.iter().any(|response| response.status() == StatusCode::TOO_MANY_REQUESTS));

        assert_eq!(request(&app, Method::GET, "/health", None).await.status(), StatusCode::OK);
        for (method, path) in
            [(Method::GET, "/v1/kdmt/battle-reports"), (Method::POST, "/v1/pk/battle-reports")]
        {
            assert_eq!(request(&app, method, path, None).await.status(), StatusCode::UNAUTHORIZED);
        }
    }
}
