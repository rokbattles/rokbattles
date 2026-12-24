//! Offline rehearsal. Only the ignored container drill opens a database.

use std::collections::{BTreeMap, BTreeSet};

use mongodb::bson::{
    RawDocumentBuf,
    raw::{RawArrayBuf, RawBson},
};

use super::*;

mod drill;

const MAX_BYTES: usize = 16 * 1024 * 1024;
const GENERATED_ID_BYTES: usize = 1 + 4 + 12;

// Exact observed labels. Never derive a namespace from arbitrary input.
const ROUTES: &[(&str, &str)] = &[
    ("Alliance", "raw_alliance"),
    ("BarCanyonKillBoss", "raw_bar_canyon_kill_boss"),
    ("Battle", "raw_battle"),
    ("CarriageSentReport", "raw_carriage_sent_report"),
    ("DuelBattle2", "raw_duel_battle_2"),
    ("EventMemberLootReport", "raw_event_member_loot_report"),
    ("GhostCavKillBar", "raw_ghost_cav_kill_bar"),
    ("KillEliteBarReport", "raw_kill_elite_bar_report"),
    ("Rss", "raw_rss"),
    ("ScoutReport", "raw_scout_report"),
    ("System", "raw_system"),
];

type Result<T> = std::result::Result<T, &'static str>;

struct Candidate {
    source: ObjectId,
    id: String,
    collection: &'static str,
    document: RawDocumentBuf,
}

// Append literal keys to avoid interpreting objects such as {"$date": ...}
// as Extended JSON. JSON integers never pass through floating point.
fn literal(value: &Value, depth: usize) -> Result<RawBson> {
    if depth > 100 && (value.is_object() || value.is_array()) {
        return Err("depth");
    }
    Ok(match value {
        Value::Null => RawBson::Null,
        Value::Bool(v) => RawBson::Boolean(*v),
        Value::String(v) => RawBson::String(v.clone()),
        Value::Number(n) if n.is_f64() => RawBson::Double(n.as_f64().ok_or("float")?),
        Value::Number(n) => RawBson::Int64(n.as_i64().ok_or("integer overflow")?),
        Value::Object(fields) => {
            let mut document = RawDocumentBuf::new();
            for (key, item) in fields {
                if key.contains('\0') {
                    return Err("null byte in key");
                }
                document.append(key, literal(item, depth + 1)?);
                if document.as_bytes().len() > MAX_BYTES {
                    return Err("size");
                }
            }
            RawBson::Document(document)
        }
        Value::Array(items) => {
            let mut array = RawArrayBuf::new();
            for item in items {
                array.push(literal(item, depth + 1)?);
                if array.as_bytes().len() > MAX_BYTES {
                    return Err("size");
                }
            }
            RawBson::Array(array)
        }
    })
}

fn candidate(source: ObjectId, id: String, decoded: &Value) -> Result<Candidate> {
    let root = decoded.as_object().ok_or("root")?;
    if root.contains_key("_id") {
        return Err("reserved _id");
    }
    if id.is_empty() || root.get("id").and_then(Value::as_str) != Some(id.as_str()) {
        return Err("identity");
    }
    let label = root.get("type").and_then(Value::as_str).ok_or("type")?;
    let (_, collection) = ROUTES.iter().find(|(name, _)| *name == label).ok_or("route")?;
    let RawBson::Document(document) = literal(decoded, 1)? else {
        return Err("root");
    };
    if document.as_bytes().len() + GENERATED_ID_BYTES > MAX_BYTES {
        return Err("size");
    }
    Ok(Candidate { source, id, collection, document })
}

fn convert(envelope: Document) -> Result<Candidate> {
    let raw = parse_raw_mail(envelope).map_err(|_error| "envelope")?;
    // Bound the allocation made by the existing verifier to ingress's file limit.
    if !(0..=25 * 1024 * 1024).contains(&raw.size) {
        return Err("source size");
    }
    let decoded = decode_mail_binary(&raw).map_err(|_error| "integrity or decode")?;
    candidate(raw.id, raw.mail_id, &decoded)
}

// Recreate the processor's input projection from repository fixtures only.
fn fixtures(root: &std::path::Path) -> Vec<Document> {
    let mut paths = Vec::new();
    collect_binary_mail_samples(root, &mut paths);
    paths.sort();
    assert!(!paths.is_empty());
    paths
        .into_iter()
        .map(|path| {
            let bytes = std::fs::read(path).expect("repository fixture");
            let decoded = rokbattles_mail_codec::decode(&bytes).unwrap_or(Value::Null);
            let mut raw = raw_mail_from_bytes(&bytes);
            raw.binary = zstd::stream::encode_all(bytes.as_slice(), 6).unwrap();
            raw.mail_id = decoded.get("id").and_then(Value::as_str).unwrap_or_default().to_owned();
            document_from_raw(&raw)
        })
        .collect()
}

#[test]
#[ignore = "offline dry run of direct BSON migration over repository samples"]
fn dry_run() {
    let rows = fixtures(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../samples"));
    let mut ids = BTreeSet::new();
    let mut counts = BTreeMap::new();
    let mut rejected = BTreeMap::new();
    let start = std::time::Instant::now();
    for row in rows {
        match convert(row) {
            Ok(c) if ids.insert(c.id.clone()) => *counts.entry(c.collection).or_insert(0) += 1,
            Ok(_) => *rejected.entry("duplicate id").or_insert(0) += 1,
            Err(reason) => *rejected.entry(reason).or_insert(0) += 1,
        }
    }
    println!(
        "eligible={} counts={counts:?} quarantine={rejected:?} elapsed={:?}",
        ids.len(),
        start.elapsed()
    );
    assert!(rejected.is_empty());
}

#[test]
fn rejects_lossy_conversions_and_preserves_literal_nested_fields() {
    let make = |root: Value| candidate(ObjectId::new(), "001".into(), &root);
    for (value, error) in [
        (json!([]), "root"),
        (json!({"id":"001","type":"Rss","_id":null}), "reserved _id"),
        (json!({"id":1,"type":"Rss"}), "identity"),
        (json!({"id":"001","type":"rss"}), "route"),
        (json!({"id":"001","type":["Rss"]}), "type"),
        (json!({"id":"001","type":"Rss","n":u64::MAX}), "integer overflow"),
        (json!({"id":"001","type":"Rss","bad\0key":null}), "null byte in key"),
    ] {
        assert_eq!(make(value).err(), Some(error));
    }
    let row = make(json!({"id":"001","type":"Rss","a.b":{
        "_id":9_007_199_254_740_993_i64, "$date":"literal", "list":[null,false,-0.0]
    }}))
    .unwrap();
    let nested = row.document.get_document("a.b").unwrap();
    assert_eq!(nested.get_i64("_id").unwrap(), 9_007_199_254_740_993);
    assert_eq!(nested.get_str("$date").unwrap(), "literal");
    assert!(nested.get_array("list").unwrap().get_f64(2).unwrap().is_sign_negative());
    assert_eq!(
        convert(document_from_raw(&raw_mail_from_bytes(b"bad"))).err(),
        Some("integrity or decode")
    );
}

#[test]
fn includes_generated_object_id_in_size_limit() {
    let make = |size| {
        candidate(ObjectId::new(), "1".into(), &json!({"id":"1","type":"Rss","x":"a".repeat(size)}))
    };
    let available = MAX_BYTES - GENERATED_ID_BYTES - make(0).unwrap().document.as_bytes().len();
    make(available).expect("exactly 16 MiB");
    assert_eq!(make(available + 1).err(), Some("size"));
}
