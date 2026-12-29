use axum::http::StatusCode;
use rustc_hash::FxHashMap;

use crate::{
    db::{BattleListIndex, EarlyKvkSeason, ReceiverCombatIndex},
    error::ApiError,
    request_error::RequestError,
    routes::reports::common::query::{
        CommanderPair, parse_commander_pair, parse_optional_i64, parse_report_cursors,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReportsFilterType {
    Home,
    Ark,
    Kvk,
    Strife,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReportsFilterSubtype {
    EarlyKvk(EarlyKvkSeason),
    KvkSeasonOfConquest,
    ArkGoldenBattleground,
    ArkSilverBattleground,
    ArkOsirisLeague,
    ArkPracticeMatch,
    ArkCustomMatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReportsFilterSide {
    None,
    Sender,
    Opponent,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReportsGarrisonBuildingType {
    Flag,
    Fortress,
    Other,
}

/// Classifies a battle from the receiving governor's perspective.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReceiverBattleKind {
    OpenField,
    /// The receiver's field march engages an enemy rally or garrison.
    Swarming,
    Rally,
    Garrison,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ReportsRequest {
    pub before_cursor: Option<i64>,
    pub after_cursor: Option<i64>,
    pub filter_type: Option<ReportsFilterType>,
    pub filter_subtype: Option<ReportsFilterSubtype>,
    pub player_id: Option<i64>,
    pub receiver_id: Option<i64>,
    pub receiver_kind: Option<ReceiverBattleKind>,
    pub(super) commanders: Option<CommanderPair>,
    pub rally_side: ReportsFilterSide,
    pub garrison_side: ReportsFilterSide,
    pub garrison_building_type: Option<ReportsGarrisonBuildingType>,
    /// Applies the `of` filter, which excludes rallies and garrisons on either side.
    pub open_field: bool,
}

impl ReportsRequest {
    pub fn sort_direction(&self) -> i32 {
        if self.before_cursor.is_some() { 1 } else { -1 }
    }

    pub(super) fn feed_index(&self) -> Option<BattleListIndex> {
        if self.player_id.is_some() {
            return None;
        }
        if self.receiver_id.is_some() {
            // Combat tabs have smaller role indexes. Open Field needs the
            // receiver's PvP timeline, which also bounds commander lookups.
            return (self.receiver_kind == Some(ReceiverBattleKind::OpenField))
                .then_some(BattleListIndex::ReceiverPvp);
        }

        if self.filter_type == Some(ReportsFilterType::Strife) {
            return Some(BattleListIndex::Strife);
        }
        if self.garrison_side != ReportsFilterSide::None {
            return Some(if self.garrison_building_type.is_some() {
                BattleListIndex::Building
            } else {
                BattleListIndex::Garrison
            });
        }
        if self.rally_side != ReportsFilterSide::None {
            return Some(BattleListIndex::Rally);
        }

        match (self.filter_type, self.filter_subtype) {
            (Some(ReportsFilterType::Ark), _) => Some(BattleListIndex::Ark),
            (Some(ReportsFilterType::Home), _) => Some(BattleListIndex::Home),
            (Some(ReportsFilterType::Kvk), Some(ReportsFilterSubtype::EarlyKvk(season))) => {
                Some(BattleListIndex::EarlyKvk(season))
            }
            // Either-side lookups can merge the two ordered commander scans.
            _ if self.commanders.is_some() => None,
            _ => Some(BattleListIndex::Pvp),
        }
    }

    /// Returns the receiver and partial index for a list filtered by battle role.
    pub fn receiver_combat_index(&self) -> Option<(i64, ReceiverCombatIndex)> {
        let index = match self.receiver_kind? {
            ReceiverBattleKind::Rally => ReceiverCombatIndex::Rally,
            ReceiverBattleKind::Garrison | ReceiverBattleKind::Swarming => {
                ReceiverCombatIndex::RallyOrGarrison
            }
            ReceiverBattleKind::OpenField => return None,
        };

        self.receiver_id.map(|id| (id, index))
    }
}

pub(crate) fn parse_reports_request(
    params: &FxHashMap<String, String>,
) -> Result<ReportsRequest, ApiError> {
    let (before_cursor, after_cursor) = parse_report_cursors(params)?;
    let filter_type = parse_filter_type(params.get("type").map(String::as_str))?;
    let filter_subtype =
        parse_filter_subtype(filter_type, params.get("subtype").map(String::as_str))?;
    let player_id =
        parse_optional_i64(params.get("pid").map(String::as_str), "Invalid governor id")?;
    if player_id.is_some_and(|id| id <= 0) {
        return Err(ApiError::bad_request("Invalid governor id"));
    }
    let receiver_id = parse_optional_i64(
        params.get("receiver").map(String::as_str),
        "Invalid receiver governor id",
    )?;
    if receiver_id.is_some_and(|id| id <= 0) {
        return Err(ApiError::bad_request("Invalid receiver governor id"));
    }
    let commanders = parse_commander_pair(params)?;

    let rally_side = parse_filter_side(params.get("rs").map(String::as_str), "Invalid rally side")?;
    let garrison_side =
        parse_filter_side(params.get("gs").map(String::as_str), "Invalid garrison side")?;

    if sides_overlap(rally_side, garrison_side) {
        return Err(ApiError::Request(RequestError::new(
            StatusCode::BAD_REQUEST,
            "report_filters_conflict",
            "Choose different sides for rally and garrison, or remove one of those filters.",
        )));
    }

    let garrison_building_type =
        parse_garrison_building_type(params.get("gb").map(String::as_str))?;

    let open_field = match params.get("of").map(String::as_str) {
        Some("1") => true,
        None | Some("0") => false,
        Some(_) => return Err(ApiError::bad_request("Invalid open field filter")),
    };

    let has_role_filter = rally_side != ReportsFilterSide::None
        || garrison_side != ReportsFilterSide::None
        || garrison_building_type.is_some();
    if open_field && has_role_filter {
        return Err(ApiError::Request(RequestError::new(
            StatusCode::BAD_REQUEST,
            "report_filters_conflict",
            "Turn off Open Field before applying rally or garrison filters.",
        )));
    }

    let receiver_kind = match params.get("kind").map(String::as_str) {
        None => None,
        Some("open-field") => Some(ReceiverBattleKind::OpenField),
        Some("swarming") => Some(ReceiverBattleKind::Swarming),
        Some("rally") => Some(ReceiverBattleKind::Rally),
        Some("garrison") => Some(ReceiverBattleKind::Garrison),
        Some(_) => return Err(ApiError::bad_request("Invalid receiver battle kind")),
    };

    if receiver_kind.is_some() && receiver_id.is_none() {
        return Err(ApiError::Request(
            RequestError::new(
                StatusCode::BAD_REQUEST,
                "report_filter_requires_receiver",
                "Select a governor before choosing a personal battle type.",
            )
            .with_field("receiver"),
        ));
    }

    if receiver_kind.is_some() && (open_field || has_role_filter) {
        return Err(ApiError::Request(RequestError::new(
            StatusCode::BAD_REQUEST,
            "report_filters_conflict",
            "Clear the Open Field, rally, and garrison filters to use a personal battle type.",
        )));
    }

    Ok(ReportsRequest {
        before_cursor,
        after_cursor,
        filter_type,
        filter_subtype,
        player_id,
        receiver_id,
        receiver_kind,
        commanders,
        rally_side,
        garrison_side,
        garrison_building_type,
        open_field,
    })
}

fn parse_filter_subtype(
    filter_type: Option<ReportsFilterType>,
    value: Option<&str>,
) -> Result<Option<ReportsFilterSubtype>, ApiError> {
    let Some(value) = value else {
        return Ok(None);
    };

    let parsed = match (filter_type, value) {
        (Some(ReportsFilterType::Kvk), "1") => ReportsFilterSubtype::EarlyKvk(EarlyKvkSeason::One),
        (Some(ReportsFilterType::Kvk), "2") => ReportsFilterSubtype::EarlyKvk(EarlyKvkSeason::Two),
        (Some(ReportsFilterType::Kvk), "3") => {
            ReportsFilterSubtype::EarlyKvk(EarlyKvkSeason::Three)
        }
        (Some(ReportsFilterType::Kvk), "100") => ReportsFilterSubtype::KvkSeasonOfConquest,
        (Some(ReportsFilterType::Ark), "1") => ReportsFilterSubtype::ArkGoldenBattleground,
        (Some(ReportsFilterType::Ark), "6") => ReportsFilterSubtype::ArkSilverBattleground,
        (Some(ReportsFilterType::Ark), "3") => ReportsFilterSubtype::ArkOsirisLeague,
        (Some(ReportsFilterType::Ark), "2") => ReportsFilterSubtype::ArkPracticeMatch,
        (Some(ReportsFilterType::Ark), "5") => ReportsFilterSubtype::ArkCustomMatch,
        _ => {
            return Err(ApiError::Request(
                RequestError::new(
                    StatusCode::BAD_REQUEST,
                    "report_subtype_invalid",
                    "Choose a subtype available for the selected report type, or clear the subtype filter.",
                )
                .with_field("subtype"),
            ));
        }
    };

    Ok(Some(parsed))
}

fn parse_filter_type(value: Option<&str>) -> Result<Option<ReportsFilterType>, ApiError> {
    let Some(value) = value else {
        return Ok(None);
    };

    let parsed = match value {
        "home" => ReportsFilterType::Home,
        "ark" => ReportsFilterType::Ark,
        "kvk" => ReportsFilterType::Kvk,
        "strife" => ReportsFilterType::Strife,
        _ => return Err(ApiError::bad_request("Invalid type")),
    };

    Ok(Some(parsed))
}

fn parse_filter_side(
    value: Option<&str>,
    error_message: &'static str,
) -> Result<ReportsFilterSide, ApiError> {
    match value {
        None | Some("none") => Ok(ReportsFilterSide::None),
        Some("sender") => Ok(ReportsFilterSide::Sender),
        Some("opponent") => Ok(ReportsFilterSide::Opponent),
        Some("both") => Ok(ReportsFilterSide::Both),
        _ => Err(ApiError::bad_request(error_message)),
    }
}

fn parse_garrison_building_type(
    value: Option<&str>,
) -> Result<Option<ReportsGarrisonBuildingType>, ApiError> {
    match value {
        None => Ok(None),
        Some("flag") => Ok(Some(ReportsGarrisonBuildingType::Flag)),
        Some("fortress") => Ok(Some(ReportsGarrisonBuildingType::Fortress)),
        Some("other") => Ok(Some(ReportsGarrisonBuildingType::Other)),
        _ => Err(ApiError::bad_request("Invalid garrison building")),
    }
}

fn sides_overlap(a: ReportsFilterSide, b: ReportsFilterSide) -> bool {
    a != ReportsFilterSide::None
        && b != ReportsFilterSide::None
        && (a == b || a == ReportsFilterSide::Both || b == ReportsFilterSide::Both)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_same_commander_in_both_slots() {
        parse_reports_request(&FxHashMap::from_iter([
            ("pc".to_owned(), "103".to_owned()),
            ("sc".to_owned(), "103".to_owned()),
        ]))
        .expect_err("a commander cannot occupy both slots");
    }

    #[test]
    fn rejects_invalid_commander_ids() {
        for slot in ["pc", "sc"] {
            for id in ["", "0", "-1", "3.5", "bad", "9223372036854775808"] {
                parse_reports_request(&FxHashMap::from_iter([(slot.to_owned(), id.to_owned())]))
                    .expect_err("commander ids must be positive integers");
            }
        }
    }

    #[test]
    fn parses_receiver_governor_id_separately_from_participant() {
        let parsed = parse_reports_request(&FxHashMap::from_iter([(
            "receiver".to_string(),
            "123".to_string(),
        )]))
        .expect("valid receiver");

        assert_eq!(parsed.receiver_id, Some(123));
        assert_eq!(parsed.player_id, None);
    }

    #[test]
    fn rejects_invalid_receiver_governor_id() {
        for value in ["", "abc", "player_123", "0", "-1", "9223372036854775808"] {
            parse_reports_request(&FxHashMap::from_iter([(
                "receiver".to_string(),
                value.to_string(),
            )]))
            .expect_err("invalid receiver should be rejected");
        }
    }

    #[test]
    fn parses_receiver_battle_kinds() {
        for (value, kind) in [
            ("open-field", ReceiverBattleKind::OpenField),
            ("swarming", ReceiverBattleKind::Swarming),
            ("rally", ReceiverBattleKind::Rally),
            ("garrison", ReceiverBattleKind::Garrison),
        ] {
            let request = parse_reports_request(&FxHashMap::from_iter([
                ("receiver".to_string(), "123".to_string()),
                ("kind".to_string(), value.to_string()),
            ]))
            .expect("valid receiver battle kind");

            assert_eq!(request.receiver_kind, Some(kind));
        }
    }

    #[test]
    fn rejects_receiver_battle_kind_without_receiver() {
        parse_reports_request(&FxHashMap::from_iter([("kind".to_string(), "rally".to_string())]))
            .expect_err("battle kind without a receiver should be rejected");
    }

    #[test]
    fn rejects_invalid_receiver_battle_kind() {
        parse_reports_request(&FxHashMap::from_iter([
            ("receiver".to_string(), "123".to_string()),
            ("kind".to_string(), "invalid".to_string()),
        ]))
        .expect_err("unsupported battle kind should be rejected");
    }

    #[test]
    fn rejects_combining_receiver_battle_kind_with_side_filters() {
        for (key, value) in [("of", "1"), ("rs", "both"), ("gs", "sender"), ("gb", "flag")] {
            parse_reports_request(&FxHashMap::from_iter([
                ("receiver".to_string(), "123".to_string()),
                ("kind".to_string(), "swarming".to_string()),
                (key.to_string(), value.to_string()),
            ]))
            .expect_err("battle kind with a side filter should be rejected");
        }
    }

    #[test]
    fn parses_filter_side() {
        let parsed = parse_reports_request(&FxHashMap::from_iter([
            ("rs".to_string(), "sender".to_string()),
            ("gs".to_string(), "none".to_string()),
        ]))
        .expect("parsed request");
        assert_eq!(parsed.rally_side, ReportsFilterSide::Sender);
        assert_eq!(parsed.garrison_side, ReportsFilterSide::None);
    }

    #[test]
    fn rejects_unknown_role_sides_and_building_types() {
        for key in ["rs", "gs", "gb"] {
            let params = FxHashMap::from_iter([(key.to_owned(), "invalid".to_owned())]);
            assert!(
                matches!(parse_reports_request(&params), Err(ApiError::BadRequest(_))),
                "{key}"
            );
        }
    }

    #[test]
    fn rejects_non_numeric_cursor() {
        let result = parse_reports_request(&FxHashMap::from_iter([(
            "after".to_string(),
            "abc".to_string(),
        )]));
        result.expect_err("input should be rejected");
    }

    #[test]
    fn parses_open_field() {
        for (value, enabled) in [("1", true), ("0", false)] {
            let request = parse_reports_request(&FxHashMap::from_iter([(
                "of".to_string(),
                value.to_string(),
            )]))
            .expect("valid open field filter");

            assert_eq!(request.open_field, enabled);
        }

        let default_request = parse_reports_request(&FxHashMap::default()).expect("valid defaults");
        assert!(!default_request.open_field);
    }

    #[test]
    fn rejects_invalid_open_field() {
        parse_reports_request(&FxHashMap::from_iter([("of".to_string(), "invalid".to_string())]))
            .expect_err("unsupported open field filter should be rejected");
    }

    #[test]
    fn rejects_open_field_with_rally_or_garrison() {
        for (key, value) in [("rs", "sender"), ("gs", "both"), ("gb", "flag")] {
            parse_reports_request(&FxHashMap::from_iter([
                ("of".to_string(), "1".to_string()),
                (key.to_string(), value.to_string()),
            ]))
            .expect_err("open field with rally or garrison should be rejected");
        }
    }

    #[test]
    fn rally_and_garrison_must_be_on_opposite_sides() {
        for rally in ["sender", "opponent", "both"] {
            for garrison in ["sender", "opponent", "both"] {
                let params = FxHashMap::from_iter([
                    ("rs".to_owned(), rally.to_owned()),
                    ("gs".to_owned(), garrison.to_owned()),
                ]);
                let opposite =
                    matches!((rally, garrison), ("sender", "opponent") | ("opponent", "sender"));
                assert_eq!(
                    parse_reports_request(&params).is_ok(),
                    opposite,
                    "{rally} / {garrison}"
                );
            }
        }
    }

    #[test]
    fn parses_type_scoped_subtypes() {
        let kvk = parse_reports_request(&FxHashMap::from_iter([
            ("type".to_string(), "kvk".to_string()),
            ("subtype".to_string(), "100".to_string()),
        ]))
        .expect("parsed KVK subtype");
        assert_eq!(kvk.filter_subtype, Some(ReportsFilterSubtype::KvkSeasonOfConquest));

        let ark = parse_reports_request(&FxHashMap::from_iter([
            ("type".to_string(), "ark".to_string()),
            ("subtype".to_string(), "6".to_string()),
        ]))
        .expect("parsed Ark subtype");
        assert_eq!(ark.filter_subtype, Some(ReportsFilterSubtype::ArkSilverBattleground));
    }

    #[test]
    fn rejects_subtype_without_matching_type() {
        let result = parse_reports_request(&FxHashMap::from_iter([(
            "subtype".to_string(),
            "1".to_string(),
        )]));
        result.expect_err("input should be rejected");
    }
}
