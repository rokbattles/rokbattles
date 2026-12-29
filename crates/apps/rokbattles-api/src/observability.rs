//! Request completion events without raw URLs, identifiers, or request data.

use std::time::{Duration, Instant};

use axum::{
    extract::{MatchedPath, Request},
    http::{Method, StatusCode},
    middleware::Next,
    response::Response,
};

const SLOW_REQUEST: Duration = Duration::from_secs(1);

pub(crate) async fn observe_request(request: Request, next: Next) -> Response {
    // Keep the route template, not a raw path: OIDC, overlays and report routes
    // can contain sensitive identifiers. Unknown routes share one label.
    let route = request.extensions().get::<MatchedPath>().cloned();
    let method = method_label(request.method());
    let started = Instant::now();

    let response = next.run(request).await;

    log_completion(
        route.as_ref().map_or("<unmatched>", MatchedPath::as_str),
        method,
        response.status(),
        started.elapsed(),
    );

    response
}

fn method_label(method: &Method) -> &'static str {
    // Extension methods are client-controlled, so avoid unbounded log labels.
    match method.as_str() {
        "GET" => "GET",
        "HEAD" => "HEAD",
        "POST" => "POST",
        "PUT" => "PUT",
        "DELETE" => "DELETE",
        "CONNECT" => "CONNECT",
        "OPTIONS" => "OPTIONS",
        "TRACE" => "TRACE",
        "PATCH" => "PATCH",
        _ => "OTHER",
    }
}

fn log_completion(route: &str, method: &str, status: StatusCode, elapsed: Duration) {
    // Measures time until response headers are ready (not streaming body time).
    let duration_ms = elapsed.as_secs_f64() * 1_000.0;
    let status_code = status.as_u16();

    // Keep normal traffic at DEBUG to avoid flooding service logs. Existing
    // RUST_LOG can enable this module when detailed request analysis is needed.
    if status.is_server_error() {
        tracing::error!(route, method, status_code, duration_ms, "API request failed");
    } else if elapsed >= SLOW_REQUEST {
        tracing::warn!(route, method, status_code, duration_ms, "slow API request");
    } else {
        tracing::debug!(route, method, status_code, duration_ms, "API request completed");
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::{
        io::{self, Write},
        sync::{Arc, Mutex},
    };

    use axum::{
        Router,
        body::{Body, to_bytes},
        http::{Request, header},
        middleware,
        routing::get,
    };
    use tower::ServiceExt;
    use tracing::instrument::WithSubscriber;

    use super::*;

    #[derive(Clone, Default)]
    pub(crate) struct LogBuffer(Arc<Mutex<Vec<u8>>>);

    impl Write for LogBuffer {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0
                .lock()
                .map_err(|_error| io::Error::other("log buffer lock poisoned"))?
                .write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl LogBuffer {
        pub(crate) fn text(&self) -> String {
            String::from_utf8(self.0.lock().expect("log buffer").clone()).expect("UTF-8 log")
        }
    }

    #[tokio::test]
    async fn report_index_failure_identifies_only_the_first_group_without_database_details() {
        // Reserve a loopback port without answering the driver handshake.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("address");
        let client = mongodb::Client::with_uri_str(format!(
            "mongodb://{addr}/?directConnection=true&serverSelectionTimeoutMS=100"
        ))
        .await
        .expect("client");
        let store = crate::db::ReportsStore::new(client.database("private_fixture"));
        let logs = LogBuffer::default();
        let writer = logs.clone();
        let subscriber = tracing_subscriber::fmt()
            .without_time()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(move || writer.clone())
            .finish();

        store.ensure_indexes().with_subscriber(subscriber).await.expect_err("unavailable database");

        let logs = logs.text();
        assert!(logs.contains("Report index group failed"), "{logs}");
        assert!(logs.contains("group=\"battle\""), "{logs}");
        assert!(logs.contains("duration_ms="), "{logs}");
        assert_eq!(logs.matches("Report index group started").count(), 1);
        assert!(!logs.contains("private_fixture") && !logs.contains(&addr.to_string()), "{logs}");
    }

    #[tokio::test]
    async fn logs_nested_route_templates_without_request_data() {
        let logs = LogBuffer::default();
        let writer = logs.clone();
        let subscriber = tracing_subscriber::fmt()
            .without_time()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(move || writer.clone())
            .finish();

        let app = Router::new()
            .nest("/v1", Router::new().route("/overlay/{secret}", get(|| async { "unchanged" })))
            .layer(middleware::from_fn(observe_request));

        async {
            let response = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri("/v1/overlay/private-path?token=private-query")
                        .header(header::AUTHORIZATION, "Bearer private-header")
                        .body(Body::from("private-body"))
                        .expect("request"),
                )
                .await
                .expect("response");
            assert_eq!(response.status(), StatusCode::OK);
            let body = to_bytes(response.into_body(), 1024).await.expect("body");
            assert_eq!(body.as_ref(), b"unchanged");

            let response = app
                .oneshot(
                    Request::builder()
                        .method(Method::from_bytes(b"private-method").expect("method"))
                        .uri("/private-missing?token=private-query")
                        .body(Body::empty())
                        .expect("request"),
                )
                .await
                .expect("response");
            assert_eq!(response.status(), StatusCode::NOT_FOUND);
        }
        .with_subscriber(subscriber)
        .await;

        let logs = logs.text();
        assert!(logs.contains("route=\"/v1/overlay/{secret}\""), "{logs}");
        assert!(logs.contains("route=\"<unmatched>\""), "{logs}");
        assert!(logs.contains("method=\"OTHER\""), "{logs}");
        assert!(logs.contains("status_code=200"), "{logs}");
        assert!(logs.contains("status_code=404"), "{logs}");
        assert!(!logs.contains("private-"), "{logs}");
    }

    #[test]
    fn logs_slow_requests_and_server_errors_at_default_levels() {
        let logs = LogBuffer::default();
        let writer = logs.clone();
        let subscriber = tracing_subscriber::fmt()
            .without_time()
            .with_ansi(false)
            .with_max_level(tracing::Level::INFO)
            .with_writer(move || writer.clone())
            .finish();

        tracing::subscriber::with_default(subscriber, || {
            log_completion("/fast", "GET", StatusCode::OK, Duration::from_millis(20));
            log_completion("/slow", "GET", StatusCode::OK, SLOW_REQUEST);
            log_completion(
                "/failed",
                "POST",
                StatusCode::INTERNAL_SERVER_ERROR,
                Duration::from_millis(20),
            );
        });

        let logs = logs.text();
        assert!(!logs.contains("/fast"), "{logs}");
        assert!(logs.contains("WARN") && logs.contains("/slow"), "{logs}");
        assert!(logs.contains("ERROR") && logs.contains("/failed"), "{logs}");
        assert!(logs.contains("duration_ms="), "{logs}");
    }
}
