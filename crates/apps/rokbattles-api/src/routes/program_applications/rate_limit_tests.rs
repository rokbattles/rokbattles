use axum::{
    Router,
    body::Body,
    http::{Method, Request, header},
    response::Response,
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
    // No session cookie: requests exercise the real auth extractor without querying MongoDB.
    let database = mongodb::Client::with_uri_str("mongodb://127.0.0.1:1")
        .await
        .expect("construct test client")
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

async fn send(app: &Router, method: Method, ip: Option<&str>) -> Response {
    let mut request = Request::builder().method(method).uri("/v1/program-applications");
    if let Some(ip) = ip {
        request = request.header("cf-connecting-ip", ip);
    }

    app.clone().oneshot(request.body(Body::empty()).expect("request")).await.expect("response")
}

#[tokio::test]
async fn status_limit_requires_trusted_identity_only_in_cloudflare_mode() {
    let cloudflare = app(RateLimitMode::Cloudflare).await;
    let local = app(RateLimitMode::Local).await;

    for method in [Method::GET, Method::HEAD] {
        assert_eq!(send(&cloudflare, method.clone(), None).await.status(), StatusCode::FORBIDDEN);
        assert_eq!(send(&local, method, None).await.status(), StatusCode::UNAUTHORIZED);
    }
}

#[tokio::test]
async fn status_reads_share_a_budget_without_reducing_submission_allowance() {
    let app = app(RateLimitMode::Cloudflare).await;
    let ip = Some("192.0.2.1");

    // The initial settings load and one conflict refresh still reach authentication.
    for _ in 0..2 {
        assert_eq!(send(&app, Method::GET, ip).await.status(), StatusCode::UNAUTHORIZED);
    }

    // Together these requests exceed the budget, though each verb alone fits.
    let responses = join_all((0..STATUS_BURST * 2 - 2).map(|index| {
        let method = if index < STATUS_BURST - 2 { Method::GET } else { Method::HEAD };
        send(&app, method, ip)
    }))
    .await;
    let limited = responses
        .iter()
        .find(|response| response.status() == StatusCode::TOO_MANY_REQUESTS)
        .expect("GET and HEAD share the burst");
    assert_eq!(limited.headers().get(header::RETRY_AFTER).expect("Retry-After"), "1");
    assert_eq!(limited.headers().get(CACHE_CONTROL).expect("Cache-Control"), "no-store");

    for _ in 0..SUBMISSION_BURST {
        assert_eq!(send(&app, Method::POST, ip).await.status(), StatusCode::UNAUTHORIZED);
    }
    assert_eq!(send(&app, Method::POST, ip).await.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(send(&app, Method::GET, Some("192.0.2.2")).await.status(), StatusCode::UNAUTHORIZED);
}
