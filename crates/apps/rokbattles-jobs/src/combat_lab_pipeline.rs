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

/// Exercise both pipelines against the same fights without reading or writing a collection.
#[cfg(test)]
pub(crate) async fn aggregate_test_battles(stages: Vec<Document>) -> Vec<Document> {
    use futures::TryStreamExt;

    let sender = doc! {
        "player_id": 11_i64,
        "commanders": { "primary": { "id": 3_i64 }, "secondary": { "id": 6_i64 } },
    };
    let opponent = doc! {
        "player_id": 12_i64,
        "battle_results": {
            "sender": { "kill_points": 150, "severely_wounded": 5, "dead": 1, "heal": 7 },
            "opponent": { "kill_points": 80, "severely_wounded": 9, "dead": 2, "heal": 12 },
        },
        "commanders": { "primary": { "id": 6_i64 }, "secondary": { "id": 3_i64 } },
    };
    let mut rally = opponent.clone();
    rally.insert("rally", true);
    rally.insert("end_tick", 2_i64);
    let mut rally_sender = sender.clone();
    rally_sender.insert("rally", true);
    let battle = |sender: Document, opponents: Vec<Document>| {
        doc! {
            "metadata": { "kvk": true, "mail_time": 1_790_000_000_000_000_i64 },
            "sender": sender, "opponents": opponents,
        }
    };
    let reports = vec![
        battle(sender.clone(), vec![opponent.clone()]),
        battle(sender, vec![opponent.clone(), rally]),
        battle(rally_sender, vec![opponent]),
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
