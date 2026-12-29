//! Authenticated submission and status endpoints for program applications.
//!
//! The session supplies the user ID. Question text, status, and timestamps are
//! assigned by the server; clients submit only the selected program, its answer,
//! and a Turnstile token.

use std::{sync::Arc, time::Duration};

use axum::{
    Json,
    extract::{DefaultBodyLimit, State, rejection::JsonRejection},
    http::{StatusCode, header::CACHE_CONTROL},
    middleware,
    response::{IntoResponse, Response},
    routing::{MethodRouter, get, post},
};
use mongodb::bson::{DateTime, oid::ObjectId};
use serde::{Deserialize, Serialize};

use crate::{
    auth::AuthenticatedSession,
    db::{FormAnswer, Program, ProgramApplication, is_duplicate_key},
    error::ApiError,
    rate_limit::{self, RateLimitMode, RateLimiter},
    request_error::RequestError,
    state::AppState,
};

const SUBMISSION_BURST: u32 = 5;
const SUBMISSION_REFILL: Duration = Duration::from_secs(30);
const MAX_SUBMISSION_BYTES: usize = 32 * 1024;

const ALREADY_ACTIVE: RequestError = RequestError::new(
    StatusCode::CONFLICT,
    "program-already-active",
    "You already have access to this program.",
);
const OPEN_APPLICATION: RequestError = RequestError::new(
    StatusCode::CONFLICT,
    "open-application-exists",
    "You already have an application awaiting review for this program.",
);

#[derive(Debug)]
enum SubmissionError {
    Request(RequestError),
    Other(ApiError),
}

impl From<RequestError> for SubmissionError {
    fn from(error: RequestError) -> Self {
        Self::Request(error)
    }
}

impl From<ApiError> for SubmissionError {
    fn from(error: ApiError) -> Self {
        match error {
            ApiError::Forbidden(ref code) if code == "verification-failed" => {
                Self::Request(RequestError::new(
                    StatusCode::FORBIDDEN,
                    "verification-failed",
                    "Please complete the verification again before submitting.",
                ))
            }
            ApiError::Forbidden(ref code) if code == "verification-unavailable" => {
                Self::Request(RequestError::new(
                    StatusCode::FORBIDDEN,
                    "verification-unavailable",
                    "Verification is unavailable right now. Please try again later.",
                ))
            }
            other => Self::Other(other),
        }
    }
}

impl IntoResponse for SubmissionError {
    fn into_response(self) -> Response {
        match self {
            Self::Request(error) => error.into_response(),
            Self::Other(error) => error.into_response(),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Submission {
    program: Program,
    answer: String,
    turnstile_token: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ApplicationSummary {
    id: String,
    program: Program,
    status: String,
    created_at: i64,
}

impl From<ProgramApplication> for ApplicationSummary {
    fn from(application: ProgramApplication) -> Self {
        Self {
            id: application.id.to_hex(),
            program: application.program,
            status: application.status,
            created_at: application.created_at.timestamp_millis(),
        }
    }
}

#[derive(Serialize)]
struct ApplicationsResponse {
    applications: Vec<ApplicationSummary>,
}

#[cfg(test)]
mod rate_limit_tests;

// Settings reads once on mount and may refresh after a submission conflict.
const STATUS_BURST: u32 = 12;
const STATUS_REFILL: Duration = Duration::from_millis(500);

/// Limits status reads separately so refreshing cannot consume a submission slot.
pub(super) fn routes(mode: RateLimitMode) -> MethodRouter<Arc<AppState>> {
    let status_limiter = Arc::new(RateLimiter::new(mode, STATUS_BURST, STATUS_REFILL));
    let status = get(get_open)
        .route_layer(middleware::from_fn_with_state(status_limiter, rate_limit::enforce));

    let submission_limiter = Arc::new(RateLimiter::new(mode, SUBMISSION_BURST, SUBMISSION_REFILL));
    let submit = post(submit)
        .layer(DefaultBodyLimit::max(MAX_SUBMISSION_BYTES))
        .layer(middleware::from_fn_with_state(submission_limiter, rate_limit::enforce));

    status.merge(submit)
}

/// Lists the authenticated user's open applications.
async fn get_open(
    session: AuthenticatedSession,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, ApiError> {
    let programs = state
        .program_applications
        .as_ref()
        .ok_or_else(|| ApiError::internal("program applications unavailable"))?;

    let applications = programs
        .store
        .list_open(&session.user.discord_id)
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?;

    Ok((
        [(CACHE_CONTROL, "no-store")],
        Json(ApplicationsResponse {
            applications: applications.into_iter().map(Into::into).collect(),
        }),
    ))
}

/// Submits one application for the authenticated user and selected program.
async fn submit(
    session: AuthenticatedSession,
    State(state): State<Arc<AppState>>,
    submission: Result<Json<Submission>, JsonRejection>,
) -> Result<impl IntoResponse, SubmissionError> {
    let Json(submission) = submission.map_err(json_rejection)?;
    let programs = state
        .program_applications
        .as_ref()
        .ok_or_else(|| ApiError::internal("program applications unavailable"))?;

    let answer = validate_answer(submission.program, &submission.answer)?;
    let role = submission.program.role();

    if session.has_role(role) {
        return Err(ALREADY_ACTIVE.into());
    }

    let applications = programs
        .store
        .list_open(&session.user.discord_id)
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?;

    if applications.iter().any(|application| application.program == submission.program) {
        return Err(OPEN_APPLICATION.into());
    }

    programs.turnstile.verify(&submission.turnstile_token).await?;

    // Verification may take several seconds. Recheck the session and roles while
    // holding the account lock, since either may have changed in the meantime.
    let _operation = state.account_operations.lock(&session.user.discord_id).await;
    session.ensure_active(state.auth_store.as_ref()).await?;

    let user = state
        .auth_store
        .find_user_by_discord_id(&session.user.discord_id)
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?
        .ok_or_else(ApiError::unauthorized)?;

    if user.roles.contains(role) {
        return Err(ALREADY_ACTIVE.into());
    }

    let now = DateTime::now();
    let application = ProgramApplication {
        id: ObjectId::new(),
        user_id: session.user.discord_id,
        program: submission.program,
        form: vec![FormAnswer { question: submission.program.question().to_owned(), answer }],
        status: "open".into(),
        approval_started: false,
        created_at: now,
        updated_at: now,
    };

    if let Err(error) = programs.store.insert(&application).await {
        if is_duplicate_key(&error) {
            return Err(OPEN_APPLICATION.into());
        }

        return Err(ApiError::internal(error.to_string()).into());
    }

    Ok((
        StatusCode::CREATED,
        [(CACHE_CONTROL, "no-store")],
        Json(ApplicationsResponse { applications: vec![application.into()] }),
    ))
}

/// Keep Axum's status, but do not expose parser diagnostics or submitted content.
fn json_rejection(rejection: JsonRejection) -> RequestError {
    let status = rejection.status();
    let (code, message) = match status {
        StatusCode::PAYLOAD_TOO_LARGE => {
            ("body-too-large", "This submission is too large. Shorten your answer and try again.")
        }
        StatusCode::UNSUPPORTED_MEDIA_TYPE => {
            ("json-required", "Send the application with an application/json content type.")
        }
        StatusCode::UNPROCESSABLE_ENTITY => (
            "invalid-submission-fields",
            "Choose a supported program and send your answer and verification token as text.",
        ),
        _ => ("invalid-json", "Send a valid JSON submission and try again."),
    };

    RequestError::new(status, code, message)
}

fn validate_answer(program: Program, answer: &str) -> Result<String, RequestError> {
    let answer = answer.trim();

    match program {
        Program::DeveloperProgram => {
            if answer.is_empty() {
                return Err(RequestError::new(
                    StatusCode::BAD_REQUEST,
                    "answer-required",
                    "Describe what you plan to build with ROK Battles before submitting.",
                )
                .with_field("answer"));
            }

            if answer.chars().count() > 5000 {
                return Err(RequestError::new(
                    StatusCode::BAD_REQUEST,
                    "answer-too-long",
                    "Shorten your integration plans to 5,000 characters or fewer.",
                )
                .with_field("answer"));
            }

            Ok(answer.to_owned())
        }
        Program::ContentCreator => {
            let invalid = || {
                RequestError::new(
                    StatusCode::BAD_REQUEST,
                    "invalid-channel-url",
                    "Enter a YouTube channel URL, such as https://www.youtube.com/@yourchannel.",
                )
                .with_field("answer")
            };

            if answer.len() > 2048 || answer.chars().any(char::is_whitespace) {
                return Err(invalid());
            }

            let mut url = reqwest::Url::parse(answer).map_err(|_error| invalid())?;

            if url.scheme() != "https"
                || !matches!(
                    url.host_str(),
                    Some("youtube.com" | "www.youtube.com" | "m.youtube.com")
                )
                || !url.username().is_empty()
                || url.password().is_some()
                || url.port().is_some()
            {
                return Err(invalid());
            }

            let path = url.path().trim_end_matches('/');
            let segments: Vec<_> = path.trim_start_matches('/').split('/').collect();
            let valid = match segments.as_slice() {
                [handle] => handle.starts_with('@') && handle.len() > 1,
                ["channel", id] => {
                    id.starts_with("UC")
                        && id.len() == 24
                        && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                }
                ["c" | "user", name] => !name.is_empty(),
                _ => false,
            };

            if !valid {
                return Err(invalid());
            }

            url.set_query(None);
            url.set_fragment(None);

            Ok(url.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn submission_validation_returns_public_json_for_bad_bodies_and_answers() {
        use axum::{
            Router,
            body::{Body, to_bytes},
            http::Request,
        };
        use tower::ServiceExt;

        async fn check(
            submission: Result<Json<Submission>, JsonRejection>,
        ) -> Result<StatusCode, RequestError> {
            let Json(submission) = submission.map_err(json_rejection)?;
            validate_answer(submission.program, &submission.answer)?;
            Ok(StatusCode::NO_CONTENT)
        }

        let router = Router::new()
            .route("/", post(check).layer(DefaultBodyLimit::max(MAX_SUBMISSION_BYTES)));
        let too_large = "x".repeat(MAX_SUBMISSION_BYTES + 1);

        for (content_type, body, status, code, field) in [
            ("text/plain", "{}", 415, "json-required", None),
            ("application/json", "{", 400, "invalid-json", None),
            ("application/json", too_large.as_str(), 413, "body-too-large", None),
            (
                "application/json",
                r#"{"program":"developer_program","answer":42,"turnstileToken":"private-fixture"}"#,
                422,
                "invalid-submission-fields",
                None,
            ),
            (
                "application/json",
                r#"{"program":"developer_program","answer":"  ","turnstileToken":"private-fixture"}"#,
                400,
                "answer-required",
                Some("answer"),
            ),
            (
                "application/json",
                r#"{"program":"content_creator","answer":"https://example.test/private-fixture","turnstileToken":"private-fixture"}"#,
                400,
                "invalid-channel-url",
                Some("answer"),
            ),
        ] {
            let response = router
                .clone()
                .oneshot(
                    Request::post("/")
                        .header("content-type", content_type)
                        .body(Body::from(body.to_owned()))
                        .expect("request"),
                )
                .await
                .expect("response");
            assert_eq!(response.status(), status);
            assert_eq!(response.headers()["content-type"], "application/json");

            let bytes = to_bytes(response.into_body(), 4096).await.expect("body");
            let payload: serde_json::Value = serde_json::from_slice(&bytes).expect("valid JSON");
            assert_eq!(payload["code"], code);
            assert_eq!(payload["field"].as_str(), field);
            assert!(payload.get("error").is_none());
            assert!(payload["message"].as_str().expect("public message").ends_with('.'));
            assert!(!String::from_utf8_lossy(&bytes).contains("private-fixture"));
        }
    }

    #[test]
    fn accepts_channel_urls_and_removes_tracking_parameters() {
        for url in [
            "https://www.youtube.com/@rokbattles",
            "https://youtube.com/channel/UCabcdefghijklmnopqrstuv",
            "https://m.youtube.com/user/creator",
            "https://youtube.com/c/creator/",
        ] {
            assert!(validate_answer(Program::ContentCreator, url).is_ok(), "{url}");
        }
        assert_eq!(
            validate_answer(
                Program::ContentCreator,
                " https://youtube.com/@creator?si=tracking#about "
            )
            .expect("valid"),
            "https://youtube.com/@creator"
        );
    }

    #[test]
    fn rejects_video_urls_and_spoofed_youtube_hosts() {
        for url in [
            "",
            "https://youtube.com/",
            "http://youtube.com/@creator",
            "https://youtu.be/abc",
            "https://youtube.com/watch?v=abc",
            "https://youtube.com/shorts/abc",
            "https://youtube.com/playlist?list=abc",
            "https://youtube.com.evil.com/@creator",
            "https://youtube.com@evil.com/@creator",
            "https://user@youtube.com/@creator",
            "https://youtube.com:123/@creator",
            "https://youtube.com/@",
            "https://youtube.com/channel/UCshort",
            "https://youtube.com/@bad name",
        ] {
            assert!(validate_answer(Program::ContentCreator, url).is_err(), "{url}");
        }
    }

    #[test]
    fn integration_plan_is_required_trimmed_and_bounded() {
        assert_eq!(
            validate_answer(Program::DeveloperProgram, " Build an alliance dashboard. ")
                .expect("valid"),
            "Build an alliance dashboard."
        );
        for answer in ["".into(), " \n\t".into(), "a".repeat(5001)] {
            validate_answer(Program::DeveloperProgram, &answer).expect_err("invalid plan");
        }
        validate_answer(Program::DeveloperProgram, &"a".repeat(5000))
            .expect("maximum length accepted");
    }

    #[test]
    fn client_cannot_supply_identity_status_questions_or_unknown_programs() {
        for body in [
            r#"{"program":"admin","answer":"x","turnstileToken":"t"}"#,
            r#"{"program":"developer_program","answer":"x","turnstileToken":"t","userId":"other"}"#,
            r#"{"program":"developer_program","answer":"x","turnstileToken":"t","status":"approved"}"#,
            r#"{"program":"developer_program","form":[{"question":"question","answer":"answer"}],"turnstileToken":"t"}"#,
        ] {
            assert!(serde_json::from_str::<Submission>(body).is_err());
        }
    }

    #[test]
    fn rejects_mongodb_operator_objects_in_submission_fields() {
        for program in ["content_creator", "developer_program"] {
            for field in ["program", "answer", "turnstileToken"] {
                for operator in [
                    serde_json::json!({ "$ne": null }),
                    serde_json::json!({ "$gt": "" }),
                    serde_json::json!({ "$regex": ".*" }),
                    serde_json::json!({ "$where": "return true" }),
                ] {
                    let mut body = serde_json::json!({
                        "program": program,
                        "answer": "https://www.youtube.com/@creator",
                        "turnstileToken": "test-token",
                    });
                    body[field] = operator;

                    assert!(
                        serde_json::from_value::<Submission>(body).is_err(),
                        "operator object accepted in {field} for {program}"
                    );
                }
            }
        }
    }

    #[test]
    fn query_shaped_answers_are_serialized_as_bson_strings() {
        for (program, answer, expected) in [
            (Program::DeveloperProgram, r#"{"$ne":null}"#, r#"{"$ne":null}"#),
            (
                Program::DeveloperProgram,
                r#"{"$where":"function() { return true; }"}"#,
                r#"{"$where":"function() { return true; }"}"#,
            ),
            (
                Program::DeveloperProgram,
                r#"{"$set":{"status":"approved","userId":"other"}}"#,
                r#"{"$set":{"status":"approved","userId":"other"}}"#,
            ),
            (
                Program::ContentCreator,
                "https://www.youtube.com/@creator?filter=%7B%22%24ne%22%3Anull%7D",
                "https://www.youtube.com/@creator",
            ),
        ] {
            let submission: Submission = serde_json::from_value(serde_json::json!({
                "program": program,
                "answer": answer,
                "turnstileToken": "test-token",
            }))
            .expect("string answer");
            let answer =
                validate_answer(submission.program, &submission.answer).expect("valid answer");
            let application = ProgramApplication {
                id: ObjectId::new(),
                user_id: "authenticated-user".to_owned(),
                program: submission.program,
                form: vec![FormAnswer {
                    question: submission.program.question().to_owned(),
                    answer,
                }],
                status: "open".to_owned(),
                approval_started: false,
                created_at: DateTime::from_millis(0),
                updated_at: DateTime::from_millis(0),
            };

            let document = mongodb::bson::to_document(&application).expect("application BSON");
            let form = document.get_array("form").expect("form");
            let entry = form[0].as_document().expect("form entry");

            assert_eq!(entry.get_str("answer").expect("BSON string"), expected);
            assert_eq!(entry.len(), 2);
            assert_eq!(document.get_str("userId").expect("owner"), "authenticated-user");
            assert_eq!(document.get_str("status").expect("status"), "open");
        }
    }
}
