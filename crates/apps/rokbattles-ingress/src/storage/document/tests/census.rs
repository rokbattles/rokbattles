//! Offline upper-cost comparison for embedding the entire decoded root.
//! Only aggregate counts and byte lengths leave the measurement loop.

use std::collections::BTreeMap;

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
    inline: usize,
    max_inline: usize,
    oversized: usize,
}

impl Sizes {
    fn add(&mut self, original: usize, compressed: usize, raw: usize, inline: usize) {
        self.count += 1;
        self.original += original;
        self.compressed += compressed;
        self.raw += raw;
        self.inline += inline;
        self.max_inline = self.max_inline.max(inline);
        self.oversized += usize::from(inline > 16 * 1024 * 1024);
    }

    fn print(&self, category: &str) {
        println!(
            "{category},{},{},{},{},{},{},{}",
            self.count,
            self.original,
            self.compressed,
            self.raw,
            self.inline,
            self.max_inline,
            self.oversized
        );
    }
}

// Embedding under one new top-level key consumes a level. Exclude ambiguous
// query paths and Extended JSON markers before invoking the BSON serializer.
fn check_shape(value: &Value, depth: usize) -> Result<(), &'static str> {
    if (value.is_array() || value.is_object()) && depth > 100 {
        return Err("depth");
    }
    match value {
        Value::Object(fields) => {
            for (key, child) in fields {
                if key.is_empty() || key.starts_with('$') || key.contains(['.', '\0']) {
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
    for path in &samples {
        let bytes = std::fs::read(path).expect("read repository sample");
        let Ok(decoded) = rokbattles_mail_codec::decode(&bytes) else {
            *rejected.entry("decode").or_default() += 1;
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
        if let Err(reason) = check_shape(&decoded, 2) {
            *rejected.entry(reason).or_default() += 1;
            continue;
        }
        let Ok(native) = bson::to_document(&decoded) else {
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
        envelope.insert("decoded", native);
        let Ok(inline) = bson::to_vec(&envelope) else {
            *rejected.entry("wire encode").or_default() += 1;
            continue;
        };
        let restored = bson::from_slice::<Document>(&inline).ok();
        let root = restored.as_ref().and_then(|doc| doc.get_document("decoded").ok());
        if root.and_then(|doc| serde_json::to_value(doc).ok()).as_ref() != Some(&decoded) {
            *rejected.entry("round trip").or_default() += 1;
            continue;
        }
        groups.entry(kind.as_str()).or_default().add(bytes.len(), compressed, raw, inline.len());
        total.add(bytes.len(), compressed, raw, inline.len());
    }

    println!("category,count,original,zstd,raw,inline,max_inline,oversized");
    for (category, sizes) in groups {
        sizes.print(category);
    }
    total.print("all");
    println!("scanned={} excluded={rejected:?}", samples.len());
    assert!(total.count > 0);
    assert_eq!(samples.len(), total.count + rejected.values().sum::<usize>());
}
