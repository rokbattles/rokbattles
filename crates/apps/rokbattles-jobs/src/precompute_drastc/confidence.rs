use mongodb::bson::{Bson, Document, doc};

use super::model::PairingKey;

pub(super) fn confidence_pipeline(supported_pairings: &[PairingKey]) -> Vec<Document> {
    vec![
        doc! {
            "$match": { "$expr": exact_pairing_condition(
                "$primary_commander_id", "$secondary_commander_id", supported_pairings
            ) }
        },
        doc! {
            "$group": {
                "_id": {
                    "primary_commander_id": "$primary_commander_id",
                    "secondary_commander_id": "$secondary_commander_id",
                    "player_id": "$player_id",
                },
                "governor_battles": { "$sum": 1_i64 },
            }
        },
        doc! {
            "$group": {
                "_id": {
                    "primary_commander_id": "$_id.primary_commander_id",
                    "secondary_commander_id": "$_id.secondary_commander_id",
                },
                "total_battles": { "$sum": "$governor_battles" },
                "unique_governors": {
                    "$sum": {
                        "$cond": [{ "$gt": ["$_id.player_id", 0_i64] }, 1_i64, 0_i64]
                    }
                },
                "governor_battles_squared_sum": {
                    "$sum": { "$multiply": ["$governor_battles", "$governor_battles"] }
                },
            }
        },
        doc! {
            "$project": {
                "_id": 0,
                "primary_commander_id": "$_id.primary_commander_id",
                "secondary_commander_id": "$_id.secondary_commander_id",
                "total_battles": 1,
                "unique_governors": 1,
                "governor_battles_squared_sum": 1,
            }
        },
    ]
}

fn exact_pairing_condition(
    primary_expr: &'static str,
    secondary_expr: &'static str,
    supported_pairings: &[PairingKey],
) -> Document {
    let pairing_values = supported_pairings
        .iter()
        .map(|key| {
            Bson::Array(vec![
                Bson::Int64(key.primary_commander_id),
                Bson::Int64(key.secondary_commander_id),
            ])
        })
        .collect::<Vec<_>>();

    doc! {
        "$in": [
            [primary_expr, secondary_expr],
            pairing_values,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_pairing_condition_uses_compact_tuple_membership() {
        let condition = exact_pairing_condition(
            "$primary",
            "$secondary",
            &[
                PairingKey { primary_commander_id: 595, secondary_commander_id: 596 },
                PairingKey { primary_commander_id: 509, secondary_commander_id: 6 },
            ],
        );
        let operands = condition.get_array("$in").expect("tuple membership operands");

        assert_eq!(operands.len(), 2);
        assert_eq!(
            operands.first(),
            Some(&Bson::Array(vec![
                Bson::String("$primary".to_string()),
                Bson::String("$secondary".to_string()),
            ]))
        );
        assert_eq!(
            operands.get(1),
            Some(&Bson::Array(vec![
                Bson::Array(vec![Bson::Int64(595), Bson::Int64(596)]),
                Bson::Array(vec![Bson::Int64(509), Bson::Int64(6)]),
            ]))
        );
    }
}
