use axum::{
    body::Body,
    http::{Request, StatusCode, header},
    response::Response,
};
use tower::ServiceExt;

use super::{DETAIL_REFILL, LIST_REFILL, RateLimitMode, Router, get, limited_routes};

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

    app.clone().oneshot(builder.body(Body::empty()).expect("request")).await.expect("response")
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

    for path in
        ["/reports/battle", "/reports/duelbattle2", "/report/battle/1", "/report/duelbattle2/2"]
    {
        assert_eq!(request(&cloudflare, path, None).await.status(), StatusCode::FORBIDDEN);

        for _ in 0..10 {
            assert_eq!(request(&local, path, None).await.status(), StatusCode::NO_CONTENT);
        }
    }
}
