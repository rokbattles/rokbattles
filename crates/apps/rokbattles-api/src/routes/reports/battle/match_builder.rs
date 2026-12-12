use mongodb::bson::{Bson, Document, doc};

use super::query::{
    CommanderPair, ReceiverBattleKind, ReportsFilterSide, ReportsFilterSubtype, ReportsFilterType,
    ReportsGarrisonBuildingType, ReportsRequest,
};
use crate::db::{BattleListIndex, exclude_test_reports_filter, home_roles, season_range};

/// Build the MongoDB `$match` object for battle report list queries.
pub(crate) fn build_reports_match(request: &ReportsRequest) -> Document {
    let index = request.public_feed_index();
    let mut match_pipeline: Vec<Document> =
        vec![exclude_test_reports_filter(), doc! { "opponents.player_id": { "$gt": 0 } }];

    if let Some(before_cursor) = request.before_cursor {
        match_pipeline.push(doc! { "metadata.mail_time": { "$gt": before_cursor } });
    } else if let Some(after_cursor) = request.after_cursor {
        match_pipeline.push(doc! { "metadata.mail_time": { "$lt": after_cursor } });
    } else if request.player_id.is_none()
        && request.receiver_id.is_none()
        && !matches!(index, Some(BattleListIndex::Ark | BattleListIndex::Strife))
    {
        // The list mapper only accepts numeric timestamps. Bounding the time
        // key lets MongoDB use suffix keys on the first page as well.
        match_pipeline.push(doc! { "metadata.mail_time": { "$type": "number" } });
    }

    if let Some(receiver_id) = request.receiver_id {
        match_pipeline.push(doc! { "metadata.mail_receiver": format!("player_{receiver_id}") });

        if let Some((_, index)) = request.receiver_combat_index() {
            match_pipeline.push(index.candidate_filter());
        }

        if let Some(kind) = request.receiver_kind {
            match_pipeline.push(build_receiver_kind_condition(receiver_id, kind));
        }
    }

    if let Some(player_id) = request.player_id {
        match_pipeline.push(doc! {
            "$or": [
                { "sender.player_id": player_id },
                { "opponents.player_id": player_id },
            ]
        });
    }

    // Preserve the independent side and opponent slot semantics of shared links.
    if let Some(commander_id) = request.sender_primary_commander_id {
        match_pipeline.push(doc! { "sender.commanders.primary.id": commander_id });
    }

    if let Some(commander_id) = request.sender_secondary_commander_id {
        match_pipeline.push(doc! { "sender.commanders.secondary.id": commander_id });
    }

    if let Some(commander_id) = request.opponent_primary_commander_id {
        match_pipeline.push(doc! {
            "opponents": {
                "$elemMatch": {
                    "player_id": { "$gt": 0 },
                    "commanders.primary.id": commander_id,
                }
            }
        });
    }

    if let Some(commander_id) = request.opponent_secondary_commander_id {
        match_pipeline.push(doc! {
            "opponents": {
                "$elemMatch": {
                    "player_id": { "$gt": 0 },
                    "commanders.secondary.id": commander_id,
                }
            }
        });
    }

    if let Some(filter_type) = request.filter_type {
        match filter_type {
            ReportsFilterType::Kvk => {
                match_pipeline.push(doc! { "metadata.kvk": true });
            }
            ReportsFilterType::Ark => {
                match_pipeline.push(doc! { "metadata.mail_role": "dungeon" });
            }
            ReportsFilterType::Home => {
                match_pipeline.push(doc! { "metadata.kvk": false });
                if index != Some(BattleListIndex::Home) {
                    // mail_role is a string. A single range exclusion lets the role
                    // index skip dungeon reports without a second $or.
                    match_pipeline.push(doc! {
                        "metadata.mail_role": { "$type": "string", "$ne": "dungeon" }
                    });
                }
                match_pipeline.push(doc! {
                    "$or": [
                        { "sender.supreme_strife.battle_id": { "$in": [Bson::Null, Bson::String(String::new())] } },
                        { "sender.supreme_strife.team_id": { "$in": [Bson::Null, Bson::Int32(0), Bson::Int64(0)] } },
                    ]
                });
            }
            ReportsFilterType::Strife => {
                match_pipeline.push(doc! {
                    "$and": [
                        { "sender.supreme_strife.battle_id": { "$gt": "" } },
                        { "sender.supreme_strife.team_id": { "$gt": 0 } },
                    ]
                });
            }
        }
    }

    if let Some(filter_subtype) = request.filter_subtype {
        let condition = match filter_subtype {
            ReportsFilterSubtype::KvkSeason1 => build_server_season_condition("1"),
            ReportsFilterSubtype::KvkSeason2 => build_server_season_condition("2"),
            ReportsFilterSubtype::KvkSeason3 => build_server_season_condition("3"),
            ReportsFilterSubtype::KvkSeasonOfConquest => build_server_season_condition("100"),
            ReportsFilterSubtype::ArkGoldenBattleground => {
                build_ark_session_condition(Some("ab"), Some(""))
            }
            ReportsFilterSubtype::ArkSilverBattleground => {
                build_ark_session_condition(None, Some("SilverEgypt"))
            }
            ReportsFilterSubtype::ArkOsirisLeague => build_ark_session_condition(Some("abl"), None),
            ReportsFilterSubtype::ArkPracticeMatch => {
                build_ark_session_condition(Some("abp"), Some("gvgn"))
            }
            ReportsFilterSubtype::ArkCustomMatch => {
                build_ark_session_condition(Some("abp"), Some("DiyEgypt"))
            }
        };
        match_pipeline.push(condition);
    }

    if request.open_field {
        let mut excluded = rally_conditions(ReportsFilterSide::Both);
        excluded.extend(garrison_conditions(ReportsFilterSide::Both, None));
        match_pipeline.push(doc! { "$nor": excluded });
    }

    let mut roles = if index == Some(BattleListIndex::Home) {
        home_roles()
    } else {
        rally_conditions(request.rally_side)
    };
    if request.garrison_side != ReportsFilterSide::None {
        // Validation permits only a single, opposite-side rally with a garrison.
        match_pipeline.extend(roles);
        roles = garrison_conditions(request.garrison_side, request.garrison_building_type);
    }

    if let Some(pair) = request.commanders {
        let marches = commander_conditions(pair);
        if request.player_id.is_none()
            && request.receiver_id.is_none()
            && !matches!(index, Some(BattleListIndex::Ark | BattleListIndex::Strife))
        {
            // Both ordered commander scans and the role indexes can bound the
            // two sides independently. A nested $or forces a fetch per role
            // candidate, even if the commander never appears in this season.
            return match_any(&match_pipeline, marches, &roles);
        }
        match_pipeline.push(doc! { "$or": marches });
    }

    if roles.len() <= 1 {
        match_pipeline.extend(roles);
    } else if index.is_some_and(|index| index.is_combat_role() || index == BattleListIndex::Home) {
        // Each branch must independently imply the partial index predicates.
        return match_any(&match_pipeline, roles, &[]);
    } else {
        match_pipeline.push(doc! { "$or": roles });
    }

    doc! { "$and": match_pipeline }
}

/// Distribute common predicates across the indexed alternatives. At most
/// two marches times four garrison conditions are needed for a single query.
fn match_any(common: &[Document], alternatives: Vec<Document>, roles: &[Document]) -> Document {
    let mut branches = Vec::new();
    for alternative in alternatives {
        let mut conditions = common.to_vec();
        conditions.push(alternative);
        if roles.is_empty() {
            branches.push(doc! { "$and": conditions });
        } else {
            for role in roles {
                let mut branch = conditions.clone();
                branch.push(role.clone());
                branches.push(doc! { "$and": branch });
            }
        }
    }
    doc! { "$or": branches }
}

fn commander_conditions(pair: CommanderPair) -> Vec<Document> {
    // A pair belongs to one march. Separate predicates would allow different
    // opponents (or the two sides) to supply one commander each.
    let mut sender = Document::new();
    let mut opponent = Document::new();
    if let Some(id) = pair.primary {
        sender.insert("sender.commanders.primary.id", id);
        opponent.insert("commanders.primary.id", id);
    }
    if let Some(id) = pair.secondary {
        sender.insert("sender.commanders.secondary.id", id);
        opponent.insert("commanders.secondary.id", id);
    }
    vec![sender, build_player_opponent_condition(opponent)]
}

fn rally_conditions(side: ReportsFilterSide) -> Vec<Document> {
    let mut conditions = Vec::new();
    add_role_conditions(&mut conditions, side, "rally", Bson::Boolean(true));
    conditions
}

fn garrison_conditions(
    side: ReportsFilterSide,
    building: Option<ReportsGarrisonBuildingType>,
) -> Vec<Document> {
    let mut conditions = Vec::new();
    let any = Bson::Document(doc! { "$gt": 0 });
    add_role_conditions(
        &mut conditions,
        side,
        "alliance_building_id",
        building.map_or_else(|| any.clone(), garrison_building_condition),
    );
    if building.is_none() {
        add_role_conditions(&mut conditions, side, "structure_id", any);
    }
    conditions
}

fn add_role_conditions(
    conditions: &mut Vec<Document>,
    side: ReportsFilterSide,
    field: &str,
    value: Bson,
) {
    if matches!(side, ReportsFilterSide::Sender | ReportsFilterSide::Both) {
        conditions.push(doc! { format!("sender.{field}"): value.clone() });
    }
    if matches!(side, ReportsFilterSide::Opponent | ReportsFilterSide::Both) {
        // The dotted predicate exposes the partial index. Keep $elemMatch so
        // an NPC role and a separate player cannot satisfy the condition.
        conditions.push(doc! {
            format!("opponents.{field}"): value.clone(),
            "opponents": { "$elemMatch": { "player_id": { "$gt": 0 }, field: value } },
        });
    }
}

fn build_receiver_kind_condition(receiver_id: i64, kind: ReceiverBattleKind) -> Document {
    let rally = || {
        build_condition_for_receiver_side(
            receiver_id,
            build_rally_condition("sender."),
            build_rally_condition(""),
        )
    };
    let garrison = || {
        build_condition_for_receiver_side(
            receiver_id,
            build_garrison_condition("sender."),
            build_garrison_condition(""),
        )
    };
    let enemy_rally_or_garrison = || build_enemy_rally_or_garrison_condition(receiver_id);

    // Combat Lab classifies a march with both flags as a garrison.
    match kind {
        ReceiverBattleKind::Garrison => garrison(),
        ReceiverBattleKind::Rally => doc! { "$and": [rally(), { "$nor": [garrison()] }] },
        ReceiverBattleKind::Swarming => doc! {
            "$and": [enemy_rally_or_garrison(), { "$nor": [rally(), garrison()] }]
        },
        ReceiverBattleKind::OpenField => doc! {
            "$nor": [rally(), garrison(), enemy_rally_or_garrison()]
        },
    }
}

fn build_enemy_rally_or_garrison_condition(receiver_id: i64) -> Document {
    doc! {
        "$or": [
            { "$and": [
                build_receiver_membership("sender.", receiver_id),
                build_player_opponent_condition(build_rally_or_garrison_condition("")),
            ] },
            { "$and": [
                build_player_opponent_condition(build_receiver_membership("", receiver_id)),
                build_rally_or_garrison_condition("sender."),
            ] },
        ]
    }
}

fn build_condition_for_receiver_side(
    receiver_id: i64,
    sender_condition: Document,
    opponent_condition: Document,
) -> Document {
    doc! {
        "$or": [
            { "$and": [build_receiver_membership("sender.", receiver_id), sender_condition] },
            build_player_opponent_condition(doc! {
                "$and": [build_receiver_membership("", receiver_id), opponent_condition]
            }),
        ]
    }
}

fn build_receiver_membership(prefix: &str, receiver_id: i64) -> Document {
    doc! {
        "$or": [
            { format!("{prefix}player_id"): receiver_id },
            { format!("{prefix}participants.player_id"): receiver_id },
        ]
    }
}

fn build_player_opponent_condition(mut condition: Document) -> Document {
    condition.insert("player_id", doc! { "$gt": 0 });
    doc! { "opponents": { "$elemMatch": condition } }
}

fn build_rally_condition(prefix: &str) -> Document {
    doc! { format!("{prefix}rally"): true }
}

fn build_rally_or_garrison_condition(prefix: &str) -> Document {
    doc! { "$or": [build_rally_condition(prefix), build_garrison_condition(prefix)] }
}

fn build_server_season_condition(base: &str) -> Document {
    let mut range = season_range(base);
    range.insert("$regex", format!(r"^{base}(?:\..*)?$"));
    doc! { "sender.server_season": range }
}

fn build_ark_session_condition(mode: Option<&str>, submode: Option<&str>) -> Document {
    let mut conditions = Vec::new();
    if let Some(mode) = mode {
        conditions.push(doc! {
            "sender.session": { "$regex": session_parameter_pattern("mode", mode) }
        });
    }
    if let Some(submode) = submode {
        conditions.push(doc! {
            "sender.session": { "$regex": session_parameter_pattern("submode", submode) }
        });
    }
    doc! { "$and": conditions }
}

fn session_parameter_pattern(name: &str, value: &str) -> String {
    format!(r"(^|&){name}={value}(&|$)")
}

fn build_garrison_condition(prefix: &str) -> Document {
    doc! {
        "$or": [
            { format!("{prefix}alliance_building_id"): { "$gt": 0 } },
            { format!("{prefix}structure_id"): { "$gt": 0 } },
        ]
    }
}

fn garrison_building_condition(garrison_type: ReportsGarrisonBuildingType) -> Bson {
    match garrison_type {
        ReportsGarrisonBuildingType::Flag => Bson::Int32(1),
        ReportsGarrisonBuildingType::Fortress => Bson::Int32(3),
        ReportsGarrisonBuildingType::Other => {
            Bson::Document(doc! { "$gt": 0, "$nin": [Bson::Int32(1), Bson::Int32(3)] })
        }
    }
}

#[cfg(test)]
mod tests {
    use mongodb::bson::Bson;
    use rustc_hash::FxHashMap;

    use super::*;
    use crate::routes::reports::battle::query::parse_reports_request;

    #[test]
    fn either_side_keeps_both_commander_slots_on_one_player_march() {
        for (key, path) in [("pc", "primary"), ("sc", "secondary")] {
            let params = FxHashMap::from_iter([(key.to_owned(), "545".to_owned())]);
            let request = parse_reports_request(&params).expect("valid single slot");
            assert_eq!(request.public_feed_index(), None);
            let filter = build_reports_match(&request);
            let branches = filter.get_array("$or").expect("either side");
            assert_eq!(branches.len(), 2);
            let sender = match_conditions(branches[0].as_document().unwrap());
            let opponent = match_conditions(branches[1].as_document().unwrap());
            assert!(sender.contains(&Bson::Document(
                doc! { format!("sender.commanders.{path}.id"): 545_i64 }
            )));
            assert!(opponent.contains(&Bson::Document(doc! { "opponents": { "$elemMatch": {
                "player_id": { "$gt": 0 }, format!("commanders.{path}.id"): 545_i64,
            } } })));
        }

        let request = parse_reports_request(&FxHashMap::from_iter([
            ("pc".to_owned(), "545".to_owned()),
            ("sc".to_owned(), "185".to_owned()),
            ("gs".to_owned(), "both".to_owned()),
        ]))
        .expect("valid commander pair and garrison");
        let sender = doc! {
            "sender.commanders.primary.id": 545_i64, "sender.commanders.secondary.id": 185_i64,
        };
        let opponent = doc! { "opponents": { "$elemMatch": {
            "player_id": { "$gt": 0 },
            "commanders.primary.id": 545_i64,
            "commanders.secondary.id": 185_i64,
        } } };
        let filter = build_reports_match(&request);
        let branches = filter.get_array("$or").expect("march and garrison alternatives");
        let roles = garrison_conditions(ReportsFilterSide::Both, None);
        assert_eq!(branches.len(), 2 * roles.len());
        for march in [sender, opponent] {
            for role in &roles {
                assert!(branches.iter().any(|branch| {
                    let conditions = match_conditions(branch.as_document().expect("role"));
                    conditions.contains(&Bson::Document(march.clone()))
                        && conditions.contains(&Bson::Document(role.clone()))
                }));
            }
        }
    }

    #[test]
    fn early_season_pair_bounds_both_sides_within_the_selected_season() {
        let request = parse_reports_request(&FxHashMap::from_iter([
            ("type".to_owned(), "kvk".to_owned()),
            ("subtype".to_owned(), "1".to_owned()),
            ("pc".to_owned(), "595".to_owned()),
            ("sc".to_owned(), "194".to_owned()),
        ]))
        .expect("valid pair and season");
        let filter = build_reports_match(&request);
        let branches = filter.get_array("$or").expect("indexed march alternatives");
        assert_eq!(branches.len(), 2);
        for branch in branches {
            let conditions = match_conditions(branch.as_document().expect("march"));
            assert!(conditions.contains(&Bson::Document(doc! { "metadata.kvk": true })));
            assert!(conditions.contains(&Bson::Document(build_server_season_condition("1"))));
        }
    }

    #[test]
    fn open_field_excludes_rally_and_garrison_battles() {
        fn last_condition(key: &str, value: &str) -> Document {
            let request = parse_reports_request(&FxHashMap::from_iter([(
                key.to_string(),
                value.to_string(),
            )]))
            .expect("valid battle filter");

            build_reports_match(&request)
                .get_array("$and")
                .expect("match conditions")
                .last()
                .and_then(Bson::as_document)
                .expect("role condition")
                .clone()
        }

        let open_field = last_condition("of", "1");
        let excluded = open_field.get_array("$nor").expect("open field exclusions");

        let mut expected = Vec::new();
        for key in ["rs", "gs"] {
            let request =
                parse_reports_request(&FxHashMap::from_iter([(key.to_owned(), "both".to_owned())]))
                    .expect("valid role");
            let filter = build_reports_match(&request);
            for branch in filter.get_array("$or").expect("either-side filter") {
                let conditions = match_conditions(branch.as_document().expect("role branch"));
                expected.push(conditions.last().expect("role predicate").clone());
            }
        }
        assert_eq!(excluded, &expected);
    }

    #[test]
    fn receiver_garrison_matches_the_governor_and_structure_on_the_same_side() {
        assert_eq!(
            build_receiver_kind_condition(123, ReceiverBattleKind::Garrison),
            doc! {
                "$or": [
                    { "$and": [
                        { "$or": [
                            { "sender.player_id": 123_i64 },
                            { "sender.participants.player_id": 123_i64 },
                        ] },
                        { "$or": [
                            { "sender.alliance_building_id": { "$gt": 0 } },
                            { "sender.structure_id": { "$gt": 0 } },
                        ] },
                    ] },
                    { "opponents": { "$elemMatch": {
                        "player_id": { "$gt": 0 },
                        "$and": [
                            { "$or": [
                                { "player_id": 123_i64 },
                                { "participants.player_id": 123_i64 },
                            ] },
                            { "$or": [
                                { "alliance_building_id": { "$gt": 0 } },
                                { "structure_id": { "$gt": 0 } },
                            ] },
                        ],
                    } } },
                ],
            }
        );
    }

    #[test]
    fn receiver_open_field_excludes_all_own_roles_and_swarming() {
        let match_kind = |kind| build_receiver_kind_condition(123, kind);
        let rally = match_kind(ReceiverBattleKind::Rally);
        let garrison = match_kind(ReceiverBattleKind::Garrison);
        let swarming = match_kind(ReceiverBattleKind::Swarming);

        let rally_conditions = rally.get_array("$and").expect("rally conditions");
        let swarming_conditions = swarming.get_array("$and").expect("swarming conditions");

        assert_eq!(rally_conditions[1], Bson::Document(doc! { "$nor": [garrison.clone()] }));
        assert_eq!(
            swarming_conditions[1],
            Bson::Document(doc! { "$nor": [rally_conditions[0].clone(), garrison.clone()] })
        );
        assert_eq!(
            match_kind(ReceiverBattleKind::OpenField),
            doc! { "$nor": [rally_conditions[0].clone(), garrison, swarming_conditions[0].clone()] }
        );
    }

    #[test]
    fn swarming_from_the_opponent_side_checks_the_sender_for_roles() {
        let condition = build_enemy_rally_or_garrison_condition(123);
        let branches = condition.get_array("$or").expect("swarming sides");

        assert_eq!(
            branches[1],
            Bson::Document(doc! { "$and": [
                { "opponents": { "$elemMatch": {
                    "player_id": { "$gt": 0 },
                    "$or": [
                        { "player_id": 123_i64 },
                        { "participants.player_id": 123_i64 },
                    ],
                } } },
                { "$or": [
                    { "sender.rally": true },
                    { "$or": [
                        { "sender.alliance_building_id": { "$gt": 0 } },
                        { "sender.structure_id": { "$gt": 0 } },
                    ] },
                ] },
            ] })
        );
    }

    #[test]
    fn receiver_filter_selects_only_the_governors_received_reports() {
        let request = parse_reports_request(&FxHashMap::from_iter([
            ("receiver".to_string(), "123".to_string()),
            ("after".to_string(), "456".to_string()),
        ]))
        .expect("valid receiver filter");

        assert_eq!(
            build_reports_match(&request),
            doc! {
                "$and": [
                    exclude_test_reports_filter(),
                    { "opponents.player_id": { "$gt": 0 } },
                    { "metadata.mail_time": { "$lt": 456_i64 } },
                    { "metadata.mail_receiver": "player_123" },
                ]
            }
        );
    }

    #[test]
    fn personal_commander_search_preserves_the_receiver_and_page_role_for_both_marches() {
        for kind in ["open-field", "swarming", "rally", "garrison"] {
            let mut params = FxHashMap::from_iter([
                ("receiver".to_owned(), "123".to_owned()),
                ("kind".to_owned(), kind.to_owned()),
            ]);
            let personal = build_reports_match(&parse_reports_request(&params).unwrap());
            let mut expected = match_conditions(&personal).clone();
            expected.push(Bson::Document(doc! { "$or": [
                { "sender.commanders.primary.id": 103_i64, "sender.commanders.secondary.id": 539_i64 },
                { "opponents": { "$elemMatch": {
                    "player_id": { "$gt": 0 },
                    "commanders.primary.id": 103_i64,
                    "commanders.secondary.id": 539_i64,
                } } },
            ] }));

            params.insert("pc".to_owned(), "103".to_owned());
            params.insert("sc".to_owned(), "539".to_owned());
            let request = parse_reports_request(&params).expect("personal commander pair");
            assert!(request.public_feed_index().is_none());
            assert_eq!(match_conditions(&build_reports_match(&request)), &expected, "{kind}");
        }
    }

    #[test]
    fn governor_and_either_side_role_are_independent_requirements() {
        let request = parse_reports_request(&FxHashMap::from_iter([
            ("pid".to_owned(), "123".to_owned()),
            ("rs".to_owned(), "both".to_owned()),
        ]))
        .expect("governor and rally");
        let filter = build_reports_match(&request);
        let conditions = match_conditions(&filter);
        assert!(conditions.contains(&Bson::Document(doc! { "$or": [
            { "sender.player_id": 123_i64 },
            { "opponents.player_id": 123_i64 },
        ] })));
        assert!(conditions.contains(&Bson::Document(doc! { "$or": [
            { "sender.rally": true },
            { "opponents.rally": true, "opponents": { "$elemMatch": {
                "player_id": { "$gt": 0 }, "rally": true,
            } } },
        ] })));
    }

    #[test]
    fn public_player_filter_still_matches_either_participant() {
        let request =
            parse_reports_request(&FxHashMap::from_iter([("pid".to_string(), "123".to_string())]))
                .expect("valid player filter");

        assert_eq!(
            build_reports_match(&request),
            doc! {
                "$and": [
                    exclude_test_reports_filter(),
                    { "opponents.player_id": { "$gt": 0 } },
                    { "$or": [
                        { "sender.player_id": 123_i64 },
                        { "opponents.player_id": 123_i64 },
                    ] },
                ]
            }
        );
    }

    #[test]
    fn opponent_slots_independently_match_human_marches() {
        let request = parse_reports_request(&FxHashMap::from_iter([
            ("opc".to_owned(), "595".to_owned()),
            ("osc".to_owned(), "194".to_owned()),
        ]))
        .expect("valid opponent slots");
        let query = build_reports_match(&request);
        let conditions = match_conditions(&query);
        for (field, id) in [("commanders.primary.id", 595_i64), ("commanders.secondary.id", 194)] {
            assert!(conditions.contains(&Bson::Document(doc! {
                "opponents": { "$elemMatch": { "player_id": { "$gt": 0 }, field: id } },
            })));
        }
    }

    #[test]
    fn home_with_a_role_still_excludes_dungeon_battles_on_every_branch() {
        let request = parse_reports_request(&FxHashMap::from_iter([
            ("type".to_owned(), "home".to_owned()),
            ("gs".to_owned(), "both".to_owned()),
        ]))
        .expect("valid home garrison");
        let query = build_reports_match(&request);
        let branches = query.get_array("$or").expect("garrison branches");
        assert_eq!(branches.len(), 4);
        for branch in branches {
            let conditions = match_conditions(branch.as_document().expect("garrison"));
            assert!(conditions.contains(&Bson::Document(doc! { "metadata.kvk": false })));
            assert!(conditions.contains(&Bson::Document(doc! {
                "metadata.mail_role": { "$type": "string", "$ne": "dungeon" },
            })));
        }
    }

    #[test]
    fn home_filter_matches_non_kvk_non_dungeon_non_strife_reports() {
        let request = parse_reports_request(&FxHashMap::from_iter([(
            "type".to_string(),
            "home".to_string(),
        )]))
        .expect("valid Home filter");

        let filter = build_reports_match(&request);

        let branches = filter.get_array("$or").expect("non-dungeon roles");
        assert_eq!(branches.len(), 2);
        for (branch, op) in branches.iter().zip(["$lt", "$gt"]) {
            let conditions = match_conditions(branch.as_document().expect("home branch"));
            for condition in [
                doc! { "metadata.kvk": false },
                doc! { "metadata.mail_role": { op: "dungeon" } },
                doc! { "$or": [
                    { "sender.supreme_strife.battle_id": { "$in": [Bson::Null, Bson::String(String::new())] } },
                    { "sender.supreme_strife.team_id": { "$in": [Bson::Null, Bson::Int32(0), Bson::Int64(0)] } },
                ] },
            ] {
                assert!(conditions.contains(&Bson::Document(condition)));
            }
        }
    }

    #[test]
    fn strife_filter_matches_active_supreme_strife_reports() {
        let request = parse_reports_request(&FxHashMap::from_iter([(
            "type".to_string(),
            "strife".to_string(),
        )]))
        .expect("valid Strife filter");

        let filter = build_reports_match(&request);

        assert_eq!(
            filter,
            doc! {
                "$and": [
                    exclude_test_reports_filter(),
                    { "opponents.player_id": { "$gt": 0 } },
                    {
                        "$and": [
                            { "sender.supreme_strife.battle_id": { "$gt": "" } },
                            { "sender.supreme_strife.team_id": { "$gt": 0 } },
                        ]
                    }
                ]
            }
        );
    }

    #[test]
    fn kvk_subtypes_match_base_and_dot_suffixed_server_seasons() {
        for subtype in ["1", "2", "3", "100"] {
            let request = parse_reports_request(&FxHashMap::from_iter([
                ("type".to_string(), "kvk".to_string()),
                ("subtype".to_string(), subtype.to_string()),
            ]))
            .expect("valid KVK subtype");

            let filter = build_reports_match(&request);

            assert!(match_conditions(&filter).contains(&Bson::Document(doc! {
                "sender.server_season": {
                    "$gte": subtype,
                    "$lt": format!("{subtype}/"),
                    "$regex": format!(r"^{subtype}(?:\..*)?$"),
                }
            })));
        }
    }

    #[test]
    fn kvk_filter_without_subtype_does_not_restrict_server_season() {
        let request =
            parse_reports_request(&FxHashMap::from_iter([("type".to_string(), "kvk".to_string())]))
                .expect("valid KVK filter");

        let filter = build_reports_match(&request);

        assert!(match_conditions(&filter).iter().all(|condition| {
            condition
                .as_document()
                .is_none_or(|condition| !condition.contains_key("sender.server_season"))
        }));
    }

    #[test]
    fn ark_golden_subtype_matches_session() {
        let request = parse_reports_request(&FxHashMap::from_iter([
            ("type".to_string(), "ark".to_string()),
            ("subtype".to_string(), "1".to_string()),
        ]))
        .expect("valid Ark subtype");

        let filter = build_reports_match(&request);

        assert!(match_conditions(&filter).contains(&Bson::Document(doc! {
            "$and": [
                { "sender.session": { "$regex": r"(^|&)mode=ab(&|$)" } },
                { "sender.session": { "$regex": r"(^|&)submode=(&|$)" } },
            ]
        })));
    }

    #[test]
    fn ark_silver_subtype_matches_session() {
        assert_ark_session_condition(
            "6",
            doc! {
                "$and": [
                    { "sender.session": { "$regex": r"(^|&)submode=SilverEgypt(&|$)" } }
                ]
            },
        );
    }

    #[test]
    fn ark_league_subtype_matches_session() {
        assert_ark_session_condition(
            "3",
            doc! {
                "$and": [
                    { "sender.session": { "$regex": r"(^|&)mode=abl(&|$)" } }
                ]
            },
        );
    }

    #[test]
    fn ark_practice_subtype_matches_session() {
        assert_ark_session_condition(
            "2",
            doc! {
                "$and": [
                    { "sender.session": { "$regex": r"(^|&)mode=abp(&|$)" } },
                    { "sender.session": { "$regex": r"(^|&)submode=gvgn(&|$)" } },
                ]
            },
        );
    }

    #[test]
    fn ark_custom_subtype_matches_session() {
        assert_ark_session_condition(
            "5",
            doc! {
                "$and": [
                    { "sender.session": { "$regex": r"(^|&)mode=abp(&|$)" } },
                    { "sender.session": { "$regex": r"(^|&)submode=DiyEgypt(&|$)" } },
                ]
            },
        );
    }

    #[test]
    fn sender_rally_filter_matches_boolean_true() {
        let request = parse_reports_request(&FxHashMap::from_iter([(
            "rs".to_string(),
            "sender".to_string(),
        )]))
        .expect("valid sender rally filter");

        assert!(
            match_conditions(&build_reports_match(&request))
                .contains(&Bson::Document(doc! { "sender.rally": true }))
        );
    }

    #[test]
    fn opponent_rally_filter_matches_boolean_true() {
        let request = parse_reports_request(&FxHashMap::from_iter([(
            "rs".to_string(),
            "opponent".to_string(),
        )]))
        .expect("valid opponent rally filter");

        assert!(match_conditions(&build_reports_match(&request)).contains(&Bson::Document(doc! {
            "opponents.rally": true,
            "opponents": {
                "$elemMatch": {
                    "player_id": { "$gt": 0 },
                    "rally": true,
                }
            }
        })));
    }

    #[test]
    fn each_garrison_branch_preserves_the_cursor_and_other_filters() {
        for (cursor, bound) in [("before", "$gt"), ("after", "$lt")] {
            let request = parse_reports_request(&FxHashMap::from_iter([
                ("spc".to_owned(), "503".to_owned()),
                ("rs".to_owned(), "opponent".to_owned()),
                ("gs".to_owned(), "sender".to_owned()),
                (cursor.to_owned(), "123456".to_owned()),
            ]))
            .expect("valid stacked filters");
            let query = build_reports_match(&request);
            let branches = query.get_array("$or").expect("indexable roles");
            assert_eq!(branches.len(), 2);
            for (branch, field) in
                branches.iter().zip(["sender.alliance_building_id", "sender.structure_id"])
            {
                let conditions = match_conditions(branch.as_document().expect("role branch"));
                for condition in [
                    doc! { field: { "$gt": 0 } },
                    doc! { "metadata.mail_time": { bound: 123456_i64 } },
                    doc! { "sender.commanders.primary.id": 503_i64 },
                    doc! { "opponents.player_id": { "$gt": 0 } },
                    doc! { "opponents.rally": true, "opponents": { "$elemMatch": { "player_id": { "$gt": 0 }, "rally": true } } },
                    exclude_test_reports_filter(),
                ] {
                    assert!(conditions.contains(&Bson::Document(condition)));
                }
            }
        }
    }

    #[test]
    fn opponent_garrison_any_requires_a_human_with_a_building_or_structure() {
        let request = parse_reports_request(&FxHashMap::from_iter([(
            "gs".to_string(),
            "opponent".to_string(),
        )]))
        .expect("valid opponent garrison filter");

        let query = build_reports_match(&request);
        let branches = query.get_array("$or").expect("building or structure");
        assert_eq!(branches.len(), 2);
        for (branch, field) in branches.iter().zip(["alliance_building_id", "structure_id"]) {
            let conditions = match_conditions(branch.as_document().expect("role branch"));
            assert!(conditions.contains(&Bson::Document(doc! {
                format!("opponents.{field}"): { "$gt": 0 },
                "opponents": { "$elemMatch": {
                    "player_id": { "$gt": 0 },
                    field: { "$gt": 0 },
                } }
            })));
        }
    }

    #[test]
    fn specific_sender_garrison_buildings_remain_alliance_only() {
        for (building, expected) in [
            ("flag", Bson::Int32(1)),
            ("fortress", Bson::Int32(3)),
            ("other", Bson::Document(doc! { "$gt": 0, "$nin": [1, 3] })),
        ] {
            let request = parse_reports_request(&FxHashMap::from_iter([
                ("gs".to_string(), "sender".to_string()),
                ("gb".to_string(), building.to_string()),
            ]))
            .expect("valid sender building filter");

            assert!(match_conditions(&build_reports_match(&request)).contains(&Bson::Document(
                doc! {
                    "sender.alliance_building_id": expected,
                }
            )));
        }
    }

    #[test]
    fn opponent_garrison_filter_exposes_partial_index_predicate() {
        let request = parse_reports_request(&FxHashMap::from_iter([
            ("gs".to_string(), "opponent".to_string()),
            ("gb".to_string(), "other".to_string()),
        ]))
        .expect("valid opponent garrison filter");

        assert!(match_conditions(&build_reports_match(&request)).contains(&Bson::Document(doc! {
            "opponents.alliance_building_id": { "$gt": 0, "$nin": [1, 3] },
            "opponents": { "$elemMatch": {
                "player_id": { "$gt": 0 },
                "alliance_building_id": { "$gt": 0, "$nin": [1, 3] },
            }},
        })));
    }

    fn assert_ark_session_condition(subtype: &str, expected: Document) {
        let request = parse_reports_request(&FxHashMap::from_iter([
            ("type".to_string(), "ark".to_string()),
            ("subtype".to_string(), subtype.to_string()),
        ]))
        .expect("valid Ark subtype");

        let filter = build_reports_match(&request);

        assert!(match_conditions(&filter).contains(&Bson::Document(expected)));
    }

    fn match_conditions(filter: &Document) -> &Vec<Bson> {
        filter.get_array("$and").expect("compound match filter")
    }
}
