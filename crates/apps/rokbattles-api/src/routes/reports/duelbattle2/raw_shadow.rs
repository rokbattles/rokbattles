//! Local experiment only. Start a disposable mongod on 127.0.0.1:27047, then run
//! cargo test -p rokbattles-api --lib raw_shadow -- --ignored --nocapture
//! Set DUEL_READS to repeat both paths after the parity check.

use std::{sync::Arc, time::Instant};

use axum::{
    Extension, Json, Router,
    body::{Body, to_bytes},
    extract::{Path, State},
    http::{Request, StatusCode, header},
    middleware,
    routing::get,
};
use futures::TryStreamExt;
use mongodb::{
    Client, Collection, Database, IndexModel,
    bson::{self, Bson, DateTime, Document, doc, oid::ObjectId},
    options::IndexOptions,
};
use rokbattles_mail_registry::{MailType, detect_mail_type};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tower::ServiceExt;

use super::{
    AccountAccess, AppState, DuelBattle2DetailResponse, authorized_receiver,
    map_duelbattle2_detail_document, parse_duelbattle2_id,
};
use crate::{
    build_router,
    db::{
        AuthRepository, GameLocalizationStore, GameQueryStore, MongoAuthStore, NewSessionRecord,
        ReportsStore, SessionPlatform, TerritoryPlannerV2Store,
    },
    error::ApiError,
    observability::observe_request,
    oidc::{self, Scope},
    rate_limit::RateLimitMode,
    state::DiscordOAuthConfig,
};

const PATH: &str = "/v1/me/governors/42/reports/duelbattle2/501";

// Each source is exactly the decoded root. Only MongoDB supplies an _id.
const SOURCES: &str = "synthetic_duel_battle_2";

// The experiment admits only this exact original discriminator. Never
// interpolate an incoming type into a collection name.
fn duel_source(root: &Value) -> bool {
    root.get("type").and_then(Value::as_str) == Some("DuelBattle2")
}

// Equality and range matches may also accept arrays containing matching
// elements. Check the field itself, independent of the winning query plan.
fn round_filter(receiver: &str, team: i64) -> Document {
    doc! {
        "receiver": receiver,
        "body.detail.AtkPlayer.DuelTeamId": team,
        "time": { "$gte": 0 },
        "$expr": { "$and": [
            { "$eq": [{ "$type": "$receiver" }, "string"] },
            { "$eq": [{ "$type": "$id" }, "string"] },
            { "$in": [{ "$type": "$time" }, ["int", "long"]] },
            { "$in": [{ "$type": "$body.detail.AtkPlayer.DuelTeamId" }, ["int", "long"]] },
        ]},
    }
}

fn round_index() -> Document {
    doc! { "receiver": 1, "body.detail.AtkPlayer.DuelTeamId": 1, "time": 1, "id": 1 }
}

async fn shadow(
    State(state): State<Arc<AppState>>,
    Path((governor, id)): Path<(String, String)>,
    Extension(sources): Extension<Collection<Document>>,
    access: AccountAccess,
) -> Result<Json<DuelBattle2DetailResponse>, ApiError> {
    let receiver = authorized_receiver(&state, &access, &governor).await?;
    let team = parse_duelbattle2_id(&id)?;
    let mut rounds = sources
        .find(round_filter(&receiver, team))
        .sort(doc! { "time": 1, "id": 1 })
        .projection(doc! { "_id": 0 })
        .await
        .expect("local query");
    let mut items = Vec::new();
    while let Some(row) = rounds.try_next().await.expect("local round") {
        let item = replay(&row, team, &receiver)
            .ok_or_else(|| ApiError::internal("invalid duel source"))?;
        items.push(item);
    }
    Ok(Json(DuelBattle2DetailResponse { items }))
}

fn replay(
    row: &Document,
    team: i64,
    receiver: &str,
) -> Option<super::types::DuelBattle2DetailItem> {
    let root = serde_json::to_value(row).ok()?;
    if !duel_source(&root)
        || detect_mail_type(&root) != Some(MailType::DuelBattle2)
        || root["receiver"] != receiver
        || root["body"]["detail"]["AtkPlayer"]["DuelTeamId"] != team
    {
        return None;
    }
    let processed = rokbattles_mail_processor_duelbattle2::process(&root).ok()?;
    map_duelbattle2_detail_document(&bson::to_document(&processed).ok()?)
}

fn player(id: i64, team: i64) -> Value {
    let hero = |hero| {
        json!({
            "HeroId": hero, "HeroLevel": 45, "Star": 4, "Awaked": false,
            "Skills": [{ "Level": 2, "SkillId": 101 }]
        })
    };
    json!({
        "PlayerId": id, "PlayerName": format!("Test {id}"), "PlayerAvatar": "avatar",
        "Abbr": "ABC", "DuelTeamId": team, "IsWin": id == 42,
        "KillScore": 90, "LosePower": 20, "UnitTotal": 100, "UnitHurt": 10,
        "UnitBadHurt": 7, "UnitDead": 3, "UnitReturn": 80,
        "Heroes": { "MainHero": hero(10), "AssistHero": hero(20),
                    "Buffs": [{ "BuffId": 1, "BuffValue": 1.25 }] }
    })
}

// Fixture preflight only. No repairs, key rewriting or migration metadata.
fn source_document(root: &Value) -> Result<Document, &'static str> {
    let fields = root.as_object().ok_or("non-object root")?;
    if fields.contains_key("_id") {
        return Err("reserved root _id");
    }
    let source = bson::to_document(root).map_err(|_error| "unrepresentable source")?;
    let bytes = bson::to_vec(&source).map_err(|_error| "invalid BSON")?;
    // Type byte, "_id" cstring and generated ObjectId.
    if bytes.len() + 17 > 16 * 1024 * 1024 {
        return Err("oversized source");
    }
    let restored: Document = bson::from_slice(&bytes).map_err(|_error| "invalid BSON")?;
    if serde_json::to_value(restored).as_ref().ok() != Some(root) {
        return Err("lossy BSON round trip");
    }
    Ok(source)
}

#[test]
fn fixture_rejects_unrepresentable_sources_without_normalization() {
    assert_eq!(source_document(&json!([])), Err("non-object root"));
    assert_eq!(source_document(&json!({"_id": "existing"})), Err("reserved root _id"));
    source_document(&json!({"count": u64::MAX})).expect_err("cannot represent u64::MAX");
    source_document(&json!({"count": 9_007_199_254_740_993_i64, "nested": {"_id": 8}}))
        .expect("lossless integer and nested id");
    for kind in [json!("duelbattle2"), json!("unknown"), Value::Null, json!(["DuelBattle2"])] {
        assert!(!duel_source(&json!({ "type": kind })));
    }
}

fn round(id: &str, time: i64, receiver: &str, team: i64) -> (Document, Document) {
    let root = json!({
        "type": "DuelBattle2", "id": id, "time": time, "receiver": receiver, "serverId": 15790,
        "body": { "_id": "nested", "detail": { "AtkPlayer": player(42, team), "DefPlayer": player(99, 601) }}
    });
    let bytes = rokbattles_mail_codec::encode(&root).expect("encode");
    let size = i64::try_from(bytes.len()).expect("fixture size");
    let checksum = format!("{:x}", Sha256::digest(&bytes));
    let decoded = rokbattles_mail_codec::decode(&bytes).expect("decode");
    assert_eq!(decoded, root);
    assert!(duel_source(&decoded), "unregistered source type");
    let source = source_document(&decoded).expect("lossless native BSON");
    let sections = rokbattles_mail_processor_duelbattle2::process(&root).expect("process");
    let mut record = bson::to_document(&sections).expect("bson");
    let metadata = record.get_document_mut("metadata").expect("metadata");
    metadata.insert("source_checksum", checksum);
    metadata.insert("source_size", size);
    (source, record)
}

#[test]
fn replay_checks_recipient_team_and_decoded_kind() {
    let (mut source, _) = round("a", 100, "player_42", 501);
    assert!(replay(&source, 501, "player_42").is_some());
    assert!(replay(&source, 501, "player_99").is_none());
    assert!(replay(&source, 502, "player_42").is_none());
    source.insert("type", "duelbattle2");
    assert!(replay(&source, 501, "player_42").is_none());
}

async fn seed(db: &Database) {
    db.create_collection(SOURCES)
        .storage_engine(doc! {
            "wiredTiger": { "configString": "block_compressor=zstd" }
        })
        .await
        .expect("create test source collection");
    let raw = db.collection::<Document>(SOURCES);
    let processed = db.collection::<Document>("mails_duelbattle2");
    raw.create_index(
        IndexModel::builder()
            .keys(doc! { "id": 1 })
            .options(IndexOptions::builder().unique(true).build())
            .build(),
    )
    .await
    .expect("mail index");
    raw.create_index(IndexModel::builder().keys(round_index()).build())
        .await
        .expect("native duel index");
    processed
        .create_index(
            IndexModel::builder()
                .keys(doc! {
                    "metadata.mail_receiver": 1, "sender.duel.team_id": 1, "metadata.mail_time": 1,
                })
                .build(),
        )
        .await
        .expect("duel index");

    for (id, time, receiver, team) in [
        ("b", 200_i64, "player_42", 501),
        ("c", 300, "player_99", 501),
        ("d", 400, "player_42", 502),
        ("a", 100, "player_42", 501),
    ] {
        let (source, record) = round(id, time, receiver, team);
        raw.insert_one(&source).await.expect("unique mail id");
        let mut stored = raw.find_one(doc! { "id": id }).await.expect("read back").expect("source");
        assert!(stored.remove("_id").is_some_and(|value| value.as_object_id().is_some()));
        assert_eq!(stored, source);
        processed.insert_one(record).await.expect("processed");
    }
}

async fn request(router: &Router, path: &str, expected: StatusCode) -> Vec<u8> {
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(path)
                .header(header::COOKIE, "sid=local")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), expected);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    to_bytes(response.into_body(), 1 << 20).await.expect("body").to_vec()
}

async fn local_database() -> Database {
    let client = Client::with_uri_str(
        "mongodb://127.0.0.1:27047/?directConnection=true&serverSelectionTimeoutMS=2000",
    )
    .await
    .expect("client");
    client.database(&format!("duel_shadow_{}", ObjectId::new()))
}

// Probe only the discovery fields, including a tie at the page boundary.
// This internal walk does not introduce a cursor on the HTTP detail route.
#[tokio::test]
#[ignore = "requires disposable local MongoDB on port 27047"]
async fn discovery_filters_before_paging_with_or_without_an_index() {
    let db = local_database().await;
    let mut docs = Vec::new();
    for (id, time) in [("c", 200), ("b", 100), ("a", 100)] {
        docs.push(doc! { "type": "DuelBattle2", "id": id, "time": time, "receiver": "player_42",
            "body": { "detail": { "AtkPlayer": { "DuelTeamId": 501 } } }
        });
    }
    let valid = docs.first().expect("valid").clone();
    for key in ["id", "time", "receiver", "DuelTeamId"] {
        for value in [None, Some(Bson::Null), Some(Bson::Boolean(true)), Some(Bson::Array(vec![]))]
        {
            let mut row = valid.clone();
            let parent = if key == "DuelTeamId" {
                row.get_document_mut("body")
                    .expect("body")
                    .get_document_mut("detail")
                    .expect("detail")
                    .get_document_mut("AtkPlayer")
                    .expect("player")
            } else {
                &mut row
            };
            let original = parent.remove(key).expect("field");
            if let Some(mut bad) = value {
                if let Bson::Array(array) = &mut bad {
                    array.push(original);
                }
                parent.insert(key, bad);
            }
            docs.push(row);
        }
    }
    for name in ["scan", "ordinary", "partial"] {
        let sources = db.collection::<Document>(name);
        sources.insert_many(&docs).await.expect("probe rows");
        if name != "scan" {
            let options = IndexOptions::builder()
                .partial_filter_expression(
                    (name == "partial").then(|| doc! { "time": { "$gte": 0 } }),
                )
                .build();
            sources
                .create_index(IndexModel::builder().keys(round_index()).options(options).build())
                .await
                .expect("probe index");
        }
        let mut filter = round_filter("player_42", 501);
        for expected in ["a", "b", "c"] {
            let row = sources
                .find_one(filter.clone())
                .sort(doc! { "time": 1, "id": 1 })
                .await
                .expect("next page")
                .expect("expected row");
            let time = row.get_i32("time").expect("time");
            assert_eq!(row.get_str("id").expect("id"), expected, "{name}");
            filter.insert(
                "$or",
                vec![
                    doc! { "time": { "$gt": time } },
                    doc! { "time": time, "id": { "$gt": expected } },
                ],
            );
        }
        assert_eq!(
            sources.count_documents(round_filter("player_42", 501)).await.expect("count"),
            3
        );
        assert!(sources.find_one(filter).await.expect("last page").is_none());
    }
    db.drop().await.expect("remove test database");
}

#[tokio::test]
#[ignore = "requires disposable local MongoDB on port 27047"]
async fn raw_shadow_matches_private_duel_detail() {
    let db = local_database().await;
    seed(&db).await;
    let auth = Arc::new(MongoAuthStore::new(db.clone()));
    let now = DateTime::now();
    auth.insert_session(NewSessionRecord {
        platform: SessionPlatform::Browser,
        session_id: "local".into(),
        user_id: "owner".into(),
        created_at: now,
        expires_at: DateTime::from_millis(now.timestamp_millis() + 600_000),
    })
    .await
    .expect("session");
    db.collection::<Document>("users")
        .insert_one(doc! {
            "discordId": "owner", "email": "test@example.invalid",
        })
        .await
        .expect("user");
    db.collection::<Document>("claimedGovernors")
        .insert_one(doc! {
            "discordId": "owner", "governorId": 42,
        })
        .await
        .expect("claim");
    let state = Arc::new(AppState::new(
        auth,
        GameQueryStore::new(db.clone()),
        GameLocalizationStore::new(db.clone()),
        ReportsStore::new(db.clone()),
        TerritoryPlannerV2Store::new(db.clone()),
        DiscordOAuthConfig {
            client_id: "unused".into(),
            client_secret: "unused".into(),
            redirect_uri: "http://localhost/unused".into(),
        },
        None,
    ));
    let live = build_router(state.clone(), RateLimitMode::Local);
    let candidate = Router::new()
        .route("/v1/me/governors/{governor_id}/reports/duelbattle2/{duel_id}", get(shadow))
        .route_layer(Extension(db.collection::<Document>(SOURCES)))
        .route_layer(Extension(Scope::GovernorDataRead))
        .layer(middleware::from_fn(oidc::private_response))
        .layer(middleware::from_fn(observe_request))
        .with_state(state);
    let reference = request(&live, PATH, StatusCode::OK).await;
    let body: Value = serde_json::from_slice(&reference).expect("JSON");
    assert_eq!(body["items"].as_array().expect("items").len(), 2);
    assert_eq!(body["items"][0]["metadata"], json!({"mailId": "a", "mailTime": 100}));
    assert_eq!(body["items"][1]["metadata"], json!({"mailId": "b", "mailTime": 200}));
    let reads =
        std::env::var("DUEL_READS").ok().and_then(|n| n.parse::<u32>().ok()).unwrap_or(1).max(1);
    for (name, router) in [("processed", &live), ("raw", &candidate)] {
        request(router, &PATH.replace("/42/", "/99/"), StatusCode::NOT_FOUND).await;
        assert_eq!(request(router, PATH, StatusCode::OK).await, reference);
        eprintln!("starting {name}");
        let start = Instant::now();
        for _ in 0..reads {
            assert_eq!(request(router, PATH, StatusCode::OK).await, reference);
        }
        eprintln!("{name}: {reads} reads in {:?}", start.elapsed());
    }
    // Only the candidate sees a newly ingested round. Reject repeated source IDs.
    let sources = db.collection::<Document>(SOURCES);
    let (extra, _) = round("e", 500, "player_42", 501);
    sources.insert_one(&extra).await.expect("new round");
    let duplicate = sources.insert_one(&extra).await.expect_err("unique source id");
    assert!(crate::db::is_duplicate_key(&duplicate));
    let changed: Value = serde_json::from_slice(&request(&candidate, PATH, StatusCode::OK).await)
        .expect("updated JSON");
    assert_eq!(changed["items"][2]["metadata"]["mailId"], "e");
    assert_eq!(request(&live, PATH, StatusCode::OK).await, reference);
    // A matching array element can satisfy MongoDB equality. The scalar
    // contract must exclude that row before extraction.
    let invalid = json!({
        "type": "DuelBattle2", "id": "invalid", "time": 600, "receiver": ["player_42"],
        "body": { "detail": { "AtkPlayer": player(42, 501), "DefPlayer": player(99, 601) }},
        "serverId": 15790,
    });
    sources.insert_one(source_document(&invalid).expect("BSON")).await.expect("array fixture");
    let after: Value = serde_json::from_slice(&request(&candidate, PATH, StatusCode::OK).await)
        .expect("filtered JSON");
    assert_eq!(after, changed);
    db.drop().await.expect("remove test database");
}
