//! Offline comparison of current envelopes and a separate native collection.
//! Only aggregate counts and byte lengths leave the measurement loop.

use std::collections::{BTreeMap, BTreeSet};

use mongodb::bson::{self, oid::ObjectId};
use rokbattles_mail_registry::detect_mail_type;
use serde_json::Value;

use super::*;

#[derive(Default)]
struct Sizes {
    count: usize,
    original: usize,
    compressed: usize,
    raw: usize,
    native: usize,
    max_native: usize,
    oversized: usize,
}

impl Sizes {
    fn add(&mut self, original: usize, compressed: usize, raw: usize, native: usize) {
        self.count += 1;
        self.original += original;
        self.compressed += compressed;
        self.raw += raw;
        self.native += native;
        self.max_native = self.max_native.max(native);
        self.oversized += usize::from(native > 16 * 1024 * 1024);
    }

    fn print(&self, category: &str) {
        println!(
            "{category},{},{},{},{},{},{},{}",
            self.count,
            self.original,
            self.compressed,
            self.raw,
            self.native,
            self.max_native,
            self.oversized
        );
    }
}

// A key containing a NUL byte cannot be a BSON cstring. Never rewrite keys.
fn check_shape(value: &Value, depth: usize) -> Result<(), &'static str> {
    if (value.is_array() || value.is_object()) && depth > 100 {
        return Err("depth");
    }
    match value {
        Value::Object(fields) => {
            for (key, child) in fields {
                if key.contains('\0') {
                    return Err("key");
                }
                check_shape(child, depth + 1)?;
            }
        }
        Value::Array(values) => {
            for child in values {
                check_shape(child, depth + 1)?;
            }
        }
        Value::Number(n) if n.is_u64() && !n.is_i64() => return Err("unsigned overflow"),
        _ => {}
    }
    Ok(())
}

#[test]
#[ignore = "offline raw vs decoded BSON size comparison across repository samples"]
fn raw_bson_census() {
    let mut samples = Vec::new();
    collect_raw_samples(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../samples"),
        &mut samples,
    );
    samples.sort();
    let mut groups = BTreeMap::<_, Sizes>::new();
    let mut rejected = BTreeMap::<_, usize>::new();
    let mut total = Sizes::default();
    let mut ids = BTreeSet::new();
    // Only the generated ObjectId element is added to the decoded document.
    let generated_id = bson::to_vec(&doc! {"_id": ObjectId::new()}).unwrap().len()
        - bson::to_vec(&doc! {}).unwrap().len();
    for path in &samples {
        let bytes = std::fs::read(path).expect("read repository sample");
        let Ok(decoded) = rokbattles_mail_codec::decode(&bytes) else {
            *rejected.entry("decode").or_default() += 1;
            continue;
        };
        // Only approved exact labels reach aggregate output. Do not print
        // unknown source values or turn them into collection names.
        let Some(label) = decoded.get("type").and_then(Value::as_str).filter(|label| {
            matches!(
                *label,
                "Battle"
                    | "BarCanyonKillBoss"
                    | "System"
                    | "Alliance"
                    | "EventMemberLootReport"
                    | "DuelBattle2"
                    | "Rss"
                    | "ScoutReport"
                    | "CarriageSentReport"
                    | "KillEliteBarReport"
                    | "GhostCavKillBar"
            )
        }) else {
            *rejected.entry("unknown or invalid type").or_default() += 1;
            continue;
        };
        let Some(kind) = detect_mail_type(&decoded) else {
            *rejected.entry("unsupported").or_default() += 1;
            continue;
        };
        let Ok(mail) = extract_metadata(&decoded) else {
            *rejected.entry("metadata").or_default() += 1;
            continue;
        };
        if decoded.get("_id").is_some() {
            *rejected.entry("reserved _id").or_default() += 1;
            continue;
        }
        if decoded.get("id").and_then(Value::as_str) != Some(mail.id.as_str()) || mail.id.is_empty()
        {
            *rejected.entry("no string id").or_default() += 1;
            continue;
        }
        if !ids.insert(mail.id.clone()) {
            *rejected.entry("duplicate id").or_default() += 1;
            continue;
        }
        if let Err(reason) = check_shape(&decoded, 1) {
            *rejected.entry(reason).or_default() += 1;
            continue;
        }
        let Ok(wire) = bson::to_vec(&decoded) else {
            *rejected.entry("encode").or_default() += 1;
            continue;
        };
        let now = DateTime::from_millis(0);
        let mut envelope = build(DocumentInput {
            original_bytes: &bytes,
            user_agent: "ROKBattles/1.0.0",
            mail: &mail,
            status: if kind.is_processable() { "processed" } else { "unprocessable" },
            now,
        })
        .expect("build raw document");
        // Include the driver's ObjectId and room for a successful queue update.
        envelope.insert("_id", ObjectId::new());
        if kind.is_processable() {
            envelope.insert("processedAt", now);
        }
        let compressed = envelope
            .get_document("mail")
            .expect("mail")
            .get_binary_generic("binary")
            .expect("binary")
            .len();
        let raw = bson::to_vec(&envelope).expect("encode raw").len();
        let native = wire.len() + generated_id;
        if bson::from_slice::<Value>(&wire).ok().as_ref() != Some(&decoded) {
            *rejected.entry("round trip").or_default() += 1;
            continue;
        }
        groups.entry(label.to_owned()).or_default().add(bytes.len(), compressed, raw, native);
        total.add(bytes.len(), compressed, raw, native);
    }

    println!("type,count,original,zstd,raw,native,max_native,oversized");
    for (label, sizes) in groups {
        sizes.print(&label);
    }
    total.print("all");
    println!("scanned={} excluded={rejected:?}", samples.len());
    assert!(total.count > 0);
    assert_eq!(samples.len(), total.count + rejected.values().sum::<usize>());
}
