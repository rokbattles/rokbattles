//! Offline storage experiment for the governor resources query.
//!
//! The caller supplies an authorized, decoded Rss mail and the corresponding
//! newly built pending ingress document, before the driver assigns an ObjectId.
//! Identity checks catch accidental mixups. The caller remains responsible for
//! verifying that the decoded data came from the same bytes.
//!
//! Filter a preview by `decoded.schema` (Int32 1), `decoded.type` ("Rss"),
//! `mail.receiver` and `mail.time` (original Int64 units). Read only the
//! four numeric fields below `decoded.body.content`. Treat absent or null
//! `ResCollectCrystal` as zero on read. IDs stay in `mail.id` as strings.
//! A missing preview or unknown schema requires the existing reader.
//!
//! This is a partial projection. It cannot replace the blob, certify that
//! every processor section is valid, or authorize a read. No database access.
//!
//! Run `cargo test -p rokbattles-bson --features rss-preview -- --nocapture`
//! to check the field mapping against paired decoded/processed Rss fixtures.
//! Omit the feature to remove this module. No application enables it.

use mongodb::bson::{self, Bson, DateTime, Document, doc, oid::ObjectId};
use serde_json::Value;

const MAX_BSON_BYTES: usize = 16 * 1024 * 1024;

/// Reasons to keep only the existing raw document. No source values are logged.
#[derive(Debug, PartialEq, Eq)]
pub enum Skip {
    UnsupportedType,
    InvalidEnvelope,
    IdentityMismatch,
    InvalidNumber,
    IntegerOverflow,
    Encoding,
    TooLarge,
}

/// Builds a separate candidate, preserving the input document on every path.
///
/// # Errors
///
/// Returns a [skip reason](Skip) if the inputs do not match the preview
/// contract or if the final document would exceed MongoDB's size limit.
pub fn preview(raw: &Document, root: &Value) -> Result<Document, Skip> {
    if root.get("type").and_then(Value::as_str) != Some("Rss") {
        return Err(Skip::UnsupportedType);
    }
    let mail = raw.get_document("mail").map_err(|_error| Skip::InvalidEnvelope)?;
    if raw.contains_key("decoded")
        || raw.contains_key("_id")
        || raw.contains_key("processedAt")
        || raw.get_str("status").ok() != Some("pending")
        || raw.get_datetime("createdAt").is_err()
        || raw.get_datetime("updatedAt").is_err()
        || mail.get_binary_generic("binary").is_err()
        || crate::nested_str(raw, &["metadata", "checksum"]).is_none()
        || !matches!(crate::nested_value(raw, &["metadata", "size"]), Some(Bson::Int64(size)) if *size >= 0)
        || crate::nested_str(raw, &["metadata", "algo"]) != Some("zstd")
    {
        return Err(Skip::InvalidEnvelope);
    }
    let id = mail.get_str("id").map_err(|_error| Skip::InvalidEnvelope)?;
    let receiver = mail.get_str("receiver").map_err(|_error| Skip::InvalidEnvelope)?;
    let time = mail.get_i64("time").map_err(|_error| Skip::InvalidEnvelope)?;
    if root.get("id").and_then(Value::as_str) != Some(id)
        || root.get("receiver").and_then(Value::as_str) != Some(receiver)
        || root.get("time").and_then(Value::as_i64) != Some(time)
    {
        return Err(Skip::IdentityMismatch);
    }

    let source =
        root.pointer("/body/content").and_then(Value::as_object).ok_or(Skip::InvalidNumber)?;
    let mut content = Document::new();
    for field in ["ResType", "ResValue", "talentAdd"] {
        content.insert(field, number(source.get(field).ok_or(Skip::InvalidNumber)?)?);
    }
    if let Some(value) = source.get("ResCollectCrystal") {
        content
            .insert("ResCollectCrystal", if value.is_null() { Bson::Null } else { number(value)? });
    }
    let mut candidate = raw.clone();
    candidate.insert(
        "decoded",
        doc! {
            "schema": 1, "type": "Rss", "body": { "content": content },
        },
    );
    // Budget the largest normal queue state, including generated fields.
    candidate.insert("_id", ObjectId::from_bytes([0; 12]));
    candidate.insert("processedAt", DateTime::from_millis(0));
    candidate.insert("status", "processed");
    if bson::to_vec(&candidate).map_err(|_error| Skip::Encoding)?.len() > MAX_BSON_BYTES {
        return Err(Skip::TooLarge);
    }
    candidate.remove("_id");
    candidate.remove("processedAt");
    candidate.insert("status", "pending");
    Ok(candidate)
}

fn number(value: &Value) -> Result<Bson, Skip> {
    let n = value.as_number().ok_or(Skip::InvalidNumber)?;
    if let Some(integer) = n.as_i64() {
        return Ok(Bson::Int64(integer));
    }
    if n.is_u64() {
        return Err(Skip::IntegerOverflow);
    }
    n.as_f64().filter(|value| value.is_finite()).map(Bson::Double).ok_or(Skip::InvalidNumber)
}

#[cfg(test)]
mod tests {
    use mongodb::bson::{Binary, spec::BinarySubtype};
    use serde_json::json;

    use super::*;

    fn envelope(root: &Value, bytes: usize) -> Document {
        doc! {
            "mail": {
                "id": root["id"].as_str().unwrap(),
                "receiver": root["receiver"].as_str().unwrap(),
                "time": root["time"].as_i64().unwrap(),
                "binary": Binary { subtype: BinarySubtype::Generic, bytes: vec![0; bytes] },
            },
            "metadata": { "algo": "zstd", "checksum": "fixture", "size": 123_i64 },
            "status": "pending",
            "createdAt": DateTime::from_millis(0),
            "updatedAt": DateTime::from_millis(0),
        }
    }

    fn synthetic() -> Value {
        json!({
            "id": "000184467440737095516160", "receiver": "player_1",
            "time": 9_007_199_254_740_993_i64, "type": "Rss",
            "senderInfo": {"Name": "omit"},
            "body": {"content": {
                "ResType": 4, "ResValue": 0.25, "talentAdd": 9_007_199_254_740_993_i64,
                "ResCollectCrystal": null, "Pos": {"X": 3}, "$date": "omit",
            }}
        })
    }

    #[test]
    fn gathering_values_match_processed_fixtures() {
        let samples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../samples/Rss");
        let mut count = 0;
        let mut extra_bytes = 0;
        for entry in std::fs::read_dir(&samples).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name();
            let Some(stem) = name.to_str().and_then(|s| s.strip_suffix("-processed.json")) else {
                continue;
            };
            let read =
                |path| -> Value { serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap() };
            let root = read(samples.join(format!("{stem}.json")));
            let expected = read(entry.path());
            let raw = envelope(&root, 0);
            let wire = bson::to_vec(&preview(&raw, &root).unwrap()).unwrap();
            extra_bytes += wire.len() - bson::to_vec(&raw).unwrap().len();
            let restored: Document = bson::from_slice(&wire).unwrap();
            let content =
                crate::nested_document(&restored, &["decoded", "body", "content"]).unwrap();
            let values = serde_json::to_value(content).unwrap();
            for (key, processed) in
                [("ResType", "rss_type"), ("ResValue", "rss_value"), ("talentAdd", "rss_bonus")]
            {
                assert_eq!(values[key], expected["rss"][processed]);
            }
            let crystals = values.get("ResCollectCrystal").filter(|v| !v.is_null());
            assert_eq!(crystals.unwrap_or(&json!(0)), &expected["rss"]["crystals_gain"]);
            assert_eq!(root["id"], expected["metadata"]["mail_id"]);
            assert_eq!(root["time"], expected["metadata"]["mail_time"]);
            assert_eq!(root["receiver"], expected["metadata"]["mail_receiver"]);
            count += 1;
        }
        assert!(count > 0);
        println!("rss_samples={count} added_bson_bytes={extra_bytes}");
    }

    #[test]
    fn wire_round_trip_preserves_raw_and_only_adds_allowlisted_values() {
        let root = synthetic();
        let raw = envelope(&root, 10);
        let wire = bson::to_vec(&preview(&raw, &root).unwrap()).unwrap();
        let mut restored: Document = bson::from_slice(&wire).unwrap();
        assert_eq!(
            restored.remove("decoded"),
            Some(Bson::Document(doc! {
                "schema": 1, "type": "Rss", "body": { "content": {
                    "ResType": 4_i64, "ResValue": 0.25, "talentAdd": 9_007_199_254_740_993_i64,
                    "ResCollectCrystal": Bson::Null,
                } }
            }))
        );
        assert_eq!(restored, raw);
    }

    #[test]
    fn skips_mismatches_instead_of_coercing_values_or_overwriting_fields() {
        let root = synthetic();
        let mut raw = envelope(&root, 10);
        for field in ["id", "receiver", "time"] {
            let mut wrong = root.clone();
            wrong[field] = json!(1);
            assert_eq!(preview(&raw, &wrong), Err(Skip::IdentityMismatch));
        }
        let mut wrong = root.clone();
        wrong["type"] = json!("Battle");
        assert_eq!(preview(&raw, &wrong), Err(Skip::UnsupportedType));
        for (value, error) in [
            (json!(u64::MAX), Skip::IntegerOverflow),
            (json!("4"), Skip::InvalidNumber),
            (json!({"$numberLong":"3"}), Skip::InvalidNumber),
        ] {
            let mut bad = root.clone();
            bad["body"]["content"]["ResType"] = value;
            assert_eq!(preview(&raw, &bad), Err(error));
        }
        raw.insert("decoded", Bson::Null);
        assert_eq!(preview(&raw, &root), Err(Skip::InvalidEnvelope));
    }

    #[test]
    fn budgets_object_id_and_successful_queue_update_at_the_exact_limit() {
        let root = synthetic();
        let mut finished = preview(&envelope(&root, 0), &root).unwrap();
        finished.insert("_id", ObjectId::new());
        finished.insert("status", "processed");
        finished.insert("processedAt", DateTime::now());
        let capacity = MAX_BSON_BYTES - bson::to_vec(&finished).unwrap().len();
        preview(&envelope(&root, capacity), &root).expect("exactly 16 MiB");
        assert!(matches!(preview(&envelope(&root, capacity + 1), &root), Err(Skip::TooLarge)));
    }
}
