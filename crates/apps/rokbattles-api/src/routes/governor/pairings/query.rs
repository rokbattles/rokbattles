use mongodb::bson::{Bson, Document, doc};
use rustc_hash::FxHashMap;

use crate::{
    error::ApiError,
    routes::governor::{common::parse_default_governor_date_range, date_range::GovernorDateRange},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PairingsActivity {
    Home,
    Ark,
    Kvk,
    Strife,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PairingsBattleType {
    OpenField,
    Swarming,
    Rally,
    Garrison,
}

#[derive(Debug, Clone)]
pub(crate) struct PairingsRequest {
    pub range: GovernorDateRange,
    pub exclude_activities: Vec<PairingsActivity>,
    pub exclude_battles: Vec<PairingsBattleType>,
}

#[derive(Debug, Clone)]
pub(crate) struct PairingRequest {
    pub range: GovernorDateRange,
    pub exclude_activities: Vec<PairingsActivity>,
    pub exclude_battles: Vec<PairingsBattleType>,
    pub primary_commander_id: i64,
    pub secondary_commander_id: i64,
    pub loadout_key: Option<String>,
}

pub(crate) fn parse_pairings_request(
    params: &FxHashMap<String, String>,
) -> Result<PairingsRequest, ApiError> {
    let range = parse_default_governor_date_range(params)?;
    let exclude_activities =
        parse_exclude_activities(params.get("excludeActivities").map(String::as_str))?;
    let exclude_battles = parse_exclude_battles(params.get("excludeBattles").map(String::as_str))?;

    Ok(PairingsRequest { range, exclude_activities, exclude_battles })
}

pub(crate) fn parse_pairing_request(
    params: &FxHashMap<String, String>,
) -> Result<PairingRequest, ApiError> {
    let PairingsRequest { range, exclude_activities, exclude_battles } =
        parse_pairings_request(params)?;

    let primary_commander_id = parse_required_commander_id(params, "primary", 1)?;
    let secondary_commander_id = parse_required_commander_id(params, "secondary", 0)?;

    let loadout_key = params
        .get("loadoutKey")
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());

    Ok(PairingRequest {
        range,
        exclude_activities,
        exclude_battles,
        primary_commander_id,
        secondary_commander_id,
        loadout_key,
    })
}

pub(crate) fn build_excluded_activity_conditions(
    exclude_activities: &[PairingsActivity],
) -> Vec<Document> {
    exclude_activities
        .iter()
        .copied()
        .map(|filter_type| match filter_type {
            PairingsActivity::Kvk => doc! { "metadata.kvk": true },
            PairingsActivity::Ark => doc! { "metadata.mail_role": "dungeon" },
            PairingsActivity::Home => doc! {
                "$and": [
                    { "metadata.kvk": { "$ne": true } },
                    { "metadata.mail_role": { "$ne": "dungeon" } },
                    {
                        "$or": [
                            { "sender.supreme_strife.battle_id": { "$in": [Bson::Null, Bson::String(String::new())] } },
                            { "sender.supreme_strife.team_id": { "$in": [Bson::Null, Bson::Int32(0), Bson::Int64(0)] } },
                        ]
                    }
                ]
            },
            PairingsActivity::Strife => doc! {
                "$and": [
                    { "sender.supreme_strife.battle_id": { "$exists": true, "$nin": [Bson::Null, Bson::String(String::new())] } },
                    { "sender.supreme_strife.team_id": { "$exists": true, "$nin": [Bson::Null, Bson::Int32(0), Bson::Int64(0)] } },
                ]
            },
        })
        .collect()
}

pub(crate) fn build_excluded_battle_type_conditions(
    exclude_battles: &[PairingsBattleType],
) -> Vec<Document> {
    exclude_battles.iter().copied().map(battle_type_condition).collect()
}

fn battle_type_condition(battle_type: PairingsBattleType) -> Document {
    match battle_type {
        PairingsBattleType::Garrison => sender_garrison_condition(),
        PairingsBattleType::Rally => doc! {
            "$and": [
                sender_not_garrison_condition(),
                sender_rally_condition(),
            ]
        },
        PairingsBattleType::Swarming => doc! {
            "$and": [
                sender_not_garrison_condition(),
                sender_not_rally_condition(),
                opponent_rally_or_garrison_condition(),
            ]
        },
        PairingsBattleType::OpenField => doc! {
            "$and": [
                sender_not_garrison_condition(),
                sender_not_rally_condition(),
                { "$nor": [opponent_rally_or_garrison_condition()] },
            ]
        },
    }
}

fn sender_garrison_condition() -> Document {
    doc! { "$or": sender_garrison_field_conditions() }
}

fn sender_not_garrison_condition() -> Document {
    doc! { "$nor": sender_garrison_field_conditions() }
}

fn sender_garrison_field_conditions() -> Vec<Document> {
    vec![
        doc! { "sender.alliance_building_id": { "$exists": true, "$ne": Bson::Null } },
        doc! { "sender.structure_id": { "$exists": true, "$ne": Bson::Null } },
    ]
}

fn sender_rally_condition() -> Document {
    doc! { "sender.rally": true }
}

fn sender_not_rally_condition() -> Document {
    doc! { "sender.rally": { "$ne": true } }
}

fn opponent_rally_or_garrison_condition() -> Document {
    doc! {
        "opponents": {
            "$elemMatch": {
                "$or": [
                    { "rally": true },
                    { "alliance_building_id": { "$exists": true, "$ne": Bson::Null } },
                    { "structure_id": { "$exists": true, "$ne": Bson::Null } },
                ]
            }
        }
    }
}

fn parse_exclude_activities(raw: Option<&str>) -> Result<Vec<PairingsActivity>, ApiError> {
    parse_unique_exclusions(raw, "Invalid excludeActivities", |value| match value {
        "home" => Some(PairingsActivity::Home),
        "ark" => Some(PairingsActivity::Ark),
        "kvk" => Some(PairingsActivity::Kvk),
        "strife" => Some(PairingsActivity::Strife),
        _ => None,
    })
}

fn parse_exclude_battles(raw: Option<&str>) -> Result<Vec<PairingsBattleType>, ApiError> {
    parse_unique_exclusions(raw, "Invalid excludeBattles", |value| match value {
        "open-field" => Some(PairingsBattleType::OpenField),
        "swarming" => Some(PairingsBattleType::Swarming),
        "rally" => Some(PairingsBattleType::Rally),
        "garrison" => Some(PairingsBattleType::Garrison),
        _ => None,
    })
}

/// Parse comma-separated filters, retaining the first occurrence of each value.
/// Both filter enums have only four variants, so a small Vec avoids a separate set.
fn parse_unique_exclusions<T: PartialEq>(
    raw: Option<&str>,
    error: &str,
    parse: impl Fn(&str) -> Option<T>,
) -> Result<Vec<T>, ApiError> {
    let mut exclusions = Vec::new();

    for value in raw.unwrap_or_default().split(',').map(str::trim).filter(|value| !value.is_empty())
    {
        let parsed = parse(value).ok_or_else(|| ApiError::bad_request(error))?;
        if !exclusions.contains(&parsed) {
            exclusions.push(parsed);
        }
    }

    Ok(exclusions)
}

fn parse_required_commander_id(
    params: &FxHashMap<String, String>,
    key: &str,
    minimum: i64,
) -> Result<i64, ApiError> {
    params
        .get(key)
        .and_then(|value| value.trim().parse::<i64>().ok())
        .filter(|value| *value >= minimum)
        .ok_or_else(|| ApiError::bad_request("Invalid pairing"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_pairing_request_accepts_solo_commanders_and_rejects_invalid_ids() {
        let params = |primary: &str, secondary: &str| {
            FxHashMap::from_iter([
                ("primary".to_string(), primary.to_string()),
                ("secondary".to_string(), secondary.to_string()),
            ])
        };
        let solo = parse_pairing_request(&params("123", "0")).expect("solo pairing");
        assert_eq!((solo.primary_commander_id, solo.secondary_commander_id), (123, 0));
        for (primary, secondary) in [("0", "1"), ("-1", "1"), ("123", "-1"), ("123", "")] {
            parse_pairing_request(&params(primary, secondary)).expect_err("invalid pairing");
        }
    }

    #[test]
    fn parse_pairing_request_defaults_to_all_loadouts() {
        let request = parse_pairing_request(&FxHashMap::from_iter([
            ("primary".to_string(), "123".to_string()),
            ("secondary".to_string(), "456".to_string()),
        ]))
        .expect("request");
        assert_eq!(request.loadout_key, None);
    }

    #[test]
    fn parse_pairing_request_accepts_loadout_key() {
        let request = parse_pairing_request(&FxHashMap::from_iter([
            ("primary".to_string(), "123".to_string()),
            ("secondary".to_string(), "456".to_string()),
            ("loadoutKey".to_string(), " eq:1:100_2:25|arm:1000_2|ins:101|fm:1 ".to_string()),
        ]))
        .expect("request");
        assert_eq!(request.loadout_key.as_deref(), Some("eq:1:100_2:25|arm:1000_2|ins:101|fm:1"));
    }

    #[test]
    fn parse_pairing_request_treats_blank_loadout_key_as_all_loadouts() {
        let request = parse_pairing_request(&FxHashMap::from_iter([
            ("primary".to_string(), "123".to_string()),
            ("secondary".to_string(), "456".to_string()),
            ("loadoutKey".to_string(), "  ".to_string()),
        ]))
        .expect("request");
        assert_eq!(request.loadout_key, None);
    }

    #[test]
    fn parse_pairings_request_resolves_date_range() {
        let request = parse_pairings_request(&FxHashMap::from_iter([
            ("start".to_string(), "2025-02-03".to_string()),
            ("end".to_string(), "2025-02-04".to_string()),
        ]))
        .expect("request");
        assert_eq!(request.range.start, "2025-02-03");
        assert_eq!(request.range.end, "2025-02-04");
    }

    #[test]
    fn parse_pairings_request_defaults_to_include_all_battles() {
        let request = parse_pairings_request(&FxHashMap::default()).expect("request");

        assert_eq!((request.exclude_activities, request.exclude_battles), (vec![], vec![]));
    }

    #[test]
    fn parse_pairings_request_parses_excluded_activities() {
        let request = parse_pairings_request(&FxHashMap::from_iter([(
            "excludeActivities".to_string(),
            "ark,kvk,ark".to_string(),
        )]))
        .expect("request");
        assert_eq!(request.exclude_activities, vec![PairingsActivity::Ark, PairingsActivity::Kvk]);
    }

    #[test]
    fn parse_pairings_request_parses_excluded_battles() {
        let request = parse_pairings_request(&FxHashMap::from_iter([(
            "excludeBattles".to_string(),
            "open-field,swarming,rally,garrison,swarming".to_string(),
        )]))
        .expect("request");

        assert_eq!(
            request.exclude_battles,
            vec![
                PairingsBattleType::OpenField,
                PairingsBattleType::Swarming,
                PairingsBattleType::Rally,
                PairingsBattleType::Garrison,
            ]
        );
    }

    #[test]
    fn parse_pairings_request_rejects_invalid_excluded_activity() {
        let request = parse_pairings_request(&FxHashMap::from_iter([(
            "excludeActivities".to_string(),
            "unknown".to_string(),
        )]));
        request.expect_err("input should be rejected");
    }

    #[test]
    fn parse_pairings_request_rejects_invalid_excluded_battle() {
        let request = parse_pairings_request(&FxHashMap::from_iter([(
            "excludeBattles".to_string(),
            "duel".to_string(),
        )]));
        request.expect_err("input should be rejected");
    }

    #[test]
    fn filters_trim_and_ignore_empty_values_in_first_seen_order() {
        let request = parse_pairings_request(&FxHashMap::from_iter([
            ("excludeActivities".to_string(), "  , kvk, ark, kvk ,, home ".to_string()),
            ("excludeBattles".to_string(), " , rally, open-field,,rally ".to_string()),
        ]))
        .expect("request");

        assert_eq!(
            request.exclude_activities,
            vec![PairingsActivity::Kvk, PairingsActivity::Ark, PairingsActivity::Home]
        );
        assert_eq!(
            request.exclude_battles,
            vec![PairingsBattleType::Rally, PairingsBattleType::OpenField]
        );
    }

    #[test]
    fn empty_filter_lists_and_whitespace_commander_ids_preserve_behavior() {
        let request = parse_pairing_request(&FxHashMap::from_iter([
            ("primary".to_string(), " 123 ".to_string()),
            ("secondary".to_string(), " 0 ".to_string()),
            ("excludeActivities".to_string(), ", , ".to_string()),
            ("excludeBattles".to_string(), " ".to_string()),
        ]))
        .expect("request");

        assert_eq!((request.primary_commander_id, request.secondary_commander_id), (123, 0));
        assert!(request.exclude_activities.is_empty());
        assert!(request.exclude_battles.is_empty());
    }

    #[test]
    fn filter_errors_keep_field_specific_messages() {
        for (key, value) in [("excludeActivities", "ark,unknown"), ("excludeBattles", "rally,duel")]
        {
            let err = parse_pairings_request(&FxHashMap::from_iter([(
                key.to_string(),
                value.to_string(),
            )]))
            .expect_err("invalid filter");
            assert!(
                matches!(err, ApiError::BadRequest(message) if message == format!("Invalid {key}"))
            );
        }
    }

    #[test]
    fn garrison_battle_condition_matches_sender_structure_fields() {
        assert_eq!(
            battle_type_condition(PairingsBattleType::Garrison),
            sender_garrison_condition()
        );
    }

    #[test]
    fn rally_battle_condition_excludes_sender_garrisons() {
        assert_eq!(
            battle_type_condition(PairingsBattleType::Rally),
            doc! {
                "$and": [
                    sender_not_garrison_condition(),
                    sender_rally_condition(),
                ]
            }
        );
    }

    #[test]
    fn sender_rally_conditions_use_boolean_schema() {
        assert_eq!(
            (sender_rally_condition(), sender_not_rally_condition()),
            (doc! { "sender.rally": true }, doc! { "sender.rally": { "$ne": true } },)
        );
    }

    #[test]
    fn swarming_battle_condition_requires_special_opponent_only() {
        assert_eq!(
            battle_type_condition(PairingsBattleType::Swarming),
            doc! {
                "$and": [
                    sender_not_garrison_condition(),
                    sender_not_rally_condition(),
                    opponent_rally_or_garrison_condition(),
                ]
            }
        );
    }

    #[test]
    fn open_field_battle_condition_excludes_all_special_marches() {
        assert_eq!(
            battle_type_condition(PairingsBattleType::OpenField),
            doc! {
                "$and": [
                    sender_not_garrison_condition(),
                    sender_not_rally_condition(),
                    { "$nor": [opponent_rally_or_garrison_condition()] },
                ]
            }
        );
    }
}
