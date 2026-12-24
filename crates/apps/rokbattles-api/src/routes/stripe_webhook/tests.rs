use axum::{body::Body, http::HeaderValue};
use tower::ServiceExt;

use super::*;

const BODY: &[u8] = br#"{ "id":"evt_example","type":"invoice.paid","livemode":false,
  "data":{"object":{"customer":"cus_example","email":"ignored@example.invalid"}}}"#;

fn key() -> hmac::Key {
    hmac::Key::new(hmac::HMAC_SHA256, b"synthetic fixture")
}

fn signature(timestamp: i64) -> String {
    let tag = hmac::sign(&key(), &[timestamp.to_string().as_bytes(), b".", BODY].concat());
    let hex: String = tag.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    format!("t={timestamp},v0=ignored,v1=old,v1={hex}")
}

#[test]
fn verifies_raw_bytes_and_both_time_bounds() {
    let mut headers = HeaderMap::new();
    headers.insert("stripe-signature", HeaderValue::from_str(&signature(1000)).expect("signature"));
    for now in [700, 1000, 1300] {
        assert_eq!(verify(&key(), &headers, BODY, now), Ok(()));
    }
    for now in [699, 1301] {
        assert_eq!(verify(&key(), &headers, BODY, now), Err(INVALID));
    }
    assert_eq!(verify(&key(), &headers, &[BODY, b" "].concat(), 1000), Err(INVALID));
    headers.append("stripe-signature", HeaderValue::from_static("t=1000"));
    assert_eq!(verify(&key(), &headers, BODY, 1000), Err(INVALID));
}

#[test]
fn only_queue_minimal_signals() {
    let now = DateTime::now();
    assert_eq!(
        signal(BODY, now),
        Ok(Some(doc! {
            "_id":"evt_example", "kind":"invoice.paid", "nextAttempt":now,
            "attempts":0, "customer":"cus_example"
        }))
    );
    let mut event: serde_json::Value = serde_json::from_slice(BODY).expect("fixture");
    event["type"] = "charge.dispute.created".into();
    event["data"]["object"]["charge"] = "ch_example".into();
    let job = signal(event.to_string().as_bytes(), now).expect("valid").expect("queued");
    assert_eq!(job.get_str("charge"), Ok("ch_example"));
    assert!(!job.contains_key("customer"));
    event["type"] = "unrelated".into();
    assert_eq!(signal(event.to_string().as_bytes(), now), Ok(None));
    event["livemode"] = true.into();
    assert_eq!(signal(event.to_string().as_bytes(), now), Err(INVALID));
}

async fn app() -> (Router, mongodb::Database) {
    let db =
        mongodb::Client::with_uri_str("mongodb://127.0.0.1:37018/?serverSelectionTimeoutMS=1000")
            .await
            .expect("client")
            .database(&format!("fixture_{}", mongodb::bson::oid::ObjectId::new()));
    (router(Inbox { signing_key: key(), events: db.collection("stripeEvents") }), db)
}

fn request(signature: &str, body: impl Into<Body>) -> Request {
    Request::post("/v1/billing/webhook")
        .header("Stripe-Signature", signature)
        .body(body.into())
        .expect("request")
}

#[tokio::test]
async fn invalid_requests_have_identical_empty_responses_before_database_access() {
    let (app, _) = app().await;
    let now = DateTime::now().timestamp_millis() / 1000;
    for req in [
        request(&signature(now - 301), BODY),
        request(&signature(now + 301), BODY),
        request(&signature(now), "changed"),
        request("invalid", BODY),
        request("invalid", vec![0; MAX_BYTES + 1]),
        Request::post("/v1/billing/webhook").body(Body::empty()).expect("request"),
    ] {
        let response = app.clone().oneshot(req).await.expect("response");
        assert_eq!(response.status(), INVALID);
        assert!(to_bytes(response.into_body(), 0).await.expect("empty").is_empty());
    }
}

#[tokio::test]
#[ignore = "requires disposable local MongoDB on 127.0.0.1:37018"]
async fn concurrent_delivery_and_redelivery_do_not_reset_jobs() {
    let (app, db) = app().await;
    let events = db.collection::<Document>("stripeEvents");
    let sign = signature(DateTime::now().timestamp_millis() / 1000);
    let send = || app.clone().oneshot(request(&sign, BODY));
    let (a, b) = tokio::join!(send(), send());
    for response in [a, b] {
        assert_eq!(response.expect("response").status(), StatusCode::NO_CONTENT);
    }
    assert_eq!(events.count_documents(doc! {}).await.expect("count"), 1);
    events.update_one(doc! {}, doc! {"$unset":{"nextAttempt":1}}).await.expect("complete");
    assert_eq!(send().await.expect("response").status(), StatusCode::NO_CONTENT);
    let done = events.find_one(doc! {}).await.expect("lookup").expect("job");
    assert!(!done.contains_key("nextAttempt"));
    db.drop().await.expect("drop fixture");
}
