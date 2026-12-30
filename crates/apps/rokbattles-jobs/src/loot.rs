//! Reward identifiers, quantities, and rates used by the loot precomputations.

use mongodb::bson::{Bson, Document, doc};
use rokbattles_bson::{bson_to_f64, bson_to_i32_exact, bson_to_i64_exact};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct LootKey {
    pub reward_type: i32,
    pub sub_type: i32,
}

#[derive(Debug, Default)]
pub(crate) struct LootStats {
    pub seen: usize,
    pub total_quantity: i64,
    pub min: Option<i64>,
    pub max: Option<i64>,
}

impl LootStats {
    pub fn record(&mut self, quantity: i64) {
        self.seen += 1;
        self.total_quantity += quantity;
        self.min = Some(self.min.map_or(quantity, |v| v.min(quantity)));
        self.max = Some(self.max.map_or(quantity, |v| v.max(quantity)));
    }
}

pub(crate) fn direct_i32(document: &Document, key: &str) -> Option<i32> {
    document.get(key).and_then(bson_to_i32_exact)
}

pub(crate) fn direct_i64(document: &Document, key: &str) -> Option<i64> {
    document.get(key).and_then(bson_to_i64_exact)
}

pub(crate) fn direct_f64(document: &Document, key: &str) -> Option<f64> {
    document.get(key).and_then(bson_to_f64)
}

pub(crate) fn rate(part: usize, total: usize) -> f64 {
    if total == 0 { 0.0 } else { part as f64 / total as f64 }
}

fn rate_i64(total_quantity: i64, seen: usize) -> f64 {
    if seen == 0 { 0.0 } else { total_quantity as f64 / seen as f64 }
}

pub(crate) fn usize_to_i64(value: usize) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

pub(crate) fn build_loot_document(
    key: LootKey,
    stats: &LootStats,
    results: usize,
    default_quantity: i64,
) -> Document {
    doc! {
        "type": key.reward_type,
        "sub_type": key.sub_type,
        "results": usize_to_i64(stats.seen),
        "drop_rate": rate(stats.seen, results),
        "quantity": {
            "min": stats.min.unwrap_or(default_quantity),
            "max": stats.max.unwrap_or(default_quantity),
        },
        "total_quantity": stats.total_quantity,
        "average_quantity": rate_i64(stats.total_quantity, stats.seen),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Reward {
    pub key: LootKey,
    pub quantity: i64,
}

impl Reward {
    fn parse(value: &Bson) -> Option<Self> {
        let doc = value.as_document()?;
        Some(Self {
            key: LootKey {
                reward_type: direct_i32(doc, "type")?,
                sub_type: direct_i32(doc, "sub_type")?,
            },
            quantity: direct_i64(doc, "value")?,
        })
    }

    pub fn positive(value: &Bson) -> Option<Self> {
        let reward = Self::parse(value)?;
        (reward.quantity > 0).then_some(reward)
    }

    pub fn with_empty_slot(value: &Bson) -> Option<Self> {
        let reward = Self::parse(value)?;
        let empty = reward.key.reward_type == 2 && reward.key.sub_type == 0 && reward.quantity == 0;
        (empty || (reward.quantity > 0 && reward.key.sub_type != 0)).then_some(reward)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use mongodb::{
        Client, Database,
        bson::{DateTime, oid::ObjectId},
    };
    use rokbattles_api::db::ReportsStore;

    use super::*;
    use crate::{
        loot_window::loot_cutoff_mail_time,
        precompute_barbarianfort::precompute_barbarian_fort_data,
        precompute_baulur::precompute_baulur_data,
        precompute_kahar_treasure::precompute_kahar_treasure_data,
        precompute_karuak_ceremony::precompute_karuak_ceremony_data,
        precompute_lohar_trial::precompute_lohar_trial_data,
        precompute_strange_incidents::precompute_strange_incidents_data,
    };

    #[test]
    fn event_reward_rules_distinguish_positive_subtype_zero_from_empty_slots() {
        let reward = |quantity| Bson::Document(doc! {"type": 2, "sub_type": 0, "value": quantity});
        assert!(Reward::positive(&reward(1)).is_some());
        assert!(Reward::with_empty_slot(&reward(1)).is_none());
        assert!(Reward::positive(&reward(0)).is_none());
        assert!(Reward::with_empty_slot(&reward(0)).is_some());
    }

    #[tokio::test]
    #[ignore = "requires a local MongoDB server in MONGODB_TEST_URI"]
    async fn loot_jobs_compute_rewards_from_raw_mail_only() {
        let uri = std::env::var("MONGODB_TEST_URI").expect("set MONGODB_TEST_URI");
        let client = Client::with_uri_str(uri).await.expect("connect");
        let db = client.database(&format!("loot_test_{}", ObjectId::new()));
        let result = tokio::spawn(check_raw_loot(db.clone())).await;
        db.drop().await.expect("remove test database");
        result.expect("check reward totals");
    }

    fn sample(kind: &str, id: &str, time: i64) -> Document {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../../samples/{kind}/Persistent.Mail.{id}.json"));
        let mut mail: Document = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        mail.insert("time", time);
        mail
    }

    async fn check_raw_loot(db: Database) {
        let store = ReportsStore::new(db.clone());
        let now = DateTime::now();
        let recent = now.timestamp_millis() * 1_000 - 1_000_000;
        let expired = loot_cutoff_mail_time(now) - 1;

        // Only the two recent copies should be read, and only one should count.
        for (kind, id) in [
            ("BarCanyonKillBoss", "21162669176948646831"),
            ("EventMemberLootReport", "28722408178369207531"),
            ("KillEliteBarReport", "58095236179130567531"),
            ("GhostCavKillBar", "13411379179417835931"),
        ] {
            let mail = sample(kind, id, recent);
            let mut copy = mail.clone();
            copy.insert("id", "copy");
            copy.insert("receiver", "player_42");
            copy.insert("time", recent + 1_000_000);
            let mut old = mail.clone();
            old.insert("id", "old");
            old.insert("time", expired);
            db.collection::<Document>(&format!("v2_mail_{kind}"))
                .insert_many([copy, old, mail])
                .await
                .unwrap();
        }

        precompute_baulur_data(&store).await.unwrap();
        precompute_karuak_ceremony_data(&store).await.unwrap();
        precompute_lohar_trial_data(&store).await.unwrap();
        precompute_strange_incidents_data(&store).await.unwrap();
        for (collection, mut expected) in [
            (
                store.precomputed_baulur_collection(),
                doc! {
                    "kind": 102_000_055, "totals.results": 7, "roll_pool.slots.0.loot.0.total_quantity": 21,
                },
            ),
            (
                store.precomputed_karuak_ceremony_collection(),
                doc! {
                    "kind": 30_001, "totals.results": 33, "slots.0.loot.0.total_quantity": 12,
                },
            ),
            (
                store.precomputed_lohar_trial_collection(),
                doc! {
                    "kind": 112, "totals.results": 2, "slots.0.loot.0.total_quantity": 10,
                },
            ),
            (
                store.precomputed_strange_incidents_collection(),
                doc! {
                    "kind": 70_005, "totals.results": 1, "slots.5.loot.0.sub_type": 8450,
                },
            ),
        ] {
            expected.extend(doc! { "totals.reports": 2, "totals.duplicate_reports": 1 });
            assert_eq!(
                collection.count_documents(expected).await.unwrap(),
                1,
                "{}",
                collection.name()
            );
        }

        // Fort statistics cover all time. Kahar counts both reward subtypes in the last year.
        let mut old_kahar = sample("System", "22165348178347040031", expired);
        old_kahar.insert("id", "old_kahar");
        db.collection::<Document>("v2_mail_System")
            .insert_many([
                sample("System", "87880577177133732531", expired),
                sample("System", "54530305177357763431", recent),
                sample("System", "22165348178347040031", recent),
                sample("System", "42958958179098346522", recent),
                sample("System", "100458224177735425125", recent), // unrelated bundle
                old_kahar,
            ])
            .await
            .unwrap();
        let kahar = precompute_kahar_treasure_data(&store).await.unwrap();
        assert_eq!((kahar.documents_read, kahar.mails_counted), (2, 2));
        let treasure = store
            .precomputed_kahar_treasure_collection()
            .find_one(doc! {
                "kind": "all", "totals.ap_used": 400, "slots.0.loot.0.total_quantity": 90_000,
            })
            .await
            .unwrap();
        assert!(treasure.is_some());
        let forts = precompute_barbarian_fort_data(&store).await.unwrap();
        assert_eq!((forts.documents_read, forts.reports_counted), (2, 2));
        let fort = store
            .precomputed_barbarian_fort_collection()
            .find_one(doc! {
                "kind": 1, "level": 10, "reward_tiers.0.tier": 7,
                "reward_tiers.0.loot": { "$elemMatch": { "sub_type": 7006, "total_quantity": 72 } },
            })
            .await
            .unwrap();
        assert!(fort.is_some());
    }
}
