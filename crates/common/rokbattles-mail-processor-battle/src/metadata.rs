//! Builds common mail metadata and Battle-specific report context.
//!
//! Adds `Id`, `Role`, KvK classification, and optional `RoomId`, `Schema`, and
//! `LLScriptSchema` values from `body.content`. Absent optional values become null.
//! The root metadata retains its timestamp units.

use rokbattles_mail_sdk::{
    ExtractError, Extractor, Section, extract_base_metadata, optional_bool_field,
    optional_u64_field, require_string_field, require_u64_field,
};
use serde_json::{Map, Value};

use crate::{
    content::{require_child_object, require_content},
    player::extract_kingdom_id,
};

/// Extracts the `metadata` section using the field rules in this module.
#[derive(Debug, Default)]
pub struct MetadataExtractor;

impl MetadataExtractor {
    /// Creates a metadata extractor.
    pub fn new() -> Self {
        Self
    }
}

impl Extractor for MetadataExtractor {
    fn section(&self) -> &'static str {
        "metadata"
    }

    fn extract(&self, input: &Value) -> Result<Section, ExtractError> {
        let metadata = extract_base_metadata(input)?;
        let content = require_content(input)?;
        let report_id = require_u64_field(content, "Id")?;
        let mail_role = require_string_field(content, "Role")?;
        let gs_id = optional_u64_field(content, "GsId")?;
        let schema = optional_u64_field(content, "Schema")?;
        let kvk = resolve_kvk(&mail_role, content, metadata.server_id, schema)?;
        let room_id = optional_u64_field(content, "RoomId")?;
        let ll_script_schema = optional_u64_field(content, "LLScriptSchema")?;

        let mut section = metadata.into_section();
        section.insert("report_id", Value::from(report_id));
        section.insert("mail_role", Value::String(mail_role));
        section.insert("gs_id", gs_id.map_or(Value::Null, Value::from));
        section.insert("kvk", Value::Bool(kvk));
        section.insert("room_id", room_id.map_or(Value::Null, Value::from));
        section.insert("schema", schema.map_or(Value::Null, Value::from));
        section.insert("ll_script_schema", ll_script_schema.map_or(Value::Null, Value::from));
        Ok(section)
    }
}

/// Resolves KvK status using role, explicit season flag, then kingdom mismatch.
///
/// Exact role `"dungeon"` returns false without inspecting sender or season data.
/// Other roles require `SelfChar`, even with an explicit `isConquerSeason` flag.
/// Role `"gsmp"` with home schema 9, 10, or 14 returns false before applying the flag.
/// A missing/null flag falls back to comparing known `COSId` with `serverId`;
/// an unknown kingdom yields false.
fn resolve_kvk(
    mail_role: &str,
    content: &Map<String, Value>,
    server_id: u64,
    schema: Option<u64>,
) -> Result<bool, ExtractError> {
    if mail_role == "dungeon" {
        return Ok(false);
    }

    let sender = require_child_object(content, "SelfChar")?;
    let is_conquer_season = optional_bool_field(content, "isConquerSeason")?;

    if mail_role == "gsmp" && matches!(schema, Some(9 | 10 | 14)) {
        return Ok(false);
    }

    if let Some(value) = is_conquer_season {
        return Ok(value);
    }

    let kingdom_id = extract_kingdom_id(sender)?;
    Ok(kingdom_id.is_some_and(|id| id != server_id))
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use rokbattles_mail_sdk::Extractor;
    use serde_json::{Value, json};

    use super::*;

    #[test]
    fn metadata_extractor_reads_fields() {
        let input = json!({
            "id": "mail-1",
            "time": 1234,
            "receiver": "player-1",
            "serverId": 55,
            "body": {
                "content": {
                    "Id": 18930744,
                    "GsId": 16131,
                    "Role": "gsmp",
                    "isConquerSeason": true,
                    "SelfChar": {
                        "COSId": 10
                    }
                }
            }
        });
        let extractor = MetadataExtractor::new();
        let section = extractor.extract(&input).unwrap();

        let fields = section.fields();
        assert_eq!(fields["mail_id"], json!("mail-1"));
        assert_eq!(fields["mail_time"], json!(1234));
        assert_eq!(fields["mail_receiver"], json!("player-1"));
        assert_eq!(fields["server_id"], json!(55));
        assert_eq!(fields["gs_id"], json!(16131));
        assert_eq!(fields["report_id"], json!(18930744));
        assert_eq!(fields["mail_role"], json!("gsmp"));
        assert_eq!(fields["kvk"], json!(true));
    }

    #[test]
    fn metadata_extractor_rejects_missing_field() {
        let input = json!({ "id": "mail-1" });
        let extractor = MetadataExtractor::new();
        let err = extractor.extract(&input).unwrap_err();
        assert!(matches!(err, ExtractError::MissingField { .. }));
    }

    #[test]
    fn roundtrip_metadata_extracts_sample() {
        let sample_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../samples/Battle/Persistent.Mail.1002579517552941234.json");
        let json = fs::read_to_string(sample_path).expect("read sample");
        let value: Value = serde_json::from_str(&json).expect("parse sample");
        let extractor = MetadataExtractor::new();
        let section = extractor.extract(&value).expect("extract sample");
        let fields = section.fields();
        assert_eq!(fields["mail_id"], json!("1002579517552941234"));
        assert_eq!(fields["mail_receiver"], json!("player_110176153"));
        assert_eq!(fields["server_id"], json!(1804));
        assert_eq!(fields["mail_time"], json!(1755294123041275u64));
        assert_eq!(fields["report_id"], json!(5391170));
        assert_eq!(fields["mail_role"], json!("gsmp"));
        assert_eq!(fields["kvk"], json!(false));
    }

    #[test]
    fn metadata_extractor_rejects_missing_report_id() {
        let input = json!({
            "id": "mail-1",
            "time": 1234,
            "receiver": "player-1",
            "serverId": 55,
            "body": {
                "content": {
                    "Role": "gsmp",
                    "SelfChar": {
                        "COSId": 999
                    }
                }
            }
        });
        let extractor = MetadataExtractor::new();
        let err = extractor.extract(&input).unwrap_err();
        assert!(matches!(err, ExtractError::MissingField { field: "Id" }));
    }

    #[test]
    fn metadata_extractor_uses_content_is_conquer_season_false_when_ids_differ() {
        let input = json!({
            "id": "mail-1",
            "time": 1234,
            "receiver": "player-1",
            "serverId": 55,
            "body": {
                "content": {
                    "Id": 18930744,
                    "Role": "gsmp",
                    "isConquerSeason": false,
                    "SelfChar": {
                        "COSId": 999
                    }
                }
            }
        });
        let extractor = MetadataExtractor::new();
        let section = extractor.extract(&input).unwrap();
        let fields = section.fields();
        assert_eq!(fields["kvk"], json!(false));
    }

    #[test]
    fn metadata_extractor_falls_back_to_server_and_kingdom_mismatch() {
        let input = json!({
            "id": "mail-1",
            "time": 1234,
            "receiver": "player-1",
            "serverId": 55,
            "body": {
                "content": {
                    "Id": 18930744,
                    "Role": "gsmp",
                    "SelfChar": {
                        "COSId": 999
                    }
                }
            }
        });
        let extractor = MetadataExtractor::new();
        let section = extractor.extract(&input).unwrap();
        let fields = section.fields();
        assert_eq!(fields["kvk"], json!(true));
    }

    #[test]
    fn metadata_extractor_falls_back_to_server_and_kingdom_match() {
        let input = json!({
            "id": "mail-1",
            "time": 1234,
            "receiver": "player-1",
            "serverId": 55,
            "body": {
                "content": {
                    "Id": 18930744,
                    "Role": "gsmp",
                    "SelfChar": {
                        "COSId": 55
                    }
                }
            }
        });
        let extractor = MetadataExtractor::new();
        let section = extractor.extract(&input).unwrap();
        let fields = section.fields();
        assert_eq!(fields["kvk"], json!(false));
        assert_eq!(fields["gs_id"], Value::Null);
    }

    #[test]
    fn metadata_extractor_prioritizes_dungeon_role_for_kvk() {
        let input = json!({
            "id": "mail-1",
            "time": 1234,
            "receiver": "player-1",
            "serverId": 55,
            "body": {
                "content": {
                    "Id": 18930744,
                    "Role": "dungeon",
                    "isConquerSeason": true,
                    "SelfChar": {
                        "COSId": 999
                    }
                }
            }
        });
        let extractor = MetadataExtractor::new();
        let section = extractor.extract(&input).unwrap();
        let fields = section.fields();
        assert_eq!(fields["kvk"], json!(false));
    }

    #[test]
    fn radiant_rivalry_samples_are_non_kvk_from_both_perspectives() {
        for mail_id in [
            "86860474179232862328",
            "87606059179232864423",
            "85293596179232871819",
            "79360537179596029625",
            "79425044179596153525",
        ] {
            let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../../../samples/Battle/Persistent.Mail.{mail_id}.json"));
            let input: Value = serde_json::from_slice(&fs::read(path).expect("read RR sample"))
                .expect("parse RR sample");

            let section = MetadataExtractor::new().extract(&input).expect("extract RR metadata");

            assert_eq!(section.fields()["kvk"], json!(false), "report {mail_id}");
        }
    }

    #[test]
    fn home_schema_overrides_season_flag_and_foreign_sender() {
        for season_flag in [Value::Null, json!(false), json!(true)] {
            for ll_schema in [0, 224] {
                let mut input = metadata_input_with_schema(Some(json!(10)));
                input["body"]["content"]["isConquerSeason"] = season_flag.clone();
                input["body"]["content"]["LLScriptSchema"] = json!(ll_schema);

                let section = MetadataExtractor::new().extract(&input).expect("extract metadata");

                assert_eq!(section.fields()["kvk"], json!(false));
            }
        }
    }

    #[test]
    fn kvk_samples_keep_their_classification() {
        for mail_id in ["67826590176494996531", "100439187175234501131", "106171761165497242010"] {
            let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../../../samples/Battle/Persistent.Mail.{mail_id}.json"));
            let input: Value = serde_json::from_slice(&fs::read(path).expect("read KvK sample"))
                .expect("parse KvK sample");

            let section = MetadataExtractor::new().extract(&input).expect("extract KvK metadata");

            assert_eq!(section.fields()["kvk"], json!(true), "report {mail_id}");
        }
    }

    #[test]
    fn metadata_extractor_preserves_ll_script_schema() {
        let input = metadata_input_with_ll_script_schema(Some(json!(320)));

        let section = MetadataExtractor::new().extract(&input).unwrap();

        assert_eq!(section.fields()["ll_script_schema"], json!(320));
    }

    #[test]
    fn metadata_extractor_preserves_schema() {
        let input = metadata_input_with_schema(Some(json!(10002)));

        let section = MetadataExtractor::new().extract(&input).unwrap();

        assert_eq!(section.fields()["schema"], json!(10002));
    }

    #[test]
    fn metadata_extractor_preserves_room_id() {
        let input = metadata_input_with_room_id(Some(json!(3539)));

        let section = MetadataExtractor::new().extract(&input).unwrap();

        assert_eq!(section.fields()["room_id"], json!(3539));
    }

    #[test]
    fn metadata_extractor_preserves_zero_room_id() {
        let input = metadata_input_with_room_id(Some(json!(0)));

        let section = MetadataExtractor::new().extract(&input).unwrap();

        assert_eq!(section.fields()["room_id"], json!(0));
    }

    #[test]
    fn metadata_extractor_uses_null_when_room_id_is_absent() {
        let input = metadata_input_with_room_id(None);

        let section = MetadataExtractor::new().extract(&input).unwrap();

        assert_eq!(section.fields()["room_id"], Value::Null);
    }

    #[test]
    fn metadata_extractor_preserves_zero_schema() {
        let input = metadata_input_with_schema(Some(json!(0)));

        let section = MetadataExtractor::new().extract(&input).unwrap();

        assert_eq!(section.fields()["schema"], json!(0));
    }

    #[test]
    fn metadata_extractor_uses_null_when_schema_is_absent() {
        let input = metadata_input_with_schema(None);

        let section = MetadataExtractor::new().extract(&input).unwrap();

        assert_eq!(section.fields()["schema"], Value::Null);
    }

    #[test]
    fn metadata_extractor_preserves_zero_ll_script_schema() {
        let input = metadata_input_with_ll_script_schema(Some(json!(0)));

        let section = MetadataExtractor::new().extract(&input).unwrap();

        assert_eq!(section.fields()["ll_script_schema"], json!(0));
    }

    #[test]
    fn metadata_extractor_uses_null_when_ll_script_schema_is_absent() {
        let input = metadata_input_with_ll_script_schema(None);

        let section = MetadataExtractor::new().extract(&input).unwrap();

        assert_eq!(section.fields()["ll_script_schema"], Value::Null);
    }

    fn metadata_input_with_ll_script_schema(ll_script_schema: Option<Value>) -> Value {
        let mut input = json!({
            "id": "mail-1",
            "time": 1234,
            "receiver": "player-1",
            "serverId": 55,
            "body": {
                "content": {
                    "Id": 18930744,
                    "Role": "gsmp",
                    "isConquerSeason": true,
                    "SelfChar": {
                        "COSId": 10
                    }
                }
            }
        });

        if let Some(value) = ll_script_schema {
            input["body"]["content"]["LLScriptSchema"] = value;
        }

        input
    }

    fn metadata_input_with_schema(schema: Option<Value>) -> Value {
        let mut input = metadata_input_with_ll_script_schema(None);

        if let Some(value) = schema {
            input["body"]["content"]["Schema"] = value;
        }

        input
    }

    fn metadata_input_with_room_id(room_id: Option<Value>) -> Value {
        let mut input = metadata_input_with_ll_script_schema(None);

        if let Some(value) = room_id {
            input["body"]["content"]["RoomId"] = value;
        }

        input
    }
}
