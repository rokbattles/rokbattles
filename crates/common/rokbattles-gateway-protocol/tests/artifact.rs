//! Exercise the public loader with a synthetic descriptor file.

use std::fs;

use rokbattles_gateway_protocol::{ArtifactError, RuntimeArtifact};
use serde_json::{Value, json};

fn artifact(version: u32) -> Value {
    let mut messages = Vec::new();
    let mut mappings = serde_json::Map::new();
    let mut add = |id: Option<u32>, name: &str, fields: Value| {
        if let Some(id) = id {
            mappings.insert(id.to_string(), json!({"descriptor": format!(".{name}")}));
        }
        messages.push(json!({"name": name, "full_name": format!(".{name}"), "fields": fields}));
    };
    let field = |name: &str, number: u32, kind: u8| {
        json!({
            "name": name,
            "number": number,
            "type": kind,
            "label": 1
        })
    };
    add(None, "Msg", json!([field("Api", 1, 5), field("Payload", 2, 12)]));
    add(None, "MailEntity", json!([field("ServerId", 1, 5)]));
    add(Some(8562), "SxNtf", json!([field("K1", 1, 5), field("K2", 2, 5)]));
    add(Some(15), "LoginAck", json!([field("PlayerId", 1, 3), field("ServerId", 2, 5)]));
    add(Some(9999), "CompressedMsg", json!([field("Len", 1, 5), field("Data", 2, 12)]));
    add(Some(61438), "ZMsg", json!([field("Len", 1, 5), field("ZData", 2, 12)]));
    add(
        Some(61437),
        "CompoundMsg",
        json!([
            {"name": "Messages", "number": 1, "type": 12, "label": 3}
        ]),
    );
    for (id, name) in
        [(7901, "MailGetAck"), (7909, "MailNtf"), (7921, "MailsNtf"), (7927, "MailCheckAck")]
    {
        add(
            Some(id),
            name,
            json!([
                {"name": "Mail", "number": 1, "type": 11, "label": 3, "type_name": ".MailEntity"}
            ]),
        );
    }
    json!({"schema_version": version, "api_map": mappings, "descriptors": {"messages": messages}})
}

#[test]
fn required_fields_must_have_distinct_numbers_within_their_message() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("artifact.json");
    for version in [1, 2] {
        let mut file = artifact(version);
        fs::write(&path, file.to_string()).unwrap();
        assert_eq!(RuntimeArtifact::load(&path).unwrap().carrier_count(), 4);

        let messages = file["descriptors"]["messages"].as_array_mut().unwrap();
        let login = messages.iter_mut().find(|msg| msg["name"] == "LoginAck").unwrap();
        login["fields"][1]["number"] = json!(1);
        fs::write(&path, file.to_string()).unwrap();
        assert!(matches!(
            RuntimeArtifact::load(&path),
            Err(ArtifactError::Invalid("descriptor field number is duplicated"))
        ));
    }
}
