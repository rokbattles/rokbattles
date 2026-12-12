use mongodb::bson::{Document, doc};
use rokbattles_bson::{nested_array, nested_bool, nested_document, nested_i64};

use super::{
    query::DuelBattle2Request,
    types::{
        DuelBattle2Entry, DuelBattle2ListItem, DuelBattle2Participant, DuelBattle2RowWithCursor,
    },
};
use crate::routes::reports::{
    FETCH_LIMIT,
    common::{map_context::BattleMapContext, query::CommanderPair},
};

fn matches_march(side: &str, pair: CommanderPair) -> Document {
    let mut slots = Vec::new();
    if let Some(id) = pair.primary {
        slots.push(doc! { "$eq": [format!("${side}.primary_commander.id"), id] });
    }
    if let Some(id) = pair.secondary {
        slots.push(doc! { "$eq": [format!("${side}.secondary_commander.id"), id] });
    }
    doc! { "$and": slots }
}

fn matches_round(request: &DuelBattle2Request) -> Option<Document> {
    let mut conditions = Vec::new();
    if let Some(id) = request.player_id {
        conditions.push(doc! { "$or": [
            { "$eq": ["$sender.player_id", id] },
            { "$eq": ["$opponent.player_id", id] },
        ] });
    }
    if let Some(pair) = request.commanders {
        conditions
            .push(doc! { "$or": [matches_march("sender", pair), matches_march("opponent", pair)] });
    }
    (!conditions.is_empty()).then(|| doc! { "$and": conditions })
}

fn participant(side: &str) -> Document {
    doc! {
        "primary_commander_id": format!("${side}.primary_commander.id"),
        "primary_commander_awakened": format!("${side}.primary_commander.awakened"),
        "secondary_commander_id": format!("${side}.secondary_commander.id"),
        "secondary_commander_awakened": format!("${side}.secondary_commander.awakened"),
    }
}

pub(super) fn build_duelbattle2_list_pipeline(request: &DuelBattle2Request) -> Vec<Document> {
    let mut rounds = doc! { "metadata.mail_time": { "$type": "number" } };
    if let Some(receiver) = &request.receiver {
        rounds.insert("metadata.mail_receiver", receiver);
    }
    let mut candidates = rounds.clone();
    candidates.insert("sender.duel.team_id", doc! { "$type": "number" });

    // The team/time indexes cover the unfiltered list. Page by the latest
    // round of the whole duel, even when an earlier round matched the filters.
    let mut duel = doc! {
        "_id": "$sender.duel.team_id",
        "latest_mail_time": { "$max": "$metadata.mail_time" },
    };
    let mut eligible = Document::new();
    let mut fields = doc! {
        "_id": 0,
        "metadata.mail_time": 1,
        "metadata.server_id": 1,
        "sender": participant("sender"),
        "opponent": participant("opponent"),
        "win": "$battle_results.sender.win",
        "sender_kill_points": "$battle_results.sender.kill_points",
        "opponent_kill_points": "$battle_results.opponent.kill_points",
        "severely_wounded": "$battle_results.opponent.severely_wounded",
        "dead": "$battle_results.opponent.dead",
    };
    if let Some(condition) = matches_round(request) {
        duel.insert("matched", doc! { "$max": &condition });
        eligible.insert("matched", true);
        fields.insert("matched", condition);
    }
    if let Some(before) = request.before_cursor {
        eligible.insert("latest_mail_time", doc! { "$gt": before });
    } else if let Some(after) = request.after_cursor {
        eligible.insert("latest_mail_time", doc! { "$lt": after });
    }

    // Only load rounds for the visible duels and the one pagination probe.
    // The same recipient scope must hold on both sides of the lookup.
    vec![
        doc! { "$match": candidates },
        doc! { "$group": duel },
        doc! { "$match": eligible },
        doc! { "$sort": { "latest_mail_time": request.sort_direction() } },
        doc! { "$limit": FETCH_LIMIT },
        doc! {
            "$lookup": {
                "from": "mails_duelbattle2",
                "localField": "_id",
                "foreignField": "sender.duel.team_id",
                "pipeline": [
                    { "$match": rounds },
                    { "$sort": { "metadata.mail_time": 1 } },
                    { "$project": fields },
                ],
                "as": "rounds",
            }
        },
    ]
}

pub(super) fn map_duelbattle2_list_document(
    document: &Document,
) -> Option<DuelBattle2RowWithCursor> {
    let duel_id = nested_i64(document, &["_id"])?;
    let latest_mail_time = nested_i64(document, &["latest_mail_time"])?;
    let rounds = nested_array(document, &["rounds"])?;
    let first = rounds.first()?.as_document()?;
    let first_mail_time = nested_i64(first, &["metadata", "mail_time"])?;

    // Show the earliest matching encounter but preserve the full duel summary.
    let mut display = None;
    let mut win_streak = 0;
    let mut kill_count = 0;
    let mut sender_kill_points = 0;
    let mut opponent_kill_points = 0;
    for round in rounds {
        let round = round.as_document()?;
        if display.is_none() && nested_bool(round, &["matched"]).unwrap_or(true) {
            display = Some(round);
        }
        win_streak += i64::from(nested_bool(round, &["win"]).unwrap_or(false));
        kill_count += nested_i64(round, &["severely_wounded"]).unwrap_or(0)
            + nested_i64(round, &["dead"]).unwrap_or(0);
        sender_kill_points += nested_i64(round, &["sender_kill_points"]).unwrap_or(0);
        opponent_kill_points += nested_i64(round, &["opponent_kill_points"]).unwrap_or(0);
    }
    let display = display?;
    Some(DuelBattle2RowWithCursor {
        latest_mail_time,
        map_context: BattleMapContext::from_server_id(
            nested_i64(first, &["metadata", "server_id"]),
            first_mail_time,
        ),
        item: DuelBattle2ListItem {
            duel_id,
            battles: rounds.len() as i64,
            kvk_mapcode: "Unknown".into(),
            kvk_banner: None,
            win_streak,
            mail_time: first_mail_time,
            kill_count,
            trade_percent: compute_trade_percent(sender_kill_points, opponent_kill_points),
            entry: DuelBattle2Entry {
                sender: map_participant(display, "sender"),
                opponent: map_participant(display, "opponent"),
            },
        },
    })
}

fn map_participant(document: &Document, key: &str) -> DuelBattle2Participant {
    let source = nested_document(document, &[key]);

    DuelBattle2Participant {
        primary_commander_id: source
            .and_then(|value| nested_i64(value, &["primary_commander_id"]))
            .unwrap_or(0),
        primary_commander_awakened: source
            .and_then(|value| nested_bool(value, &["primary_commander_awakened"])),
        secondary_commander_id: source
            .and_then(|value| nested_i64(value, &["secondary_commander_id"]))
            .unwrap_or(0),
        secondary_commander_awakened: source
            .and_then(|value| nested_bool(value, &["secondary_commander_awakened"])),
    }
}

fn compute_trade_percent(sender_kill_points: i64, opponent_kill_points: i64) -> i64 {
    if sender_kill_points == opponent_kill_points {
        return 100;
    }

    if opponent_kill_points <= 0 {
        return 0;
    }

    ((sender_kill_points as f64 / opponent_kill_points as f64) * 100.0).round() as i64
}

#[cfg(test)]
mod tests {
    use super::compute_trade_percent;

    #[test]
    fn computes_trade_percent() {
        assert_eq!(compute_trade_percent(250, 250), 100);
        assert_eq!(compute_trade_percent(500, 250), 200);
        assert_eq!(compute_trade_percent(500, 0), 0);
    }

    fn arena_document(server_id: Option<i64>) -> mongodb::bson::Document {
        mongodb::bson::doc! {
            "_id": 42,
            "latest_mail_time": 1_789_929_300_000_000_i64,
            "rounds": [
                {
                    "metadata": { "mail_time": 1_789_929_193_000_000_i64, "server_id": server_id },
                    "win": true, "dead": 12_000, "sender_kill_points": 400,
                    "opponent": { "primary_commander_id": 100 },
                },
                {
                    "metadata": { "mail_time": 1_789_929_250_000_000_i64, "server_id": 999 },
                    "win": false, "severely_wounded": 345, "opponent_kill_points": 250,
                    "opponent": { "primary_commander_id": 103, "secondary_commander_id":539 },
                },
                {
                    "metadata": { "mail_time": 1_789_929_300_000_000_i64 },
                    "win": true, "sender_kill_points": 100,
                    "opponent": { "primary_commander_id": 500 },
                },
            ],
        }
    }

    #[test]
    fn arena_uses_first_report_server_and_time_without_a_kvk_flag() {
        use mongodb::bson::doc;
        let row = super::map_duelbattle2_list_document(&arena_document(Some(16053)))
            .expect("valid arena row");
        let snapshots = [
            doc! {
                "Id": 16053, "Order": 13249, "Mode": 16,
                "OpenTime": 1_789_000_000_000_i64, "CloseTime": 1_789_929_250_000_i64,
                "MapName": "LostLand_Map_4_2_v2",
            },
            doc! {
                "Id": 16053, "Order": 13300, "Mode": 16,
                "OpenTime": 1_789_929_250_000_i64, "CloseTime": 1_790_000_000_000_i64,
                "MapName": "LostLand_Map_20_v2",
            },
        ];
        assert_eq!(
            row.map_context.resolve(&snapshots),
            (
                "#C13249".into(),
                Some("https://cdn.rokbattles.com/game/sprites/img_ServerBanner5.png".into())
            )
        );
    }

    #[test]
    fn arena_missing_invalid_or_unmatched_server_stays_unknown() {
        for server_id in [None, Some(0), Some(-1), Some(16053)] {
            let row = super::map_duelbattle2_list_document(&arena_document(server_id))
                .expect("missing context must not discard a duel");
            assert_eq!(row.map_context.resolve(&[]), ("Unknown".into(), None));
        }
    }

    #[test]
    fn arena_response_preserves_totals_and_timestamps_without_exposing_lookup_fields() {
        let row = super::map_duelbattle2_list_document(&arena_document(Some(16053)))
            .expect("valid arena row");
        assert_eq!(row.latest_mail_time, 1_789_929_300_000_000);
        let value = serde_json::to_value(row.item).expect("serializable row");
        assert_eq!(value["battles"], 3);
        assert_eq!(value["winStreak"], 2);
        assert_eq!(value["killCount"], 12345);
        assert_eq!(value["tradePercent"], 200);
        assert_eq!(value["mailTime"], 1_789_929_193_000_000_i64);
        assert_eq!(value["kvkMapcode"], "Unknown");
        assert!(value["kvkBanner"].is_null());
        assert_eq!(value["entry"]["opponent"]["primaryCommanderId"], 100);
        for private in ["serverId", "metadata", "mapContext", "rounds", "matched"] {
            assert!(value.get(private).is_none(), "leaked {private}");
        }
    }

    #[test]
    fn shows_the_first_matching_round_but_counts_every_round_including_losses() {
        let mut duel = arena_document(Some(16053));
        for (round, matched) in
            duel.get_array_mut("rounds").unwrap().iter_mut().zip([false, true, true])
        {
            round.as_document_mut().unwrap().insert("matched", matched);
        }
        let row = super::map_duelbattle2_list_document(&duel).unwrap();
        assert_eq!(row.item.entry.opponent.primary_commander_id, 103);
        assert_eq!(row.item.entry.opponent.secondary_commander_id, 539);
        assert_eq!(row.item.battles, 3);
        assert_eq!(row.item.win_streak, 2);
        assert_eq!(row.item.kill_count, 12_345);
        assert_eq!(row.item.trade_percent, 200);
        assert_eq!(row.item.mail_time, 1_789_929_193_000_000);
        assert_eq!(row.latest_mail_time, 1_789_929_300_000_000);
    }

    #[test]
    fn personal_duels_scope_both_candidates_and_displayed_rounds_to_the_receiver() {
        for receiver in [Some("player_123"), None] {
            let request = super::DuelBattle2Request {
                receiver: receiver.map(str::to_owned),
                ..Default::default()
            };
            let pipeline = super::build_duelbattle2_list_pipeline(&request);
            let candidates = pipeline[0].get_document("$match").unwrap();
            assert_eq!(candidates.get_str("metadata.mail_receiver").ok(), receiver);
            let lookup = pipeline.last().unwrap().get_document("$lookup").unwrap();
            let rounds = lookup.get_array("pipeline").unwrap()[0]
                .as_document()
                .unwrap()
                .get_document("$match")
                .unwrap();
            assert_eq!(rounds.get_str("metadata.mail_receiver").ok(), receiver);
        }
    }

    #[test]
    fn matches_both_commanders_on_one_march_and_governor_in_the_same_round() {
        use mongodb::bson::doc;

        let request = super::DuelBattle2Request {
            player_id: Some(123),
            commanders: Some(super::CommanderPair { primary: Some(103), secondary: Some(539) }),
            ..Default::default()
        };
        assert_eq!(
            super::matches_round(&request),
            Some(doc! { "$and": [
                { "$or": [
                    { "$eq": ["$sender.player_id", 123_i64] },
                    { "$eq": ["$opponent.player_id", 123_i64] },
                ] },
                { "$or": [
                    { "$and": [
                        { "$eq": ["$sender.primary_commander.id", 103_i64] },
                        { "$eq": ["$sender.secondary_commander.id", 539_i64] },
                    ] },
                    { "$and": [
                        { "$eq": ["$opponent.primary_commander.id", 103_i64] },
                        { "$eq": ["$opponent.secondary_commander.id", 539_i64] },
                    ] },
                ] },
            ] })
        );
    }

    #[test]
    fn filters_before_paging_by_the_latest_round_of_each_duel() {
        use mongodb::bson::doc;
        let request = super::DuelBattle2Request {
            after_cursor: Some(100),
            commanders: Some(super::CommanderPair { primary: None, secondary: Some(539) }),
            ..Default::default()
        };
        let pipeline = super::build_duelbattle2_list_pipeline(&request);
        let group = pipeline[1].get_document("$group").unwrap();
        assert_eq!(
            group.get_document("latest_mail_time").unwrap(),
            &doc! {"$max":"$metadata.mail_time"}
        );
        assert_eq!(
            group.get_document("matched").unwrap(),
            &doc! {"$max": super::matches_round(&request).unwrap()}
        );
        assert_eq!(
            pipeline[2],
            doc! {"$match":{"matched":true,"latest_mail_time":{"$lt":100_i64}}}
        );
        assert_eq!(pipeline[4], doc! {"$limit":26_i64});
        assert!(pipeline[5].contains_key("$lookup"));
    }
}
