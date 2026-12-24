//! RFC 8484 HTTP request and response handling.

use axum::{
    Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{
        HeaderMap, StatusCode,
        header::{CACHE_CONTROL, CONTENT_TYPE, HeaderValue},
    },
    response::{IntoResponse, Response},
    routing::{get, post},
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Deserialize;

use crate::{
    DNS_MEDIA_TYPE, DnsProbe, DoHForwarder, MAX_DNS_MESSAGE_BYTES, ResolveError, Resolver,
    probe::{NONCE_LENGTH, Nonce},
    resolver::IntraResolution,
};

const MAX_ENCODED_DNS_MESSAGE_BYTES: usize = MAX_DNS_MESSAGE_BYTES.div_ceil(3) * 4;

#[derive(Debug, Deserialize)]
struct DnsQuery {
    dns: String,
}

#[derive(Clone)]
struct AppState {
    resolver: Resolver,
    forwarder: DoHForwarder,
    probe: Option<DnsProbe>,
}

#[derive(Debug, thiserror::Error)]
enum HttpError {
    #[error("the dns query parameter must be unpadded base64url")]
    InvalidDnsParameter,
    #[error("Content-Type must be application/dns-message")]
    UnsupportedMediaType,
    #[error("DNS message exceeds 65535 bytes")]
    MessageTooLarge,
    #[error("request body is not a valid DNS message")]
    InvalidDnsMessage,
    #[error("failed to encode DNS response")]
    ResponseEncoding,
}

impl IntoResponse for HttpError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::InvalidDnsParameter | Self::InvalidDnsMessage => StatusCode::BAD_REQUEST,
            Self::UnsupportedMediaType => StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Self::MessageTooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Self::ResponseEncoding => StatusCode::INTERNAL_SERVER_ERROR,
        };
        (status, self.to_string()).into_response()
    }
}

/// Builds the HTTP router for the iOS `/query` and Intra `/intra` endpoints.
pub fn router(resolver: Resolver, forwarder: DoHForwarder) -> Router {
    router_with_probe(resolver, forwarder, None)
}

/// Builds the DNS-over-HTTPS router with optional browser checks.
///
/// Pass `None` to disable the probe control routes. Both DNS endpoints still
/// handle probe names locally.
pub fn router_with_probe(
    resolver: Resolver,
    forwarder: DoHForwarder,
    probe: Option<DnsProbe>,
) -> Router {
    Router::new()
        .route("/query", get(get_dns_query).post(post_dns_query))
        .route("/intra", get(get_intra_query).post(post_intra_query))
        .layer(DefaultBodyLimit::max(MAX_DNS_MESSAGE_BYTES))
        .route(
            "/dns-probe/{operation}",
            post(probe_request).layer(DefaultBodyLimit::max(NONCE_LENGTH)),
        )
        .with_state(AppState { resolver, forwarder, probe })
}

async fn probe_request(
    State(state): State<AppState>,
    Path(operation): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let status = match (&state.probe, operation.as_str()) {
        (Some(probe), "start" | "result") => match probe.authenticate(&headers, &body) {
            Ok(nonce) if operation == "start" => probe.start(nonce).await,
            Ok(nonce) => probe.result(nonce).await,
            Err(status) => status,
        },
        _ => StatusCode::NOT_FOUND,
    };

    (status, [(CACHE_CONTROL, "no-store")]).into_response()
}

async fn get_dns_query(
    State(state): State<AppState>,
    Query(query): Query<DnsQuery>,
) -> Result<Response, HttpError> {
    let wire_request = decode_dns_parameter(&query.dns)?;
    resolve(&state, &wire_request).await
}

async fn post_dns_query(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, HttpError> {
    require_dns_media_type(&headers)?;

    resolve(&state, &body).await
}

async fn get_intra_query(
    State(state): State<AppState>,
    Query(query): Query<DnsQuery>,
) -> Result<Response, HttpError> {
    let wire_request = decode_dns_parameter(&query.dns)?;
    resolve_for_intra(&state, &wire_request).await
}

async fn post_intra_query(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, HttpError> {
    require_dns_media_type(&headers)?;

    resolve_for_intra(&state, &body).await
}

async fn resolve(state: &AppState, wire_request: &[u8]) -> Result<Response, HttpError> {
    let (wire_response, nonce) =
        state.resolver.resolve_for_ios(wire_request).map_err(map_resolve_error)?;

    Ok(observed_dns_response(state, wire_response, nonce).await)
}

async fn resolve_for_intra(state: &AppState, wire_request: &[u8]) -> Result<Response, HttpError> {
    match state.resolver.resolve_for_intra(wire_request).map_err(map_resolve_error)? {
        IntraResolution::Local(response, nonce) => {
            Ok(observed_dns_response(state, response, nonce).await)
        }
        IntraResolution::Forward => match state.forwarder.forward(wire_request).await {
            Ok(response) => Ok(dns_response(response)),
            Err(_) => {
                state.resolver.servfail(wire_request).map(dns_response).map_err(map_resolve_error)
            }
        },
    }
}

async fn observed_dns_response(
    state: &AppState,
    wire_response: Vec<u8>,
    nonce: Option<Nonce>,
) -> Response {
    let mut response = dns_response(wire_response);

    if let Some(nonce) = nonce {
        if let Some(probe) = &state.probe {
            probe.observe(nonce).await;
        }

        // A cached reply would skip recording the lookup.
        response.headers_mut().insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }

    response
}

fn dns_response(wire_response: Vec<u8>) -> Response {
    let mut response = wire_response.into_response();
    response.headers_mut().insert(CONTENT_TYPE, HeaderValue::from_static(DNS_MEDIA_TYPE));
    response
}

fn require_dns_media_type(headers: &HeaderMap) -> Result<(), HttpError> {
    let content_type = headers.get(CONTENT_TYPE).and_then(|value| value.to_str().ok());
    if !content_type.is_some_and(|value| value.eq_ignore_ascii_case(DNS_MEDIA_TYPE)) {
        return Err(HttpError::UnsupportedMediaType);
    }
    Ok(())
}

fn map_resolve_error(error: ResolveError) -> HttpError {
    match error {
        ResolveError::Decode(_) => HttpError::InvalidDnsMessage,
        ResolveError::Encode(_) => HttpError::ResponseEncoding,
    }
}

fn decode_dns_parameter(encoded: &str) -> Result<Vec<u8>, HttpError> {
    if encoded.len() > MAX_ENCODED_DNS_MESSAGE_BYTES {
        return Err(HttpError::MessageTooLarge);
    }
    let wire_request =
        URL_SAFE_NO_PAD.decode(encoded).map_err(|_error| HttpError::InvalidDnsParameter)?;
    if wire_request.len() > MAX_DNS_MESSAGE_BYTES {
        return Err(HttpError::MessageTooLarge);
    }
    Ok(wire_request)
}

#[cfg(test)]
mod tests {
    use std::{
        net::Ipv4Addr,
        sync::{
            Arc, Mutex,
            mpsc::{self, Receiver, Sender, TryRecvError},
        },
        time::Duration,
    };

    use axum::{
        body::{Body, to_bytes},
        extract::State,
        http::{
            Method, Request,
            header::{ACCEPT, AUTHORIZATION},
        },
        routing::post,
    };
    use hickory_proto::{
        op::{Message, MessageType, OpCode, Query, ResponseCode},
        rr::{Name, RData, Record, RecordType, rdata::A},
    };
    use reqwest::Url;
    use tokio::task::JoinHandle;
    use tower::ServiceExt;

    use super::*;
    use crate::ROCGATE_HOSTNAMES;

    const GATEWAY_IPV4_A: Ipv4Addr = Ipv4Addr::new(93, 184, 216, 34);
    const GATEWAY_IPV4_B: Ipv4Addr = Ipv4Addr::new(1, 1, 1, 1);
    const UPSTREAM_IPV4: Ipv4Addr = Ipv4Addr::new(198, 51, 100, 42);
    const PROBE_SECRET: &str = "1111111111111111111111111111111111111111111111111111111111111111";

    #[derive(Clone)]
    struct MockState {
        requests: Sender<ForwardedRequest>,
        delay: Duration,
        failure_status: Arc<Mutex<Option<StatusCode>>>,
    }

    #[derive(Debug)]
    struct ForwardedRequest {
        body: Vec<u8>,
        content_type: Option<HeaderValue>,
        accept: Option<HeaderValue>,
    }

    struct MockUpstream {
        url: Url,
        requests: Receiver<ForwardedRequest>,
        failure_status: Arc<Mutex<Option<StatusCode>>>,
        task: JoinHandle<()>,
    }

    impl Drop for MockUpstream {
        fn drop(&mut self) {
            self.task.abort();
        }
    }

    impl MockUpstream {
        async fn start(delay: Duration) -> Self {
            Self::start_with_status(delay, None).await
        }

        async fn start_failing(status: StatusCode) -> Self {
            Self::start_with_status(Duration::ZERO, Some(status)).await
        }

        async fn start_with_status(delay: Duration, failure_status: Option<StatusCode>) -> Self {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("mock upstream should bind");
            let address = listener.local_addr().expect("mock address should be available");
            let url = Url::parse(&format!("http://{address}/dns-query"))
                .expect("mock URL should be valid");
            let (request_tx, requests) = mpsc::channel();
            let failure_status = Arc::new(Mutex::new(failure_status));
            let app = Router::new().route("/dns-query", post(mock_upstream_query)).with_state(
                MockState { requests: request_tx, delay, failure_status: failure_status.clone() },
            );
            let task = tokio::spawn(async move {
                axum::serve(listener, app).await.expect("mock upstream should serve");
            });
            Self { url, requests, failure_status, task }
        }
    }

    fn app() -> Router {
        let unavailable =
            Url::parse("http://127.0.0.1:9/dns-query").expect("fixture URL should be valid");
        app_with_upstreams([unavailable.clone(), unavailable], Duration::from_secs(1))
    }

    fn app_with_upstreams(upstream_urls: [Url; 2], timeout: Duration) -> Router {
        app_with_limits(
            upstream_urls,
            timeout,
            timeout.saturating_add(timeout),
            crate::MAX_CONCURRENT_UPSTREAM_QUERIES,
        )
    }

    fn app_with_limits(
        upstream_urls: [Url; 2],
        endpoint_timeout: Duration,
        total_timeout: Duration,
        max_concurrent_queries: usize,
    ) -> Router {
        let resolver = Resolver::new(vec![GATEWAY_IPV4_A, GATEWAY_IPV4_B])
            .expect("resolver fixture should be valid");
        let forwarder = DoHForwarder::with_test_limits(
            upstream_urls,
            endpoint_timeout,
            total_timeout,
            max_concurrent_queries,
        )
        .expect("forwarder fixture should build");
        router(resolver, forwarder)
    }

    fn probe_app() -> Router {
        let resolver = Resolver::new(vec![GATEWAY_IPV4_A]).expect("resolver fixture should build");
        let forwarder = DoHForwarder::new().expect("forwarder fixture should build");
        let probe = DnsProbe::new(PROBE_SECRET).expect("probe fixture should build");

        router_with_probe(resolver, forwarder, Some(probe))
    }

    async fn probe_control(
        app: Router,
        operation: &str,
        nonce: String,
        authorized: bool,
    ) -> Response {
        let mut request =
            Request::builder().method(Method::POST).uri(format!("/dns-probe/{operation}"));
        if authorized {
            request = request.header(AUTHORIZATION, format!("Bearer {PROBE_SECRET}"));
        }

        app.oneshot(request.body(Body::from(nonce)).expect("fixture request should build"))
            .await
            .expect("probe control should return a response")
    }

    fn dns_query(name: &str) -> Vec<u8> {
        dns_query_for(name, RecordType::A)
    }

    fn dns_query_for(name: &str, record_type: RecordType) -> Vec<u8> {
        let mut message = Message::new(0x1234, MessageType::Query, OpCode::Query);
        message.metadata.recursion_desired = true;
        message.add_query(Query::query(
            Name::from_ascii(name).expect("query name fixture should be valid"),
            record_type,
        ));
        message.to_vec().expect("query fixture should encode")
    }

    async fn send_post(
        app: Router,
        path: &'static str,
        body: Vec<u8>,
        content_type: &'static str,
    ) -> Response {
        app.oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(path)
                .header(CONTENT_TYPE, content_type)
                .body(Body::from(body))
                .expect("request fixture should build"),
        )
        .await
        .expect("router should respond")
    }

    async fn send_get(app: Router, path: &str, wire_query: &[u8]) -> Response {
        let encoded = URL_SAFE_NO_PAD.encode(wire_query);
        app.oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!("{path}?dns={encoded}"))
                .body(Body::empty())
                .expect("request fixture should build"),
        )
        .await
        .expect("router should respond")
    }

    async fn decode_dns_response(response: Response) -> Message {
        let body = to_bytes(response.into_body(), MAX_DNS_MESSAGE_BYTES)
            .await
            .expect("response body should be readable");
        Message::from_vec(&body).expect("response should contain a DNS message")
    }

    async fn mock_upstream_query(
        State(state): State<MockState>,
        headers: HeaderMap,
        body: Bytes,
    ) -> Response {
        state
            .requests
            .send(ForwardedRequest {
                body: body.to_vec(),
                content_type: headers.get(CONTENT_TYPE).cloned(),
                accept: headers.get(ACCEPT).cloned(),
            })
            .expect("test should retain mock request receiver");
        tokio::time::sleep(state.delay).await;
        if let Some(status) = *state.failure_status.lock().expect("mock status") {
            return status.into_response();
        }

        let request = Message::from_vec(&body).expect("forwarded request should be valid DNS");
        let mut response = Message::response(request.metadata.id, request.metadata.op_code);
        response.add_queries(request.queries.iter().cloned());
        response.metadata.recursion_desired = request.metadata.recursion_desired;
        response.metadata.recursion_available = true;
        let query = request.queries.first().expect("forwarded request should have one question");
        response.add_answer(Record::from_rdata(
            query.name().clone(),
            60,
            RData::A(A(UPSTREAM_IPV4)),
        ));
        dns_response(response.to_vec().expect("mock response should encode"))
    }

    #[tokio::test]
    async fn ios_post_query_should_return_dns_wire_format_response() {
        let response =
            send_post(app(), "/query", dns_query(ROCGATE_HOSTNAMES[0]), DNS_MEDIA_TYPE).await;
        let status = response.status();
        let content_type = response.headers().get(CONTENT_TYPE).cloned();
        let message = decode_dns_response(response).await;

        assert_eq!(
            (status, content_type.as_ref(), message.answers.len()),
            (StatusCode::OK, Some(&HeaderValue::from_static(DNS_MEDIA_TYPE)), 2)
        );
    }

    #[tokio::test]
    async fn ios_get_query_should_return_dns_wire_format_response() {
        let response = send_get(app(), "/query", &dns_query(ROCGATE_HOSTNAMES[0])).await;
        let message = decode_dns_response(response).await;

        assert_eq!(message.answers.len(), 2);
    }

    #[tokio::test]
    async fn cloned_http_router_should_share_gateway_rotation() {
        let app = app();
        let first = decode_dns_response(
            send_get(app.clone(), "/query", &dns_query(ROCGATE_HOSTNAMES[0])).await,
        )
        .await;
        let second =
            decode_dns_response(send_get(app, "/query", &dns_query(ROCGATE_HOSTNAMES[0])).await)
                .await;

        assert_eq!(first.answers[0].data, RData::A(A(GATEWAY_IPV4_A)));
        assert_eq!(second.answers[0].data, RData::A(A(GATEWAY_IPV4_B)));
    }

    #[tokio::test]
    async fn intra_post_target_query_should_return_local_answer() {
        let response =
            send_post(app(), "/intra", dns_query(ROCGATE_HOSTNAMES[0]), DNS_MEDIA_TYPE).await;
        let message = decode_dns_response(response).await;

        assert_eq!(
            message.answers.first().map(|answer| &answer.data),
            Some(&RData::A(A(GATEWAY_IPV4_A)))
        );
    }

    #[tokio::test]
    async fn intra_get_target_query_should_return_local_answer() {
        let response = send_get(app(), "/intra", &dns_query(ROCGATE_HOSTNAMES[0])).await;
        let message = decode_dns_response(response).await;

        assert_eq!(
            message.answers.first().map(|answer| &answer.data),
            Some(&RData::A(A(GATEWAY_IPV4_A)))
        );
    }

    #[tokio::test]
    async fn intra_target_aaaa_query_should_return_nodata() {
        let response = send_post(
            app(),
            "/intra",
            dns_query_for(ROCGATE_HOSTNAMES[0], RecordType::AAAA),
            DNS_MEDIA_TYPE,
        )
        .await;
        let message = decode_dns_response(response).await;

        assert_eq!(
            (message.metadata.response_code, message.answers.is_empty()),
            (ResponseCode::NoError, true)
        );
    }

    #[tokio::test]
    async fn both_doh_paths_should_confirm_and_consume_the_matching_attempt() {
        let app = probe_app();

        for (index, path) in ["/query", "/intra"].into_iter().enumerate() {
            for post in [false, true] {
                let nonce = format!("{:032x}", 2 * index + usize::from(post));
                let query =
                    dns_query_for(&format!("{nonce}.DNS-PROBE.rokbattles.com"), RecordType::AAAA);

                assert_eq!(
                    probe_control(app.clone(), "start", nonce.clone(), true).await.status(),
                    StatusCode::NO_CONTENT
                );

                let response = if post {
                    send_post(app.clone(), path, query, DNS_MEDIA_TYPE).await
                } else {
                    send_get(app.clone(), path, &query).await
                };
                assert_eq!(response.headers()[CACHE_CONTROL], "no-store");
                let response = decode_dns_response(response).await;
                assert_eq!(response.metadata.response_code, ResponseCode::NXDomain);
                assert!(response.answers.is_empty());

                for expected in [StatusCode::NO_CONTENT, StatusCode::NOT_FOUND] {
                    assert_eq!(
                        probe_control(app.clone(), "result", nonce.clone(), true).await.status(),
                        expected
                    );
                }
            }
        }
    }

    #[tokio::test]
    async fn intra_should_keep_probe_names_local_when_checks_are_disabled() {
        let query = dns_query("0123456789abcdef0123456789abcdef.dns-probe.rokbattles.com");
        let response = send_get(app(), "/intra", &query).await;
        let reply = decode_dns_response(response).await;

        assert_eq!(reply.metadata.response_code, ResponseCode::NXDomain);
        assert!(reply.answers.is_empty());
    }

    #[tokio::test]
    async fn probe_controls_should_require_authorization_and_only_expose_start_and_result() {
        let app = probe_app();
        let nonce = "abcdef0123456789abcdef0123456789".to_string();

        for operation in ["start", "result"] {
            assert_eq!(
                probe_control(app.clone(), operation, nonce.clone(), false).await.status(),
                StatusCode::UNAUTHORIZED
            );
        }

        assert_eq!(
            probe_control(app, "observed", nonce, true).await.status(),
            StatusCode::NOT_FOUND
        );
    }

    #[tokio::test]
    async fn cdn_queries_should_be_answered_locally_on_both_endpoints() {
        let primary = MockUpstream::start(Duration::ZERO).await;
        let fallback = MockUpstream::start(Duration::ZERO).await;
        for path in ["/query", "/intra"] {
            for record_type in [RecordType::A, RecordType::AAAA] {
                let app = app_with_upstreams(
                    [primary.url.clone(), fallback.url.clone()],
                    Duration::from_secs(1),
                );
                let query = dns_query_for("rocgate.lilithcdn.com", record_type);
                for response in [
                    send_get(app.clone(), path, &query).await,
                    send_post(app, path, query, DNS_MEDIA_TYPE).await,
                ] {
                    let message = decode_dns_response(response).await;
                    assert_eq!(message.metadata.response_code, ResponseCode::NoError);
                    if record_type == RecordType::A {
                        assert_eq!(message.answers.len(), 2);
                        for address in [GATEWAY_IPV4_A, GATEWAY_IPV4_B] {
                            assert!(
                                message
                                    .answers
                                    .iter()
                                    .any(|answer| answer.data == RData::A(A(address)))
                            );
                        }
                    } else {
                        assert!(message.answers.is_empty());
                    }
                }
            }
        }
        assert_eq!(
            primary.requests.try_recv().expect_err("CDN query should stay local"),
            mpsc::TryRecvError::Empty
        );
        assert_eq!(
            fallback.requests.try_recv().expect_err("CDN query should stay local"),
            mpsc::TryRecvError::Empty
        );
    }

    #[tokio::test]
    async fn intra_non_target_query_should_be_forwarded_to_upstream_doh() {
        let primary = MockUpstream::start(Duration::ZERO).await;
        let fallback = MockUpstream::start(Duration::ZERO).await;
        let query = dns_query("www.cloudflare.com");
        let response = send_post(
            app_with_upstreams([primary.url.clone(), fallback.url.clone()], Duration::from_secs(1)),
            "/intra",
            query.clone(),
            DNS_MEDIA_TYPE,
        )
        .await;
        let message = decode_dns_response(response).await;
        let forwarded = primary.requests.recv().expect("primary should receive one request");

        assert_eq!(
            (
                message.answers.first().map(|answer| &answer.data),
                forwarded.body,
                forwarded.content_type,
                forwarded.accept,
                matches!(fallback.requests.try_recv(), Err(TryRecvError::Empty)),
            ),
            (
                Some(&RData::A(A(UPSTREAM_IPV4))),
                query,
                Some(HeaderValue::from_static(DNS_MEDIA_TYPE)),
                Some(HeaderValue::from_static(DNS_MEDIA_TYPE)),
                true,
            )
        );
    }

    #[tokio::test]
    async fn intra_query_should_fail_over_when_primary_doh_is_unavailable() {
        let fallback = MockUpstream::start(Duration::ZERO).await;
        let unavailable =
            Url::parse("http://127.0.0.1:9/dns-query").expect("fixture URL should be valid");
        let query = dns_query("www.cloudflare.com");
        let response = send_post(
            app_with_upstreams([unavailable, fallback.url.clone()], Duration::from_secs(1)),
            "/intra",
            query.clone(),
            DNS_MEDIA_TYPE,
        )
        .await;
        let message = decode_dns_response(response).await;
        let forwarded = fallback.requests.recv().expect("fallback should receive the retry");

        assert_eq!(
            (message.answers.first().map(|answer| &answer.data), forwarded.body),
            (Some(&RData::A(A(UPSTREAM_IPV4))), query)
        );
    }

    #[tokio::test]
    async fn intra_query_should_fail_over_when_primary_doh_response_is_invalid() {
        let primary = MockUpstream::start_failing(StatusCode::BAD_GATEWAY).await;
        let fallback = MockUpstream::start(Duration::ZERO).await;
        let query = dns_query("www.cloudflare.com");
        let response = send_post(
            app_with_upstreams([primary.url.clone(), fallback.url.clone()], Duration::from_secs(1)),
            "/intra",
            query.clone(),
            DNS_MEDIA_TYPE,
        )
        .await;
        let message = decode_dns_response(response).await;
        let primary_request = primary.requests.recv().expect("primary should receive the query");
        let fallback_request = fallback.requests.recv().expect("fallback should receive the retry");

        assert_eq!(
            (
                message.answers.first().map(|answer| &answer.data),
                primary_request.body,
                fallback_request.body,
            ),
            (Some(&RData::A(A(UPSTREAM_IPV4))), query.clone(), query)
        );
    }

    #[tokio::test]
    async fn forwarder_should_preserve_both_errors_then_retry_the_primary() {
        let primary = MockUpstream::start_failing(StatusCode::NO_CONTENT).await;
        let fallback = MockUpstream::start_failing(StatusCode::SERVICE_UNAVAILABLE).await;
        let forwarder = DoHForwarder::with_test_limits(
            [primary.url.clone(), fallback.url.clone()],
            Duration::from_secs(3),
            Duration::from_secs(5),
            1,
        )
        .expect("forwarder should build");
        let query = dns_query("upstream.example");
        let error = forwarder.forward(&query).await.expect_err("neither attempt returned DNS");
        assert!(matches!(
            error,
            crate::ForwardError::AttemptsFailed { primary, fallback }
                if matches!(*primary, crate::ForwardError::UnsupportedMediaType)
                    && matches!(*fallback, crate::ForwardError::Status(StatusCode::SERVICE_UNAVAILABLE))
        ));
        assert_eq!(fallback.requests.try_recv().expect("fallback attempt").body, query);

        *primary.failure_status.lock().expect("mock status") = None;
        let response = forwarder.clone().forward(&query).await.expect("permit should be reusable");
        let message = Message::from_vec(&response).expect("valid response");
        assert_eq!(
            message.answers.first().map(|answer| &answer.data),
            Some(&RData::A(A(UPSTREAM_IPV4)))
        );
        assert!(matches!(fallback.requests.try_recv(), Err(TryRecvError::Empty)));
    }

    #[tokio::test]
    async fn endpoint_timeouts_should_be_distinct_from_the_shared_deadline() {
        let upstream = MockUpstream::start(Duration::from_secs(5)).await;
        let forwarder = DoHForwarder::with_test_limits(
            [upstream.url.clone(), upstream.url.clone()],
            Duration::from_millis(50),
            Duration::from_secs(2),
            1,
        )
        .expect("forwarder should build");
        let error = forwarder
            .forward(&dns_query("private.example"))
            .await
            .expect_err("both attempts should time out");

        assert_eq!(
            error.to_string(),
            "both upstream DoH attempts failed (primary: upstream DoH endpoint timeout; fallback: upstream DoH endpoint timeout)"
        );
    }

    #[tokio::test]
    async fn shared_deadline_should_release_the_only_forwarding_permit() {
        let upstream = MockUpstream::start(Duration::from_secs(5)).await;
        let forwarder = DoHForwarder::with_test_limits(
            [upstream.url.clone(), upstream.url.clone()],
            Duration::from_secs(2),
            Duration::from_millis(50),
            1,
        )
        .expect("forwarder should build");
        let query = dns_query("private.example");

        for _ in 0..2 {
            assert!(matches!(forwarder.forward(&query).await, Err(crate::ForwardError::Deadline)));
        }
    }

    #[tokio::test]
    async fn intra_upstream_timeout_should_return_dns_servfail() {
        let upstream = MockUpstream::start(Duration::from_millis(200)).await;
        let response = send_post(
            app_with_upstreams(
                [upstream.url.clone(), upstream.url.clone()],
                Duration::from_millis(20),
            ),
            "/intra",
            dns_query("www.cloudflare.com"),
            DNS_MEDIA_TYPE,
        )
        .await;
        let status = response.status();
        let content_type = response.headers().get(CONTENT_TYPE).cloned();
        let message = decode_dns_response(response).await;

        assert_eq!(
            (status, content_type, message.metadata.response_code, message.metadata.id),
            (
                StatusCode::OK,
                Some(HeaderValue::from_static(DNS_MEDIA_TYPE)),
                ResponseCode::ServFail,
                0x1234,
            )
        );
    }

    #[tokio::test]
    async fn saturated_upstream_capacity_should_shed_without_starting_an_exchange() {
        let primary = MockUpstream::start(Duration::from_millis(200)).await;
        let fallback = MockUpstream::start(Duration::ZERO).await;
        let app = app_with_limits(
            [primary.url.clone(), fallback.url.clone()],
            Duration::from_secs(1),
            Duration::from_secs(1),
            1,
        );
        let query = dns_query("www.cloudflare.com");
        let first = tokio::spawn(send_post(app.clone(), "/intra", query.clone(), DNS_MEDIA_TYPE));

        tokio::time::timeout(Duration::from_secs(1), async {
            loop {
                match primary.requests.try_recv() {
                    Ok(_) => break,
                    Err(TryRecvError::Empty) => tokio::task::yield_now().await,
                    Err(TryRecvError::Disconnected) => {
                        panic!("primary request channel should remain connected")
                    }
                }
            }
        })
        .await
        .expect("first query should reach the primary");

        let shed = send_post(app.clone(), "/intra", query, DNS_MEDIA_TYPE).await;
        let shed_message = decode_dns_response(shed).await;
        let first_message =
            decode_dns_response(first.await.expect("first query should complete")).await;

        assert_eq!(
            (
                shed_message.metadata.response_code,
                first_message.metadata.response_code,
                matches!(fallback.requests.try_recv(), Err(TryRecvError::Empty)),
            ),
            (ResponseCode::ServFail, ResponseCode::NoError, true)
        );

        assert!(matches!(primary.requests.try_recv(), Err(TryRecvError::Empty)));
        let retry = dns_query("recovered.example");
        let recovered = decode_dns_response(send_get(app, "/intra", &retry).await).await;
        assert_eq!(recovered.metadata.response_code, ResponseCode::NoError);
        assert_eq!(primary.requests.try_recv().expect("recovered exchange").body, retry);
        assert!(matches!(fallback.requests.try_recv(), Err(TryRecvError::Empty)));
    }

    #[tokio::test]
    async fn ios_non_target_query_should_remain_refused_without_forwarding() {
        let upstream = MockUpstream::start(Duration::ZERO).await;
        let response = send_post(
            app_with_upstreams(
                [upstream.url.clone(), upstream.url.clone()],
                Duration::from_secs(1),
            ),
            "/query",
            dns_query("www.cloudflare.com"),
            DNS_MEDIA_TYPE,
        )
        .await;
        let message = decode_dns_response(response).await;

        assert_eq!(
            (
                message.metadata.response_code,
                matches!(upstream.requests.try_recv(), Err(TryRecvError::Empty)),
            ),
            (ResponseCode::Refused, true)
        );
    }

    #[tokio::test]
    async fn malformed_dns_post_body_should_be_rejected() {
        let response = send_post(app(), "/query", vec![0, 1, 2], DNS_MEDIA_TYPE).await;

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn malformed_get_parameter_should_be_rejected() {
        let response = app()
            .oneshot(
                Request::builder()
                    .uri("/query?dns=not+base64")
                    .body(Body::empty())
                    .expect("request fixture should build"),
            )
            .await
            .expect("router should respond");

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn post_without_dns_media_type_should_be_rejected() {
        let response =
            send_post(app(), "/query", dns_query(ROCGATE_HOSTNAMES[0]), "application/octet-stream")
                .await;

        assert_eq!(response.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }

    #[test]
    fn oversized_encoded_get_message_should_be_rejected_before_decoding() {
        let encoded = URL_SAFE_NO_PAD.encode(vec![0; MAX_DNS_MESSAGE_BYTES + 1]);
        let error =
            decode_dns_parameter(&encoded).expect_err("decoded message should exceed DNS limit");

        assert!(matches!(error, HttpError::MessageTooLarge));
    }

    #[tokio::test]
    async fn oversized_post_message_should_be_rejected() {
        let response =
            send_post(app(), "/query", vec![0; MAX_DNS_MESSAGE_BYTES + 1], DNS_MEDIA_TYPE).await;

        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[tokio::test]
    async fn unsupported_http_method_should_return_method_not_allowed() {
        let response = app()
            .oneshot(
                Request::builder()
                    .method(Method::PUT)
                    .uri("/query")
                    .body(Body::empty())
                    .expect("request fixture should build"),
            )
            .await
            .expect("router should respond");

        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    }

    #[tokio::test]
    async fn old_dns_query_path_should_not_be_served() {
        let response = app()
            .oneshot(
                Request::builder()
                    .uri("/dns-query")
                    .body(Body::empty())
                    .expect("request fixture should build"),
            )
            .await
            .expect("router should respond");

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}
