use mongodb::bson::{Bson, Document, doc};
use rokbattles_bson::{
    bson_to_i64_exact, nested_array, nested_bool, nested_document, nested_i64, nested_i64_exact,
    nested_str, nested_string,
};

use super::{
    commander_skins::map_commander_skins,
    map_context::BattleMapContext,
    stratagems::resolve_battle_effects,
    structure_override::resolve_avatar_override,
    types::{
        BattleReportAlliance, BattleReportArmament, BattleReportAttack, BattleReportAuxiliarySkill,
        BattleReportBattleResult, BattleReportBattleResults, BattleReportCastle,
        BattleReportCommander, BattleReportCommanderSet, BattleReportCommanderSkill,
        BattleReportDetail, BattleReportMetadata, BattleReportNpc, BattleReportOpponent,
        BattleReportPlayer, BattleReportRelic, BattleReportSummary, BattleReportSummaryEntry,
        BattleReportSupportSkill, BattleReportSupportSkills, BattleReportSupremeStrife,
        BattleReportTimeline,
    },
};
use crate::db::exclude_test_reports_filter;

pub(super) fn build_battle_detail_filter(report_id: &str) -> Document {
    doc! {
        "$and": [
            exclude_test_reports_filter(),
            { "metadata.mail_id": report_id },
        ]
    }
}

pub(super) fn build_battle_detail_projection(include_rgi: bool) -> Document {
    let mut projection = Document::new();
    projection.insert("_id", 0);

    for field in [
        "metadata.mail_id",
        "metadata.mail_time",
        "metadata.gs_id",
        "metadata.mail_role",
        "metadata.kvk",
        "metadata.schema",
        "sender.player_id",
        "sender.kingdom_id",
        "sender.player_name",
        "sender.alliance.abbreviation",
        "sender.avatar_url",
        "sender.frame_url",
        "sender.tracking_key",
        "sender.rally",
        "sender.alliance_building_id",
        "sender.character_type",
        "sender.is_turret",
        "sender.is_outpost",
        "sender.structure_id",
        "sender.castle.x",
        "sender.castle.y",
        "sender.app_uid",
        "sender.support_skills.enable",
        "sender.support_skills.skills.hero_id",
        "sender.support_skills.skills.skill_id",
        "sender.support_skills.skills.skill_level",
        "sender.auxiliary_skills.hero_id",
        "sender.auxiliary_skills.level",
        "sender.auxiliary_skills.skill_id",
        "sender.supreme_strife.talents",
        "sender.supreme_strife.battle_id",
        "sender.supreme_strife.team_id",
        "sender.commanders.primary.id",
        "sender.commanders.primary.awakened",
        "sender.commanders.primary.skins",
        "sender.commanders.primary.level",
        "sender.commanders.primary.formation",
        "sender.commanders.primary.equipment",
        "sender.commanders.primary.relics.id",
        "sender.commanders.primary.skills.id",
        "sender.commanders.primary.skills.level",
        "sender.commanders.primary.armaments.id",
        "sender.commanders.primary.armaments.configuration",
        "sender.commanders.primary.armaments.affix",
        "sender.commanders.primary.armaments.buffs",
        "sender.commanders.secondary.id",
        "sender.commanders.secondary.awakened",
        "sender.commanders.secondary.skins",
        "sender.commanders.secondary.level",
        "sender.commanders.secondary.skills.id",
        "sender.commanders.secondary.skills.level",
        "sender.commanders.secondary.equipment",
        "sender.commanders.secondary.relics.id",
        "sender.commanders.secondary.armaments.affix",
        "sender.commanders.secondary.armaments.buffs",
        "summary.sender.kill_points",
        "summary.sender.dead",
        "summary.sender.severely_wounded",
        "summary.sender.slightly_wounded",
        "summary.sender.remaining",
        "summary.sender.troop_units",
        "summary.opponent.kill_points",
        "summary.opponent.dead",
        "summary.opponent.severely_wounded",
        "summary.opponent.slightly_wounded",
        "summary.opponent.remaining",
        "summary.opponent.troop_units",
        "timeline.start_timestamp",
        "timeline.start_tick",
        "opponents.player_id",
        "opponents.kingdom_id",
        "opponents.start_tick",
        "opponents.end_tick",
        "opponents.attack.x",
        "opponents.attack.y",
        "opponents.npc.type",
        "opponents.npc.b_type",
        "opponents.player_name",
        "opponents.alliance.abbreviation",
        "opponents.avatar_url",
        "opponents.frame_url",
        "opponents.rally",
        "opponents.alliance_building_id",
        "opponents.character_type",
        "opponents.is_turret",
        "opponents.is_outpost",
        "opponents.structure_id",
        "opponents.castle.x",
        "opponents.castle.y",
        "opponents.app_uid",
        "opponents.tracking_key",
        "opponents.support_skills.enable",
        "opponents.support_skills.skills.hero_id",
        "opponents.support_skills.skills.skill_id",
        "opponents.support_skills.skills.skill_level",
        "opponents.auxiliary_skills.hero_id",
        "opponents.auxiliary_skills.level",
        "opponents.auxiliary_skills.skill_id",
        "opponents.supreme_strife.talents",
        "opponents.commanders.primary.id",
        "opponents.commanders.primary.awakened",
        "opponents.commanders.primary.skins",
        "opponents.commanders.primary.level",
        "opponents.commanders.primary.formation",
        "opponents.commanders.primary.equipment",
        "opponents.commanders.primary.relics.id",
        "opponents.commanders.primary.skills.id",
        "opponents.commanders.primary.skills.level",
        "opponents.commanders.primary.armaments.id",
        "opponents.commanders.primary.armaments.configuration",
        "opponents.commanders.primary.armaments.affix",
        "opponents.commanders.primary.armaments.buffs",
        "opponents.commanders.secondary.id",
        "opponents.commanders.secondary.awakened",
        "opponents.commanders.secondary.skins",
        "opponents.commanders.secondary.level",
        "opponents.commanders.secondary.skills.id",
        "opponents.commanders.secondary.skills.level",
        "opponents.commanders.secondary.equipment",
        "opponents.commanders.secondary.relics.id",
        "opponents.commanders.secondary.armaments.affix",
        "opponents.commanders.secondary.armaments.buffs",
        "opponents.battle_results.sender.reinforcements_join",
        "opponents.battle_results.sender.reinforcements_leave",
        "opponents.battle_results.sender.kill_points",
        "opponents.battle_results.sender.acclaim",
        "opponents.battle_results.sender.severely_wounded",
        "opponents.battle_results.sender.slightly_wounded",
        "opponents.battle_results.sender.remaining",
        "opponents.battle_results.sender.dead",
        "opponents.battle_results.sender.heal",
        "opponents.battle_results.sender.troop_units",
        "opponents.battle_results.sender.troop_units_max",
        "opponents.battle_results.sender.power",
        "opponents.battle_results.sender.attack_power",
        "opponents.battle_results.sender.skill_power",
        "opponents.battle_results.opponent.reinforcements_join",
        "opponents.battle_results.opponent.reinforcements_leave",
        "opponents.battle_results.opponent.kill_points",
        "opponents.battle_results.opponent.acclaim",
        "opponents.battle_results.opponent.severely_wounded",
        "opponents.battle_results.opponent.slightly_wounded",
        "opponents.battle_results.opponent.remaining",
        "opponents.battle_results.opponent.dead",
        "opponents.battle_results.opponent.heal",
        "opponents.battle_results.opponent.troop_units",
        "opponents.battle_results.opponent.troop_units_max",
        "opponents.battle_results.opponent.power",
        "opponents.battle_results.opponent.attack_power",
        "opponents.battle_results.opponent.skill_power",
        "opponents.battle_effects",
    ] {
        projection.insert(field, 1);
    }

    if include_rgi {
        for field in [
            "sender.camp_id",
            "sender.server_season",
            "opponents.camp_id",
            "timeline.sampling.tick",
            "timeline.sampling.count",
            "timeline.events.tick",
            "timeline.events.type",
            "timeline.events.count",
        ] {
            projection.insert(field, 1);
        }
    }
    projection
}

pub(super) fn map_battle_detail_document(document: &Document) -> Option<BattleReportDetail> {
    let report_schema = nested_i64_exact(document, &["metadata", "schema"]);
    let metadata = map_detail_metadata(document)?;

    Some(BattleReportDetail {
        rgi: None,
        prokingdoms_url: BattleMapContext::from_document(document, metadata.mail_time)
            .prokingdoms_url(),
        metadata,
        sender: map_detail_player(nested_document(document, &["sender"]), report_schema),
        summary: map_detail_summary(nested_document(document, &["summary"])),
        opponents: map_detail_opponents(document, report_schema),
        timeline: map_detail_timeline(nested_document(document, &["timeline"])),
    })
}

fn map_detail_metadata(document: &Document) -> Option<BattleReportMetadata> {
    Some(BattleReportMetadata {
        mail_id: nested_str(document, &["metadata", "mail_id"])?.to_string(),
        mail_time: nested_i64(document, &["metadata", "mail_time"])?,
        mail_role: nested_string(document, &["metadata", "mail_role"]),
        kvk: nested_bool(document, &["metadata", "kvk"]),
    })
}

fn map_detail_player(
    document: Option<&Document>,
    report_schema: Option<i64>,
) -> BattleReportPlayer {
    let Some(document) = document else {
        return BattleReportPlayer::default();
    };
    let avatar_override = resolve_avatar_override(document, report_schema);
    let has_avatar_override = avatar_override.is_some();
    let (avatar_url, frame_url) = avatar_override.map_or_else(
        || (nested_string(document, &["avatar_url"]), nested_string(document, &["frame_url"])),
        |avatar_url| {
            (
                Some(avatar_url),
                Some("https://imimg.lilithcdn.com/roc/img_ProfileBg220x220_a.png".to_string()),
            )
        },
    );

    BattleReportPlayer {
        player_id: nested_i64_exact(document, &["player_id"]).unwrap_or_default(),
        player_name: nested_string(document, &["player_name"]).unwrap_or_default(),
        alliance: BattleReportAlliance {
            abbreviation: nested_string(document, &["alliance", "abbreviation"])
                .unwrap_or_default(),
        },
        avatar_url,
        frame_url,
        avatar_override: has_avatar_override,
        tracking_key: nested_string(document, &["tracking_key"]),
        rally: nested_bool(document, &["rally"]),
        alliance_building_id: nested_i64_exact(document, &["alliance_building_id"]),
        castle: BattleReportCastle {
            x: nested_i64(document, &["castle", "x"]).unwrap_or_default(),
            y: nested_i64(document, &["castle", "y"]).unwrap_or_default(),
        },
        app_uid: nested_i64_exact(document, &["app_uid"]),
        commanders: map_detail_commanders(document),
        support_skills: map_detail_support_skills(nested_document(document, &["support_skills"])),
        auxiliary_skills: map_detail_auxiliary_skills(document),
        supreme_strife: map_detail_supreme_strife(document),
    }
}

fn map_detail_supreme_strife(document: &Document) -> Option<BattleReportSupremeStrife> {
    let talents = nested_array(document, &["supreme_strife", "talents"])?
        .iter()
        .filter_map(bson_to_i64_exact)
        .filter(|id| *id > 0)
        .collect::<Vec<_>>();

    (!talents.is_empty()).then_some(BattleReportSupremeStrife { talents })
}

fn map_detail_commanders(document: &Document) -> BattleReportCommanderSet {
    BattleReportCommanderSet {
        primary: map_detail_commander(nested_document(document, &["commanders", "primary"])),
        secondary: map_detail_commander(nested_document(document, &["commanders", "secondary"])),
    }
}

fn map_detail_commander(document: Option<&Document>) -> BattleReportCommander {
    let Some(document) = document else {
        return BattleReportCommander::default();
    };

    BattleReportCommander {
        id: nested_i64_exact(document, &["id"]),
        awakened: nested_bool(document, &["awakened"]),
        skins: map_commander_skins(nested_document(document, &["skins"])),
        level: nested_i64_exact(document, &["level"]),
        formation: nested_i64_exact(document, &["formation"]),
        equipment: nested_string(document, &["equipment"]),
        relics: map_detail_relics(document),
        skills: map_detail_skills(document),
        armaments: map_detail_armaments(document),
    }
}

fn map_detail_relics(document: &Document) -> Vec<BattleReportRelic> {
    let Some(relics) = nested_array(document, &["relics"]) else {
        return Vec::new();
    };

    relics
        .iter()
        .filter_map(Bson::as_document)
        .filter_map(|relic| nested_i64_exact(relic, &["id"]).map(|id| BattleReportRelic { id }))
        .collect()
}

fn map_detail_skills(document: &Document) -> Vec<BattleReportCommanderSkill> {
    let Some(skills) = nested_array(document, &["skills"]) else {
        return Vec::new();
    };

    skills
        .iter()
        .filter_map(Bson::as_document)
        .map(|skill| BattleReportCommanderSkill {
            id: nested_i64_exact(skill, &["id"]).unwrap_or_default(),
            level: nested_i64_exact(skill, &["level"]).unwrap_or_default(),
        })
        .collect()
}

fn map_detail_armaments(document: &Document) -> Vec<BattleReportArmament> {
    let Some(armaments) = nested_array(document, &["armaments"]) else {
        return Vec::new();
    };

    armaments
        .iter()
        .filter_map(Bson::as_document)
        .map(|armament| BattleReportArmament {
            id: nested_i64_exact(armament, &["id"]),
            configuration: nested_i64_exact(armament, &["configuration"]),
            affix: nested_string(armament, &["affix"]),
            buffs: nested_string(armament, &["buffs"]),
        })
        .collect()
}

fn map_detail_support_skills(document: Option<&Document>) -> BattleReportSupportSkills {
    let Some(document) = document else {
        return BattleReportSupportSkills::default();
    };

    BattleReportSupportSkills {
        enable: nested_bool(document, &["enable"]),
        skills: map_detail_support_skill_entries(document),
    }
}

fn map_detail_support_skill_entries(document: &Document) -> Vec<BattleReportSupportSkill> {
    let Some(skills) = nested_array(document, &["skills"]) else {
        return Vec::new();
    };

    skills
        .iter()
        .filter_map(Bson::as_document)
        .map(|skill| BattleReportSupportSkill {
            hero_id: nested_i64_exact(skill, &["hero_id"]).unwrap_or_default(),
            skill_id: nested_i64_exact(skill, &["skill_id"]).unwrap_or_default(),
            skill_level: nested_i64_exact(skill, &["skill_level"]).unwrap_or_default(),
        })
        .collect()
}

fn map_detail_auxiliary_skills(document: &Document) -> Vec<BattleReportAuxiliarySkill> {
    let Some(skills) = nested_array(document, &["auxiliary_skills"]) else {
        return Vec::new();
    };

    skills
        .iter()
        .filter_map(Bson::as_document)
        .map(|skill| BattleReportAuxiliarySkill {
            hero_id: nested_i64_exact(skill, &["hero_id"]).unwrap_or_default(),
            level: nested_i64_exact(skill, &["level"]).unwrap_or_default(),
            skill_id: nested_i64_exact(skill, &["skill_id"]).unwrap_or_default(),
        })
        .collect()
}

fn map_detail_summary(document: Option<&Document>) -> BattleReportSummary {
    let Some(document) = document else {
        return BattleReportSummary::default();
    };

    BattleReportSummary {
        sender: map_detail_summary_entry(nested_document(document, &["sender"])),
        opponent: map_detail_summary_entry(nested_document(document, &["opponent"])),
    }
}

fn map_detail_summary_entry(document: Option<&Document>) -> BattleReportSummaryEntry {
    let Some(document) = document else {
        return BattleReportSummaryEntry::default();
    };

    BattleReportSummaryEntry {
        kill_points: nested_i64(document, &["kill_points"]),
        dead: nested_i64(document, &["dead"]),
        severely_wounded: nested_i64(document, &["severely_wounded"]),
        slightly_wounded: nested_i64(document, &["slightly_wounded"]),
        remaining: nested_i64(document, &["remaining"]),
        troop_units: nested_i64(document, &["troop_units"]),
    }
}

fn map_detail_opponents(
    document: &Document,
    report_schema: Option<i64>,
) -> Vec<BattleReportOpponent> {
    let Some(opponents) = nested_array(document, &["opponents"]) else {
        return Vec::new();
    };

    opponents
        .iter()
        .filter_map(Bson::as_document)
        .map(|opponent| map_detail_opponent(opponent, report_schema))
        .collect()
}

fn map_detail_opponent(document: &Document, report_schema: Option<i64>) -> BattleReportOpponent {
    let base = map_detail_player(Some(document), report_schema);
    let start_tick = nested_i64(document, &["start_tick"]).unwrap_or_default();
    let battle_results = map_detail_battle_results(nested_document(document, &["battle_results"]));
    let battle_effects = resolve_battle_effects(document, report_schema, &battle_results);

    BattleReportOpponent {
        player_id: base.player_id,
        player_name: base.player_name,
        alliance: base.alliance,
        avatar_url: base.avatar_url,
        frame_url: base.frame_url,
        avatar_override: base.avatar_override,
        tracking_key: base.tracking_key,
        rally: base.rally,
        alliance_building_id: base.alliance_building_id,
        castle: base.castle,
        app_uid: base.app_uid,
        commanders: base.commanders,
        support_skills: base.support_skills,
        auxiliary_skills: base.auxiliary_skills,
        supreme_strife: base.supreme_strife,
        start_tick,
        end_tick: nested_i64(document, &["end_tick"]).unwrap_or(start_tick),
        attack: BattleReportAttack {
            x: nested_i64(document, &["attack", "x"]).unwrap_or_default(),
            y: nested_i64(document, &["attack", "y"]).unwrap_or_default(),
        },
        npc: BattleReportNpc {
            r#type: nested_i64_exact(document, &["npc", "type"]),
            b_type: nested_i64_exact(document, &["npc", "b_type"]),
        },
        battle_results,
        battle_effects,
    }
}

fn map_detail_battle_results(document: Option<&Document>) -> BattleReportBattleResults {
    let Some(document) = document else {
        return BattleReportBattleResults::default();
    };

    BattleReportBattleResults {
        sender: map_detail_battle_result(nested_document(document, &["sender"])),
        opponent: map_detail_battle_result(nested_document(document, &["opponent"])),
    }
}

fn map_detail_battle_result(document: Option<&Document>) -> BattleReportBattleResult {
    let Some(document) = document else {
        return BattleReportBattleResult::default();
    };

    BattleReportBattleResult {
        reinforcements_join: nested_i64(document, &["reinforcements_join"]),
        reinforcements_leave: nested_i64(document, &["reinforcements_leave"]),
        kill_points: nested_i64(document, &["kill_points"]),
        acclaim: nested_i64(document, &["acclaim"]),
        severely_wounded: nested_i64(document, &["severely_wounded"]),
        slightly_wounded: nested_i64(document, &["slightly_wounded"]),
        remaining: nested_i64(document, &["remaining"]),
        dead: nested_i64(document, &["dead"]),
        heal: nested_i64(document, &["heal"]),
        troop_units: nested_i64(document, &["troop_units"]),
        troop_units_max: nested_i64(document, &["troop_units_max"]),
        power: nested_i64(document, &["power"]),
        attack_power: nested_i64(document, &["attack_power"]),
        skill_power: nested_i64(document, &["skill_power"]),
    }
}

fn map_detail_timeline(document: Option<&Document>) -> BattleReportTimeline {
    let Some(document) = document else {
        return BattleReportTimeline::default();
    };

    BattleReportTimeline {
        start_timestamp: nested_i64(document, &["start_timestamp"]).unwrap_or_default(),
        start_tick: nested_i64(document, &["start_tick"]).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use mongodb::bson::{Bson, Document, doc};

    use super::{
        build_battle_detail_filter, build_battle_detail_projection, map_battle_detail_document,
        map_detail_player,
    };
    use crate::db::exclude_test_reports_filter;

    #[test]
    fn builds_filter_from_report_id() {
        let filter = build_battle_detail_filter("mail-123");
        assert_eq!(
            filter,
            doc! {
                "$and": [
                    exclude_test_reports_filter(),
                    { "metadata.mail_id": "mail-123" },
                ]
            }
        );
    }

    #[test]
    fn includes_required_fields_in_projection() {
        let projection = build_battle_detail_projection(false);

        for field in [
            "metadata.gs_id",
            "sender.kingdom_id",
            "sender.commanders.primary.armaments.id",
            "sender.commanders.primary.armaments.configuration",
            "sender.supreme_strife.battle_id",
            "sender.supreme_strife.team_id",
            "opponents.kingdom_id",
            "opponents.commanders.primary.armaments.id",
            "opponents.commanders.primary.armaments.configuration",
        ] {
            assert_eq!(projection.get_i32(field), Ok(1), "{field}");
        }

        assert_eq!(projection.get_i32("metadata.mail_id").ok(), Some(1));
        assert_eq!(projection.get_i32("metadata.schema").ok(), Some(1));
        let with_rgi = build_battle_detail_projection(true);
        for key in [
            "timeline.sampling.tick",
            "timeline.sampling.count",
            "timeline.events.tick",
            "timeline.events.count",
            "timeline.events.type",
            "sender.camp_id",
            "sender.server_season",
            "opponents.camp_id",
        ] {
            assert!(!projection.contains_key(key), "{key}");
            assert_eq!(with_rgi.get_i32(key), Ok(1), "{key}");
        }
        assert_eq!(projection.get_i32("sender.structure_id").ok(), Some(1));
        assert_eq!(projection.get_i32("sender.character_type").ok(), Some(1));
        assert_eq!(projection.get_i32("opponents.structure_id").ok(), Some(1));
        assert_eq!(projection.get_i32("opponents.is_outpost").ok(), Some(1));
        assert_eq!(projection.get_i32("sender.commanders.primary.id").ok(), Some(1));
        assert_eq!(projection.get_i32("sender.commanders.primary.awakened").ok(), Some(1));
        assert_eq!(projection.get_i32("sender.commanders.primary.relics.id").ok(), Some(1));
        assert_eq!(projection.get_i32("sender.commanders.primary.skills.id").ok(), Some(1));
        assert_eq!(projection.get_i32("sender.support_skills.enable").ok(), Some(1));
        assert_eq!(projection.get_i32("sender.support_skills.skills.skill_id").ok(), Some(1));
        assert_eq!(projection.get_i32("sender.auxiliary_skills.skill_id").ok(), Some(1));
        assert_eq!(projection.get_i32("opponents.auxiliary_skills.skill_id").ok(), Some(1));
        assert_eq!(projection.get_i32("sender.supreme_strife.talents").ok(), Some(1));
        assert_eq!(projection.get_i32("opponents.supreme_strife.talents").ok(), Some(1));
        assert_eq!(
            projection.get_i32("opponents.battle_results.opponent.kill_points").ok(),
            Some(1)
        );
        assert_eq!(projection.get_i32("opponents.battle_effects").ok(), Some(1));
    }

    #[test]
    fn prokingdoms_url_uses_gs_id_and_mail_time_in_battle_detail() {
        let document = doc! {
            "metadata": {
                "mail_id": "mail-1", "gs_id": 15597, "server_id": 1804, "kvk": true,
                "mail_time": 1_755_441_253_600_000_i64,
            },
            "timeline": { "start_timestamp": 1_755_294_123_i64 },
        };

        let report = map_battle_detail_document(&document).expect("valid report");
        let value = serde_json::to_value(report).expect("serializable report");

        assert_eq!(value["prokingdoms_url"], "https://prokingdoms.com/kvk/15597/1755441253");
    }

    #[test]
    fn prokingdoms_url_never_falls_back_to_battle_time() {
        for mail_time in [0, -1] {
            let document = doc! {
                "metadata": {
                    "mail_id": "mail-1", "gs_id": 15597, "kvk": true,
                    "mail_time": mail_time,
                },
                "timeline": { "start_timestamp": 1_755_294_123_i64 },
            };

            let report = map_battle_detail_document(&document).expect("valid report");
            let value = serde_json::to_value(report).expect("serializable report");

            assert!(value.get("prokingdoms_url").is_none());
        }
    }

    #[test]
    fn prokingdoms_url_is_omitted_for_ineligible_or_incomplete_battle_details() {
        for metadata in [
            doc! { "kvk": false, "gs_id": 15597 },
            doc! { "gs_id": 15597 },
            doc! { "kvk": true },
            doc! { "kvk": true, "server_id": 15597 },
            doc! { "kvk": true, "gs_id": Bson::Null, "server_id": 15597 },
            doc! { "kvk": true, "gs_id": 0, "server_id": 15597 },
            doc! { "kvk": true, "gs_id": -1, "server_id": 15597 },
            doc! { "kvk": true, "gs_id": 15597, "mail_role": "dungeon" },
        ] {
            let mut document = doc! { "metadata": metadata };
            let metadata = document.get_document_mut("metadata").unwrap();
            metadata.insert("mail_id", "mail-1");
            metadata.insert("mail_time", 1_755_441_253_600_000_i64);

            let report = map_battle_detail_document(&document).expect("valid report");
            let value = serde_json::to_value(report).expect("serializable report");

            assert!(value.get("prokingdoms_url").is_none());
        }
    }

    #[test]
    fn prokingdoms_url_excludes_strife_and_radiant_rivalry_even_with_kvk_flag() {
        for sender in [
            doc! { "supreme_strife": { "battle_id": "match", "team_id": 1 } },
            doc! { "kingdom_id": 2000 },
        ] {
            let document = doc! {
                "metadata": {
                    "mail_id": "mail-1", "gs_id": 15597, "kvk": true,
                    "mail_role": "gsmp", "schema": 10,
                    "mail_time": 1_755_441_253_600_000_i64,
                },
                "sender": sender,
            };

            let report = map_battle_detail_document(&document).expect("valid report");
            let value = serde_json::to_value(report).expect("serializable report");

            assert!(value.get("prokingdoms_url").is_none());
        }
    }

    #[test]
    fn maps_detail_document_when_required_fields_are_present() {
        let document = doc! {
            "metadata": {
                "mail_id": "mail-1",
                "mail_time": 123_i64,
                "mail_role": "sender",
                "kvk": true,
            },
            "sender": {
                "player_id": 1_i64,
                "player_name": "Alpha",
                "alliance": {
                    "abbreviation": "AAA",
                },
                "tracking_key": "tracking",
                "rally": true,
                "alliance_building_id": Bson::Null,
                "castle": { "x": 10_i64, "y": 20_i64 },
                "app_uid": 777_i64,
                "support_skills": {
                    "enable": true,
                    "skills": [
                        { "hero_id": 10_i64, "skill_id": 101_i64, "skill_level": 5_i64 },
                    ],
                },
                "auxiliary_skills": [
                    { "hero_id": 20_i64, "level": 4_i64, "skill_id": 202_i64 },
                ],
                "commanders": {
                    "primary": {
                        "id": 10_i64,
                        "awakened": true,
                        "level": 60_i64,
                        "formation": 3_i64,
                        "equipment": "{1:100}",
                        "relics": [
                            { "id": 10001_i64, "level": 2_i64 },
                        ],
                        "skills": [
                            { "id": 101_i64, "level": 5_i64 },
                        ],
                        "armaments": [
                            { "id": 1_i32, "configuration": 73101000_i32, "affix": "1_2", "buffs": "100_3" },
                        ],
                    },
                    "secondary": {
                        "id": 11_i64,
                        "level": 50_i64,
                        "skills": [
                            { "id": 201_i64, "level": 4_i64 },
                        ],
                    },
                },
            },
            "summary": {
                "sender": {
                    "kill_points": 100_i64,
                    "dead": 10_i64,
                },
                "opponent": {
                    "kill_points": 90_i64,
                },
            },
            "timeline": {
                "start_timestamp": 1_000_i64,
                "start_tick": 50_i64,
            },
            "opponents": [
                {
                    "player_id": 2_i64,
                    "player_name": "Bravo",
                    "alliance": {
                        "abbreviation": "BBB",
                    },
                    "start_tick": 60_i64,
                    "attack": { "x": 1_i64, "y": 2_i64 },
                    "npc": { "type": 5_i64, "b_type": 8_i64 },
                    "commanders": {
                        "primary": {
                            "armaments": [
                                { "id": 3_i64, "configuration": 75320011_i64, "affix": "304", "buffs": "3001_0.017" },
                            ],
                        },
                    },
                    "support_skills": {
                        "enable": false,
                        "skills": [],
                    },
                    "auxiliary_skills": [
                        { "hero_id": 30_i64, "level": 3_i64, "skill_id": 303_i64 },
                    ],
                    "battle_results": {
                        "sender": {
                            "kill_points": 40_i64,
                        },
                        "opponent": {
                            "kill_points": 30_i64,
                        },
                    },
                },
            ],
        };

        let mapped = map_battle_detail_document(&document).expect("detail should map");
        assert_eq!(mapped.metadata.mail_id, "mail-1");
        assert_eq!(mapped.metadata.mail_time, 123);
        assert_eq!(mapped.sender.player_name, "Alpha");
        assert_eq!(mapped.sender.commanders.primary.id, Some(10));
        assert_eq!(mapped.sender.commanders.primary.awakened, Some(true));
        assert_eq!(mapped.sender.commanders.primary.relics.len(), 1);
        assert_eq!(mapped.sender.commanders.primary.relics[0].id, 10001);
        assert_eq!(mapped.sender.commanders.primary.skills.len(), 1);
        assert_eq!(mapped.sender.commanders.primary.skills[0].id, 101);
        assert_eq!(mapped.sender.commanders.primary.armaments.len(), 1);
        assert_eq!(mapped.sender.commanders.primary.armaments[0].id, Some(1));
        assert_eq!(mapped.sender.commanders.primary.armaments[0].configuration, Some(73101000));
        assert_eq!(mapped.sender.support_skills.enable, Some(true));
        assert_eq!(mapped.sender.support_skills.skills.len(), 1);
        assert_eq!(mapped.sender.support_skills.skills[0].skill_id, 101);
        assert_eq!(mapped.sender.auxiliary_skills[0].skill_id, 202);
        assert_eq!(mapped.summary.sender.kill_points, Some(100));
        assert_eq!(mapped.opponents.len(), 1);
        let opponent_armament = &mapped.opponents[0].commanders.primary.armaments[0];
        assert_eq!(opponent_armament.id, Some(3));
        assert_eq!(opponent_armament.configuration, Some(75320011));
        assert_eq!(opponent_armament.affix.as_deref(), Some("304"));
        assert_eq!(mapped.opponents[0].npc.r#type, Some(5));
        assert_eq!(mapped.opponents[0].support_skills.enable, Some(false));
        assert_eq!(mapped.opponents[0].auxiliary_skills[0].skill_id, 303);
        assert_eq!(mapped.timeline.start_tick, 50);
    }

    #[test]
    fn maps_supreme_strife_talents_from_report_samples() {
        for (sample, expected_sender, expected_opponent) in [
            (
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../../samples/Battle/Persistent.Mail.34468067179069970029-processed.json"
                )),
                Some(vec![3, 18, 1]),
                Some(vec![10, 18, 1]),
            ),
            (
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../../samples/Battle/Persistent.Mail.7861550117686797332-processed.json"
                )),
                None,
                None,
            ),
        ] {
            let document: Document = serde_json::from_str(sample).expect("valid report sample");
            let mapped = map_battle_detail_document(&document).expect("detail should map");
            assert_eq!(
                mapped.sender.supreme_strife.as_ref().map(|strife| &strife.talents),
                expected_sender.as_ref()
            );
            assert!(!mapped.opponents.is_empty());
            for opponent in &mapped.opponents {
                assert_eq!(
                    opponent.supreme_strife.as_ref().map(|strife| &strife.talents),
                    expected_opponent.as_ref()
                );
            }
            let serialized = serde_json::to_value(&mapped).expect("detail should serialize");
            assert_eq!(
                serialized["sender"].get("supremeStrife").is_some(),
                expected_sender.is_some()
            );
        }
    }

    #[test]
    fn supreme_strife_talents_omit_missing_empty_and_invalid_values() {
        for document in [
            doc! {},
            doc! { "supreme_strife": { "talents": Bson::Null } },
            doc! { "supreme_strife": { "talents": [] } },
            doc! { "supreme_strife": { "talents": [0, -1, 3.5, "3", Bson::Null] } },
        ] {
            assert!(map_detail_player(Some(&document), None).supreme_strife.is_none());
        }

        let document =
            doc! { "supreme_strife": { "talents": [3_i32, 0, 18_i64, 3.5, 999_i64, 1.0] } };
        let mapped = map_detail_player(Some(&document), None);
        assert_eq!(mapped.supreme_strife.expect("valid talents").talents, vec![3, 18, 999, 1]);
    }

    #[test]
    fn maps_schema_819_stratagems_onto_each_attack() {
        let document = doc! {
            "metadata": {
                "mail_id": "mail-koab",
                "mail_time": 123_i64,
                "schema": 819_i64,
            },
            "sender": {},
            "opponents": [{
                "battle_results": {
                    "sender": { "severely_wounded": 12_691_i64 },
                },
                "battle_effects": {
                    "sender": {
                        "modifier_sources": [{
                            "source": "policy_v2",
                            "ids": [24_i64, 22_i64],
                        }],
                        "statistics": [],
                    },
                    "opponent": {
                        "modifier_sources": [{
                            "source": "policy_v2",
                            "ids": [2_i64, 14_i64],
                        }],
                        "statistics": [{
                            "source": "policy_v2",
                            "id": 2_i64,
                            "stats": [{ "key": "ExtraBadHurt", "value": 719_i64 }],
                        }],
                    },
                },
            }],
        };

        let mapped = map_battle_detail_document(&document).expect("detail should map");
        let effects = mapped.opponents[0].battle_effects.as_ref().expect("KOAB effects");

        assert_eq!(effects.sender[0].name, "Kind-Hearted");
        assert_eq!(effects.opponent[0].name, "Decimation");
        assert_eq!(effects.opponent[0].effective_percentage, Some(6.0));
    }

    #[test]
    fn structure_replaces_sender_avatar_and_frame() {
        let document = doc! {
            "metadata": {
                "mail_id": "16210617176935008431",
                "mail_time": 123_i64,
                "schema": 10_002_i64,
            },
            "sender": {
                "avatar_url": "https://example.com/avatar.png",
                "frame_url": "https://example.com/frame.png",
                "structure_id": 109_i64,
            },
        };

        let mapped = map_battle_detail_document(&document).expect("detail should map");

        assert_eq!(
            (
                mapped.sender.avatar_url.as_deref(),
                mapped.sender.frame_url.as_deref(),
                mapped.sender.avatar_override,
            ),
            (
                Some("https://cdn.rokbattles.com/game/sprites/img_iconGVGBuilding16.png"),
                Some("https://imimg.lilithcdn.com/roc/img_ProfileBg220x220_a.png"),
                true,
            )
        );
    }

    #[test]
    fn alliance_building_replaces_opponent_avatar_and_frame() {
        let document = doc! {
            "metadata": {
                "mail_id": "53118177176782122317",
                "mail_time": 123_i64,
                "schema": 320_i64,
            },
            "sender": {},
            "opponents": [{
                "avatar_url": "https://example.com/avatar.png",
                "frame_url": "https://example.com/frame.png",
                "character_type": 7_i64,
                "alliance_building_id": 3_i64,
            }],
        };

        let mapped = map_battle_detail_document(&document).expect("detail should map");
        let opponent = mapped.opponents.first().expect("opponent should map");

        assert_eq!(
            (
                opponent.avatar_url.as_deref(),
                opponent.frame_url.as_deref(),
                opponent.avatar_override,
            ),
            (
                Some("https://cdn.rokbattles.com/game/sprites/img_iconAlliMainHall.png"),
                Some("https://imimg.lilithcdn.com/roc/img_ProfileBg220x220_a.png"),
                true,
            )
        );
    }

    #[test]
    fn ordinary_participant_keeps_avatar_and_frame() {
        let document = doc! {
            "metadata": { "mail_id": "mail-1", "mail_time": 123_i64 },
            "sender": {
                "avatar_url": "https://example.com/avatar.png",
                "frame_url": "https://example.com/frame.png",
                "character_type": 1_i64,
                "alliance_building_id": 1_i64,
            },
        };

        let mapped = map_battle_detail_document(&document).expect("detail should map");

        assert_eq!(
            (
                mapped.sender.avatar_url.as_deref(),
                mapped.sender.frame_url.as_deref(),
                mapped.sender.avatar_override,
            ),
            (Some("https://example.com/avatar.png"), Some("https://example.com/frame.png"), false,)
        );
    }

    #[test]
    fn structure_without_sprite_keeps_avatar_and_frame() {
        let document = doc! {
            "metadata": { "mail_id": "mail-1", "mail_time": 123_i64 },
            "sender": {
                "avatar_url": "https://example.com/avatar.png",
                "frame_url": "https://example.com/frame.png",
                "structure_id": 125_i64,
            },
        };

        let mapped = map_battle_detail_document(&document).expect("detail should map");

        assert_eq!(
            (
                mapped.sender.avatar_url.as_deref(),
                mapped.sender.frame_url.as_deref(),
                mapped.sender.avatar_override,
            ),
            (Some("https://example.com/avatar.png"), Some("https://example.com/frame.png"), false,)
        );
    }

    #[test]
    fn skips_detail_document_without_required_metadata_fields() {
        let missing_mail_id = doc! {
            "metadata": {
                "mail_time": 123_i64,
            },
        };

        assert!(map_battle_detail_document(&missing_mail_id).is_none());
    }
}
