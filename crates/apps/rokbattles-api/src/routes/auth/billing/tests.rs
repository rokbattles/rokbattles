use std::{collections::BTreeMap, sync::Arc};

use axum::{
    Form,
    body::{Body, to_bytes},
    extract::{Path, Query},
    http::Request,
};
use tokio::sync::{Mutex, Notify};
use tower::ServiceExt;

use super::*;
use crate::db::{AuthRepository, MongoAuthStore, NewSessionRecord, SessionPlatform};

type Fields = BTreeMap<String, String>;

#[derive(Default)]
struct Fixture {
    checkout: Mutex<Vec<(String, Fields)>>,
    subscribed: Mutex<bool>,
    first_subscription: Mutex<Option<&'static str>>,
    delay_next: Mutex<bool>,
    observed: Notify,
    release: Notify,
    unsafe_url: Mutex<bool>,
}

async fn checkout(
    State(fixture): State<Arc<Fixture>>,
    headers: HeaderMap,
    Form(form): Form<Fields>,
) -> Json<Value> {
    let key = headers.get("idempotency-key").and_then(|v| v.to_str().ok()).expect("key");
    let mut requests = fixture.checkout.lock().await;
    let index = requests.iter().position(|(attempt, _)| attempt == key).unwrap_or(requests.len());
    requests.push((key.to_owned(), form));
    // Cached creation data must never be trusted on replay.
    Json(
        json!({"id":format!("cs_test_{index}"),"url":"https://checkout.stripe.com/stale","livemode":false}),
    )
}

async fn retrieve(
    State(fixture): State<Arc<Fixture>>,
    Path(id): Path<String>,
    Query(query): Query<Fields>,
) -> Json<Value> {
    assert_eq!(query.get("expand[]").map(String::as_str), Some("subscription"));
    let subscription = *fixture.first_subscription.lock().await;
    let completed = id == "cs_test_0" && subscription.is_some();
    let delay = completed && std::mem::take(&mut *fixture.delay_next.lock().await);
    if delay {
        fixture.observed.notify_one();
        fixture.release.notified().await;
    }
    let url = if *fixture.unsafe_url.lock().await {
        "https://other.invalid".to_owned()
    } else {
        format!("https://checkout.stripe.com/c/pay/{id}")
    };
    Json(json!({"id":id,"mode":"subscription","customer":"cus_a","livemode":false,"url":url,
        "status": if completed {"complete"} else {"open"},
        "subscription": if completed {json!({"customer":"cus_a","livemode":false,"status":subscription})} else {Value::Null} }))
}

async fn subscriptions(
    State(fixture): State<Arc<Fixture>>,
    Query(query): Query<Fields>,
) -> Json<Value> {
    assert_eq!(query.get("customer").map(String::as_str), Some("cus_a"));
    let data =
        if *fixture.subscribed.lock().await { json!([{"status":"incomplete"}]) } else { json!([]) };
    Json(json!({"data":data,"has_more":false}))
}

async fn portal(Form(form): Form<Fields>) -> Json<Value> {
    assert_eq!(form.get("customer").map(String::as_str), Some("cus_a"));
    assert_eq!(form.get("return_url"), Some(&format!("{SITE}/account/settings")));
    Json(json!({"url":"https://billing.stripe.com/p/session/fixture","livemode":false}))
}

async fn send(app: &Router, sid: &str, origin: &str, body: Value) -> (StatusCode, Value) {
    let request = Request::post("/v1/billing/session")
        .header("content-type", "application/json")
        .header("cookie", format!("sid={sid}"))
        .header("origin", origin)
        .body(Body::from(body.to_string()))
        .expect("request");
    let response = app.clone().oneshot(request).await.expect("session");
    assert_eq!(response.headers().get("cache-control").expect("no store"), "no-store");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 4096).await.expect("body");
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

#[test]
fn rejects_browser_selected_pricing_customers_and_returns() {
    for bad in [
        json!({"action":"monthly","price":"price_other"}),
        json!({"action":"portal","customer":"cus_else"}),
        json!({"action":"annual","return_url":"https://else.invalid"}),
        json!({"action":"other"}),
    ] {
        assert!(serde_json::from_value::<Action>(bad).is_err());
    }
}

async fn setup() -> (mongodb::Database, Arc<Fixture>, Router, Router, tokio::task::JoinHandle<()>) {
    let db =
        mongodb::Client::with_uri_str("mongodb://127.0.0.1:37018/?serverSelectionTimeoutMS=1000")
            .await
            .expect("client")
            .database(&format!("fixture_{}", ObjectId::new()));
    let store = Arc::new(MongoAuthStore::new(db.clone()));
    let users = db.collection::<Document>("users");
    for id in ["alice", "bob"] {
        users.insert_one(doc! {"discordId":id,"email":"same@example.invalid"}).await.expect("user");
        store
            .insert_session(NewSessionRecord {
                session_id: id.into(),
                user_id: id.into(),
                platform: SessionPlatform::Browser,
                created_at: DateTime::now(),
                expires_at: DateTime::from_millis(i64::MAX),
            })
            .await
            .expect("session");
    }
    let fixture = Arc::new(Fixture::default());
    let service = Router::new()
        .route(
            "/v1/customers",
            post(|headers: HeaderMap, Form(form): Form<Fields>| async move {
                assert!(form.is_empty());
                assert!(headers.contains_key("idempotency-key"));
                assert_eq!(headers.get("stripe-version").expect("version"), "2026-12-16.endive");
                Json(json!({"id":"cus_a","livemode":false}))
            }),
        )
        .route("/v1/subscriptions", get(subscriptions))
        .route("/v1/checkout/sessions", post(checkout))
        .route("/v1/checkout/sessions/{id}", get(retrieve))
        .route("/v1/billing_portal/sessions", post(portal))
        .with_state(fixture.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("address").port();
    let server = tokio::spawn(async move { axum::serve(listener, service).await.expect("server") });
    let build = || {
        router(
            db.clone(),
            AuthState::new(store.clone()),
            port,
            "price_month".into(),
            "price_year".into(),
        )
    };
    let a = build().await.expect("api");
    let b = build().await.expect("other instance");
    (db, fixture, a, b, server)
}

async fn read_status(a: &Router) -> Value {
    let response = a
        .clone()
        .oneshot(
            Request::get("/v1/billing?billing=return")
                .header("cookie", "sid=alice")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("status");
    assert_eq!(response.status(), StatusCode::OK);
    serde_json::from_slice(&to_bytes(response.into_body(), 1024).await.expect("body"))
        .expect("json")
}

#[tokio::test]
#[ignore = "requires disposable local MongoDB on 127.0.0.1:37018"]
async fn hosted_sessions_use_authenticated_customer_and_persist_one_attempt() {
    let (db, fixture, a, b, server) = setup().await;

    let plan = json!({"action":"annual"});
    assert_eq!(send(&a, "missing", SITE, plan.clone()).await.0, StatusCode::UNAUTHORIZED);
    for origin in ["", "https://other.invalid"] {
        assert_eq!(send(&a, "alice", origin, plan.clone()).await.0, StatusCode::FORBIDDEN);
    }
    let (first, second) =
        tokio::join!(send(&a, "alice", SITE, plan.clone()), send(&b, "alice", SITE, plan.clone()));
    assert_eq!(first.0, StatusCode::OK);
    assert_eq!(first, second);
    assert_eq!(first.1["url"], "https://checkout.stripe.com/c/pay/cs_test_0");
    {
        let attempts = fixture.checkout.lock().await;
        // Another API instance may already have saved the Session ID before the second read.
        assert!((1..=2).contains(&attempts.len()));
        assert_eq!(attempts.first(), attempts.last());
        let (_, form) = attempts.first().expect("form");
        for (name, value) in [
            ("mode", "subscription"),
            ("line_items[0][quantity]", "1"),
            ("line_items[0][price]", "price_year"),
            ("customer", "cus_a"),
        ] {
            assert_eq!(form.get(name).map(String::as_str), Some(value));
        }
        assert_eq!(
            form.get("success_url"),
            Some(&format!("{SITE}/account/settings?billing=return"))
        );
        assert_eq!(form.get("cancel_url"), Some(&format!("{SITE}/account/settings")));
        assert_eq!(form.len(), 7);
    }
    let status = read_status(&a).await;
    assert_eq!(status, json!({"state":"inactive","pro":false,"portal":true,"resume":"annual"}));
    let manage = json!({"action":"portal"});
    assert_eq!(send(&a, "bob", SITE, manage.clone()).await.0, CONFLICT);
    assert_eq!(send(&a, "alice", SITE, manage).await.0, StatusCode::OK);
    assert_eq!(send(&a, "alice", SITE, json!({"action":"monthly"})).await.0, CONFLICT);
    *fixture.unsafe_url.lock().await = true;
    assert_eq!(send(&a, "alice", SITE, plan.clone()).await.0, UNAVAILABLE);
    *fixture.subscribed.lock().await = true;
    assert_eq!(send(&a, "alice", SITE, plan).await.0, CONFLICT);
    server.abort();
    db.drop().await.expect("drop fixture");
}

#[test]
fn only_expiry_or_a_matching_terminal_subscription_allows_replacement() {
    let mut response = json!({"id":"cs_test_0","mode":"subscription","customer":"cus_a","livemode":false,
        "status":"expired","subscription":null});
    let state = |s: &Value| classify(s, "cs_test_0", "cus_a");
    assert_eq!(state(&response), Ok(CheckoutState::Available));
    response["status"] = "complete".into();
    assert_eq!(state(&response), Ok(CheckoutState::Pending));
    for status in ["active", "past_due", "incomplete", "unpaid", "unknown"] {
        response["subscription"] = json!({"customer":"cus_a","livemode":false,"status":status});
        assert_eq!(state(&response), Ok(CheckoutState::Pending));
    }
    for status in ["canceled", "incomplete_expired"] {
        response["subscription"] = json!({"customer":"cus_a","livemode":false,"status":status});
        assert_eq!(state(&response), Ok(CheckoutState::Available));
        response["subscription"]["customer"] = "cus_other".into();
        assert_eq!(state(&response), Ok(CheckoutState::Pending));
    }
    for (field, value) in [
        ("customer", json!("cus_b")),
        ("livemode", json!(true)),
        ("id", json!("cs_test_b")),
        ("mode", json!("payment")),
    ] {
        let mut mismatch = response.clone();
        mismatch[field] = value;
        assert_eq!(state(&mismatch), Err(UNAVAILABLE));
    }
}

#[tokio::test]
#[ignore = "requires disposable local MongoDB on 127.0.0.1:37018"]
async fn stale_cancellation_cannot_replace_a_newer_open_checkout() {
    let (db, fixture, a, b, server) = setup().await;
    let plan = json!({"action":"annual"});
    let first = send(&a, "alice", SITE, plan.clone()).await;
    assert_eq!(first.0, StatusCode::OK);
    *fixture.first_subscription.lock().await = Some("incomplete");
    let pending = read_status(&a).await;
    assert_eq!(pending["state"], "pending");
    assert!(pending["resume"].is_null());
    assert_eq!(send(&b, "alice", SITE, plan.clone()).await.0, CONFLICT);

    *fixture.first_subscription.lock().await = Some("canceled");
    let canceled = read_status(&a).await;
    assert_eq!(canceled["state"], "inactive");
    assert!(canceled["resume"].is_null());

    // Pause one lookup of the old canceled subscription while a second process
    // replaces its completed session. The older response must not rotate the key again.
    *fixture.delay_next.lock().await = true;
    let newer = async {
        timeout(Duration::from_secs(4), fixture.observed.notified()).await.expect("old lookup");
        let result = send(&b, "alice", SITE, plan.clone()).await;
        fixture.release.notify_one();
        result
    };
    let (stale, fresh) = tokio::join!(send(&a, "alice", SITE, plan.clone()), newer);
    assert_eq!(fresh.0, StatusCode::OK);
    assert_ne!(first, fresh);
    assert_eq!(stale, fresh);
    assert_eq!(read_status(&a).await["resume"], "annual");
    assert_eq!(send(&a, "alice", SITE, plan).await, fresh);
    let attempts = fixture.checkout.lock().await;
    assert_eq!(attempts.len(), 2);
    assert_ne!(attempts.first().expect("old").0, attempts.last().expect("new").0);
    server.abort();
    db.drop().await.expect("drop fixture");
}

#[tokio::test]
#[ignore = "requires disposable local MongoDB on 127.0.0.1:37018"]
async fn replay_after_lost_session_write_cannot_return_a_completed_url() {
    let (db, fixture, app, _, server) = setup().await;
    let plan = json!({"action":"monthly"});
    assert_eq!(send(&app, "alice", SITE, plan.clone()).await.0, StatusCode::OK);
    // Simulate losing the database write after the provider accepted creation.
    db.collection::<Document>("users")
        .update_one(doc! {"discordId":"alice"}, doc! {"$unset":{"stripeCheckout.session":1}})
        .await
        .expect("lost session ID");
    *fixture.first_subscription.lock().await = Some("canceled");
    assert_eq!(send(&app, "alice", SITE, plan).await.0, CONFLICT);
    assert!(read_status(&app).await["resume"].is_null());
    let attempts = fixture.checkout.lock().await;
    assert_eq!(attempts.len(), 2);
    assert_eq!(attempts.first(), attempts.last());
    server.abort();
    db.drop().await.expect("drop fixture");
}
