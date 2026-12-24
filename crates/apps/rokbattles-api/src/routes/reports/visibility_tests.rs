//! Run with a disposable mongod on port 27047 and
//! cargo test -p rokbattles-api --lib visibility_tests -- --ignored

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use mongodb::{
    Client,
    bson::{DateTime, Document, doc, oid::ObjectId},
};
use serde_json::{Value, json};
use tower::ServiceExt;

use super::tests::router_for_db;
use crate::db::{
    AuthRepository, MongoAuthStore, NewSessionRecord, SessionPlatform, TEST_CLIENT_APP_ID,
};

const PERSONAL: &str = "/v1/me/governors/42/reports/battle";

async fn get(router: &Router, uri: &str, expected: StatusCode) -> Value {
    let mut request = Request::builder().uri(uri);
    let personal = uri.starts_with("/v1/me/");
    if personal {
        request = request.header(header::COOKIE, "sid=viewer");
    }
    let response = router
        .clone()
        .oneshot(request.body(Body::empty()).expect("request"))
        .await
        .expect("response");
    assert_eq!(response.status(), expected, "{uri}");
    let cache = if personal { "no-store" } else { "public, max-age=2592000" };
    assert_eq!(response.headers()[header::CACHE_CONTROL], cache, "{uri}");
    let bytes = to_bytes(response.into_body(), 1 << 20).await.expect("body");
    serde_json::from_slice(&bytes).expect("JSON")
}

fn battle(id: &str, time: i64, receiver: &str, attack: i64) -> Document {
    doc! {
        "metadata": {
            "mail_id": id, "mail_time": time, "mail_receiver": receiver,
            "source_checksum": "private", "source_size": 42,
        },
        "sender": { "player_id": 42, "rally": true },
        "opponents": [{ "player_id": 77, "attack": { "id": attack } }],
    }
}

#[tokio::test]
#[ignore = "requires disposable local MongoDB on port 27047"]
async fn battle_pages_and_details_follow_current_claims_and_receiver_scope() {
    let client = Client::with_uri_str(
        "mongodb://127.0.0.1:27047/?directConnection=true&serverSelectionTimeoutMS=2000",
    )
    .await
    .expect("client");
    let db = client.database(&format!("battle_reads_{}", ObjectId::new()));
    let now = DateTime::now();
    MongoAuthStore::new(db.clone())
        .insert_session(NewSessionRecord {
            platform: SessionPlatform::Browser,
            session_id: "viewer".into(),
            user_id: "viewer".into(),
            created_at: now,
            expires_at: DateTime::from_millis(now.timestamp_millis() + 600_000),
        })
        .await
        .expect("session");
    db.collection::<Document>("users")
        .insert_one(doc! {
            "discordId": "viewer", "email": "viewer@example.invalid"
        })
        .await
        .expect("viewer");
    let claims = db.collection::<Document>("claimedGovernors");
    claims.insert_one(doc! {
        "discordId": "owner", "governorId": 42, "shares": [{ "_id": ObjectId::new(), "discordId": "viewer" }],
    }).await.expect("shared claim");

    let mut reports: Vec<_> =
        (1..=27).map(|n| battle(&format!("m-{n}"), n * 100, "player_42", n)).collect();
    // The 26th distinct battle requires fetching beyond the first MongoDB batch.
    reports.extend((1..=10).map(|n| battle(&format!("copy-{n}"), 2700 - n, "player_42", 27)));
    reports.push(battle("other", 3000, "player_77", 30));
    let mut excluded = battle("test", 3100, "player_42", 31);
    excluded.get_document_mut("sender").expect("sender").insert("app_id", TEST_CLIENT_APP_ID);
    reports.push(excluded);
    db.collection::<Document>("mails_battle").insert_many(reports).await.expect("reports");
    let router = router_for_db(db.clone());

    let first = get(&router, &format!("{PERSONAL}?receiver=77"), StatusCode::OK).await;
    let ids = |page: &Value| {
        page["items"]
            .as_array()
            .expect("items")
            .iter()
            .map(|item| item["mailId"].as_str().expect("mail id").to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&first), (3..=27).rev().map(|n| format!("m-{n}")).collect::<Vec<_>>());
    assert_eq!(first["nextAfter"], "300");
    assert_eq!(first["previousBefore"], Value::Null);
    let last = get(&router, &format!("{PERSONAL}?after=300"), StatusCode::OK).await;
    assert_eq!(ids(&last), ["m-2", "m-1"]);
    assert_eq!(last["nextAfter"], Value::Null);
    assert_eq!(last["previousBefore"], "200");
    let back = get(&router, &format!("{PERSONAL}?before=200"), StatusCode::OK).await;
    assert_eq!(back["items"].as_array().expect("items").len(), 25);
    assert_eq!(back["nextAfter"], "300");
    assert_eq!(back["previousBefore"], Value::Null);

    let detail = format!("{PERSONAL}/m-27");
    let shared = get(&router, &detail, StatusCode::OK).await;
    assert_eq!(shared["id"], "m-27");
    assert_eq!(
        shared["mail"]["metadata"],
        json!({
            "mailId": "m-27", "mailTime": 2700, "mailRole": null, "kvk": null,
        })
    );
    assert_eq!(get(&router, "/v1/report/battle/m-27", StatusCode::OK).await, shared);
    assert_eq!(get(&router, "/v1/report/battle/other", StatusCode::OK).await["id"], "other");
    assert_eq!(
        get(&router, "/v1/report/battle/test", StatusCode::OK).await,
        json!({ "id": "test", "mail": null })
    );
    for id in ["other", "test", "missing"] {
        get(&router, &format!("{PERSONAL}/{id}"), StatusCode::NOT_FOUND).await;
    }

    claims
        .update_one(doc! { "governorId": 42 }, doc! { "$set": { "shares": [] } })
        .await
        .expect("revoke share");
    get(&router, PERSONAL, StatusCode::NOT_FOUND).await;
    get(&router, &detail, StatusCode::NOT_FOUND).await;
    db.drop().await.expect("remove test database");
}
