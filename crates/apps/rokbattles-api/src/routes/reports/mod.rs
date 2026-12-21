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

pub mod battle;
pub(crate) mod common;
pub mod duelbattle2;

const PAGE_SIZE: usize = 25;
const FETCH_LIMIT: i64 = PAGE_SIZE as i64 + 1;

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
    let lists = Arc::new(RateLimiter::new(mode, LIST_BURST, LIST_REFILL));
    let details = Arc::new(RateLimiter::new(mode, DETAIL_BURST, DETAIL_REFILL));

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

#[cfg(test)]
mod tests {
    use axum::{
        body::Body,
        http::{Request, StatusCode, header},
        response::Response,
    };
    use tower::ServiceExt;

    use super::*;

    fn limiter_router(mode: RateLimitMode) -> Router {
        limited_routes(
            mode,
            get(|| async { StatusCode::NO_CONTENT }),
            get(|| async { StatusCode::NO_CONTENT }),
            get(|| async { StatusCode::NO_CONTENT }),
            get(|| async { StatusCode::NO_CONTENT }),
        )
        .route("/unrelated", get(|| async { StatusCode::NO_CONTENT }))
    }

    async fn request(app: &Router, path: &str, ip: Option<&str>) -> Response {
        let mut builder = Request::builder().uri(path);
        if let Some(ip) = ip {
            builder = builder.header("cf-connecting-ip", ip);
        }

        app.clone()
            .oneshot(builder.body(Body::empty()).expect("request"))
            .await
            .expect("response")
    }

    #[tokio::test]
    async fn list_and_detail_limits_are_shared_by_type_but_independent() {
        let app = limiter_router(RateLimitMode::Cloudflare);
        let ip = Some("192.0.2.1");

        for path in ["/reports/battle", "/reports/duelbattle2", "/reports/battle"] {
            assert_eq!(request(&app, path, ip).await.status(), StatusCode::NO_CONTENT);
        }

        for path in ["/reports/battle", "/reports/duelbattle2"] {
            let response = request(&app, path, ip).await;
            assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
            assert_eq!(response.headers()[header::RETRY_AFTER], "1");
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        }

        for path in [
            "/report/battle/1",
            "/report/duelbattle2/2",
            "/report/battle/3",
            "/report/duelbattle2/4",
            "/report/battle/5",
        ] {
            assert_eq!(request(&app, path, ip).await.status(), StatusCode::NO_CONTENT);
        }

        for path in ["/report/battle/6", "/report/duelbattle2/7"] {
            let response = request(&app, path, ip).await;
            assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
            assert_eq!(response.headers()[header::RETRY_AFTER], "1");
        }

        let other_ip = Some("192.0.2.2");
        for path in ["/reports/battle", "/report/battle/1"] {
            assert_eq!(request(&app, path, other_ip).await.status(), StatusCode::NO_CONTENT);
        }

        tokio::time::sleep(LIST_REFILL.max(DETAIL_REFILL)).await;
        for path in ["/reports/duelbattle2", "/report/duelbattle2/8"] {
            assert_eq!(request(&app, path, ip).await.status(), StatusCode::NO_CONTENT);
        }

        assert_eq!(request(&app, "/unrelated", None).await.status(), StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    async fn report_routes_require_cloudflare_identity_only_in_cloudflare_mode() {
        let cloudflare = limiter_router(RateLimitMode::Cloudflare);
        let local = limiter_router(RateLimitMode::Local);

        for path in [
            "/reports/battle",
            "/reports/duelbattle2",
            "/report/battle/1",
            "/report/duelbattle2/2",
        ] {
            assert_eq!(request(&cloudflare, path, None).await.status(), StatusCode::FORBIDDEN);

            for _ in 0..10 {
                assert_eq!(request(&local, path, None).await.status(), StatusCode::NO_CONTENT);
            }
        }
    }
}
