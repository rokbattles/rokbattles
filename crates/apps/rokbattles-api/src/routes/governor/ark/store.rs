use mongodb::{
    bson::{Document, doc},
    options::FindOptions,
};

use super::{
    MATCH_DELTA_MILLIS,
    mapper::{build_secondary_window, extract_mail_times},
};
use crate::{
    db::ReportsStore, error::ApiError, routes::governor::store_utils::fetch_collection_documents,
};

pub(super) async fn fetch_ark_battle_results_mails(
    store: &ReportsStore,
    mail_receiver: &str,
    limit: i64,
) -> Result<Vec<Document>, ApiError> {
    let mut filter = ark_battle_results_filter(mail_receiver);
    // Only history starts at 2025-01-01 00:00 UTC. Older match links still work.
    filter.insert("time", doc! { "$gte": 1_735_689_600_000_000_i64 });

    let options = FindOptions::builder()
        .sort(doc! { "time": -1 })
        .limit(limit)
        .projection(doc! {
            "_id": 0,
            "id": 1,
            "time": 1,
            "body.kvs.isWin": 1,
            "body.kvs.BattleType": 1,
            "body.kvs.myAsId": 1,
            "body.kvs.asInfos": 1,
        })
        .build();
    fetch_collection_documents(store.alliance_collection(), filter, options).await
}

pub(super) async fn fetch_ark_battle_results_mail_by_id(
    store: &ReportsStore,
    mail_receiver: &str,
    mail_id: &str,
) -> Result<Option<Document>, ApiError> {
    let mut filter = ark_battle_results_filter(mail_receiver);
    filter.insert("id", mail_id);
    store
        .alliance_collection()
        .find_one(filter)
        .projection(doc! { "_id": 0, "id": 1, "time": 1, "body.kvs": 1 })
        .await
        .map_err(|error| ApiError::internal(error.to_string()))
}

fn ark_battle_results_filter(mail_receiver: &str) -> Document {
    // Type 14 is shared with other events. Type 60 is specific to Ark.
    doc! {
        "receiver": mail_receiver,
        "$or": [
            { "body.type": { "$in": [60, "60"] } },
            {
                "body.type": { "$in": [14, "14"] },
                "body.param": { "$in": [1, "1"] },
                "body.kvs.BattleType": { "$in": [
                    "Egype", "Egypt", "EgyptLeague", "SilverEgypt", "diy_egypt",
                    "Practice", "InvitePractice", "InviteMatch",
                ] },
            },
        ],
    }
}

pub(super) enum ArkView {
    History,
    Detail,
}

pub(super) async fn fetch_ark_individual_results_mails(
    store: &ReportsStore,
    mail_receiver: &str,
    battle_results: &[Document],
    view: ArkView,
) -> Result<Vec<Document>, ApiError> {
    let Some(window) =
        build_secondary_window(&extract_mail_times(battle_results), MATCH_DELTA_MILLIS)
    else {
        return Ok(Vec::new());
    };

    let filter = doc! {
        "receiver": mail_receiver,
        "time": {
            "$gte": window.start_millis.saturating_mul(1_000),
            "$lt": window.end_millis.saturating_mul(1_000),
        },
        "$or": [
            { "body.type": { "$in": [62, "62"] } },
            { "body.type": { "$in": [15, "15"] }, "body.param": { "$in": [1, "1"] } },
        ],
    };
    // History only needs the personal score. Keep commander stats out of the list query.
    let mut projection = doc! { "_id": 0, "id": 1, "time": 1 };
    match view {
        ArkView::History => {
            projection.insert("body.kvs.TotalScoreRank.Info.Score", 1);
            projection.insert("body.kvs.FightReport.TotalScore", 1);
        }
        ArkView::Detail => {
            projection.insert("body.kvs.TotalScoreRank", 1);
            projection.insert("body.kvs.FightReport", 1);
        }
    }
    let options = FindOptions::builder().projection(projection).build();
    fetch_collection_documents(store.alliance_collection(), filter, options).await
}

#[cfg(test)]
mod tests {
    use mongodb::{Client, bson::oid::ObjectId};

    use super::*;
    use crate::routes::governor::ark::{
        mapper::{map_match_detail, map_match_record},
        matcher::match_ark_mails,
        types::ArkLeague,
    };

    #[tokio::test]
    #[ignore = "requires a local MongoDB server in MONGODB_TEST_URI"]
    async fn raw_alliance_results_are_scoped_by_receiver_subtype_and_time() {
        let uri = std::env::var("MONGODB_TEST_URI").expect("set MONGODB_TEST_URI");
        let client = Client::with_uri_str(uri).await.unwrap();
        let db = client.database(&format!("ark_test_{}", ObjectId::new()));
        let store = ReportsStore::new(db.clone());
        store.ensure_indexes().await.unwrap();

        let team: Document = serde_json::from_str(include_str!(
            "../../../../../../../samples/Alliance/Persistent.Mail.47482462178023613231.json"
        ))
        .unwrap();
        let personal: Document = serde_json::from_str(include_str!(
            "../../../../../../../samples/Alliance/Persistent.Mail.47482460178023613231.json"
        ))
        .unwrap();
        let receiver = "player_71738515";
        let cutoff = 1_735_689_600_000_000_i64;
        let mail = |id: &str, time: i64, body: Document| {
            doc! { "receiver": receiver, "id": id, "time": time, "body": body }
        };
        let mut other_team = team.clone();
        other_team.insert("receiver", "player_42");
        let mut other_personal = personal.clone();
        other_personal.insert("receiver", "player_42");
        db.collection::<Document>("v2_mail_Alliance")
            .insert_many([
                team,
                personal,
                other_team,
                other_personal,
                mail(
                    "old",
                    cutoff - 1,
                    doc! {
                        "type": "14", "param": "1", "kvs": { "BattleType": "Egype" }
                    },
                ),
                mail("current", cutoff, doc! { "type": "60" }),
                mail("info", cutoff, doc! { "type": 61 }),
                mail(
                    "event",
                    cutoff,
                    doc! { "type": 14, "param": 1, "kvs": { "BattleType": "Other" } },
                ),
                mail(
                    "other-param",
                    cutoff,
                    doc! { "type": 14, "param": 2, "kvs": { "BattleType": "Egypt" } },
                ),
                mail("no-param", cutoff, doc! { "type": 15 }),
                mail("first", cutoff - 60_000_000, doc! { "type": "15", "param": "1" }),
                mail("last", cutoff + 60_000_999, doc! { "type": "62" }),
                mail("early", cutoff - 60_000_001, doc! { "type": 62 }),
                mail("late", cutoff + 60_001_000, doc! { "type": 62 }),
            ])
            .await
            .unwrap();

        let history = fetch_ark_battle_results_mails(&store, receiver, 100).await.unwrap();
        let ids = |mails: &[Document]| {
            mails.iter().map(|mail| mail.get_str("id").unwrap().to_owned()).collect::<Vec<_>>()
        };
        assert_eq!(ids(&history), ["47482462178023613231", "current"]);
        let edges =
            fetch_ark_individual_results_mails(&store, receiver, &history[1..], ArkView::History)
                .await
                .unwrap();
        let mut edges = ids(&edges);
        edges.sort();
        assert_eq!(edges, ["first", "last"]);

        let by_id = |id| fetch_ark_battle_results_mail_by_id(&store, receiver, id);
        assert!(by_id("old").await.unwrap().is_some());
        assert!(by_id("info").await.unwrap().is_none());
        assert!(
            fetch_ark_battle_results_mail_by_id(&store, "player_42", "old")
                .await
                .unwrap()
                .is_none()
        );
        let details = vec![by_id("47482462178023613231").await.unwrap().unwrap()];
        let results =
            fetch_ark_individual_results_mails(&store, receiver, &history[..1], ArkView::History)
                .await
                .unwrap();
        let detailed_results =
            fetch_ark_individual_results_mails(&store, receiver, &details, ArkView::Detail)
                .await
                .unwrap();
        db.drop().await.unwrap();
        assert_eq!(ids(&results), ["47482460178023613231"]);
        assert_eq!(ids(&detailed_results), ids(&results));

        let matches = match_ark_mails(history, results, MATCH_DELTA_MILLIS);
        let summary = map_match_record(&matches[0], 0);
        assert_eq!(summary.league, ArkLeague::Osiris);
        assert_eq!(summary.personal_score, Some(95120));
        assert_eq!(summary.winner_alliance_id, Some(4805441));
        let matches = match_ark_mails(details, detailed_results, MATCH_DELTA_MILLIS);
        let detail = map_match_detail(&matches[0], 0);
        assert_eq!(detail.overview.rank, Some(11));
        assert_eq!(detail.participants.len(), 45);
        assert_eq!(detail.highlights[2].player_value, Some(2046.82));
        assert_eq!(detail.pairings[0].primary_commander_id, Some(509));
    }
}
