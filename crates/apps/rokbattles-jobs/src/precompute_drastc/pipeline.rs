use mongodb::bson::{Bson, DateTime, Document, doc};
use rokbattles_api::db::exclude_test_client_filter;

use super::{
    activity::{DAY_US, WEEK_DAYS, WINDOW_DAYS, gaussian_weights},
    confidence::confidence_pipeline,
    model::PairingKey,
};
use crate::{
    combat_lab_pipeline::{conditional_entry, normalize_timestamp_expr},
    combat_lab_season::CombatLabSeason,
    commander_catalog::eligible_battle_match,
};

const MIN_REFERENCE_RANGE_PAIRING_BATTLES: i64 = 5_000;

pub(super) fn build_drastc_pipeline(
    commander_ids: &[i64],
    supported_pairings: &[PairingKey],
    cutoff_mail_time: i64,
    season: CombatLabSeason,
    activity_end: Option<DateTime>,
) -> Vec<Document> {
    let mut pipeline =
        build_pairing_entries_pipeline(commander_ids, cutoff_mail_time, season, activity_end);
    let scores = vec![
        raw_totals_group_stage(activity_end.is_some()),
        reference_eligibility_stage(),
        reference_metric_stage(),
        reference_window_stage(),
        drastc_output_project_stage(),
    ];

    // Score ranges need every eligible pairing. Only confidence is restricted to supported
    // pairings. Both branches reduce to one row per pair before leaving the facet, so its
    // result size is bounded by the commander catalog.
    pipeline.extend([
        doc! { "$facet": { "scores": scores, "confidence": confidence_pipeline(supported_pairings) } },
        doc! { "$project": { "rows": { "$concatArrays": ["$scores", "$confidence"] } } },
        doc! { "$unwind": "$rows" },
        doc! { "$replaceWith": "$rows" },
    ]);
    season.scope_pipeline(pipeline)
}

fn build_pairing_entries_pipeline(
    commander_ids: &[i64],
    cutoff_mail_time: i64,
    season: CombatLabSeason,
    activity_end: Option<DateTime>,
) -> Vec<Document> {
    let sender_condition = distinct_commanders("$sender.commanders");
    let opponent_condition = distinct_commanders("$opponents.commanders");
    let entry = |primary, secondary, player, own, enemy| {
        let mut entry = perspective_entry(primary, secondary, player, own, enemy);
        if activity_end.is_some() {
            entry.insert("mail_time", "$metadata.mail_time");
            entry.insert("age", "$_age");
        }
        entry
    };
    let sender_entry = conditional_entry(
        doc! { "$and": [{ "$not": ["$_swarming"] }, sender_condition] },
        entry(
            "$sender.commanders.primary.id",
            "$sender.commanders.secondary.id",
            "$sender.player_id",
            "opponents.battle_results.sender",
            "opponents.battle_results.opponent",
        ),
    );
    let opponent_entry = conditional_entry(
        opponent_condition,
        entry(
            "$opponents.commanders.primary.id",
            "$opponents.commanders.secondary.id",
            "$opponents.player_id",
            "opponents.battle_results.opponent",
            "opponents.battle_results.sender",
        ),
    );

    // Both sides must be eligible. Reject excluded senders before expanding the report.
    let mut initial_match = exclude_test_client_filter();
    initial_match.extend(doc! {
        "metadata.kvk": true,
        "metadata.mail_time": { "$gte": cutoff_mail_time },
        "opponents.player_id": { "$gt": 0_i64 },
        "sender.commanders.primary.id": { "$in": commander_ids },
        "sender.commanders.secondary.id": { "$in": commander_ids },
        "$expr": { "$not": [rally_or_garrison_expr("$sender")] },
    });

    let mut derived = doc! {
        "_duration": { "$let": {
            "vars": { "ms": battle_duration_expr() },
            "in": { "$cond": [{ "$gt": ["$$ms", 0] }, { "$divide": ["$$ms", 1000.0] }, 1.0] },
        } }
    };
    if let Some(end) = activity_end {
        // Age zero covers the last complete UTC day. Subtract one microsecond
        // so mail exactly at midnight belongs to the day starting there.
        derived.insert(
            "_age",
            doc! { "$floor": { "$divide": [
                { "$subtract": [end.timestamp_millis() * 1_000 - 1, "$metadata.mail_time"] },
                DAY_US,
            ] } },
        );
    }
    vec![
        doc! { "$match": initial_match },
        // A rally or garrison anywhere in the original report makes the sender a
        // swarmer. An ordinary opponent can still contribute its own perspective.
        doc! { "$set": { "_swarming": opponent_rally_or_garrison_expr() } },
        doc! { "$unwind": "$opponents" },
        eligible_battle_match(commander_ids, season),
        doc! { "$match": {
            "opponents.player_id": { "$gt": 0_i64 },
            "$expr": { "$not": [rally_or_garrison_expr("$opponents")] },
        } },
        doc! { "$set": derived },
        doc! {
            "$project": {
                "entries": {
                    "$concatArrays": [
                        sender_entry,
                        opponent_entry,
                    ],
                }
            }
        },
        doc! { "$unwind": "$entries" },
        doc! { "$replaceRoot": { "newRoot": "$entries" } },
    ]
}

/// The report and opponent filters already check catalog membership. Their query
/// `$in` also matches arrays, so require distinct numeric IDs for each perspective.
fn distinct_commanders(path: &str) -> Document {
    let primary = format!("{path}.primary.id");
    let secondary = format!("{path}.secondary.id");
    doc! {
        "$and": [
            { "$isNumber": &primary },
            { "$isNumber": &secondary },
            { "$ne": [primary, secondary] },
        ]
    }
}

fn rally_or_garrison_expr(side: &str) -> Document {
    doc! {
        "$or": [
            { "$eq": [format!("{side}.rally"), true] },
            { "$ne": [{ "$ifNull": [format!("{side}.alliance_building_id"), Bson::Null] }, Bson::Null] },
            { "$ne": [{ "$ifNull": [format!("{side}.structure_id"), Bson::Null] }, Bson::Null] },
        ]
    }
}

fn opponent_rally_or_garrison_expr() -> Document {
    doc! {
        "$gt": [
            { "$size": { "$filter": {
                "input": { "$ifNull": ["$opponents", []] },
                "as": "opponent",
                "cond": rally_or_garrison_expr("$$opponent"),
                "limit": 1,
            } } },
            0,
        ]
    }
}

fn raw_totals_group_stage(include_activity: bool) -> Document {
    let mut group = doc! {
        "_id": {
            "primary_commander_id": "$primary_commander_id",
            "secondary_commander_id": "$secondary_commander_id",
        },
        "total_battles": { "$sum": 1 },
        "kill_points_gained": { "$sum": "$kill_points_gained" },
        "kill_points_lost": { "$sum": "$kill_points_lost" },
        "severely_wounded_inflicted": { "$sum": "$severely_wounded_inflicted" },
        "severely_wounded_taken": { "$sum": "$severely_wounded_taken" },
        "healing_total": { "$sum": "$healing_total" },
        "opponent_dead": { "$sum": "$opponent_dead" },
        "opponent_slightly_wounded": { "$sum": "$opponent_slightly_wounded" },
        "sender_dead": { "$sum": "$sender_dead" },
        "sender_slightly_wounded": { "$sum": "$sender_slightly_wounded" },
        "normalized_duration_seconds_total": { "$sum": "$normalized_duration_seconds" },
        "decisive_battles": { "$sum": "$decisive_battle" },
        "wins": { "$sum": "$win" },
        "positive_trades": { "$sum": "$positive_trade" },
    };
    if include_activity {
        // Keep the existing one-row-per-pair facet bound. Only the weekly scan
        // needs these counters, and no exponentiation runs per observation.
        group.insert("first_mail_time", doc! { "$min": "$mail_time" });
        for (prefix, offset) in [("", 0), ("last_week_", WEEK_DAYS)] {
            let in_window = |start| {
                doc! { "$and": [
                    { "$gte": ["$age", start] },
                    { "$lt": ["$age", start + WINDOW_DAYS] },
                ] }
            };
            group.insert(
                format!("{prefix}weighted"),
                doc! { "$sum": { "$cond": [
                    in_window(offset),
                    { "$arrayElemAt": [gaussian_weights(), { "$subtract": ["$age", offset] }] },
                    0.0,
                ] } },
            );
            group.insert(
                format!("{prefix}prior"),
                doc! { "$sum": { "$cond": [
                    in_window(offset + WINDOW_DAYS), 1_i64, 0_i64,
                ] } },
            );
        }
    }
    doc! { "$group": group }
}

fn reference_eligibility_stage() -> Document {
    doc! {
        "$set": {
            "_reference_eligible": {
                "$gte": ["$total_battles", MIN_REFERENCE_RANGE_PAIRING_BATTLES]
            }
        }
    }
}

fn reference_metric_stage() -> Document {
    doc! {
        "$set": {
            "_reference_damage": {
                "$cond": [
                    "$_reference_eligible",
                    {
                        "$divide": [
                            {
                                "$add": [
                                    "$opponent_dead",
                                    "$severely_wounded_inflicted",
                                    "$opponent_slightly_wounded",
                                ]
                            },
                            { "$max": ["$normalized_duration_seconds_total", 1.0] },
                        ]
                    },
                    Bson::Null,
                ]
            },
            "_reference_sustainability": {
                "$cond": [
                    "$_reference_eligible",
                    {
                        "$divide": [
                            {
                                "$subtract": [
                                    "$healing_total",
                                    {
                                        "$add": [
                                            "$sender_dead",
                                            "$severely_wounded_taken",
                                            "$sender_slightly_wounded",
                                        ]
                                    },
                                ]
                            },
                            { "$max": ["$normalized_duration_seconds_total", 1.0] },
                        ]
                    },
                    Bson::Null,
                ]
            },
            "_reference_consistency": {
                "$cond": [
                    "$_reference_eligible",
                    aggregate_consistency_rate_expr(),
                    Bson::Null,
                ]
            },
            "_reference_trade": {
                "$cond": [
                    "$_reference_eligible",
                    aggregate_trade_ratio_expr(),
                    Bson::Null,
                ]
            },
        }
    }
}

fn reference_window_stage() -> Document {
    let window = doc! { "documents": ["unbounded", "unbounded"] };
    doc! {
        "$setWindowFields": {
            "output": {
                "_reference_samples": {
                    "$sum": { "$cond": ["$_reference_eligible", 1, 0] },
                    "window": window.clone(),
                },
                "_reference_damage_percentiles": {
                    "$percentile": {
                        "input": "$_reference_damage",
                        "p": [0.1, 0.9],
                        "method": "approximate",
                    },
                    "window": window.clone(),
                },
                "_reference_sustainability_percentiles": {
                    "$percentile": {
                        "input": "$_reference_sustainability",
                        "p": [0.1, 0.9],
                        "method": "approximate",
                    },
                    "window": window.clone(),
                },
                "_reference_consistency_percentiles": {
                    "$percentile": {
                        "input": "$_reference_consistency",
                        "p": [0.1, 0.9],
                        "method": "approximate",
                    },
                    "window": window.clone(),
                },
                "_reference_trade_percentiles": {
                    "$percentile": {
                        "input": "$_reference_trade",
                        "p": [0.9],
                        "method": "approximate",
                    },
                    "window": window,
                },
            }
        }
    }
}

fn raw_totals_aggregate_document() -> Document {
    doc! {
        "total_battles": "$total_battles",
        "kill_points_gained": "$kill_points_gained",
        "kill_points_lost": "$kill_points_lost",
        "severely_wounded_inflicted": "$severely_wounded_inflicted",
        "severely_wounded_taken": "$severely_wounded_taken",
        "healing_total": "$healing_total",
        "opponent_dead": "$opponent_dead",
        "opponent_slightly_wounded": "$opponent_slightly_wounded",
        "sender_dead": "$sender_dead",
        "sender_slightly_wounded": "$sender_slightly_wounded",
        "normalized_duration_seconds_total": "$normalized_duration_seconds_total",
        "decisive_battles": "$decisive_battles",
        "wins": "$wins",
        "positive_trades": "$positive_trades",
    }
}

fn drastc_output_project_stage() -> Document {
    doc! {
        "$project": {
            "_id": 0,
            "primary_commander_id": "$_id.primary_commander_id",
            "secondary_commander_id": "$_id.secondary_commander_id",
            "observed": raw_totals_aggregate_document(),
            "first_mail_time": 1,
            "weighted": 1,
            "prior": 1,
            "last_week_weighted": 1,
            "last_week_prior": 1,
            "reference_ranges": {
                "samples": "$_reference_samples",
                "damage": "$_reference_damage_percentiles",
                "sustainability": "$_reference_sustainability_percentiles",
                "consistency": "$_reference_consistency_percentiles",
                "trade": "$_reference_trade_percentiles",
            },
        }
    }
}

fn aggregate_trade_ratio_expr() -> Document {
    doc! {
        "$cond": [
            { "$and": [
                { "$lte": ["$kill_points_gained", 0] },
                { "$lte": ["$kill_points_lost", 0] },
            ] },
            1.0,
            {
                "$cond": [
                    { "$lte": ["$kill_points_lost", 0] },
                    0.0,
                    { "$divide": ["$kill_points_gained", "$kill_points_lost"] },
                ]
            },
        ]
    }
}

fn aggregate_consistency_rate_expr() -> Document {
    let positive_trade_rate = doc! {
        "$divide": ["$positive_trades", "$total_battles"]
    };
    let win_rate = doc! {
        "$divide": ["$wins", "$decisive_battles"]
    };

    doc! {
        "$cond": [
            { "$gt": ["$decisive_battles", 0] },
            { "$divide": [{ "$add": [win_rate, positive_trade_rate.clone()] }, 2.0] },
            positive_trade_rate,
        ]
    }
}

fn perspective_entry(
    primary_expr: &'static str,
    secondary_expr: &'static str,
    player_expr: &str,
    self_results_path: &'static str,
    enemy_results_path: &'static str,
) -> Document {
    let kill_points_gained = numeric_field(self_results_path, "kill_points");
    let kill_points_lost = numeric_field(enemy_results_path, "kill_points");
    let opponent_dead = numeric_field(enemy_results_path, "dead");
    let opponent_severely_wounded = numeric_field(enemy_results_path, "severely_wounded");
    let opponent_slightly_wounded = numeric_field(enemy_results_path, "slightly_wounded");
    let sender_dead = numeric_field(self_results_path, "dead");
    let sender_severely_wounded = numeric_field(self_results_path, "severely_wounded");
    let sender_slightly_wounded = numeric_field(self_results_path, "slightly_wounded");
    let inflicted_lethal =
        doc! { "$add": [opponent_dead.clone(), opponent_severely_wounded.clone()] };
    let received_lethal = doc! { "$add": [sender_dead.clone(), sender_severely_wounded.clone()] };

    doc! {
        "primary_commander_id": primary_expr,
        "secondary_commander_id": secondary_expr,
        "player_id": { "$ifNull": [player_expr, 0_i64] },
        "kill_points_gained": kill_points_gained,
        "kill_points_lost": kill_points_lost,
        "severely_wounded_inflicted": opponent_severely_wounded.clone(),
        "severely_wounded_taken": sender_severely_wounded.clone(),
        "healing_total": numeric_field(self_results_path, "heal"),
        "opponent_dead": opponent_dead,
        "opponent_slightly_wounded": opponent_slightly_wounded,
        "sender_dead": sender_dead,
        "sender_slightly_wounded": sender_slightly_wounded,
        "normalized_duration_seconds": "$_duration",
        "decisive_battle": {
            "$cond": [
                { "$ne": [inflicted_lethal.clone(), received_lethal.clone()] },
                1,
                0,
            ]
        },
        "win": {
            "$cond": [
                { "$gt": [inflicted_lethal, received_lethal] },
                1,
                0,
            ]
        },
        "positive_trade": {
            "$cond": [
                { "$gt": [
                    numeric_field(self_results_path, "kill_points"),
                    numeric_field(enemy_results_path, "kill_points"),
                ] },
                1,
                0,
            ]
        },
    }
}

fn numeric_field(path: &str, field: &str) -> Document {
    doc! { "$ifNull": [format!("${path}.{field}"), 0] }
}

fn battle_duration_expr() -> Document {
    doc! {
        "$max": [
            0,
            {
                "$subtract": [
                    normalize_timestamp_expr({
                        doc! {
                            "$add": [
                                numeric_path("$timeline.start_timestamp"),
                                numeric_path("$opponents.end_tick"),
                            ]
                        }
                    }),
                    normalize_timestamp_expr({
                        doc! {
                            "$add": [
                                numeric_path("$timeline.start_timestamp"),
                                numeric_path("$opponents.start_tick"),
                            ]
                        }
                    }),
                ]
            },
        ]
    }
}

fn numeric_path(path: &'static str) -> Document {
    doc! { "$ifNull": [path, 0] }
}

#[cfg(test)]
mod tests {
    use mongodb::bson::{Bson, doc};

    use super::*;

    #[test]
    fn reference_eligibility_requires_large_open_field_pairings() {
        assert_eq!(
            reference_eligibility_stage(),
            doc! {
                "$set": {
                    "_reference_eligible": {
                        "$gte": ["$total_battles", MIN_REFERENCE_RANGE_PAIRING_BATTLES]
                    }
                }
            }
        );
    }

    #[test]
    fn build_drastc_pipeline_starts_with_indexable_kvk_filter() {
        let cutoff_mail_time = 1_755_000_000_000_000_i64;
        let pipeline =
            build_drastc_pipeline(&[509, 6], &[], cutoff_mail_time, CombatLabSeason::Soc, None);
        let matcher = pipeline
            .first()
            .and_then(|stage| stage.get_document("$match").ok())
            .expect("leading match");

        assert_eq!(matcher.get_bool("metadata.kvk"), Ok(true));
        assert_eq!(matcher.get_document("sender.app_id"), Ok(&doc! { "$ne": 10_088_010_i64 }));
        assert_eq!(
            matcher
                .get_document("opponents.player_id")
                .and_then(|player_id| player_id.get_i64("$gt")),
            Ok(0)
        );
        assert_eq!(
            matcher
                .get_document("metadata.mail_time")
                .and_then(|mail_time| mail_time.get_i64("$gte")),
            Ok(cutoff_mail_time)
        );
        assert!(!matcher.contains_key("opponents"));
        assert!(matcher.contains_key("sender.commanders.primary.id"));
        assert!(matcher.contains_key("sender.commanders.secondary.id"));
    }

    #[test]
    fn open_field_entries_feed_both_scores_and_governor_counts() {
        let pipeline = build_drastc_pipeline(&[509, 6], &[], 100, CombatLabSeason::Soc, None);
        let facet = pipeline.iter().find_map(|s| s.get_document("$facet").ok()).expect("facet");
        let scores = facet.get_array("scores").expect("score stages");
        let confidence = facet.get_array("confidence").expect("confidence stages");
        assert!(scores[0].as_document().expect("all pairs").contains_key("$group"));
        assert!(confidence[0].as_document().expect("supported pairs").contains_key("$match"));
        assert_eq!(
            confidence[1]
                .as_document()
                .expect("group")
                .get_document("$group")
                .expect("governors")
                .get_document("_id")
                .expect("key")
                .get_str("player_id"),
            Ok("$player_id")
        );
        assert_eq!(pipeline.last(), Some(&doc! { "$replaceWith": "$rows" }));
    }

    #[test]
    fn reference_window_computes_all_four_open_field_percentile_ranges() {
        let window = reference_window_stage();
        let output = window
            .get_document("$setWindowFields")
            .and_then(|window| window.get_document("output"))
            .expect("window output");

        for field in [
            "_reference_damage_percentiles",
            "_reference_sustainability_percentiles",
            "_reference_consistency_percentiles",
            "_reference_trade_percentiles",
        ] {
            output.get_document(field).expect("operation should succeed");
        }
        let project = drastc_output_project_stage();
        project
            .get_document("$project")
            .and_then(|project| project.get_document("observed"))
            .expect("operation should succeed");
    }

    #[test]
    fn rally_and_both_kinds_of_garrison_disqualify_open_field_fights() {
        assert_eq!(
            rally_or_garrison_expr("$$opponent"),
            doc! {
                "$or": [
                    { "$eq": ["$$opponent.rally", true] },
                    { "$ne": [{ "$ifNull": ["$$opponent.alliance_building_id", Bson::Null] }, Bson::Null] },
                    { "$ne": [{ "$ifNull": ["$$opponent.structure_id", Bson::Null] }, Bson::Null] },
                ]
            }
        );
    }

    #[test]
    fn presoc_aggregation_filters_sender_season_before_extracting_pairings() {
        let pipeline = build_drastc_pipeline(&[3, 6], &[], 100, CombatLabSeason::PreSoc, None);
        assert_eq!(
            pipeline[0],
            doc! {
                "$match": { "sender.server_season": { "$in": [
                    "1", "2",
                    mongodb::bson::Regex { pattern: r"^1\..*$".into(), options: String::new() },
                    mongodb::bson::Regex { pattern: r"^2\..*$".into(), options: String::new() },
                ] } }
            }
        );
        assert_eq!(
            pipeline[1].get_document("$match").expect("report match").get_bool("metadata.kvk"),
            Ok(true)
        );
        assert!(format!("{pipeline:?}").contains("$setWindowFields"));
    }

    #[test]
    fn excludes_ineligible_commanders_on_both_sides_before_projecting_fights() {
        use crate::commander_catalog::{combat_lab_commander_ids, eligible_battle_match};
        for season in [CombatLabSeason::Soc, CombatLabSeason::PreSoc] {
            let ids = combat_lab_commander_ids(season).expect("eligible commanders");
            let pipeline = build_drastc_pipeline(&ids, &[], 100, season, None);
            let unwind = pipeline
                .iter()
                .position(|stage| stage.get_str("$unwind") == Ok("$opponents"))
                .expect("unwind opponents");
            assert_eq!(pipeline[unwind + 1], eligible_battle_match(&ids, season));
        }
    }
}
