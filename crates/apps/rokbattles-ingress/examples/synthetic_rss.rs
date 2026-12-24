//! Emits synthetic, paired raw and decoded Rss rows for tools/mail-storage.
//! Accepts no input and has no database connection.
use std::io::{BufWriter, Write, stdout};

use mongodb::bson::{self, Binary, Bson, DateTime, doc, spec::BinarySubtype};
use serde_json::json;
use sha2::{Digest, Sha256};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut output = BufWriter::new(stdout().lock());
    let now = DateTime::from_millis(1_770_000_000_000);
    for i in 0_i64..8192 {
        let id = format!("10000000000000000{i:04}");
        let receiver = format!("player_{}", i % 32);
        let time = 1_770_000_000_000_000_i64 + i * 1_000_000;
        let mail = json!({
            "id": id, "time": time, "receiver": receiver, "type": "Rss", "serverId": 1001,
            "sender": "system", "box": "Report", "title": "", "addition": "", "attachments": [],
            "isMergeChild": false, "unread": false,
            "senderInfo": {"Name":"system","Abbr":""}, "receiverInfo":{"Name":"","Abbr":""},
            "body":{"content":{
                "ResType": 1+i%5, "ResValue": i as f64 + 0.25, "talentAdd": i%71,
                "ResCollectCrystal": i%13, "Level": 6, "Time": time/1_000_000,
                "Pos": {"X":(i*997%4096) as f64 + 0.5, "Y":(i*571%4096) as f64 + 0.25},
                "FactionTechPoint":0, "KingdomTechPoint":0, "LegionTechPoint":0,
            }}
        });
        let bytes = rokbattles_mail_codec::encode(&mail)?;
        let decoded = rokbattles_mail_codec::decode(&bytes)?;
        if decoded != mail {
            return Err("synthetic mail did not round-trip".into());
        }
        let checksum = format!("{:x}", Sha256::digest(&bytes));
        let binary = Binary {
            subtype: BinarySubtype::Generic,
            bytes: zstd::stream::encode_all(bytes.as_slice(), 6)?,
        };
        let raw = doc! {
            "metadata": { "userAgent": "ROKBattles/1.0.0", "checksum": checksum,
                "size": i64::try_from(bytes.len())?, "algo": "zstd" },
            "mail": { "id": id, "receiver": receiver, "time": time, "binary": binary },
            "status": "pending", "createdAt": now, "updatedAt": now,
        };
        let pair = doc! { "source": raw, "native": bson::to_document(&decoded)? };
        writeln!(output, "{}", Bson::Document(pair).into_canonical_extjson())?;
    }
    output.flush()?;
    Ok(())
}
