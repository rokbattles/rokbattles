use std::{collections::BTreeMap, sync::Arc};

use axum::{
    Form,
    body::{Body, to_bytes},
    extract::Query,
    http::Request,
};
use tokio::sync::Mutex;
use tower::ServiceExt;

use super::*;
use crate::db::{AuthRepository, MongoAuthStore, NewSessionRecord, SessionPlatform};

type Fields = BTreeMap<String, String>;

#[derive(Default)]
struct Fixture {
    checkout: Mutex<Vec<(String, Fields)>>,
    subscribed: Mutex<bool>,
    unsafe_url: Mutex<bool>,
}

async fn checkout(
    State(fixture): State<Arc<Fixture>>,
    headers: HeaderMap,
    Form(form): Form<Fields>,
) -> Json<Value> {
    let key = headers.get("idempotency-key").and_then(|v| v.to_str().ok()).expect("key");
    fixture.checkout.lock().await.push((key.to_owned(), form));
    let url = if *fixture.unsafe_url.lock().await {
        "https://other.invalid"
    } else {
        "https://checkout.stripe.com/c/pay/fixture"
    };
    Json(json!({"url":url,"livemode":false}))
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

#[tokio::test]
#[ignore = "requires disposable local MongoDB on 127.0.0.1:37018"]
async fn hosted_sessions_use_authenticated_customer_and_persist_one_attempt() {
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
    let plan = json!({"action":"annual"});
    assert_eq!(send(&a, "missing", SITE, plan.clone()).await.0, StatusCode::UNAUTHORIZED);
    for origin in ["", "https://other.invalid"] {
        assert_eq!(send(&a, "alice", origin, plan.clone()).await.0, StatusCode::FORBIDDEN);
    }
    let (first, second) =
        tokio::join!(send(&a, "alice", SITE, plan.clone()), send(&b, "alice", SITE, plan.clone()));
    assert_eq!(first.0, StatusCode::OK);
    assert_eq!(first, second);
    {
        let attempts = fixture.checkout.lock().await;
        assert_eq!(attempts.len(), 2);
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
    let status: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 1024).await.expect("body"))
            .expect("json");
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
