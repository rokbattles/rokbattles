//! MongoDB projection expressions shared by Combat Lab jobs.

use mongodb::bson::{Bson, Document, doc};

pub(crate) fn commander_condition(primary: &str, secondary: &str, ids: &[Bson]) -> Document {
    doc! {
        "$and": [
            { "$in": [primary, ids.to_vec()] },
            { "$in": [secondary, ids.to_vec()] },
            { "$ne": [primary, secondary] },
        ]
    }
}

pub(crate) fn conditional_entry(condition: Document, entry: Document) -> Document {
    doc! {
        "$cond": [
            condition,
            Bson::Array(vec![Bson::Document(entry)]),
            Bson::Array(Vec::new()),
        ]
    }
}

pub(crate) fn normalize_timestamp_expr(value: Document) -> Document {
    doc! {
        "$let": {
            "vars": {
                "raw": value.clone(),
                "abs": { "$abs": value },
            },
            "in": {
                "$switch": {
                    "branches": [
                        {
                            "case": { "$lt": ["$$abs", 1_000_000_000_000_f64] },
                            "then": { "$multiply": ["$$raw", 1000.0] },
                        },
                        {
                            "case": { "$gte": ["$$abs", 100_000_000_000_000_000_f64] },
                            "then": { "$divide": ["$$raw", 1_000_000.0] },
                        },
                        {
                            "case": { "$gte": ["$$abs", 100_000_000_000_000_f64] },
                            "then": { "$divide": ["$$raw", 1000.0] },
                        },
                    ],
                    "default": "$$raw",
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) const TEST_MAIL_MS: i64 = 1_790_000_000_000;

/// Exercise both pipelines against the same fights without reading or writing a collection.
#[cfg(test)]
pub(crate) async fn aggregate_test_battles(stages: Vec<Document>) -> Vec<Document> {
    use futures::TryStreamExt;

    let battle = |mut sender: Document, mut opponents: Vec<Document>| {
        sender.extend(doc! {
            "player_id": 11_i64, "server_season": "2.1",
            "commanders": { "primary": { "id": 3_i64 }, "secondary": { "id": 6_i64 } },
        });
        for opponent in &mut opponents {
            opponent.extend(doc! {
                "player_id": 12_i64,
                "battle_results": {
                    "sender": { "kill_points": 150, "severely_wounded": 5, "dead": 1, "heal": 7 },
                    "opponent": { "kill_points": 80, "severely_wounded": 9, "dead": 2, "heal": 12 },
                },
                "commanders": { "primary": { "id": 6_i64 }, "secondary": { "id": 3_i64 } },
            });
        }
        doc! {
            "metadata": { "kvk": true, "mail_time": TEST_MAIL_MS * 1_000 },
            "sender": sender, "opponents": opponents,
        }
    };
    let reports = vec![
        battle(doc! {}, vec![doc! {}]),
        battle(doc! {}, vec![doc! {}, doc! { "rally": true, "end_tick": 2_i64 }]),
        battle(doc! { "rally": true }, vec![doc! {}]),
        battle(doc! {}, vec![doc! { "structure_id": 1_i64 }]),
        battle(doc! { "alliance_building_id": 1_i64 }, vec![doc! {}]),
    ];
    let source = doc! { "$documents": { "$literal": reports } };
    let client = mongodb::Client::with_uri_str(std::env::var("MONGODB_URI").expect("test URI"))
        .await
        .expect("test client");
    client
        .default_database()
        .expect("database in test URI")
        .aggregate(std::iter::once(source).chain(stages))
        .await
        .expect("aggregate fixture")
        .try_collect()
        .await
        .expect("fixture rows")
}
