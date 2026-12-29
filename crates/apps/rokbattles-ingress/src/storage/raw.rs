//! Store the decoded JSON literally, including keys that look like BSON Extended JSON.

use mongodb::bson::{
    DateTime,
    raw::{RawArrayBuf, RawBson, RawDocumentBuf},
    rawdoc,
};
use serde_json::{Map, Value};

use crate::{error::ApiError, mail::metadata::MailMetadata};

pub(super) const TYPES: [&str; 11] = [
    "Alliance",
    "BarCanyonKillBoss",
    "Battle",
    "CarriageSentReport",
    "DuelBattle2",
    "EventMemberLootReport",
    "GhostCavKillBar",
    "KillEliteBarReport",
    "Rss",
    "ScoutReport",
    "System",
];

pub(super) struct Upload {
    pub collection: String,
    pub document: RawDocumentBuf,
    pub metadata: RawDocumentBuf,
}

impl Upload {
    pub fn new(
        decoded: &Value,
        mail: &MailMetadata,
        uploaded_at: DateTime,
        agent: &str,
    ) -> Result<Self, ApiError> {
        Ok(Self {
            collection: collection_name(decoded)?,
            document: build(decoded)?,
            metadata: rawdoc! {
                "id": mail.id.as_str(),
                "time": mail.time,
                "receiver": mail.receiver.as_str(),
                "uploadedAt": uploaded_at,
                "userAgent": agent,
            },
        })
    }
}

fn collection_name(decoded: &Value) -> Result<String, ApiError> {
    let label = rokbattles_mail_registry::raw_mail_type(decoded)
        .ok_or_else(|| ApiError::bad_request("missing mail type"))?;
    TYPES
        .into_iter()
        .find(|name| name.eq_ignore_ascii_case(label))
        .map(|name| format!("v2_mail_{name}"))
        .ok_or_else(|| ApiError::unsupported_type(label))
}

fn build(decoded: &Value) -> Result<RawDocumentBuf, ApiError> {
    let root = decoded.as_object().ok_or_else(|| ApiError::bad_request("invalid mail root"))?;
    if root.contains_key("_id") {
        return Err(ApiError::bad_request("reserved mail field _id"));
    }

    let doc = object(root, 1)?;
    // BSON type, "_id" cstring and ObjectId. Check before committing the legacy insert.
    const ID_BYTES: usize = 1 + 4 + 12;
    if doc.as_bytes().len() + ID_BYTES > 16 * 1024 * 1024 {
        return Err(ApiError::PayloadTooLarge);
    }
    Ok(doc)
}

fn object(map: &Map<String, Value>, depth: usize) -> Result<RawDocumentBuf, ApiError> {
    let mut doc = RawDocumentBuf::new();
    for (key, value) in map {
        // RawDocumentBuf::append panics on an embedded NUL.
        if key.contains('\0') {
            return Err(ApiError::bad_request("invalid mail field name"));
        }
        doc.append(key, bson(value, depth)?);
    }
    Ok(doc)
}

fn bson(value: &Value, depth: usize) -> Result<RawBson, ApiError> {
    match value {
        Value::Null => Ok(RawBson::Null),
        Value::Bool(value) => Ok(RawBson::Boolean(*value)),
        Value::String(value) => Ok(RawBson::String(value.clone())),
        Value::Number(number) => {
            if let Some(n) = number.as_i64() {
                return Ok(i32::try_from(n).map(RawBson::Int32).unwrap_or(RawBson::Int64(n)));
            }
            // The codec reads numbers from doubles, including integers above i64::MAX.
            number
                .as_f64()
                .map(RawBson::Double)
                .ok_or_else(|| ApiError::bad_request("invalid number"))
        }
        Value::Array(_) | Value::Object(_) if depth >= 100 => {
            Err(ApiError::bad_request("mail exceeds MongoDB nesting limit"))
        }
        Value::Array(values) => {
            let mut array = RawArrayBuf::new();
            for value in values {
                array.push(bson(value, depth + 1)?);
            }
            Ok(RawBson::Array(array))
        }
        Value::Object(map) => object(map, depth + 1).map(RawBson::Document),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn routes_by_persistent_label_only() {
        for label in TYPES {
            let decoded = json!({"type": label.to_ascii_lowercase()});
            assert_eq!(collection_name(&decoded).unwrap(), format!("v2_mail_{label}"));
        }
        for label in ["Battle2", "SystemBundle", "AllianceAOOBattleResults", "other.collection"] {
            assert!(matches!(
                collection_name(&json!({"type": label})),
                Err(ApiError::UnsupportedType(_))
            ));
        }
    }

    #[test]
    fn all_sample_types_round_trip_without_processing() {
        let samples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../samples");
        for label in TYPES {
            let mut checked = 0;
            for entry in samples.join(label).read_dir().expect("sample directory") {
                let path = entry.expect("sample entry").path();
                let name = path.file_name().unwrap().to_str().unwrap();
                if !name.starts_with("Persistent.Mail.") || name.ends_with(".json") {
                    continue;
                }
                let bytes = std::fs::read(&path).expect("sample file");
                let decoded = rokbattles_mail_codec::decode(&bytes).expect("decode sample");
                assert_eq!(collection_name(&decoded).unwrap(), format!("v2_mail_{label}"));
                let doc = build(&decoded).unwrap().to_document().unwrap();
                assert_eq!(
                    mongodb::bson::Bson::Document(doc).into_relaxed_extjson(),
                    decoded,
                    "{name}"
                );
                checked += 1;
            }
            assert!(checked > 0, "no samples for {label}");
        }
    }

    #[test]
    fn keeps_literal_fields_and_numeric_values() {
        let decoded = json!({
            "id":"123", "time":1772127772844751_i64, "type":"System",
            "body":{"$oid":"abcdef012345678901234567", "list":[1, 1.25, null, true, {"_id":2}]}
        });
        let raw = build(&decoded).unwrap();
        assert_eq!(raw.get_i64("time").unwrap(), 1772127772844751);
        let body = raw.get_document("body").unwrap();
        assert_eq!(body.get_str("$oid").unwrap(), "abcdef012345678901234567");
        assert_eq!(body.get_array("list").unwrap().get_i32(0).unwrap(), 1);
        assert_eq!(
            mongodb::bson::Bson::Document(raw.to_document().unwrap()).into_relaxed_extjson(),
            decoded
        );
    }

    #[test]
    fn rejects_reserved_and_unrepresentable_fields() {
        for decoded in [json!({"_id":"supplied"}), json!({"body":{"bad\0key":1}})] {
            assert!(matches!(build(&decoded), Err(ApiError::BadRequest(_))));
        }
        assert!(matches!(
            build(&json!({"body":"x".repeat(16 * 1024 * 1024)})),
            Err(ApiError::PayloadTooLarge)
        ));
    }
}
