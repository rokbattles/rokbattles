//! Exercise grouping, matching and pagination together on a disposable MongoDB.
//! Run with cargo test -p rokbattles-api --lib list_requests -- --ignored.

use std::sync::Arc;

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use mongodb::{
    Client, Database,
    bson::{DateTime, Document, doc, oid::ObjectId},
};
use serde_json::Value;
use tower::ServiceExt;

use crate::{
    build_router,
    db::{
        AuthRepository, GameLocalizationStore, GameQueryStore, MongoAuthStore, NewSessionRecord,
        ReportsStore, SessionPlatform, TerritoryPlannerV2Store,
    },
    rate_limit::RateLimitMode,
    state::{AppState, DiscordOAuthConfig},
};

async fn router(db: Database) -> Router {
    let auth = Arc::new(MongoAuthStore::new(db.clone()));
    let now = DateTime::now();
    auth.insert_session(NewSessionRecord {
        platform: SessionPlatform::Browser,
        session_id: "arena".into(),
        user_id: "viewer".into(),
        created_at: now,
        expires_at: DateTime::from_millis(now.timestamp_millis() + 600_000),
    })
    .await
    .expect("local session");
    db.collection::<Document>("users")
        .insert_one(doc! {
            "discordId": "viewer", "email": "viewer@example.invalid"
        })
        .await
        .expect("viewer");
    db.collection::<Document>("claimedGovernors")
        .insert_one(doc! {
            "discordId": "viewer", "governorId": 42
        })
        .await
        .expect("claim");
    let state = AppState::new(
        auth,
        GameQueryStore::new(db.clone()),
        GameLocalizationStore::new(db.clone()),
        ReportsStore::new(db.clone()),
        TerritoryPlannerV2Store::new(db),
        DiscordOAuthConfig {
            client_id: "unused".into(),
            client_secret: "unused".into(),
            redirect_uri: "http://localhost/unused".into(),
        },
        None,
    );
    build_router(Arc::new(state), RateLimitMode::Local)
}

fn round(team: i64, time: i64, player: i64, primary: i64, secondary: i64) -> Document {
    doc! {
        "metadata": { "mail_receiver": format!("player_{player}"), "mail_time": time },
        "sender": {
            "player_id": player, "duel": { "team_id": team },
            "primary_commander": { "id": primary }, "secondary_commander": { "id": secondary },
        },
        "opponent": {"player_id": 77},
        "battle_results": {
            "sender": { "win": primary == 31, "kill_points": 60 },
            "opponent": { "dead": 1, "severely_wounded": 4, "kill_points": 30 }
        }
    }
}

async fn page(router: &Router, path: &str) -> Value {
    let mut request = Request::builder().uri(path);
    if path.starts_with("/v1/me/") {
        request = request.header(header::COOKIE, "sid=arena");
    }
    let response = router
        .clone()
        .oneshot(request.body(Body::empty()).expect("request"))
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK, "{path}");
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let bytes = to_bytes(response.into_body(), 1 << 20).await.expect("body");
    serde_json::from_slice(&bytes).expect("JSON")
}

fn teams(page: &Value) -> Vec<i64> {
    page["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| item["duelId"].as_i64().expect("team"))
        .collect()
}

#[tokio::test]
#[ignore = "requires disposable local MongoDB on port 27047, leaves an isolated fixture database"]
async fn arena_pages_use_the_last_visible_round_and_summarize_the_entire_duel() {
    let client = Client::with_uri_str(
        "mongodb://127.0.0.1:27047/?directConnection=true&serverSelectionTimeoutMS=2000",
    )
    .await
    .expect("local client");
    let db = client.database(&format!("arena_pages_{}", ObjectId::new()));
    let mut rows = Vec::new();
    // The first round sets the display time, the middle round matches the
    // commanders, and the final round controls the cursor. Insert out of order.
    for team in 1..=27 {
        rows.extend([
            round(team, team * 100 + 10, 42, 11, 12),
            round(team, team * 100, 42, 21, 22),
            round(team, team * 100 + 5, 42, 31, 32),
        ]);
    }
    // A later round for another receiver changes the public order only.
    rows.push(round(3, 3000, 99, 31, 32));
    // The player's two commanders never appear on the same march. A matching
    // pair in someone else's round must not qualify this team for either query.
    rows.extend([
        round(28, 3100, 42, 31, 12),
        round(28, 3200, 42, 11, 32),
        round(28, 3300, 99, 31, 32),
    ]);
    db.collection::<Document>("mails_duelbattle2").insert_many(rows).await.expect("rounds");
    let app = router(db).await;
    let mine = "/v1/me/governors/42/reports/duelbattle2?pc=31&sc=32&pid=99";
    let public = "/v1/reports/duelbattle2?pc=31&sc=32&pid=42";
    let (first, shared) = tokio::join!(page(&app, mine), page(&app, public));
    assert_eq!(teams(&first), (3..=27).rev().collect::<Vec<_>>());
    assert_eq!(first["nextAfter"], "310");
    assert_eq!(first["previousBefore"], Value::Null);
    let boundary = &first["items"][24];
    assert_eq!(boundary["mailTime"], 300);
    assert_eq!(boundary["entry"]["sender"]["primaryCommanderId"], 31);
    assert_eq!(boundary["battles"], 3);
    assert_eq!(boundary["winStreak"], 1);
    assert_eq!(boundary["killCount"], 15);
    assert_eq!(boundary["tradePercent"], 200);
    assert_eq!(shared["items"][0]["duelId"], 3);
    assert_eq!(shared["items"][0]["battles"], 4);
    assert_eq!(shared["nextAfter"], "410");

    let last = page(&app, &format!("{mine}&after=310")).await;
    assert_eq!(teams(&last), [2, 1]);
    assert_eq!(last["nextAfter"], Value::Null);
    assert_eq!(last["previousBefore"], "210");
    assert_eq!(page(&app, &format!("{mine}&before=210")).await, first);
}
