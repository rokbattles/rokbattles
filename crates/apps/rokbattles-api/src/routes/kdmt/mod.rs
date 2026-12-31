use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Query, State, rejection::QueryRejection},
    response::IntoResponse,
    routing::get,
};
use futures::TryStreamExt;
use mongodb::{
    Collection,
    bson::{Bson, DateTime, Document, doc, oid::ObjectId},
};
use serde::{Deserialize, Serialize};

use self::{auth::KdmtAuthorization, cursor::Cursor};
use crate::{
    db::{
        ReportsStore, battle_loot, exclude_test_reports_filter,
        raw_loot::{LootSource, feed_metadata},
    },
    error::ApiError,
    state::AppState,
};

mod auth;
mod cursor;

const KINGDOM_ID: i64 = 821;
const WINDOW_MILLIS: i64 = 90 * 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Feed {
    Battles,
    Resources,
    Barbarians,
    BarbarianForts,
    Baulurs,
    KaruakCeremony,
    KaharsTreasure,
    EliteBarbarians,
}

impl Feed {
    const ALL: [Self; 8] = [
        Self::Battles,
        Self::Resources,
        Self::Barbarians,
        Self::BarbarianForts,
        Self::Baulurs,
        Self::KaruakCeremony,
        Self::KaharsTreasure,
        Self::EliteBarbarians,
    ];

    fn path(self) -> &'static str {
        match self {
            Self::Battles => "/battle-reports",
            Self::Resources => "/resources",
            Self::Barbarians => "/loot/barbarians",
            Self::BarbarianForts => "/loot/barbarian-forts",
            Self::Baulurs => "/loot/baulurs",
            Self::KaruakCeremony => "/loot/karuak-ceremony",
            Self::KaharsTreasure => "/loot/kahars-treasure",
            Self::EliteBarbarians => "/loot/elite-barbarians",
        }
    }

    fn collection(self, store: &ReportsStore) -> &Collection<Document> {
        match self {
            Self::Battles => store.battle_collection(),
            Self::Barbarians => store.raw_battle_collection(),
            Self::Resources => store.rss_collection(),
            Self::BarbarianForts | Self::KaharsTreasure => store.system_collection(),
            Self::Baulurs => store.barcanyonkillboss_collection(),
            Self::KaruakCeremony => store.event_member_loot_report_collection(),
            Self::EliteBarbarians => store.kill_elite_bar_report_collection(),
        }
    }

    fn loot_source(self) -> Option<LootSource> {
        match self {
            Self::BarbarianForts => Some(LootSource::Fort),
            Self::KaharsTreasure => Some(LootSource::Kahar),
            Self::Baulurs | Self::EliteBarbarians => Some(LootSource::Npc),
            Self::KaruakCeremony => Some(LootSource::Karuak),
            _ => None,
        }
    }

    fn projection(self, player_id: Option<i64>) -> Document {
        if let (Some(source), Some(id)) = (self.loot_source(), player_id) {
            return source.feed_projection(id);
        }
        if self == Self::Resources {
            let mut projection = feed_metadata();
            projection.insert(
                "rss",
                doc! {
                    "rss_type": "$body.content.ResType",
                    "rss_value": "$body.content.ResValue",
                    "rss_bonus": "$body.content.talentAdd",
                    "crystals_gain": { "$ifNull": ["$body.content.ResCollectCrystal", 0] },
                    "level": "$body.content.Level",
                    "time": "$body.content.Time",
                    "pos": { "x": "$body.content.Pos.X", "y": "$body.content.Pos.Y" },
                },
            );
            return projection;
        }
        if self == Self::Barbarians {
            // The full report serializer consumes the complete raw Battle.
            return Document::new();
        }
        doc! { "metadata.source_checksum": 0, "metadata.source_size": 0 }
    }

    fn has_participants(self) -> bool {
        matches!(self, Self::Baulurs | Self::KaruakCeremony | Self::EliteBarbarians)
    }
}

pub(super) fn router() -> Router<Arc<AppState>> {
    let mut router = Router::new();

    for feed in Feed::ALL {
        router = router
            .route(feed.path(), get(move |state, auth, query| list(state, auth, query, feed)));
    }

    router
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Request {
    player_id: Option<i64>,
    #[serde(default = "default_size")]
    size: u32,
    cursor: Option<String>,
}

fn default_size() -> u32 {
    100
}

impl Request {
    fn validate(&self, feed: Feed, now: i64) -> Result<Option<ObjectId>, ApiError> {
        if !(1..=1000).contains(&self.size) {
            return Err(ApiError::bad_request("size must be between 1 and 1000"));
        }

        if self.player_id.is_some_and(|id| id <= 0) {
            return Err(ApiError::bad_request("playerId must be positive"));
        }

        if feed != Feed::Battles && self.player_id.is_none() {
            return Err(ApiError::bad_request("playerId is required for resources and loot"));
        }

        self.cursor
            .as_deref()
            .map(|cursor| Cursor::decode(cursor, feed, self.player_id, now))
            .transpose()
            .map(Option::flatten)
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Response {
    items: Vec<Document>,
    size: u32,
    has_more: bool,
    next_cursor: String,
}

async fn list(
    State(state): State<Arc<AppState>>,
    _authorization: KdmtAuthorization,
    query: Result<Query<Request>, QueryRejection>,
    feed: Feed,
) -> Result<impl IntoResponse, ApiError> {
    let Query(request) = query.map_err(|error| ApiError::bad_request(error.body_text()))?;
    let now = DateTime::now().timestamp_millis();
    let after = request.validate(feed, now)?;

    let response = fetch_page(&state.reports_store, feed, &request, after, now).await?;

    Ok(([("Cache-Control", "no-store")], Json(response)))
}

fn time_filter(now: i64) -> Document {
    doc! { "metadata.mail_time": {
        "$gte": (now - WINDOW_MILLIS) * 1000,
        "$lte": now * 1000,
    } }
}

fn membership_filter(player_id: i64, now: i64) -> Document {
    doc! { "$and": [
        exclude_test_reports_filter(),
        { "sender.player_id": player_id },
        { "sender.kingdom_id": KINGDOM_ID },
        time_filter(now),
        { "metadata.mail_role": { "$ne": "dungeon" } },
    ] }
}

async fn ensure_membership(store: &ReportsStore, player_id: i64, now: i64) -> Result<(), ApiError> {
    let report = store
        .battle_collection()
        .find_one(membership_filter(player_id, now))
        .projection(doc! { "sender.kingdom_id": 1 })
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?;

    validate_membership(report.as_ref())
}

fn validate_membership(report: Option<&Document>) -> Result<(), ApiError> {
    let kingdom = report
        .and_then(|report| report.get_document("sender").ok())
        .and_then(|sender| sender.get("kingdom_id"))
        .and_then(integer);

    if kingdom != Some(KINGDOM_ID) {
        return Err(ApiError::Forbidden(
            "Player has no recent eligible sender report in kingdom 1821".into(),
        ));
    }

    Ok(())
}

fn integer(value: &Bson) -> Option<i64> {
    match value {
        Bson::Int32(value) => Some(i64::from(*value)),
        Bson::Int64(value) => Some(*value),
        _ => None,
    }
}

fn report_filter(
    feed: Feed,
    player_id: Option<i64>,
    after: Option<ObjectId>,
    now: i64,
) -> Document {
    let mut filter = if feed == Feed::Battles {
        let mut filter = exclude_test_reports_filter();
        filter.extend(time_filter(now));
        filter
    } else {
        let mut filter = feed.loot_source().map(LootSource::filter).unwrap_or_default();
        filter.insert("time", doc! { "$gte": (now - WINDOW_MILLIS) * 1000, "$lte": now * 1000 });
        filter
    };

    filter
        .insert("_id", after.map_or_else(|| doc! { "$type": "objectId" }, |id| doc! { "$gt": id }));

    if feed == Feed::Battles {
        filter.insert("sender.kingdom_id", KINGDOM_ID);
        filter.insert(
            "sender.player_id",
            player_id.map_or_else(|| Bson::Document(doc! { "$gt": 0 }), Bson::Int64),
        );
    } else if let Some(player_id) = player_id {
        filter.insert("receiver", format!("player_{player_id}"));

        if feed.has_participants() {
            filter.insert("body.content.infos.playerId", player_id);
        }

        if feed == Feed::Barbarians {
            filter.extend(battle_loot::reward_filter());
            filter.insert("body.content.SelfChar.PId", player_id);
            filter.insert("body.content.SelfChar.COSId", KINGDOM_ID);
        }
    }

    filter
}

async fn fetch_page(
    store: &ReportsStore,
    feed: Feed,
    request: &Request,
    after: Option<ObjectId>,
    now: i64,
) -> Result<Response, ApiError> {
    if feed != Feed::Battles {
        let player_id =
            request.player_id.ok_or_else(|| ApiError::bad_request("playerId is required"))?;
        ensure_membership(store, player_id, now).await?;
    }

    let mut query = feed
        .collection(store)
        .find(report_filter(feed, request.player_id, after, now))
        .sort(doc! { "_id": 1 })
        .projection(feed.projection(request.player_id));
    // Localized or malformed reports may be skipped before filling a page.
    if !matches!(feed, Feed::KaruakCeremony | Feed::BarbarianForts | Feed::Barbarians) {
        query = query.limit(i64::from(request.size) + 1);
    }
    let mut cursor = query.await.map_err(|error| ApiError::internal(error.to_string()))?;
    let mut items = Vec::new();
    let mut has_more = false;
    let mut last_id = after;
    while let Some(item) = cursor.try_next().await.map_err(|e| ApiError::internal(e.to_string()))? {
        let id = item.get_object_id("_id").map_err(|e| ApiError::internal(e.to_string()))?;
        let mut item = if feed == Feed::Barbarians {
            let Some(report) = battle_report(item).await? else { continue };
            report
        } else if let Some(source) = feed.loot_source() {
            let Some(item) = source.resolve(item) else { continue };
            item
        } else {
            item
        };
        if items.len() == request.size as usize {
            has_more = true;
            break;
        }
        last_id = Some(id);
        item.remove("_id");
        if feed.has_participants()
            && let Ok(participants) = item.get_array_mut("participants")
        {
            for participant in participants.iter_mut().filter_map(Bson::as_document_mut) {
                expand_avatar(participant);
            }
        }
        items.push(item);
    }

    Ok(Response {
        items,
        size: request.size,
        has_more,
        next_cursor: Cursor::encode(feed, request.player_id, last_id, now)?,
    })
}

// KDMT expects full Battle reports even on its barbarian feed. Use the same
// serializer as combat reports without persisting or querying a processed copy.
async fn battle_report(mut mail: Document) -> Result<Option<Document>, ApiError> {
    mail.remove("_id");
    tokio::task::spawn_blocking(move || {
        let raw = serde_json::to_value(mail).map_err(|e| ApiError::internal(e.to_string()))?;
        let Ok(report) = rokbattles_mail_processor_battle::process(&raw) else {
            return Ok(None);
        };
        mongodb::bson::to_document(&report).map(Some).map_err(|e| ApiError::internal(e.to_string()))
    })
    .await
    .map_err(|e| ApiError::internal(e.to_string()))?
}

// Clients encode avatar fields either as a document, embedded JSON, or a bare URL.
fn expand_avatar(row: &mut Document) {
    let value = row.remove("avatar").unwrap_or(Bson::Null);
    let avatar = match value {
        Bson::String(ref text) => serde_json::from_str::<Document>(text).ok(),
        Bson::Document(ref doc) => Some(doc.clone()),
        _ => None,
    };
    let normalize = |value: Bson| if value.as_str() == Some("null") { Bson::Null } else { value };
    let (url, frame) = match avatar {
        Some(mut doc) => (
            doc.remove("avatar").unwrap_or(Bson::Null),
            doc.remove("avatarFrame").unwrap_or(Bson::Null),
        ),
        None => (value, Bson::Null),
    };
    row.insert("avatar_url", normalize(url));
    row.insert("frame_url", normalize(frame));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(player_id: Option<i64>, size: u32, cursor: Option<String>) -> Request {
        Request { player_id, size, cursor }
    }

    #[test]
    fn membership_filter_requires_recent_non_ark_sender_report_in_kingdom_821() {
        let now = WINDOW_MILLIS + 123;
        assert_eq!(
            membership_filter(142543772, now),
            doc! { "$and": [
                exclude_test_reports_filter(),
                { "sender.player_id": 142543772_i64 },
                { "sender.kingdom_id": 821_i64 },
                { "metadata.mail_time": { "$gte": 123000_i64, "$lte": now * 1000 } },
                { "metadata.mail_role": { "$ne": "dungeon" } },
            ] }
        );
    }

    #[test]
    fn battle_and_barbarian_filters_use_internal_kingdom_id() {
        for (feed, player_id) in
            [(Feed::Battles, None), (Feed::Battles, Some(42)), (Feed::Barbarians, Some(42))]
        {
            let filter = report_filter(feed, player_id, None, WINDOW_MILLIS);
            let field = if feed == Feed::Barbarians {
                "body.content.SelfChar.COSId"
            } else {
                "sender.kingdom_id"
            };
            assert_eq!(filter.get_i64(field).unwrap(), 821);
        }
    }

    #[test]
    fn membership_accepts_internal_id_for_kingdom_1821() {
        for kingdom_id in [Bson::Int32(821), Bson::Int64(821)] {
            let report = doc! { "sender": { "kingdom_id": kingdom_id } };
            validate_membership(Some(&report)).unwrap();
        }
    }

    #[test]
    fn membership_rejects_other_kingdoms_and_missing_ids() {
        for report in [
            doc! { "sender": { "kingdom_id": 1821_i64 } },
            doc! { "sender": { "kingdom_id": 822_i64 } },
            doc! { "sender": { "kingdom_id": "821" } },
            doc! { "sender": { "kingdom_id": Bson::Null } },
            doc! { "sender": {} },
            doc! {},
        ] {
            assert!(matches!(validate_membership(Some(&report)), Err(ApiError::Forbidden(_))));
        }
        assert!(matches!(validate_membership(None), Err(ApiError::Forbidden(_))));
    }

    #[test]
    fn validates_size_player_and_unknown_parameters() {
        let now = DateTime::now().timestamp_millis();

        for feed in Feed::ALL {
            for size in [1, 100, 1000] {
                request(Some(42), size, None).validate(feed, now).unwrap();
            }

            for size in [0, 1001, u32::MAX] {
                request(Some(42), size, None).validate(feed, now).unwrap_err();
            }

            for player_id in [0, -1] {
                request(Some(player_id), 100, None).validate(feed, now).unwrap_err();
            }

            assert_eq!(request(None, 100, None).validate(feed, now).is_ok(), feed == Feed::Battles);
        }

        assert_eq!(serde_json::from_str::<Request>("{}").unwrap().size, 100);
        serde_json::from_str::<Request>(r#"{"serverId":1821}"#).unwrap_err();
        serde_json::from_str::<Request>(r#"{"openTime":1}"#).unwrap_err();
    }

    #[tokio::test]
    #[ignore = "requires a local MongoDB server in MONGODB_TEST_URI"]
    async fn raw_feeds_keep_the_response_shape_and_only_export_the_requested_player() {
        let client = mongodb::Client::with_uri_str(std::env::var("MONGODB_TEST_URI").unwrap())
            .await
            .unwrap();
        let db = client.database(&format!("kdmt_raw_{}", ObjectId::new()));
        let result = tokio::spawn(check_raw_feeds(ReportsStore::new(db.clone()))).await;
        db.drop().await.unwrap();
        result.unwrap();
    }

    async fn check_raw_feeds(store: ReportsStore) {
        const PLAYER: i64 = 71_738_515;
        let now = 1_783_700_000_000;
        let req = request(Some(PLAYER), 1, None);
        store.ensure_indexes().await.unwrap();
        store.ensure_kdmt_indexes().await.unwrap();

        // Membership is still established by a full, eligible sender report.
        assert!(matches!(
            fetch_page(&store, Feed::Resources, &req, None, now).await,
            Err(ApiError::Forbidden(_))
        ));
        store
            .battle_collection()
            .insert_one(doc! {
                "sender": { "kingdom_id": KINGDOM_ID, "player_id": PLAYER },
                "metadata": { "mail_time": now * 1000 },
            })
            .await
            .unwrap();

        let mut rss: Document = serde_json::from_str(include_str!(
            "../../../../../../samples/Rss/Persistent.Mail.113164877177212776431.json"
        ))
        .unwrap();
        rss.insert("time", now * 1_000);
        store.rss_collection().insert_one(rss).await.unwrap();
        let page = fetch_page(&store, Feed::Resources, &req, None, now).await.unwrap();
        let row = &page.items[0];
        assert_eq!(row.len(), 2);
        assert_eq!(row["metadata"]["mail_receiver"].as_str(), Some("player_71738515"));
        assert_eq!(row["rss"]["rss_value"].as_f64(), Some(4104.32));

        let event: Document = serde_json::from_str(include_str!(
            "../../../../../../samples/EventMemberLootReport/Persistent.Mail.28722408178369207531.json"
        )).unwrap();
        let mut unknown = event.clone();
        unknown
            .get_document_mut("body")
            .unwrap()
            .get_document_mut("content")
            .unwrap()
            .insert("subTitle", "Unknown");
        let mut second = event.clone();
        second.insert("id", "second");
        store
            .event_member_loot_report_collection()
            .insert_many([unknown, event, second])
            .await
            .unwrap();
        let feed = Feed::KaruakCeremony;
        let page = fetch_page(&store, feed, &req, None, now).await.unwrap();
        assert!(page.has_more);
        assert_eq!(page.items.len(), 1);
        let row = &page.items[0];
        assert_eq!(row.len(), 3);
        let players = row.get_array("participants").unwrap();
        assert_eq!(players.len(), 1);
        assert_eq!(players[0]["player_name"].as_str(), Some("Grigvar x Dimi"));
        assert!(players[0]["avatar_url"].as_str().is_some());
        assert_eq!(players[0]["frame_url"], Bson::Null);
        let after = Cursor::decode(&page.next_cursor, feed, Some(PLAYER), now).unwrap();
        let next = fetch_page(&store, feed, &req, after, now).await.unwrap();
        assert!(!next.has_more);
        assert_eq!(next.items[0]["metadata"]["mail_id"].as_str(), Some("second"));

        let mut raw: Document = serde_json::from_str(include_str!(
            "../../../../../../samples/Battle/Persistent.Mail.33830971176980291131.json"
        ))
        .unwrap();
        raw.insert("time", now * 1_000);
        let mut other = raw.clone();
        other
            .get_document_mut("body")
            .unwrap()
            .get_document_mut("content")
            .unwrap()
            .get_document_mut("SelfChar")
            .unwrap()
            .insert("COSId", KINGDOM_ID);
        let mut test_client = other.clone();
        test_client
            .get_document_mut("body")
            .unwrap()
            .get_document_mut("content")
            .unwrap()
            .get_document_mut("SelfChar")
            .unwrap()
            .insert("AppUid", "10088010-123");
        store.raw_battle_collection().insert_many([raw, other, test_client]).await.unwrap();
        let page = fetch_page(&store, Feed::Barbarians, &req, None, now).await.unwrap();
        assert!(!page.has_more);
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0]["metadata"]["mail_id"].as_str(), Some("33830971176980291131"));
        assert!(page.items[0].contains_key("opponents"));
        assert!(!page.items[0].contains_key("body"));
    }
}
