//! Opt-in mail routes. Only the ingress proxy may assert the origin credential.
use std::{env, path::Path, sync::Arc, time::Duration};

use axum::{
    Router,
    extract::{Request, State},
    http::{HeaderMap, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use subtle::ConstantTimeEq;
use tokio::{runtime::Handle, sync::Semaphore, task, time::timeout};

use crate::rate_limit::{RateLimitMode, cloudflare_ip};

const ORIGIN_HEADER: &str = "x-upload-origin";
const READ_TIMEOUT: Duration = Duration::from_secs(60);
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(90);
const MAX_IN_FLIGHT: usize = 4;

struct Admission {
    origin: String,
    mode: RateLimitMode,
    slots: Arc<Semaphore>,
}

pub async fn from_env(mode: RateLimitMode) -> Result<Router, &'static str> {
    let Some(path) = env::var_os("UPLOAD_ARTIFACT_PATH") else {
        return Ok(Router::new());
    };
    // Return only fixed diagnostics. Neither the URI nor the descriptor is safe to print.
    let config = rokbattles_ingress::Config::from_env()
        .map_err(|_error| "uploads require MONGODB_URI and a nonempty RELAY_TOKEN")?;
    let origin =
        env::var("UPLOAD_ORIGIN_TOKEN").map_err(|_error| "uploads require UPLOAD_ORIGIN_TOKEN")?;
    if origin.len() < 32
        || !origin.bytes().all(|b| b.is_ascii_graphic())
        || origin == config.relay_token
    {
        return Err("invalid upload origin credential");
    }
    let admission =
        Arc::new(Admission { origin, mode, slots: Arc::new(Semaphore::new(MAX_IN_FLIGHT)) });
    let routes = rokbattles_ingress::upload_router(config, Path::new(&path), Some(READ_TIMEOUT))
        .await
        .map_err(|_error| {
            "upload initialization failed: check descriptor, database and unique mail index"
        })?;
    Ok(routes.route_layer(middleware::from_fn_with_state(admission, admit)))
}

fn trusted(headers: &HeaderMap, expected: &str) -> bool {
    let mut values = headers.get_all(ORIGIN_HEADER).iter();
    let Some(value) = values.next() else { return false };
    values.next().is_none() && bool::from(value.as_bytes().ct_eq(expected.as_bytes()))
}

async fn admit(
    State(admission): State<Arc<Admission>>,
    mut request: Request,
    next: Next,
) -> Response {
    if !trusted(request.headers(), &admission.origin) {
        return StatusCode::FORBIDDEN.into_response();
    }
    request.headers_mut().remove(ORIGIN_HEADER);
    if admission.mode == RateLimitMode::Cloudflare
        && let Err(rejection) = cloudflare_ip(request.headers())
    {
        return rejection.into_response();
    }
    let Ok(permit) = admission.slots.clone().try_acquire_owned() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };

    // Decoding, reconstruction and zstd are synchronous. Bound the workers even
    // when clients disconnect, and never cancel an in-progress Mongo operation.
    let worker = task::spawn_blocking(move || {
        let _permit = permit;
        Handle::current().block_on(next.run(request))
    });
    match timeout(RESPONSE_TIMEOUT, worker).await {
        Ok(Ok(response)) => response,
        Ok(Err(_join_error)) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        Err(_elapsed) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use axum::{body::Body, http::HeaderMap, routing::post};
    use tower::ServiceExt;

    use super::*;

    fn guarded(mode: RateLimitMode, slots: Arc<Semaphore>) -> Router {
        let admission = Arc::new(Admission { origin: "fixture".into(), mode, slots });
        Router::new()
            .route(
                "/v2/upload",
                post(|headers: HeaderMap| async move {
                    assert!(!headers.contains_key(ORIGIN_HEADER));
                    StatusCode::CREATED
                }),
            )
            .route_layer(middleware::from_fn_with_state(admission, admit))
    }

    async fn send(app: &Router, origin: &[&str], identity: &[&str]) -> StatusCode {
        let mut request = axum::http::Request::post("/v2/upload")
            .header("x-forwarded-for", "192.0.2.5")
            .header("host", "ingress.example");
        for value in origin {
            request = request.header(ORIGIN_HEADER, *value);
        }
        for value in identity {
            request = request.header("cf-connecting-ip", *value);
        }
        app.clone()
            .oneshot(request.body(Body::empty()).expect("request"))
            .await
            .expect("response")
            .status()
    }

    #[tokio::test]
    async fn forwarded_headers_cannot_replace_origin_authentication() {
        let ip = "192.0.2.1";
        for mode in [RateLimitMode::Cloudflare, RateLimitMode::Local] {
            let app = guarded(mode, Arc::new(Semaphore::new(1)));
            for origin in [&[][..], &["wrong"], &["fixture", "fixture"]] {
                assert_eq!(send(&app, origin, &[ip]).await, StatusCode::FORBIDDEN);
            }
            assert_eq!(send(&app, &["fixture"], &[ip]).await, StatusCode::CREATED);
        }
        let app = guarded(RateLimitMode::Cloudflare, Arc::new(Semaphore::new(1)));
        for identity in [&[][..], &["invalid"], &[ip, ip]] {
            assert_eq!(send(&app, &["fixture"], identity).await, StatusCode::FORBIDDEN);
        }
    }

    #[tokio::test]
    async fn saturation_rejects_without_queuing_and_recovers() {
        let slots = Arc::new(Semaphore::new(1));
        let app = guarded(RateLimitMode::Local, slots.clone());
        let held = slots.try_acquire().expect("slot");
        assert_eq!(send(&app, &["fixture"], &[]).await, StatusCode::SERVICE_UNAVAILABLE);
        drop(held);
        assert_eq!(send(&app, &["fixture"], &[]).await, StatusCode::CREATED);
        assert_eq!(slots.available_permits(), 1);
    }
}
