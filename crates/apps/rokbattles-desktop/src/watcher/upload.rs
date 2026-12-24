//! Uploads mail to ingress and validates its acknowledgements.
//!
//! An acknowledgement must match the uploaded filename's mail ID and pair HTTP 201
//! with `stored` or HTTP 200 with `skipped`. Invalid acknowledgements allow retries
//! because ingress may have stored the mail before the client lost the response.

use std::{io::Read, time::Duration};

use flate2::{Compression, read::GzEncoder};
use reqwest::{
    StatusCode,
    header::{CONTENT_ENCODING, HeaderMap, HeaderValue},
    multipart::{Form, Part},
};
use serde::Deserialize;

/// An acknowledged upload outcome.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum UploadStatus {
    /// Ingress stored the mail under a new ID.
    Stored,
    /// Ingress already has this ID and retains the previously stored mail.
    Skipped,
}

impl UploadStatus {
    pub(crate) fn log_message(self, file_name: &str) -> String {
        match self {
            UploadStatus::Stored => format!("Stored new mail {file_name}"),
            UploadStatus::Skipped => format!("Skipped mail {file_name} (ID already stored)"),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum UploadApiError {
    #[error("upload preparation failed: {0}")]
    Preparation(#[from] tokio::task::JoinError),

    #[error("upload request failed: {0}")]
    Request(#[from] reqwest::Error),

    #[error("API rejected upload: {status} {message}")]
    Rejected { status: StatusCode, retry_after: Option<Duration>, message: String },

    #[error("invalid upload acknowledgement ({status}): {message}")]
    Protocol { status: StatusCode, message: String },
}

impl UploadApiError {
    /// Returns whether the upload can be retried without a source change.
    ///
    /// Preparation, transport, and protocol errors, HTTP 429, and server errors allow retries.
    /// Other HTTP rejections require a changed file signature before another attempt.
    pub(crate) fn is_retryable(&self) -> bool {
        match self {
            Self::Preparation(_) | Self::Request(_) | Self::Protocol { .. } => true,
            Self::Rejected { status, .. } => {
                *status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error()
            }
        }
    }

    /// Returns the server's retry delay if its deadline can be stored in SQLite.
    ///
    /// Returns `None` for a missing or zero delay, or if adding it to `now_ms`
    /// exceeds SQLite's signed 64-bit timestamp range. Use exponential backoff instead.
    pub(crate) fn retry_after(&self, now_ms: u128) -> Option<Duration> {
        match self {
            Self::Rejected { retry_after: Some(delay), .. } if !delay.is_zero() => {
                i64::try_from(now_ms.checked_add(delay.as_millis())?).ok()?;

                Some(*delay)
            }
            _ => None,
        }
    }

    pub(crate) fn is_rate_limited(&self) -> bool {
        matches!(self, Self::Rejected { status: StatusCode::TOO_MANY_REQUESTS, .. })
    }
}

#[derive(Deserialize)]
struct UploadResponse {
    status: UploadStatus,
    mail_id: String,
}

/// Uploads mail bytes and validates the acknowledgement against `file_name`.
///
/// Sends gzip when it reduces the request size after accounting for the
/// multipart file part's `Content-Encoding` header.
///
/// # Errors
///
/// Returns an error if upload preparation or the request fails, ingress rejects
/// it, or the response is too large or lacks a matching acknowledgement.
///
/// # Cancellation
///
/// Ingress may store the mail even if this future is cancelled. Leave the source
/// pending until an attempt receives a valid acknowledgement.
pub(crate) async fn post_file_to_api(
    client: &reqwest::Client,
    api_url: &str,
    file_name: &str,
    bytes: Vec<u8>,
) -> Result<UploadStatus, UploadApiError> {
    let part = tokio::task::spawn_blocking(move || encode_mail_part(bytes))
        .await?
        .file_name(file_name.to_string())
        .mime_str("application/octet-stream")?;
    let form = Form::new().part("file", part);

    let resp = client.post(api_url).multipart(form).send().await?;
    let status = resp.status();

    if !status.is_success() {
        let retry_after = resp
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|h| h.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
            .map(Duration::from_secs);

        let message = read_response_body(resp)
            .await
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_else(|error| format!("could not read error response: {error}"));

        return Err(UploadApiError::Rejected { status, retry_after, message });
    }

    let body = read_response_body(resp)
        .await
        .map_err(|error| UploadApiError::Protocol { status, message: error.to_string() })?;

    let response = serde_json::from_slice::<UploadResponse>(&body)
        .map_err(|error| UploadApiError::Protocol { status, message: error.to_string() })?;

    if file_name.strip_prefix("Persistent.Mail.") != Some(response.mail_id.as_str()) {
        return Err(UploadApiError::Protocol {
            status,
            message: format!("mail ID {} does not match {file_name}", response.mail_id),
        });
    }

    if !matches!(
        (status, response.status),
        (StatusCode::CREATED, UploadStatus::Stored) | (StatusCode::OK, UploadStatus::Skipped)
    ) {
        return Err(UploadApiError::Protocol {
            status,
            message: format!("unexpected HTTP status for {:?}", response.status),
        });
    }

    Ok(response.status)
}

fn encode_mail_part(bytes: Vec<u8>) -> Part {
    const GZIP_HEADER_BYTES: usize = "content-encoding: gzip\r\n".len();

    // Stop encoding once gzip can no longer reduce the request size.
    let limit = bytes.len().saturating_sub(GZIP_HEADER_BYTES);
    let mut compressed = Vec::new();
    let result = GzEncoder::new(bytes.as_slice(), Compression::fast())
        .take(limit as u64)
        .read_to_end(&mut compressed);

    if result.is_ok() && compressed.len() < limit {
        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_ENCODING, HeaderValue::from_static("gzip"));
        Part::bytes(compressed).headers(headers)
    } else {
        Part::bytes(bytes)
    }
}

async fn read_response_body(mut response: reqwest::Response) -> anyhow::Result<Vec<u8>> {
    const LIMIT: usize = 8192;
    // A stalled body must not delay a known rejection or its Retry-After.
    anyhow::ensure!(
        response.content_length().is_none_or(|len| len <= LIMIT as u64),
        "response body exceeds {LIMIT} bytes"
    );

    let mut body = Vec::new();

    while let Some(chunk) = response.chunk().await? {
        anyhow::ensure!(chunk.len() <= LIMIT - body.len(), "response body exceeds {LIMIT} bytes");

        body.extend_from_slice(&chunk);
    }

    Ok(body)
}

pub(crate) fn upload_backoff(attempts: u32) -> Duration {
    let seconds = 2u64.saturating_pow(attempts.min(10));

    Duration::from_secs(seconds.clamp(2, 300))
}

#[cfg(test)]
pub(super) mod tests {
    use flate2::bufread::GzDecoder;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    use super::*;
    use crate::watcher::{
        apply_upload_result,
        state::WatcherState,
        store::{FileSig, QueuedUpload, UploadDb, UploadStore},
    };

    pub(in crate::watcher) async fn respond_once(
        response: String,
    ) -> (String, tokio::task::JoinHandle<Vec<u8>>) {
        let (url, serve) = bind_upload_api(response).await;
        let task = tokio::spawn(async move {
            tokio::time::timeout(Duration::from_secs(5), serve)
                .await
                .expect("local API completed within timeout")
        });

        (url, task)
    }

    pub(in crate::watcher) async fn bind_upload_api(
        response: String,
    ) -> (String, impl Future<Output = Vec<u8>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind local API");
        let url = format!("http://{}/v2/upload", listener.local_addr().expect("local address"));

        (url, async move {
            let (mut stream, _) = listener.accept().await.expect("accept upload");
            let request = read_request(&mut stream).await;

            stream.write_all(response.as_bytes()).await.expect("write API response");
            stream.shutdown().await.expect("close response");

            request
        })
    }

    pub(in crate::watcher) async fn read_request(stream: &mut tokio::net::TcpStream) -> Vec<u8> {
        let mut request = Vec::new();
        let mut buffer = [0; 4096];

        loop {
            let count = stream.read(&mut buffer).await.expect("read upload");
            assert_ne!(count, 0, "request ended before its body");
            request.extend_from_slice(buffer.get(..count).expect("read fits buffer"));

            if let Some(header_end) = request.windows(4).position(|part| part == b"\r\n\r\n") {
                let headers =
                    std::str::from_utf8(request.get(..header_end).expect("request headers"))
                        .expect("ASCII request headers");

                let body_len = headers
                    .lines()
                    .filter_map(|line| line.split_once(':'))
                    .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                    .expect("multipart content length")
                    .1
                    .trim()
                    .parse::<usize>()
                    .expect("numeric content length");

                if request.len() >= header_end + 4 + body_len {
                    break;
                }
            }
        }

        request
    }

    pub(in crate::watcher) fn response(status: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    pub(in crate::watcher) fn client() -> reqwest::Client {
        reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .expect("local API client")
    }

    fn pending_upload() -> (WatcherState, QueuedUpload) {
        let mut state = WatcherState::new(UploadStore::default());

        state.enqueue_upload(QueuedUpload {
            path: "Persistent.Mail.123".to_string(),
            sig: Some(FileSig { size: 1, modified: 0 }),
            attempts: 0,
            not_before_ms: None,
        });

        let item = state.next_preparation(1000).expect("pending upload ready");

        (state, item)
    }

    fn split_headers(message: &[u8]) -> (&str, &[u8]) {
        let header_end =
            message.windows(4).position(|part| part == b"\r\n\r\n").expect("header terminator");
        let headers = message.get(..header_end).expect("headers");
        let body = message.get(header_end + 4..).expect("body");

        (std::str::from_utf8(headers).expect("UTF-8 headers"), body)
    }

    #[tokio::test]
    async fn upload_acknowledges_stored_mail_and_sends_a_gzip_file_part() {
        let (url, server) = respond_once(response(
            "201 Created",
            r#"{"status":"stored","mail_id":"123","mail_type":"Battle"}"#,
        ))
        .await;
        let bytes = b"\x00binary mail\xff".repeat(128);
        let (mut state, item) = pending_upload();

        let result = post_file_to_api(&client(), &url, "Persistent.Mail.123", bytes.clone()).await;

        assert_eq!(result.as_ref().expect("acknowledged upload"), &UploadStatus::Stored);

        let message = apply_upload_result(&mut state, item, "Persistent.Mail.123", result, 1000);
        assert!(state.uploads.pending.is_empty());
        assert_eq!(message, "Stored new mail Persistent.Mail.123");

        let request = server.await.expect("API task");
        let (request_headers, body) = split_headers(&request);
        let (part_headers, payload) = split_headers(body);

        assert!(request_headers.starts_with("POST /v2/upload HTTP/1.1\r\n"));
        assert!(!request_headers.to_ascii_lowercase().contains("content-encoding:"));
        assert!(part_headers.contains("name=\"file\"; filename=\"Persistent.Mail.123\""));
        assert!(part_headers.contains("Content-Type: application/octet-stream"));
        assert!(
            part_headers.lines().any(|line| line.eq_ignore_ascii_case("content-encoding: gzip"))
        );

        let mut decoder = GzDecoder::new(payload);
        let mut decoded = Vec::new();
        decoder.read_to_end(&mut decoded).expect("decode uploaded gzip");
        assert_eq!(decoded, bytes);
        assert!(decoder.get_ref().starts_with(b"\r\n--"), "multipart closing boundary");
    }

    #[tokio::test]
    async fn sends_raw_mail_when_gzip_would_not_shrink_the_request() {
        let (url, server) =
            respond_once(response("201 Created", r#"{"status":"stored","mail_id":"123"}"#)).await;
        let bytes = vec![b'x'; 32];

        post_file_to_api(&client(), &url, "Persistent.Mail.123", bytes.clone())
            .await
            .expect("acknowledged upload");

        let request = server.await.expect("API task");
        let (_, body) = split_headers(&request);
        let (part_headers, payload) = split_headers(body);
        assert!(!part_headers.to_ascii_lowercase().contains("content-encoding:"));
        assert!(
            payload.strip_prefix(bytes.as_slice()).expect("original bytes").starts_with(b"\r\n--")
        );
    }

    #[tokio::test]
    async fn upload_acknowledges_existing_id_without_claiming_equal_bytes() {
        let (url, server) = respond_once(response(
            "200 OK",
            r#"{"status":"skipped","mail_id":"123","mail_type":"Battle"}"#,
        ))
        .await;
        let (mut state, item) = pending_upload();

        let result = post_file_to_api(&client(), &url, "Persistent.Mail.123", vec![1]).await;

        server.await.expect("API task");

        let message = apply_upload_result(&mut state, item, "Persistent.Mail.123", result, 1000);
        assert_eq!(message, "Skipped mail Persistent.Mail.123 (ID already stored)");
        assert!(state.uploads.pending.is_empty());
    }

    #[tokio::test]
    async fn unverifiable_success_remains_queued_for_retry() {
        for body in [
            "",
            "not json",
            "{}",
            r#"{"status":"stored"}"#,
            r#"{"mail_id":"123"}"#,
            r#"{"status":null,"mail_id":"123"}"#,
            r#"{"status":"skipped","mail_id":123}"#,
            r#"{"status":"updated","mail_id":"123"}"#,
            r#"{"status":"unknown","mail_id":"123"}"#,
            r#"{"status":"stored","mail_id":"456"}"#,
            r#"{"status":"skipped","mail_id":"456"}"#,
            r#"{"status":"skipped","mail_id":"0123"}"#,
        ] {
            let (url, server) = respond_once(response("200 OK", body)).await;
            let (mut state, item) = pending_upload();

            let result = post_file_to_api(&client(), &url, "Persistent.Mail.123", vec![1]).await;

            server.await.expect("API task");
            assert!(
                matches!(&result, Err(UploadApiError::Protocol { .. })),
                "{body:?}: {result:?}"
            );

            let message =
                apply_upload_result(&mut state, item, "Persistent.Mail.123", result, 1000);
            assert!(state.next_preparation(2999).is_none());

            let retry =
                state.next_preparation(3000).expect("invalid acknowledgement remains pending");
            assert_eq!(retry.path, "Persistent.Mail.123");
            assert_eq!(retry.attempts, 1);
            assert!(message.starts_with("Failed to upload"));
            assert!(state.uploads.api_backoff_until_ms.is_none());
        }
    }

    #[tokio::test]
    async fn truncated_success_body_remains_queued_for_retry() {
        let (url, server) = respond_once(
            "HTTP/1.1 200 OK\r\nContent-Length: 1000\r\nConnection: close\r\n\r\n{".to_string(),
        )
        .await;
        let (mut state, item) = pending_upload();

        let result = post_file_to_api(&client(), &url, "Persistent.Mail.123", vec![1]).await;

        server.await.expect("API task");
        assert!(matches!(&result, Err(UploadApiError::Protocol { .. })));

        let message = apply_upload_result(&mut state, item, "Persistent.Mail.123", result, 1000);
        assert!(state.next_preparation(3000).is_some());
        assert!(message.contains("invalid upload acknowledgement"));
    }

    #[tokio::test]
    async fn upload_rejects_unexpected_http_status_for_known_outcomes() {
        for (http_status, outcome) in
            [("202 Accepted", "stored"), ("200 OK", "stored"), ("201 Created", "skipped")]
        {
            let body = format!(r#"{{"status":"{outcome}","mail_id":"123","mail_type":"Battle"}}"#);
            let (url, server) = respond_once(response(http_status, &body)).await;

            let result = post_file_to_api(&client(), &url, "Persistent.Mail.123", vec![1]).await;

            server.await.expect("API task");
            assert!(
                matches!(result, Err(UploadApiError::Protocol { .. })),
                "{http_status}: {outcome}"
            );
        }
    }

    #[tokio::test]
    async fn connection_failure_remains_queued_for_retry() {
        let (url, server) = respond_once(String::new()).await;
        let (mut state, item) = pending_upload();

        let result = post_file_to_api(&client(), &url, "Persistent.Mail.123", vec![1]).await;
        assert!(matches!(&result, Err(UploadApiError::Request(_))));

        let message = apply_upload_result(&mut state, item, "Persistent.Mail.123", result, 1000);

        server.await.expect("API task");
        assert!(state.next_preparation(2999).is_none());
        assert!(state.next_preparation(3000).is_some());
        assert!(message.contains("upload request failed"));
    }

    #[tokio::test]
    async fn server_failure_remains_queued_and_logs_rejection_reason() {
        let (url, server) = respond_once(response(
            "502 Bad Gateway",
            r#"{"error":"clamav scan failed: unavailable"}"#,
        ))
        .await;
        let (mut state, item) = pending_upload();

        let result = post_file_to_api(&client(), &url, "Persistent.Mail.123", vec![1]).await;

        let message = apply_upload_result(&mut state, item, "Persistent.Mail.123", result, 1000);

        server.await.expect("API task");
        assert!(state.next_preparation(3000).is_some());
        assert!(message.contains("clamav scan failed: unavailable"));
        assert!(state.uploads.api_backoff_until_ms.is_none());
    }

    #[tokio::test]
    async fn rate_limit_preserves_pending_item_and_honors_retry_after() {
        let (url, server) = respond_once(
            "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 7\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                .to_string(),
        )
        .await;
        let (mut state, item) = pending_upload();

        let result = post_file_to_api(&client(), &url, "Persistent.Mail.123", vec![1]).await;

        let message = apply_upload_result(&mut state, item, "Persistent.Mail.123", result, 1000);

        server.await.expect("API task");
        assert_eq!(state.rate_limit_remaining_ms(1000), Some(7000));
        assert!(state.next_preparation(7999).is_none());
        assert!(state.next_preparation(8000).is_some());
        assert_eq!(message, "Rate limited by API (429). Pausing uploads for 7s.");
    }

    #[tokio::test]
    async fn retry_after_preserves_valid_delays_and_falls_back_when_deadline_cannot_be_stored() {
        for status in ["429 Too Many Requests", "503 Service Unavailable"] {
            for (header, expected_delay_ms) in [
                ("3600", 3_600_000),
                ("9223372036854775", 2000),
                ("9223372036854776", 2000),
                ("18446744073709551615", 2000),
                ("18446744073709551616", 2000),
            ] {
                let dir = tempfile::tempdir().expect("database directory");
                let db = UploadDb::open(dir.path()).expect("upload database");
                let (mut state, item) = pending_upload();
                state.flush(&db).expect("persist pending source");
                let (url, server) = respond_once(format!(
                    "HTTP/1.1 {status}\r\nRetry-After: {header}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                ))
                .await;

                let result =
                    post_file_to_api(&client(), &url, "Persistent.Mail.123", vec![1]).await;
                server.await.expect("API task");
                apply_upload_result(&mut state, item, "Persistent.Mail.123", result, 1000);
                state.flush(&db).expect("server delay must not prevent saving upload state");
                drop(db);

                let db = UploadDb::open(dir.path()).expect("restart");
                let store = db.load().expect("recover retry");
                let retry = store.pending.values().next().expect("retryable source retained");
                let deadline = 1000 + expected_delay_ms;

                assert_eq!(retry.not_before_ms, Some(deadline), "{status}, Retry-After: {header}");
                assert_eq!(retry.attempts, 1);
                assert!(store.acknowledged.is_empty());
                assert!(store.rejected.is_empty());
                assert_eq!(
                    store.api_backoff_until_ms,
                    status.starts_with("429").then_some(deadline)
                );
            }
        }
    }

    #[tokio::test]
    async fn zero_retry_after_uses_existing_backoff() {
        let (url, server) = respond_once(
            "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                .to_string(),
        )
        .await;
        let (mut state, item) = pending_upload();

        let result = post_file_to_api(&client(), &url, "Persistent.Mail.123", vec![1]).await;

        let _message = apply_upload_result(&mut state, item, "Persistent.Mail.123", result, 1000);

        server.await.expect("API task");
        assert_eq!(state.rate_limit_remaining_ms(1000), Some(2000));
        assert!(state.next_preparation(3000).is_some());
    }

    #[tokio::test]
    async fn input_rejections_log_reason_without_retry_or_success() {
        for (status, reason) in [
            ("400 Bad Request", "mail id mismatch"),
            ("422 Unprocessable Entity", "unsupported mail type"),
        ] {
            let body = format!(r#"{{"error":"{reason}"}}"#);
            let (url, server) = respond_once(response(status, &body)).await;
            let (mut state, item) = pending_upload();

            let result = post_file_to_api(&client(), &url, "Persistent.Mail.123", vec![1]).await;
            assert!(matches!(&result, Err(UploadApiError::Rejected { .. })));

            let message =
                apply_upload_result(&mut state, item, "Persistent.Mail.123", result, 1000);

            server.await.expect("API task");
            assert!(state.uploads.pending.is_empty());
            assert!(message.starts_with("Failed to upload"));
            assert!(message.contains(reason));
        }
    }

    #[tokio::test]
    async fn unreadable_rejection_body_preserves_http_failure_classification() {
        for (status, retryable) in [("400 Bad Request", false), ("503 Service Unavailable", true)] {
            let (url, server) = respond_once(format!(
                "HTTP/1.1 {status}\r\nContent-Length: 1000\r\nConnection: close\r\n\r\n{{"
            ))
            .await;
            let (mut state, item) = pending_upload();

            let result = post_file_to_api(&client(), &url, "Persistent.Mail.123", vec![1]).await;

            let message =
                apply_upload_result(&mut state, item, "Persistent.Mail.123", result, 1000);

            server.await.expect("API task");
            assert_eq!(state.next_preparation(3000).is_some(), retryable);
            assert!(message.contains("could not read error response"));
        }
    }

    #[test]
    fn upload_backoff_clamps_to_bounds() {
        assert_eq!(upload_backoff(0), Duration::from_secs(2));
        assert_eq!(upload_backoff(2), Duration::from_secs(4));
        assert_eq!(upload_backoff(10), Duration::from_secs(300));
        assert_eq!(upload_backoff(20), Duration::from_secs(300));
    }

    #[tokio::test]
    async fn oversized_acknowledgement_without_content_length_still_retries() {
        let body = "x".repeat(8193);
        let (url, server) =
            respond_once(format!("HTTP/1.1 201 Created\r\nConnection: close\r\n\r\n{body}")).await;
        let error = post_file_to_api(&client(), &url, "Persistent.Mail.123", vec![1])
            .await
            .expect_err("oversized acknowledgement");
        server.await.expect("API task");

        assert!(error.is_retryable());
        assert!(error.to_string().contains("response body exceeds 8192 bytes"));
    }

    #[tokio::test]
    async fn oversized_rate_limit_does_not_wait_for_the_body() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("local API");
        let url = format!("http://{}/v2/upload", listener.local_addr().expect("address"));
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept");
            read_request(&mut stream).await;
            let headers = b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: 42\r\nContent-Length: 8193\r\n\r\n";
            stream.write_all(headers).await.expect("headers");
            // Hold the body open until the client has classified the response.
            std::future::pending::<()>().await;
        });

        let error = post_file_to_api(&client(), &url, "Persistent.Mail.123", vec![1])
            .await
            .expect_err("rate limited");
        server.abort();
        assert!(error.is_rate_limited());
        assert_eq!(error.retry_after(1000), Some(Duration::from_secs(42)));
        assert!(error.to_string().contains("response body exceeds 8192 bytes"));
    }
}
