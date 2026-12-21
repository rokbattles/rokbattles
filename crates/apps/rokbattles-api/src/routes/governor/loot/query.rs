use rustc_hash::FxHashMap;

use crate::{
    error::ApiError,
    routes::governor::{common::parse_default_governor_date_range, date_range::GovernorDateRange},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BarbarianLootNpc {
    Barbarians,
    Marauders,
}

#[derive(Debug, Clone)]
pub(crate) struct BarbarianLootRequest {
    pub range: GovernorDateRange,
    pub npc: BarbarianLootNpc,
    pub levels: Vec<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FortLootNpc {
    BarbarianForts,
    MarauderEncampments,
}

#[derive(Debug, Clone)]
pub(crate) struct FortLootRequest {
    pub range: GovernorDateRange,
    pub npc: FortLootNpc,
    pub level: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BaulurLootNpc {
    IronhandBaulur,
    MiserKhaolak,
}

#[derive(Debug, Clone)]
pub(crate) struct BaulurLootRequest {
    pub range: GovernorDateRange,
    pub npc: BaulurLootNpc,
}

#[derive(Debug, Clone)]
pub(crate) struct KaharTreasureLootRequest {
    pub range: GovernorDateRange,
}

#[derive(Debug, Clone)]
pub(crate) struct KaruakCeremonyLootRequest {
    pub range: GovernorDateRange,
    pub boss_id: i64,
}

#[derive(Debug, Clone)]
pub(crate) struct LoharTrialLootRequest {
    pub range: GovernorDateRange,
    pub npc_id: i64,
}

pub(crate) fn parse_lohar_trial_loot_request(
    params: &FxHashMap<String, String>,
) -> Result<LoharTrialLootRequest, ApiError> {
    let range = parse_default_governor_date_range(params)?;
    let npc_id =
        match params.get("type").map(|value| value.trim()).filter(|value| !value.is_empty()) {
            Some("junior-lohar") | None => 111,
            Some("dauntless-lohar") => 112,
            Some(_) => return Err(ApiError::bad_request("Invalid type")),
        };

    Ok(LoharTrialLootRequest { range, npc_id })
}

const KARUAK_BOSSES: [(&str, i64); 5] = [
    ("bladefist-andaal", 30_001),
    ("bearkeeper-lukor", 30_002),
    ("bruteshield-murdos", 30_003),
    ("warmender-pache", 30_004),
    ("solon-por", 30_005),
];

pub(crate) fn parse_barbarian_loot_request(
    params: &FxHashMap<String, String>,
) -> Result<BarbarianLootRequest, ApiError> {
    let range = parse_default_governor_date_range(params)?;
    let npc = match params.get("type").map(|value| value.trim()).filter(|value| !value.is_empty()) {
        Some("barbarians") | None => BarbarianLootNpc::Barbarians,
        Some("marauders") => BarbarianLootNpc::Marauders,
        Some(_) => return Err(ApiError::bad_request("Invalid type")),
    };
    let levels = parse_levels(params, "level")?;
    validate_barbarian_levels(npc, &levels)?;

    Ok(BarbarianLootRequest { range, npc, levels })
}

pub(crate) fn parse_fort_loot_request(
    params: &FxHashMap<String, String>,
) -> Result<FortLootRequest, ApiError> {
    let range = parse_default_governor_date_range(params)?;
    let npc = match params.get("type").map(|value| value.trim()).filter(|value| !value.is_empty()) {
        Some("barbarian-forts") | None => FortLootNpc::BarbarianForts,
        Some("marauder-encampments") => FortLootNpc::MarauderEncampments,
        Some(_) => return Err(ApiError::bad_request("Invalid type")),
    };
    let levels = parse_levels(params, "level")?;
    if levels.len() > 1 {
        return Err(ApiError::bad_request("Only one level can be selected"));
    }
    let level = levels.first().copied();
    validate_fort_level(npc, level)?;

    Ok(FortLootRequest { range, npc, level })
}

pub(crate) fn parse_baulur_loot_request(
    params: &FxHashMap<String, String>,
) -> Result<BaulurLootRequest, ApiError> {
    let range = parse_default_governor_date_range(params)?;
    let npc = match params.get("type").map(|value| value.trim()).filter(|value| !value.is_empty()) {
        Some("ironhand-baulur") | None => BaulurLootNpc::IronhandBaulur,
        Some("miser-khaolak") => BaulurLootNpc::MiserKhaolak,
        Some(_) => return Err(ApiError::bad_request("Invalid type")),
    };

    Ok(BaulurLootRequest { range, npc })
}

pub(crate) fn parse_kahar_treasure_loot_request(
    params: &FxHashMap<String, String>,
) -> Result<KaharTreasureLootRequest, ApiError> {
    let range = parse_default_governor_date_range(params)?;
    Ok(KaharTreasureLootRequest { range })
}

pub(crate) fn parse_karuak_ceremony_loot_request(
    params: &FxHashMap<String, String>,
) -> Result<KaruakCeremonyLootRequest, ApiError> {
    let range = parse_default_governor_date_range(params)?;
    let selected = params.get("type").map(String::as_str).unwrap_or(KARUAK_BOSSES[0].0);
    let boss_id = KARUAK_BOSSES
        .iter()
        .find_map(|(key, id)| (*key == selected).then_some(*id))
        .ok_or_else(|| ApiError::bad_request("Invalid type"))?;

    Ok(KaruakCeremonyLootRequest { range, boss_id })
}

fn parse_levels(params: &FxHashMap<String, String>, key: &str) -> Result<Vec<i32>, ApiError> {
    let Some(raw) = params.get(key).map(|value| value.trim()).filter(|value| !value.is_empty())
    else {
        return Ok(Vec::new());
    };

    // Sort and deduplicate once rather than scanning the previous levels for every value.
    let mut levels = raw
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| {
            value
                .parse::<i32>()
                .map_err(|_error| ApiError::bad_request(format!("Invalid {key}")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    levels.sort_unstable();
    levels.dedup();

    Ok(levels)
}

fn validate_barbarian_levels(npc: BarbarianLootNpc, levels: &[i32]) -> Result<(), ApiError> {
    for level in levels {
        let valid = match npc {
            BarbarianLootNpc::Barbarians => (1..=55).contains(level),
            BarbarianLootNpc::Marauders => matches!(level, 1 | 41),
        };
        if !valid {
            return Err(ApiError::bad_request("Invalid level"));
        }
    }

    Ok(())
}

fn validate_fort_level(npc: FortLootNpc, level: Option<i32>) -> Result<(), ApiError> {
    let Some(level) = level else {
        return Ok(());
    };
    let valid = match npc {
        FortLootNpc::BarbarianForts => (1..=15).contains(&level),
        FortLootNpc::MarauderEncampments => matches!(level, 1 | 11),
    };
    if valid { Ok(()) } else { Err(ApiError::bad_request("Invalid level")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_barbarian_loot_request_defaults_to_barbarians_all_levels() {
        let request = parse_barbarian_loot_request(&date_params()).expect("request");

        assert_eq!(request.npc, BarbarianLootNpc::Barbarians);
        assert!(request.levels.is_empty());
        assert_eq!(request.range.start, "2025-02-03");
        assert_eq!(request.range.end, "2025-02-04");
    }

    #[test]
    fn parse_barbarian_loot_request_allows_multiple_distinct_levels() {
        let mut params = date_params();
        params.insert("level".to_string(), "41,1,41".to_string());

        let request = parse_barbarian_loot_request(&params).expect("request");

        assert_eq!(request.levels, vec![1, 41]);
    }

    #[test]
    fn levels_are_sorted_and_deduplicated_even_for_large_input() {
        let mut raw = (1..=2000).rev().map(|value| value.to_string()).collect::<Vec<_>>().join(",");
        raw.push_str(", 2000, , 1");

        let params = FxHashMap::from_iter([("level".to_string(), raw)]);
        assert_eq!(parse_levels(&params, "level").expect("levels"), (1..=2000).collect::<Vec<_>>());
    }

    #[test]
    fn malformed_levels_return_the_existing_bad_request() {
        let mut params = date_params();
        params.insert("level".to_string(), " , 41, invalid ".to_string());

        let error = parse_barbarian_loot_request(&params).expect_err("invalid level");
        assert!(matches!(error, ApiError::BadRequest(message) if message == "Invalid level"));
    }

    #[test]
    fn repeated_fort_level_is_still_a_single_selection() {
        let mut params = date_params();
        params.insert("level".to_string(), " 1,1, ,1".to_string());

        let request = parse_fort_loot_request(&params).expect("request");
        assert_eq!(request.level, Some(1));
    }

    #[test]
    fn parse_barbarian_loot_request_rejects_invalid_marauder_level() {
        let mut params = date_params();
        params.insert("type".to_string(), "marauders".to_string());
        params.insert("level".to_string(), "2".to_string());

        parse_barbarian_loot_request(&params).expect_err("input should be rejected");
    }

    #[test]
    fn parse_fort_loot_request_rejects_multiple_levels() {
        let mut params = date_params();
        params.insert("level".to_string(), "1,2".to_string());

        parse_fort_loot_request(&params).expect_err("input should be rejected");
    }

    #[test]
    fn parse_baulur_loot_request_defaults_to_ironhand_baulur() {
        let request = parse_baulur_loot_request(&date_params()).expect("request");

        assert_eq!(request.npc, BaulurLootNpc::IronhandBaulur);
    }

    #[test]
    fn parse_kahar_treasure_loot_request_accepts_date_filters() {
        let request = parse_kahar_treasure_loot_request(&date_params()).expect("request");

        assert_eq!(request.range.start, "2025-02-03");
        assert_eq!(request.range.end, "2025-02-04");
    }

    #[test]
    fn parse_karuak_ceremony_loot_request_selects_each_boss() {
        for (key, boss_id) in KARUAK_BOSSES {
            let mut params = date_params();
            params.insert("type".to_string(), key.to_string());
            let request = parse_karuak_ceremony_loot_request(&params).expect("request");
            assert_eq!(request.boss_id, boss_id);
        }
    }

    #[test]
    fn parse_kahar_treasure_loot_request_ignores_type_filter() {
        let mut params = date_params();
        params.insert("type".to_string(), "baulurs".to_string());

        let request = parse_kahar_treasure_loot_request(&params).expect("request");

        assert_eq!(request.range.start, "2025-02-03");
        assert_eq!(request.range.end, "2025-02-04");
    }

    #[test]
    fn parse_lohar_trial_defaults_to_junior_and_accepts_both_npcs() {
        let request = parse_lohar_trial_loot_request(&date_params()).expect("request");
        assert_eq!(request.npc_id, 111);
        assert_eq!(request.range.start, "2025-02-03");
        assert_eq!(request.range.end, "2025-02-04");
        for (key, id) in [("junior-lohar", 111), ("dauntless-lohar", 112)] {
            let mut params = date_params();
            params.insert("type".into(), key.into());
            assert_eq!(parse_lohar_trial_loot_request(&params).expect("request").npc_id, id);
        }
    }

    #[test]
    fn parse_lohar_trial_rejects_unknown_npc() {
        let mut params = date_params();
        params.insert("type".into(), "barbarians".into());
        parse_lohar_trial_loot_request(&params).expect_err("unknown NPC should be rejected");
    }

    fn date_params() -> FxHashMap<String, String> {
        FxHashMap::from_iter([
            ("start".to_string(), "2025-02-03".to_string()),
            ("end".to_string(), "2025-02-04".to_string()),
        ])
    }
}
