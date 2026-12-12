use mongodb::bson::{Bson, Document, doc};
use rokbattles_api::db::exclude_test_client_filter;

use crate::{
    combat_lab_pipeline::{commander_condition, conditional_entry, normalize_timestamp_expr},
    combat_lab_season::CombatLabSeason,
    commander_catalog::eligible_battle_match,
};

const DAY_MS: i64 = 24 * 60 * 60 * 1_000;
const PERFORMANCE_CHUNK_MS: i64 = 32 * DAY_MS;
const LOADOUT_CHUNK_MS: i64 = 126 * DAY_MS;
const WEEK_MS: i64 = 7 * DAY_MS;

pub(super) fn performance_pipeline(
    commander_ids: &[i64],
    start_ms: i64,
    end_ms: i64,
    season: CombatLabSeason,
) -> Vec<Document> {
    let mut pipeline =
        pairing_entries_pipeline(commander_ids, start_ms, end_ms, EntryShape::Performance, season);
    pipeline.extend([
        performance_date_stage(),
        doc! {
            "$group": {
                "_id": { "p": "$p", "s": "$s", "m": "$m", "d": "$d", "c": "$c" },
                "b": { "$sum": 1_i64 },
                "kg": { "$sum": "$kg" },
                "kl": { "$sum": "$kl" },
                "si": { "$sum": "$si" },
                "st": { "$sum": "$st" },
                "du": { "$sum": "$du" },
                "rd": { "$sum": { "$cond": [{ "$gt": ["$du", 0_i64] }, "$du", 1_000_i64] } },
                "da": { "$sum": "$da" },
                "h": { "$sum": "$h" },
            }
        },
        doc! { "$set": { "row": performance_row("$_id.c") } },
        // Sum the small set of scenarios for each day instead of doubling every fight.
        doc! {
            "$group": {
                "_id": { "p": "$_id.p", "s": "$_id.s", "m": "$_id.m", "d": "$_id.d" },
                "b": { "$sum": "$b" },
                "kg": { "$sum": "$kg" },
                "kl": { "$sum": "$kl" },
                "si": { "$sum": "$si" },
                "st": { "$sum": "$st" },
                "du": { "$sum": "$du" },
                "rd": { "$sum": "$rd" },
                "da": { "$sum": "$da" },
                "h": { "$sum": "$h" },
                "scenarios": { "$push": "$row" },
            }
        },
        doc! {
            "$project": {
                "v": { "$concatArrays": ["$scenarios", [performance_row(0_i64)]] },
            }
        },
        doc! {
            "$group": {
                "_id": { "p": "$_id.p", "s": "$_id.s", "m": "$_id.m" },
                "v": { "$concatArrays": "$v" },
            }
        },
        doc! { "$project": { "_id": 0, "p": "$_id.p", "s": "$_id.s", "m": "$_id.m", "v": 1 } },
    ]);
    season.scope_pipeline(pipeline)
}

fn performance_row(scenario: impl Into<Bson>) -> Bson {
    Bson::Array(vec![
        "$_id.d".into(),
        scenario.into(),
        "$b".into(),
        "$kg".into(),
        "$kl".into(),
        "$si".into(),
        "$st".into(),
        "$du".into(),
        "$rd".into(),
        "$da".into(),
        "$h".into(),
    ])
}

pub(super) fn loadout_pipeline(
    commander_ids: &[i64],
    start_ms: i64,
    end_ms: i64,
    daily_cutoff_ms: i64,
    season: CombatLabSeason,
) -> Vec<Document> {
    let mut pipeline =
        pairing_entries_pipeline(commander_ids, start_ms, end_ms, EntryShape::Loadout, season);
    pipeline.extend([
        doc! { "$match": { "u": { "$gt": 0_i64 } } },
        loadout_scenario_and_date_stage(daily_cutoff_ms),
        doc! { "$unwind": "$c" },
        doc! {
            "$group": {
                "_id": { "p": "$p", "s": "$s", "m": "$m", "d": "$d", "c": "$c", "u": "$u" },
                "x": {
                    "$top": {
                        "sortBy": { "t": -1 },
                        "output": {
                            "f": "$f", "e": "$e", "a": "$a",
                            "ps": "$ps", "pe": "$pe", "ss": "$ss", "se": "$se",
                        },
                    }
                },
            }
        },
        doc! {
            "$project": {
                "_id": 0, "p": "$_id.p", "s": "$_id.s", "m": "$_id.m",
                "d": "$_id.d", "c": "$_id.c",
                "v": [
                    "$_id.d", "$_id.c", "$_id.u", "$x.f", "$x.e", "$x.a",
                    skill_build_expr("$x.ps"), "$x.pe", skill_build_expr("$x.ss"), "$x.se",
                ],
            }
        },
        doc! {
            "$group": {
                "_id": { "p": "$p", "s": "$s", "m": "$m", "d": "$d", "c": "$c" },
                "v": { "$push": "$v" },
            }
        },
        doc! {
            "$project": {
                "_id": 0, "p": "$_id.p", "s": "$_id.s", "m": "$_id.m",
                "d": "$_id.d", "c": "$_id.c", "v": 1,
            }
        },
    ]);
    season.scope_pipeline(pipeline)
}

#[derive(Clone, Copy)]
enum EntryShape {
    Performance,
    Loadout,
}

fn pairing_entries_pipeline(
    commander_ids: &[i64],
    start_ms: i64,
    end_ms: i64,
    shape: EntryShape,
    season: CombatLabSeason,
) -> Vec<Document> {
    let ids = commander_ids.iter().copied().map(Bson::Int64).collect::<Vec<_>>();
    let sender_condition = commander_condition(
        "$sender.commanders.primary.id",
        "$sender.commanders.secondary.id",
        &ids,
    );
    let opponent_condition = commander_condition(
        "$opponents.commanders.primary.id",
        "$opponents.commanders.secondary.id",
        &ids,
    );
    let sender = conditional_entry(
        sender_condition,
        perspective_entry(
            "$sender.commanders.primary.id",
            "$sender.commanders.secondary.id",
            "$sender.player_id",
            "$sender.commanders.primary",
            "$sender.commanders.secondary",
            "$_senderScenario",
            "opponents.battle_results.sender",
            "opponents.battle_results.opponent",
            shape,
        ),
    );
    let opponent = conditional_entry(
        opponent_condition,
        perspective_entry(
            "$opponents.commanders.primary.id",
            "$opponents.commanders.secondary.id",
            "$opponents.player_id",
            "$opponents.commanders.primary",
            "$opponents.commanders.secondary",
            opponent_scenario_expr(),
            "opponents.battle_results.opponent",
            "opponents.battle_results.sender",
            shape,
        ),
    );

    let mut initial_match = exclude_test_client_filter();
    initial_match.extend(doc! {
        "metadata.kvk": true,
        "metadata.mail_time": {
            "$gte": start_ms.saturating_mul(1_000),
            "$lt": end_ms.saturating_mul(1_000),
        },
        "opponents.player_id": { "$gt": 0_i64 },
        "$or": [
            {
                "sender.commanders.primary.id": { "$in": ids.clone() },
                "sender.commanders.secondary.id": { "$in": ids.clone() },
            },
            {
                "opponents": {
                    "$elemMatch": {
                        "player_id": { "$gt": 0_i64 },
                        "commanders.primary.id": { "$in": ids.clone() },
                        "commanders.secondary.id": { "$in": ids },
                    }
                }
            },
        ],
    });

    let mut stages = vec![
        doc! { "$match": initial_match },
        doc! { "$set": { "_senderScenario": sender_scenario_expr() } },
        doc! { "$unwind": "$opponents" },
        eligible_battle_match(commander_ids, season),
        doc! { "$match": { "opponents.player_id": { "$gt": 0_i64 } } },
    ];
    if matches!(shape, EntryShape::Performance) {
        // Both perspectives of the same fight use the same duration.
        stages.push(doc! { "$set": { "_duration": battle_duration_expr() } });
    }
    stages.extend([
        doc! { "$project": { "x": { "$concatArrays": [sender, opponent] } } },
        doc! { "$unwind": "$x" },
        doc! { "$replaceRoot": { "newRoot": "$x" } },
        doc! { "$match": { "t": { "$gte": start_ms, "$lt": end_ms } } },
    ]);
    stages
}

fn performance_date_stage() -> Document {
    doc! {
        "$set": {
            "d": { "$subtract": ["$t", { "$mod": ["$t", DAY_MS] }] },
            "m": { "$subtract": ["$t", { "$mod": ["$t", PERFORMANCE_CHUNK_MS] }] },
        }
    }
}

fn loadout_scenario_and_date_stage(daily_cutoff_ms: i64) -> Document {
    doc! {
        "$set": {
            "c": [0_i64, "$c"],
            "d": {
                "$cond": [
                    { "$gte": ["$t", daily_cutoff_ms] },
                    { "$subtract": ["$t", { "$mod": ["$t", DAY_MS] }] },
                    { "$subtract": ["$t", { "$mod": ["$t", WEEK_MS] }] },
                ]
            },
            "m": { "$subtract": ["$t", { "$mod": ["$t", LOADOUT_CHUNK_MS] }] },
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "Each argument names a field in a battle perspective projection"
)]
fn perspective_entry(
    primary: &'static str,
    secondary: &'static str,
    player: &'static str,
    primary_path: &'static str,
    secondary_path: &'static str,
    scenario: impl Into<Bson>,
    own_results: &'static str,
    enemy_results: &'static str,
    shape: EntryShape,
) -> Document {
    let mut entry = doc! {
        "p": primary,
        "s": secondary,
        "t": timestamp_millis_expr(doc! { "$ifNull": ["$metadata.mail_time", 0_i64] }),
        "u": { "$ifNull": [player, 0_i64] },
        "c": scenario.into(),
    };

    match shape {
        EntryShape::Performance => {
            let inflicted = numeric_field(enemy_results, "severely_wounded");
            entry.extend(doc! {
                "kg": numeric_field(own_results, "kill_points"),
                "kl": numeric_field(enemy_results, "kill_points"),
                "si": inflicted.clone(),
                "st": numeric_field(own_results, "severely_wounded"),
                "du": "$_duration",
                "da": { "$add": [numeric_field(enemy_results, "slightly_wounded"), inflicted] },
                "h": numeric_field(own_results, "heal"),
            });
        }
        EntryShape::Loadout => {
            entry.extend(doc! {
                "f": { "$ifNull": [format!("{primary_path}.formation"), 0_i64] },
                "e": { "$ifNull": [format!("{primary_path}.equipment"), Bson::Null] },
                "a": { "$ifNull": [format!("{primary_path}.armaments"), []] },
                "ps": { "$ifNull": [format!("{primary_path}.skills"), []] },
                "pe": { "$ifNull": [format!("{primary_path}.awakened"), Bson::Null] },
                "ss": { "$ifNull": [format!("{secondary_path}.skills"), []] },
                "se": { "$ifNull": [format!("{secondary_path}.awakened"), Bson::Null] },
            });
        }
    }
    entry
}

fn skill_build_expr(path: &str) -> Document {
    doc! {
        "$let": {
            "vars": {
                "allSkills": { "$ifNull": [path, []] },
            },
            "in": {
                "$let": {
                    "vars": { "skills": { "$slice": ["$$allSkills", 4_i64] } },
                    "in": {
                        "$cond": [
                            {
                                "$and": [
                                    { "$in": [{ "$size": "$$allSkills" }, [4_i64, 5_i64]] },
                                    {
                                        "$allElementsTrue": {
                                            "$map": {
                                                "input": "$$skills",
                                                "as": "skill",
                                                "in": {
                                                    "$and": [
                                                        { "$gt": ["$$skill.id", 0_i64] },
                                                        { "$gte": ["$$skill.level", 1_i64] },
                                                        { "$lte": ["$$skill.level", 5_i64] },
                                                    ]
                                                },
                                            }
                                        }
                                    },
                                    {
                                        "$eq": [
                                            {
                                                "$size": {
                                                    "$setUnion": [
                                                        {
                                                            "$map": {
                                                                "input": "$$skills",
                                                                "as": "skill",
                                                                "in": "$$skill.id",
                                                            }
                                                        },
                                                        [],
                                                    ]
                                                }
                                            },
                                            4_i64,
                                        ]
                                    },
                                    {
                                        "$or": [
                                            { "$eq": [{ "$size": "$$allSkills" }, 4_i64] },
                                            {
                                                "$eq": [
                                                    { "$arrayElemAt": ["$$allSkills.level", 4_i64] },
                                                    1_i64,
                                                ]
                                            },
                                        ]
                                    },
                                ]
                            },
                            {
                                "$reduce": {
                                    "input": "$$skills",
                                    "initialValue": 0_i64,
                                    "in": {
                                        "$add": [
                                            { "$multiply": ["$$value", 10_i64] },
                                            "$$this.level",
                                        ]
                                    },
                                }
                            },
                            Bson::Null,
                        ]
                    }
                }
            }
        }
    }
}

fn numeric_field(path: &str, field: &str) -> Document {
    doc! { "$toLong": { "$ifNull": [format!("${path}.{field}"), 0_i64] } }
}

fn sender_scenario_expr() -> Document {
    doc! {
        "$switch": {
            "branches": [
                { "case": sender_garrison_expr(), "then": 4_i64 },
                { "case": { "$eq": ["$sender.rally", true] }, "then": 3_i64 },
                { "case": opponent_rally_or_garrison_expr(), "then": 2_i64 },
            ],
            "default": 1_i64,
        }
    }
}

fn opponent_scenario_expr() -> Document {
    doc! {
        "$switch": {
            "branches": [
                { "case": opponent_garrison_expr(), "then": 4_i64 },
                { "case": { "$eq": ["$opponents.rally", true] }, "then": 3_i64 },
                {
                    "case": { "$or": [sender_garrison_expr(), { "$eq": ["$sender.rally", true] }] },
                    "then": 2_i64,
                },
            ],
            "default": 1_i64,
        }
    }
}

fn sender_garrison_expr() -> Document {
    doc! {
        "$or": [
            { "$ne": [{ "$ifNull": ["$sender.alliance_building_id", Bson::Null] }, Bson::Null] },
            { "$ne": [{ "$ifNull": ["$sender.structure_id", Bson::Null] }, Bson::Null] },
        ]
    }
}

fn opponent_garrison_expr() -> Document {
    doc! {
        "$or": [
            { "$ne": [{ "$ifNull": ["$opponents.alliance_building_id", Bson::Null] }, Bson::Null] },
            { "$ne": [{ "$ifNull": ["$opponents.structure_id", Bson::Null] }, Bson::Null] },
        ]
    }
}

fn opponent_rally_or_garrison_expr() -> Document {
    doc! {
        "$gt": [
            {
                "$size": {
                    "$filter": {
                        "input": { "$ifNull": ["$opponents", []] },
                        "as": "opponent",
                        "cond": {
                            "$or": [
                                { "$eq": ["$$opponent.rally", true] },
                                { "$ne": [{ "$ifNull": ["$$opponent.alliance_building_id", Bson::Null] }, Bson::Null] },
                                { "$ne": [{ "$ifNull": ["$$opponent.structure_id", Bson::Null] }, Bson::Null] },
                            ]
                        },
                    }
                }
            },
            0_i64,
        ]
    }
}

fn battle_duration_expr() -> Document {
    doc! {
        "$toLong": {
            "$max": [
                0_i64,
                {
                    "$subtract": [
                        timestamp_millis_expr(doc! {
                            "$add": [
                                { "$ifNull": ["$timeline.start_timestamp", 0_i64] },
                                { "$ifNull": ["$opponents.end_tick", 0_i64] },
                            ]
                        }),
                        timestamp_millis_expr(doc! {
                            "$add": [
                                { "$ifNull": ["$timeline.start_timestamp", 0_i64] },
                                { "$ifNull": ["$opponents.start_tick", 0_i64] },
                            ]
                        }),
                    ]
                },
            ]
        }
    }
}

fn timestamp_millis_expr(value: Document) -> Document {
    doc! { "$toLong": normalize_timestamp_expr(value) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn performance_pipeline_rolls_up_daily_scenarios_without_duplicating_fights() {
        let pipeline = performance_pipeline(&[1, 2], 0, 100, CombatLabSeason::Soc);
        let rendered = format!("{pipeline:?}");

        let matcher = pipeline[0].get_document("$match").expect("leading match");
        assert_eq!(matcher.get_document("sender.app_id"), Ok(&doc! { "$ne": 10_088_010_i64 }));
        assert_eq!(
            matcher
                .get_document("opponents.player_id")
                .and_then(|player_id| player_id.get_i64("$gt")),
            Ok(0)
        );
        assert!(!matcher.contains_key("opponents"));

        assert!(!rendered.contains("range"));
        assert_eq!(rendered.matches("$unwind").count(), 2);
        assert!(!pipeline.iter().any(|s| s.get_str("$unwind") == Ok("$c")));
        assert!(!rendered.contains("$dateTrunc"));
        assert!(!rendered.contains("$sort"));
        assert!(rendered.contains("\"m\""));
        assert!(rendered.contains("\"d\""));
    }

    #[tokio::test]
    #[ignore = "requires a local MongoDB 9.0+ database in MONGODB_URI"]
    async fn daily_totals_include_each_fight_once_and_keep_duration_fallbacks() {
        let time = 1_790_000_000_000_i64;
        let pipeline = performance_pipeline(&[3, 6], time, time + 1, CombatLabSeason::Soc);
        let rows = crate::combat_lab_pipeline::aggregate_test_battles(pipeline).await;
        assert_eq!(rows.len(), 2);
        for row in rows {
            let sender = row.get_i64("p") == Ok(3);
            let mut counts = Vec::new();
            for value in row.get_array("v").expect("daily records") {
                let fields = value.as_array().expect("performance tuple");
                let battles = fields[2].as_i64().expect("battles");
                let scenario = fields[1].as_i64().expect("scenario");
                if scenario == 0 {
                    let totals =
                        fields[3..].iter().map(|v| v.as_i64().unwrap()).collect::<Vec<_>>();
                    // One two-second fight and three fights with the one-second rate fallback.
                    let expected = if sender {
                        [600, 320, 36, 20, 2_000, 5_000, 36, 28]
                    } else {
                        [320, 600, 20, 36, 2_000, 5_000, 20, 48]
                    };
                    assert_eq!(totals, expected);
                }
                counts.push((scenario, battles));
            }
            counts.sort_unstable();
            let expected = if sender {
                [(0, 4), (1, 1), (2, 2), (3, 1)]
            } else {
                [(0, 4), (1, 2), (2, 1), (3, 1)]
            };
            assert_eq!(counts, expected);
        }
    }

    #[test]
    fn loadout_pipeline_compacts_skill_objects_after_selecting_latest_snapshots() {
        let pipeline = loadout_pipeline(&[1, 2], 0, 100, 50, CombatLabSeason::Soc);
        let rendered = format!("{pipeline:?}");
        let top = rendered.find("$top").expect("latest snapshot selection");
        let skill_compaction = rendered.find("$slice").expect("skill compaction");

        assert!(skill_compaction > top);
        assert!(!rendered.contains("$sortArray"));
        assert!(rendered.contains("[Int64(4), Int64(5)]"));
        assert!(rendered.contains("$$allSkills.level"));
        assert!(rendered.contains("$$this.level"));
    }

    #[test]
    fn presoc_performance_and_loadouts_filter_season_before_expanding_opponents() {
        for pipeline in [
            performance_pipeline(&[3, 6], 0, 100, CombatLabSeason::PreSoc),
            loadout_pipeline(&[3, 6], 0, 100, 50, CombatLabSeason::PreSoc),
        ] {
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
        }
    }

    #[test]
    fn excludes_ineligible_commanders_on_both_sides_before_projecting_fights() {
        use crate::commander_catalog::{combat_lab_commander_ids, eligible_battle_match};
        for season in [CombatLabSeason::Soc, CombatLabSeason::PreSoc] {
            let ids = combat_lab_commander_ids(season).expect("eligible commanders");
            for pipeline in [
                performance_pipeline(&ids, 0, 100, season),
                loadout_pipeline(&ids, 0, 100, 50, season),
            ] {
                let unwind = pipeline
                    .iter()
                    .position(|stage| stage.get_str("$unwind") == Ok("$opponents"))
                    .expect("unwind opponents");
                assert_eq!(pipeline[unwind + 1], eligible_battle_match(&ids, season));
            }
        }
    }
}
