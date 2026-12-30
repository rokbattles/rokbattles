//! Loot projections shared by governor queries and the periodic barbarian job.

use mongodb::bson::{Document, doc};

use super::TEST_CLIENT_APP_ID;

fn exclude_test_client() -> Document {
    // The client ID precedes the dash in AppUid. A bare number is a user ID.
    doc! {
        "body.content.SelfChar.AppUid": {
            "$not": { "$regex": format!(r"^\s*\+?0*{TEST_CLIENT_APP_ID}-") }
        }
    }
}

fn attack_entries() -> Document {
    doc! {"$cond": [
        { "$eq": [{ "$type": "$body.content.Attacks" }, "object"] },
        { "$objectToArray": "$body.content.Attacks" },
        [],
    ]}
}

/// The KDMT loot feed exports full reports with any non-empty NPC loot.
pub(crate) fn reward_filter() -> Document {
    let mut filter = exclude_test_client();
    filter.insert(
        "$expr",
        doc! { "$anyElementTrue": [{ "$map": {
            "input": attack_entries(), "as": "entry",
            "in": { "$cond": [
                { "$isArray": "$$entry.v.NpcKillLoot" },
                { "$gt": [{ "$size": "$$entry.v.NpcKillLoot" }, 0] },
                false,
            ] }
        } }] },
    );
    filter.insert(
        "$nor",
        vec![doc! {
            "serverId": 1,
            "body.content.Role": "dungeon",
            "$and": [
                { "body.content.SelfChar.Session": { "$regex": r"(^|&)mode=abp(&|$)" } },
                { "body.content.SelfChar.Session": { "$regex": r"(^|&)submode=DiyEgypt(&|$)" } },
            ],
        }],
    );
    filter
}

/// Select raw Battle mail containing the requested NPCs. Personal queries keep
/// every attack in a matching report to identify collateral kills. The scheduled
/// job only needs attacks against NPCs, across all players and mail times.
pub fn pipeline(mut opponent: Document, governor: Option<(&str, &Document)>) -> Vec<Document> {
    let mut filter = exclude_test_client();
    if let Some((receiver, time)) = governor {
        filter.insert("receiver", receiver);
        filter.extend(time.clone());
    }

    let mut attacks = attack_entries();
    let mut fields = doc! {
        "npc": {
            "type": integer("$$attack.v.CIdt.NpcType"),
            "b_type": integer("$$attack.v.CIdt.NpcBType"),
            "experience": integer("$$attack.v.NpcAtkExp"),
            "loot": { "$map": {
                "input": { "$cond": [
                    { "$isArray": "$$attack.v.NpcKillLoot" }, "$$attack.v.NpcKillLoot", null,
                ] },
                "as": "reward",
                "in": {
                    "type": integer("$$reward.Type"),
                    "sub_type": integer("$$reward.SubType"),
                    "value": integer("$$reward.Value"),
                }
            } }
        }
    };
    let mut projection = doc! { "_id": 0 };
    if governor.is_some() {
        projection.insert("metadata.mail_time", "$time");
        fields.insert("player_id", integer("$$attack.v.CIdt.PId"));
        fields.insert("start_tick", "$$attack.v.Bts");
        fields
            .insert("battle_results", doc! { "opponent": { "remaining": "$$attack.v.Kill.Cnt" } });
        fields.insert("key", "$$attack.k");
        fields.insert(
            "number",
            doc! { "$convert": {
                "input": { "$getField": {
                    "input": { "$regexFind": { "input": "$$attack.k", "regex": "^[0-9]+" } },
                    "field": "match",
                } },
                "to": "decimal",
                "onError": null,
            } },
        );
        opponent.insert("player_id", -2);
    } else {
        // Dynamic attack keys preclude an index on PId. Skip PvP opponents before
        // mapping the reward fields, especially for large multi-attack battles.
        attacks = doc! { "$filter": {
            "input": attacks, "as": "attack",
            "cond": { "$eq": [integer("$$attack.v.CIdt.PId"), -2] },
        } };
        fields.insert("player_id", doc! { "$literal": -2 });
    }

    projection.insert(
        "opponents",
        doc! { "$map": {
            "input": attacks, "as": "attack", "in": fields,
        } },
    );
    let mut stages = vec![
        doc! { "$match": filter },
        doc! { "$project": projection },
        doc! { "$match": { "opponents": { "$elemMatch": opponent } } },
    ];
    if governor.is_some() {
        // When ticks tie, the original order is numeric prefix then full (possibly suffixed) key.
        stages.push(doc! { "$set": { "opponents": { "$sortArray": {
            "input": "$opponents", "sortBy": { "number": 1, "key": 1 },
        } } } });
    }
    stages
}

// The game can encode an integer as a decimal string. Leave other values to
// Mongo's numeric matching and the Rust consumer's exact integer checks.
fn integer(path: &str) -> Document {
    doc! { "$cond": [
        { "$eq": [{ "$type": path }, "string"] },
        { "$convert": { "input": path, "to": "long", "onError": null } },
        path,
    ] }
}

#[cfg(test)]
mod tests {
    use futures::TryStreamExt;
    use mongodb::{Client, Database, bson::oid::ObjectId};
    use rokbattles_bson::{nested_array, nested_i64_exact};

    use super::*;

    #[tokio::test]
    #[ignore = "requires a local MongoDB server in MONGODB_TEST_URI"]
    async fn raw_battle_loot_preserves_attacks_and_excludes_test_clients() {
        let client =
            Client::with_uri_str(std::env::var("MONGODB_TEST_URI").unwrap()).await.unwrap();
        let db = client.database(&format!("battle_loot_test_{}", ObjectId::new()));
        let result = tokio::spawn(check_battles(db.clone())).await;
        db.drop().await.unwrap();
        result.unwrap();
    }

    async fn check_battles(db: Database) {
        let collection = db.collection::<Document>("v2_mail_Battle");
        let sample: Document = serde_json::from_str(include_str!(
            "../../../../../samples/Battle/Persistent.Mail.33830971176980291131.json"
        ))
        .unwrap();
        let marauder = |uid: &str| {
            doc! {
                "receiver": "player_1",
                "time": 123,
                "body": { "content": {
                    "SelfChar": { "AppUid": uid },
                    "Attacks": {
                        "10": { "CIdt": { "PId": 12 }, "Bts": 4 },
                        "2_f": { "CIdt": { "PId": "-2", "NpcType": "99", "NpcBType": "15" },
                            "Bts": 4, "NpcAtkExp": "3000", "NpcKillLoot": [
                                { "Type": "2", "SubType": "128", "Value": "5" },
                            ] },
                        "2_a": { "CIdt": { "PId": -2 }, "Bts": 4, "NpcKillLoot": {} },
                    }
                } },
            }
        };
        collection
            .insert_many([
                sample,
                marauder("10088010"),
                marauder(" 10088010-123"),
                doc! { "body": { "content": { "Attacks": [] } } },
            ])
            .await
            .unwrap();

        let time = doc! { "time": { "$gt": 1_769_802_911_843_204_i64 } };
        let rows: Vec<_> = collection
            .aggregate(pipeline(doc! { "npc.b_type": 1 }, Some(("player_71738515", &time))))
            .await
            .unwrap()
            .try_collect()
            .await
            .unwrap();
        assert_eq!(rows.len(), 1);
        let opponents = rows[0].get_array("opponents").unwrap();
        assert_eq!(opponents.len(), 2);
        let barbarian = opponents[0].as_document().unwrap();
        let fort = opponents[1].as_document().unwrap();
        assert_eq!(nested_i64_exact(barbarian, &["npc", "type"]), Some(34));
        assert_eq!(nested_i64_exact(barbarian, &["npc", "experience"]), Some(4760));
        assert_eq!(
            nested_i64_exact(barbarian, &["battle_results", "opponent", "remaining"]),
            Some(0)
        );
        assert_eq!(nested_array(barbarian, &["npc", "loot"]).unwrap().len(), 3);
        assert_eq!(nested_i64_exact(fort, &["start_tick"]), Some(906321));

        let target = doc! { "npc.b_type": 15, "npc.type": { "$in": [99, 100] } };
        let time = doc! { "time": 123 };
        for governor in [None, Some(("player_1", &time))] {
            let rows: Vec<_> = collection
                .aggregate(pipeline(target.clone(), governor))
                .await
                .unwrap()
                .try_collect()
                .await
                .unwrap();
            assert_eq!(rows.len(), 1);
            let opponents = rows[0].get_array("opponents").unwrap();
            if governor.is_some() {
                let keys: Vec<_> = opponents.iter().map(|a| a["key"].as_str().unwrap()).collect();
                assert_eq!(keys, ["2_a", "2_f", "10"]);
            } else {
                assert_eq!(opponents.len(), 2);
            }
            let npc = opponents
                .iter()
                .find_map(|opponent| {
                    opponent["npc"].as_document().filter(|npc| npc.contains_key("type"))
                })
                .unwrap();
            assert_eq!(npc.get_i64("experience").unwrap(), 3000);
            assert_eq!(
                npc.get_array("loot").unwrap()[0].as_document().unwrap(),
                &doc! { "type": 2_i64, "sub_type": 128_i64, "value": 5_i64 }
            );
        }
    }
}
