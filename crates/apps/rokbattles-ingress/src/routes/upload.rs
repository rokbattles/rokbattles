//! Handles direct mail uploads to `POST /v2/upload`.
//!
//! Decode the full multipart envelope once. Only legacy single-file clients
//! may set Content-Encoding on a part. Response negotiation is independent.
//! See the ingress README for limits, acknowledgements and retries.

mod encoding;

use std::sync::Arc;

use axum::{
    Json,
    body::Body,
    extract::{FromRequest, Multipart, Request, State},
    http::{
        StatusCode,
        header::{CONTENT_ENCODING, CONTENT_LENGTH},
    },
    response::{IntoResponse, Response},
};
use bytes::{Bytes, BytesMut};
use encoding::Encoding;
use rokbattles_mail_registry::is_supported_mail_type;
use serde::Serialize;

use super::headers::{extract_user_agent, is_allowed_content_type};
use crate::{
    error::ApiError,
    mail::{
        self, StoreOutcome,
        metadata::{extract_mail_id, extract_mail_type},
    },
    state::AppState,
};

/// Response from the mail upload endpoint.
#[derive(Debug, Serialize)]
struct UploadResponse {
    status: &'static str,
    mail_id: String,
    mail_type: String,
}

#[derive(Debug)]
struct UploadInput {
    bytes: Bytes,
    file_name: String,
    file_id: String,
}

#[derive(Debug)]
struct ValidatedMail {
    bytes: Bytes,
    decoded: serde_json::Value,
    mail_id: String,
    mail_type: String,
}

/// A result's position identifies its file, including repeated IDs. Keep each
/// result smaller than the required multipart headers and never echo errors.
#[derive(Serialize)]
struct BatchResponse {
    results: Vec<&'static str>,
}

pub(super) async fn upload(State(state): State<Arc<AppState>>, request: Request) -> Response {
    let encoding = encoding::negotiate(request.headers());
    encoding::respond(encoding, handle(state, request)).await
}

/// Read and decompress the entire envelope before making the first write.
async fn handle(state: Arc<AppState>, request: Request) -> Result<Response, ApiError> {
    let user_agent = extract_user_agent(request.headers())?.to_owned();
    let files = read_upload(request).await?;
    process(files, async move |mail| {
        mail::store(
            &state.storage,
            &mail.bytes,
            &mail.decoded,
            &mail.mail_id,
            &mail.mail_type,
            &user_agent,
        )
        .await
    })
    .await
}

/// Only one decoded document and one database operation are live at a time.
/// The single-file response remains the desktop client's original contract.
async fn process(
    files: Vec<UploadInput>,
    store: impl AsyncFn(&ValidatedMail) -> Result<StoreOutcome, ApiError>,
) -> Result<Response, ApiError> {
    let single = files.len() == 1;
    let mut results = Vec::with_capacity(files.len());
    for file in files {
        // Invalid inputs may never await a database call.
        tokio::task::coop::consume_budget().await;
        let result = async {
            let mail = validate(file)?;
            let action = store(&mail).await?;
            Ok((action, mail.mail_id, mail.mail_type))
        }
        .await;
        if single {
            let (action, mail_id, mail_type) = result?;
            let status = match action {
                StoreOutcome::Stored => StatusCode::CREATED,
                StoreOutcome::Skipped => StatusCode::OK,
            };
            let response = UploadResponse { status: action.label(), mail_id, mail_type };
            return Ok((status, Json(response)).into_response());
        }
        results.push(match result {
            Ok((action, _, _)) => action.label(),
            Err(
                ApiError::BadRequest(_) | ApiError::DecodeFailed(_) | ApiError::UnsupportedType(_),
            ) => "rejected",
            Err(_) => "retry",
        });
    }
    Ok(Json(BatchResponse { results }).into_response())
}

fn validate(upload: UploadInput) -> Result<ValidatedMail, ApiError> {
    if upload.bytes.is_empty() {
        return Err(ApiError::bad_request("missing upload file"));
    }
    if is_probably_json(&upload.bytes) {
        return Err(ApiError::bad_request("expected binary mail buffer, received JSON"));
    }

    let decoded = rokbattles_mail_codec::decode(&upload.bytes)
        .map_err(|error| ApiError::decode_failed(error.to_string()))?;

    let mail_type = extract_mail_type(&decoded)?;
    if !is_supported_mail_type(mail_type.as_str()) {
        return Err(ApiError::unsupported_type(mail_type));
    }

    let mail_id =
        extract_mail_id(&decoded).ok_or_else(|| ApiError::bad_request("missing mail id"))?;
    if mail_id != upload.file_id {
        return Err(ApiError::bad_request(format!(
            "mail id mismatch (payload {mail_id}, filename {})",
            upload.file_name
        )));
    }

    Ok(ValidatedMail { bytes: upload.bytes, decoded, mail_id, mail_type })
}

async fn read_upload(request: Request) -> Result<Vec<UploadInput>, ApiError> {
    let encoding = Encoding::from_headers(request.headers())?;
    // Multipart stops at the closing boundary. Include any epilogue and
    // enforce the same limit for bodies without a Content-Length header.
    // Use Axum's DefaultBodyLimit and coalesce frames as they arrive.
    let (mut parts, body) = request.into_parts();
    let bytes = BytesMut::from_request(Request::from_parts(parts.clone(), body), &())
        .await
        .map_err(|_error| ApiError::bad_request("Error parsing `multipart/form-data` request"))?;
    // The decoded limit includes multipart framing, headers and epilogue.
    let body = encoding.decode(bytes.freeze()).await?;
    let outer_header = parts.headers.remove(CONTENT_ENCODING).is_some();
    parts.headers.remove(CONTENT_LENGTH);
    let mut multipart = Multipart::from_request(Request::from_parts(parts, Body::from(body)), &())
        .await
        .map_err(|error| ApiError::bad_request(error.to_string()))?;

    let mut legacy = None;
    let mut files = Vec::new();
    while let Some(field) =
        multipart.next_field().await.map_err(|error| ApiError::bad_request(error.to_string()))?
    {
        // Even empty files cost a filename, MIME headers and boundary in
        // the wire budget. Yield cooperatively while walking buffered parts.
        tokio::task::coop::consume_budget().await;
        let file_name = field
            .file_name()
            .map(|name| name.to_string())
            .ok_or_else(|| ApiError::bad_request("missing file name"))?;
        let file_id = parse_mail_id_from_filename(&file_name)?;

        let content_type =
            field.content_type().ok_or_else(|| ApiError::bad_request("missing content type"))?;
        if !is_allowed_content_type(content_type) {
            return Err(ApiError::bad_request(format!("unsupported content type: {content_type}")));
        }

        if field.headers().contains_key(CONTENT_ENCODING) {
            if outer_header || !files.is_empty() {
                return Err(ApiError::bad_request("unexpected file content encoding"));
            }
            legacy = Some(Encoding::from_headers(field.headers())?);
        }
        let bytes =
            field.bytes().await.map_err(|error| ApiError::bad_request(error.to_string()))?;
        files.push(UploadInput { bytes, file_name, file_id });
    }
    if files.is_empty() {
        return Err(ApiError::bad_request("missing upload file"));
    }
    // Wait for the closing boundary before allowing the legacy exception.
    // No request can run both a body decoder and a file decoder.
    if let Some(encoding) = legacy {
        let [file] = files.as_mut_slice() else {
            return Err(ApiError::bad_request("unexpected file content encoding"));
        };
        file.bytes = encoding.decode(std::mem::take(&mut file.bytes)).await?;
    }
    Ok(files)
}

/// Extracts consecutive digits after `Persistent.Mail.` in the basename.
/// Any suffix after the ID is ignored.
fn parse_mail_id_from_filename(file_name: &str) -> Result<String, ApiError> {
    let base = std::path::Path::new(file_name)
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| ApiError::bad_request("invalid file name"))?;

    let prefix = "Persistent.Mail.";
    let rest = base
        .strip_prefix(prefix)
        .ok_or_else(|| ApiError::bad_request("filename must start with Persistent.Mail.<ID>"))?;
    let id: String = rest.chars().take_while(|ch| ch.is_ascii_digit()).collect();
    if id.is_empty() {
        return Err(ApiError::bad_request("filename must include numeric mail id"));
    }

    Ok(id)
}

/// Detects a JSON-like prefix for an early error; `false` does not validate the binary.
fn is_probably_json(bytes: &[u8]) -> bool {
    let sample = bytes.get(..256).unwrap_or(bytes);
    let Ok(text) = std::str::from_utf8(sample) else {
        return false;
    };

    let trimmed = text.trim_start_matches(|ch: char| ch.is_whitespace() || ch == '\u{feff}');
    trimmed.starts_with('{') || trimmed.starts_with('[')
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, io::Read};

    use axum::{
        body::to_bytes,
        extract::DefaultBodyLimit,
        http::{
            HeaderValue,
            header::{ACCEPT_ENCODING, VARY},
        },
    };
    use flate2::{Compression as GzipLevel, read::GzEncoder};
    use rustc_hash::FxHashSet;
    use serde_json::{Value, json};

    use super::*;
    use crate::routes::MAX_UPLOAD_BYTES;

    fn compress_mail(bytes: &[u8]) -> [(&'static str, Vec<u8>); 2] {
        let mut gzip = Vec::new();
        GzEncoder::new(bytes, GzipLevel::default()).read_to_end(&mut gzip).expect("encode gzip");
        let mut br = Vec::new();
        brotli::CompressorReader::new(bytes, 4096, 5, 22)
            .read_to_end(&mut br)
            .expect("encode Brotli");
        [("gzip", gzip), ("br", br)]
    }

    fn mail(id: &str, kind: &str) -> Vec<u8> {
        rokbattles_mail_codec::encode(&json!({
            "id": id, "type": kind, "time": 42, "receiver": "player_1"
        }))
        .expect("encode mail")
    }

    fn request(files: &[(&str, Option<&str>, &[u8])]) -> Request {
        let mut body = Vec::new();
        for (id, encoding, bytes) in files {
            body.extend_from_slice(format!("--mail-boundary\r\n\
                Content-Disposition: form-data; name=\"file\"; filename=\"Persistent.Mail.{id}\"\r\n\
                Content-Type: application/octet-stream\r\n").as_bytes());
            if let Some(encoding) = encoding {
                body.extend_from_slice(format!("Content-Encoding: {encoding}\r\n").as_bytes());
            }
            body.extend_from_slice(b"\r\n");
            body.extend_from_slice(bytes);
            body.extend_from_slice(b"\r\n");
        }
        body.extend_from_slice(b"--mail-boundary--\r\n");
        let mut request = Request::post("/v2/upload")
            .header("content-type", "multipart/form-data; boundary=mail-boundary")
            .header("user-agent", "ROKBattles/test")
            .body(Body::from(body))
            .expect("request");
        DefaultBodyLimit::max(MAX_UPLOAD_BYTES).apply(&mut request);
        request
    }

    async fn read_file(encoding: Option<&str>, bytes: &[u8]) -> Result<UploadInput, ApiError> {
        let mut files = read_upload(request(&[("13411379179417835931", encoding, bytes)])).await?;
        Ok(files.pop().expect("one file"))
    }

    async fn serve(request: Request, stored: &RefCell<FxHashSet<String>>) -> Response {
        let encoding = encoding::negotiate(request.headers());
        encoding::respond(encoding, async {
            let files = read_upload(request).await?;
            process(files, async |mail| {
                let id = &mail.mail_id;
                if id == "3" {
                    return Err(ApiError::Database);
                }
                Ok(if stored.borrow_mut().insert(id.to_owned()) {
                    StoreOutcome::Stored
                } else {
                    StoreOutcome::Skipped
                })
            })
            .await
        })
        .await
    }

    async fn send(request: Request, stored: &RefCell<FxHashSet<String>>) -> (StatusCode, Value) {
        let response = serve(request, stored).await;
        assert_eq!(response.headers().get(VARY).expect("vary"), "Accept-Encoding");
        assert!(!response.headers().contains_key(CONTENT_ENCODING));
        let status = response.status();
        let body = to_bytes(response.into_body(), MAX_UPLOAD_BYTES).await.expect("response");
        (status, serde_json::from_slice(&body).expect("json"))
    }

    async fn encoded_requests(req: Request) -> [Request; 2] {
        let (parts, body) = req.into_parts();
        let bytes = to_bytes(body, MAX_UPLOAD_BYTES).await.expect("envelope");
        compress_mail(&bytes).map(|(coding, bytes)| {
            let mut req = Request::from_parts(parts.clone(), Body::from(bytes));
            req.headers_mut().insert(CONTENT_ENCODING, HeaderValue::from_static(coding));
            req
        })
    }

    #[tokio::test]
    async fn request_and_response_codings_are_independent() {
        let first = mail("1", "Battle");
        let batch = || request(&[("1", None, &first), ("1", None, &first)]);
        for mut req in encoded_requests(batch()).await {
            let accept = if req.headers().get(CONTENT_ENCODING).expect("request coding") == "gzip" {
                "br"
            } else {
                "gzip"
            };
            req.headers_mut().insert(ACCEPT_ENCODING, HeaderValue::from_static(accept));
            let response = serve(req, &RefCell::default()).await;
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(response.headers().get(VARY).expect("vary"), "Accept-Encoding");
            assert_eq!(response.headers().get(CONTENT_ENCODING).expect("response coding"), accept);
            let coding = Encoding::from_headers(response.headers()).expect("one coding");
            let bytes = to_bytes(response.into_body(), 1024).await.expect("body");
            assert_eq!(
                coding.decode(bytes).await.expect("decode"),
                r#"{"results":["stored","skipped"]}"#
            );
        }
        for req in encoded_requests(batch()).await {
            assert_eq!(
                send(req, &RefCell::default()).await,
                (StatusCode::OK, json!({"results":["stored","skipped"]}))
            );
        }
    }

    #[tokio::test]
    async fn unacceptable_response_coding_fails_before_storage() {
        let stored = RefCell::default();
        let mut req = request(&[("1", None, &mail("1", "Battle"))]);
        req.headers_mut().insert(ACCEPT_ENCODING, HeaderValue::from_static("zstd, *;q=0"));
        let response = serve(req, &stored).await;
        assert_eq!(response.status(), StatusCode::NOT_ACCEPTABLE);
        assert_eq!(response.headers().get(VARY).expect("vary"), "Accept-Encoding");
        assert!(stored.borrow().is_empty());
    }

    #[tokio::test]
    async fn only_legacy_single_uploads_allow_a_compressed_part() {
        let first = mail("1", "Battle");
        for (coding, compressed) in compress_mail(&first) {
            let part = ("1", Some(coding), compressed.as_slice());
            let plain = ("1", None, first.as_slice());
            let stored = RefCell::default();
            for files in [[part, plain], [plain, part], [part, part]] {
                assert_eq!(send(request(&files), &stored).await.0, StatusCode::BAD_REQUEST);
            }
            for files in [&[part][..], &[plain, part][..]] {
                for req in encoded_requests(request(files)).await {
                    assert_eq!(send(req, &stored).await.0, StatusCode::BAD_REQUEST);
                }
            }
            assert!(stored.borrow().is_empty());
            for (code, status) in [(StatusCode::CREATED, "stored"), (StatusCode::OK, "skipped")] {
                assert_eq!(
                    send(request(&[part]), &stored).await,
                    (code, json!({"status":status,"mail_id":"1","mail_type":"Battle"}))
                );
            }
        }
    }

    #[tokio::test]
    async fn rejects_unsupported_repeated_and_invalid_body_codings() {
        let stored = RefCell::default();
        let first = mail("1", "Battle");
        let batch = || request(&[("1", None, &first), ("1", None, &first)]);
        for header in ["zstd", "gzip, br", "identity, identity", "gzip", "br"] {
            let mut req = batch();
            req.headers_mut().append(CONTENT_ENCODING, HeaderValue::from_static(header));
            assert_eq!(send(req, &stored).await.0, StatusCode::BAD_REQUEST);
        }
        for mut req in encoded_requests(batch()).await {
            req.headers_mut().append(CONTENT_ENCODING, HeaderValue::from_static("identity"));
            assert_eq!(send(req, &stored).await.0, StatusCode::BAD_REQUEST);
        }
        assert!(stored.borrow().is_empty());
    }

    #[tokio::test]
    async fn single_file_preserves_desktop_statuses_and_body() {
        let stored = RefCell::default();
        for (code, status) in [(StatusCode::CREATED, "stored"), (StatusCode::OK, "skipped")] {
            assert_eq!(
                send(request(&[("1", None, &mail("1", "Battle"))]), &stored).await,
                (code, json!({"status":status,"mail_id":"1","mail_type":"Battle"}))
            );
        }
        for (id, bytes, status) in [
            ("1", vec![], StatusCode::BAD_REQUEST),
            ("1", mail("2", "Battle"), StatusCode::BAD_REQUEST),
            ("1", mail("1", "Unknown"), StatusCode::UNPROCESSABLE_ENTITY),
            ("3", mail("3", "Battle"), StatusCode::INTERNAL_SERVER_ERROR),
        ] {
            let (code, body) = send(request(&[(id, None, &bytes)]), &stored).await;
            assert_eq!(code, status);
            assert!(body["error"].is_string());
        }
    }

    #[tokio::test]
    async fn mixed_batch_reports_each_position_and_retries_are_idempotent() {
        let stored = RefCell::default();
        let first = mail("1", "Battle");
        let second = mail("2", "Battle");
        let files = [
            ("1", None, first.as_slice()),
            ("2", None, &second),
            ("2", None, &second),
            ("4", None, b""),
            ("4", None, b"{}"),
            ("4", None, &first),
            ("3", None, &mail("3", "Battle")),
            ("5", None, &mail("5", "Battle")),
        ];
        for outcome in ["stored", "skipped"] {
            assert_eq!(
                send(request(&files), &stored).await,
                (
                    StatusCode::OK,
                    json!({"results":[outcome, outcome, "skipped", "rejected", "rejected", "rejected", "retry", outcome]})
                )
            );
        }
        assert_eq!(stored.borrow().len(), 3);
    }

    #[tokio::test]
    async fn invalid_later_envelopes_never_write_the_first_file() {
        let stored = RefCell::default();
        let first = mail("1", "Battle");
        let mut outer = request(&[("1", None, &first)]);
        outer.headers_mut().insert(CONTENT_ENCODING, HeaderValue::from_static("gzip"));
        assert_eq!(send(outer, &stored).await.0, StatusCode::BAD_REQUEST);
        for (id, encoding) in [("2", "gzip"), ("2", "br"), ("2", "zstd"), ("bad", "identity")] {
            let req = request(&[("1", None, &first), (id, Some(encoding), b"invalid")]);
            assert_eq!(send(req, &stored).await.0, StatusCode::BAD_REQUEST);
        }
        let mut truncated = request(&[("1", None, &first), ("2", None, b"mail")]);
        let body = std::mem::take(truncated.body_mut());
        let mut bytes = to_bytes(body, MAX_UPLOAD_BYTES).await.expect("body");
        bytes.truncate(bytes.len() - b"--mail-boundary--\r\n".len());
        *truncated.body_mut() = Body::from(bytes);
        assert_eq!(send(truncated, &stored).await.0, StatusCode::BAD_REQUEST);
        assert!(stored.borrow().is_empty());
    }

    #[tokio::test]
    async fn multipart_framing_counts_towards_the_wire_limit() {
        let length = |req: &Request| {
            use axum::body::HttpBody;
            usize::try_from(req.body().size_hint().exact().expect("known length")).expect("size")
        };
        let first = mail("1", "Battle");
        let make = |bytes: &[u8]| request(&[("1", None, &first), ("2", None, bytes)]);
        let mut second = vec![0; MAX_UPLOAD_BYTES - length(&make(b""))];
        let exact = make(&second);
        assert_eq!(length(&exact), MAX_UPLOAD_BYTES);
        assert_eq!(read_upload(exact).await.expect("at limit").len(), 2);
        second.push(0);
        let stored = RefCell::default();
        assert_eq!(send(make(&second), &stored).await.0, StatusCode::BAD_REQUEST);
        assert!(stored.borrow().is_empty());
    }

    #[tokio::test]
    async fn decoded_budget_includes_the_entire_multipart_envelope() {
        let stored = RefCell::default();
        let first = mail("1", "Battle");
        let req = request(&[("1", None, &first), ("2", None, b"")]);
        let mut envelope =
            to_bytes(req.into_body(), MAX_UPLOAD_BYTES).await.expect("framing").to_vec();
        let end = envelope.split_off(envelope.len() - b"\r\n--mail-boundary--\r\n".len());
        envelope.resize(MAX_UPLOAD_BYTES - end.len(), 0);
        envelope.extend_from_slice(&end);
        for extra in [false, true] {
            if extra {
                envelope.push(b' ');
            }
            for (encoding, bytes) in compress_mail(&envelope) {
                let mut req = request(&[]);
                req.headers_mut().insert(CONTENT_ENCODING, HeaderValue::from_static(encoding));
                *req.body_mut() = Body::from(bytes);
                if extra {
                    assert_eq!(send(req, &stored).await.0, StatusCode::PAYLOAD_TOO_LARGE);
                } else {
                    assert_eq!(read_upload(req).await.expect("at limit").len(), 2);
                }
            }
        }
        assert!(stored.borrow().is_empty());
    }

    #[tokio::test]
    async fn many_small_parts_each_get_one_bounded_result() {
        let stored = RefCell::default();
        let bytes = mail("1", "Battle");
        let mut files = vec![("1", None, bytes.as_slice()); 513];
        files.push(("2", None, b""));
        let (status, response) = send(request(&files), &stored).await;
        assert_eq!(status, StatusCode::OK);
        let results = response["results"].as_array().expect("results");
        assert_eq!(results.len(), files.len());
        assert_eq!(results.first(), Some(&json!("stored")));
        assert_eq!(results.iter().filter(|value| **value == "skipped").count(), 512);
        assert_eq!(results.last(), Some(&json!("rejected")));
        assert_eq!(stored.borrow().len(), 1);
    }

    #[tokio::test]
    async fn rejects_json_disguised_as_binary_upload() {
        let upload = read_file(None, b"{}").await.expect("file");
        assert!(matches!(
            validate(upload),
            Err(ApiError::BadRequest(message))
                if message == "expected binary mail buffer, received JSON"
        ));
    }

    #[test]
    fn parses_mail_id_from_filename() {
        let id = parse_mail_id_from_filename("Persistent.Mail.12345").unwrap();
        assert_eq!(id, "12345");
        let id = parse_mail_id_from_filename("Persistent.Mail.999.json").unwrap();
        assert_eq!(id, "999");
    }

    #[test]
    fn rejects_invalid_filename() {
        parse_mail_id_from_filename("battle.mail.1").expect_err("input should be rejected");
        parse_mail_id_from_filename("Persistent.Mail.").expect_err("input should be rejected");
    }

    #[test]
    fn detects_json_payloads() {
        assert!(is_probably_json(br#"{\"type\":\"Battle\"}"#));
        assert!(is_probably_json(b"  [1,2,3]"));
        assert!(!is_probably_json(b"\xFF\xF5\xDD\x4C"));
    }

    #[tokio::test]
    async fn reads_identical_mail_bytes_for_each_encoding() {
        let raw = include_bytes!(
            "../../../../../samples/GhostCavKillBar/Persistent.Mail.13411379179417835931"
        );
        for encoding in [None, Some("Identity")] {
            let upload = read_file(encoding, raw).await.expect("raw mail");
            assert_eq!(upload.bytes.as_ref(), raw);
        }
        for (encoding, bytes) in compress_mail(raw) {
            let upload = read_file(Some(encoding), &bytes).await.expect("compressed mail");
            assert_eq!(upload.file_id, "13411379179417835931");
            assert_eq!(upload.bytes.as_ref(), raw, "{encoding}");
        }
    }

    #[tokio::test]
    async fn rejects_unsupported_and_stacked_encodings() {
        for encoding in ["zstd", "gzip, br"] {
            let error =
                read_file(Some(encoding), b"binary-mail").await.expect_err("unsupported encoding");
            assert!(matches!(
                error,
                ApiError::BadRequest(message) if message.starts_with("unsupported content encoding")
            ));
        }
    }

    #[tokio::test]
    async fn rejects_truncated_streams_and_trailing_bytes() {
        for (encoding, bytes) in compress_mail(b"binary-mail") {
            let truncated = bytes.get(..bytes.len() - 1).expect("truncated compressed stream");
            let mut trailing = bytes.clone();
            trailing.extend_from_slice(b"trailing bytes");
            for invalid in [truncated, trailing.as_slice()] {
                let error =
                    read_file(Some(encoding), invalid).await.expect_err("invalid compressed mail");
                assert!(matches!(
                    error, ApiError::BadRequest(message) if message == "invalid compressed mail"
                ));
            }
        }
    }

    #[tokio::test]
    async fn rejects_json_after_decompression() {
        for (encoding, bytes) in compress_mail(b"{}") {
            let file = read_file(Some(encoding), &bytes).await.expect("envelope");
            let error = validate(file).expect_err("JSON payload");
            assert!(matches!(
                error,
                ApiError::BadRequest(message)
                    if message == "expected binary mail buffer, received JSON"
            ));
        }
    }

    #[tokio::test]
    async fn rejects_the_large_window_brotli_extension() {
        let params = brotli::enc::BrotliEncoderParams {
            large_window: true,
            quality: 5,
            ..Default::default()
        };
        let mut bytes = Vec::new();
        brotli::CompressorReader::with_params(b"binary-mail".as_slice(), 4096, &params)
            .read_to_end(&mut bytes)
            .expect("encode large-window Brotli");

        let error = read_file(Some("br"), &bytes).await.expect_err("large-window Brotli");
        assert!(matches!(
            error, ApiError::BadRequest(message) if message == "unsupported Brotli window format"
        ));
    }

    #[tokio::test]
    async fn enforces_the_decompressed_size_limit() {
        let mut raw = vec![0; MAX_UPLOAD_BYTES];
        for (encoding, bytes) in compress_mail(&raw) {
            let upload = read_file(Some(encoding), &bytes).await.expect("mail at size limit");
            assert_eq!(upload.bytes.len(), MAX_UPLOAD_BYTES, "{encoding}");
        }
        raw.push(0);
        for (encoding, bytes) in compress_mail(&raw) {
            let error = read_file(Some(encoding), &bytes).await.expect_err("mail over size limit");
            assert_eq!(error.into_response().status(), StatusCode::PAYLOAD_TOO_LARGE, "{encoding}");
        }
    }
}
