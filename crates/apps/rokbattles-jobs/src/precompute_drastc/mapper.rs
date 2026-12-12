use futures::StreamExt;
use mongodb::{
    Collection,
    bson::{Bson, Document},
};
use rokbattles_bson::{bson_to_f64, bson_to_i64};
use rokbattles_drastc::{DrastcConfidence, DrastcReferenceRanges, ReferenceRange};

use super::{
    model::{DrastcAggregation, PairingKey, PairingRawTotals},
    pipeline::build_drastc_pipeline,
};
use crate::{combat_lab_season::CombatLabSeason, error::JobsError};

pub(super) async fn read_drastc_aggregation(
    source: &Collection<Document>,
    commander_ids: &[i64],
    supported_pairings: &[PairingKey],
    cutoff_mail_time: i64,
    season: CombatLabSeason,
) -> Result<DrastcAggregation, JobsError> {
    let mut cursor = source
        .aggregate(build_drastc_pipeline(
            commander_ids,
            supported_pairings,
            cutoff_mail_time,
            season,
        ))
        .allow_disk_use(true)
        .hint(season.source_hint())
        .await?;
    let mut aggregation = DrastcAggregation::default();
    while let Some(next) = cursor.next().await {
        merge_result(&mut aggregation, &next?);
    }
    Ok(aggregation)
}

fn merge_result(aggregation: &mut DrastcAggregation, document: &Document) {
    let Some(key) = direct_i64(document, "primary_commander_id")
        .zip(direct_i64(document, "secondary_commander_id"))
        .map(|(primary_commander_id, secondary_commander_id)| PairingKey {
            primary_commander_id,
            secondary_commander_id,
        })
    else {
        return;
    };

    if let Ok(observed) = document.get_document("observed") {
        aggregation.observed.insert(key, map_raw_totals(observed));
    } else if let (Some(battles), Some(governors), Some(squares)) = (
        direct_i64(document, "total_battles"),
        direct_i64(document, "unique_governors"),
        direct_f64(document, "governor_battles_squared_sum"),
    ) {
        aggregation.confidences.insert(
            key,
            DrastcConfidence::from_governor_distribution(
                u64::try_from(battles).unwrap_or_default(),
                u64::try_from(governors).unwrap_or_default(),
                squares,
            ),
        );
    }
    if let Ok(ranges) = document.get_document("reference_ranges")
        && let Some(ranges) = map_reference_ranges(ranges)
    {
        aggregation.reference_ranges = ranges;
    }
}

fn map_raw_totals(document: &Document) -> PairingRawTotals {
    PairingRawTotals {
        total_battles: direct_i64(document, "total_battles").unwrap_or_default(),
        kill_points_gained: direct_i64(document, "kill_points_gained").unwrap_or_default(),
        kill_points_lost: direct_i64(document, "kill_points_lost").unwrap_or_default(),
        severely_wounded_inflicted: direct_i64(document, "severely_wounded_inflicted")
            .unwrap_or_default(),
        severely_wounded_taken: direct_i64(document, "severely_wounded_taken").unwrap_or_default(),
        healing_total: direct_i64(document, "healing_total").unwrap_or_default(),
        opponent_dead: direct_i64(document, "opponent_dead").unwrap_or_default(),
        opponent_slightly_wounded: direct_i64(document, "opponent_slightly_wounded")
            .unwrap_or_default(),
        sender_dead: direct_i64(document, "sender_dead").unwrap_or_default(),
        sender_slightly_wounded: direct_i64(document, "sender_slightly_wounded")
            .unwrap_or_default(),
        normalized_duration_seconds_total: direct_f64(
            document,
            "normalized_duration_seconds_total",
        )
        .unwrap_or_default(),
        decisive_battles: direct_i64(document, "decisive_battles").unwrap_or_default(),
        wins: direct_i64(document, "wins").unwrap_or_default(),
        positive_trades: direct_i64(document, "positive_trades").unwrap_or_default(),
    }
}

fn map_reference_ranges(document: &Document) -> Option<DrastcReferenceRanges> {
    let samples = usize::try_from(direct_i64(document, "samples")?).ok()?;
    Some(DrastcReferenceRanges {
        damage: percentile_range(samples, document, "damage"),
        sustainability: percentile_range(samples, document, "sustainability"),
        trade: trade_range(samples, document),
        consistency: percentile_range(samples, document, "consistency"),
    })
}

fn percentile_range(samples: usize, document: &Document, key: &str) -> ReferenceRange {
    let Some(Bson::Array(values)) = document.get(key) else {
        return ReferenceRange::new(0, 0.0, 0.0);
    };
    ReferenceRange::new(
        samples,
        values.first().and_then(bson_to_f64).unwrap_or_default(),
        values.get(1).and_then(bson_to_f64).unwrap_or_default(),
    )
}

fn trade_range(samples: usize, document: &Document) -> ReferenceRange {
    let Some(Bson::Array(values)) = document.get("trade") else {
        return ReferenceRange::new(0, 0.0, 0.0);
    };
    ReferenceRange::new(samples, 0.0, values.first().and_then(bson_to_f64).unwrap_or_default())
}

fn direct_i64(document: &Document, key: &str) -> Option<i64> {
    document.get(key).and_then(bson_to_i64)
}
fn direct_f64(document: &Document, key: &str) -> Option<f64> {
    document.get(key).and_then(bson_to_f64)
}

#[cfg(test)]
mod tests {
    use mongodb::bson::doc;

    use super::*;

    #[tokio::test]
    #[ignore = "requires a local MongoDB 9.0+ database in MONGODB_URI"]
    async fn mixed_reports_exclude_swarming_senders_but_keep_open_field_opponents() {
        let sender = PairingKey { primary_commander_id: 3, secondary_commander_id: 6 };
        let opponent = PairingKey { primary_commander_id: 6, secondary_commander_id: 3 };
        for season in [CombatLabSeason::Soc, CombatLabSeason::PreSoc] {
            let pipeline = build_drastc_pipeline(&[3, 6], &[opponent], 0, season);
            let mut result = DrastcAggregation::default();
            for row in crate::combat_lab_pipeline::aggregate_test_battles(pipeline).await {
                merge_result(&mut result, &row);
            }

            // Both pairs inform reference ranges. Only the supported one contributes confidence.
            assert_eq!(result.observed.len(), 2);
            assert_eq!(result.observed[&sender].total_battles, 1);
            assert_eq!(result.observed[&opponent].total_battles, 2);
            assert_eq!(result.confidences.len(), 1);
            assert_eq!(result.confidences[&opponent].unique_governors, 1);
            assert_eq!(result.confidences[&opponent].effective_governors, 1.0);
        }
    }

    #[test]
    fn incomplete_governor_counts_do_not_replace_observations_or_create_confidence() {
        let key = PairingKey { primary_commander_id: 3, secondary_commander_id: 6 };
        let mut result = DrastcAggregation::default();
        merge_result(
            &mut result,
            &doc! {
                "primary_commander_id": 3,
                "secondary_commander_id": 6,
                "observed": { "total_battles": 10, "kill_points_gained": 750 },
                "reference_ranges": { "samples": 5, "damage": [10.0, 25.0] },
            },
        );

        let counts = doc! {
            "primary_commander_id": 3,
            "secondary_commander_id": 6,
            "total_battles": 10,
            "unique_governors": 2,
            "governor_battles_squared_sum": 50,
        };
        for field in counts.keys() {
            let mut partial = counts.clone();
            partial.remove(field);
            merge_result(&mut result, &partial);
        }
        assert!(result.confidences.is_empty());
        assert_eq!(result.observed.len(), 1);
        assert_eq!(result.observed[&key].kill_points_gained, 750);
        assert_eq!(result.reference_ranges.damage, ReferenceRange::new(5, 10.0, 25.0));
    }

    #[test]
    fn confidence_and_observations_for_the_same_pair_merge_in_either_order() {
        let key = PairingKey { primary_commander_id: 595, secondary_commander_id: 596 };
        let observed = doc! {
            "primary_commander_id": 595_i64,
            "secondary_commander_id": 596_i64,
            "observed": { "total_battles": 111_512_i64 },
        };
        let confidence = doc! {
            "primary_commander_id": 595_i64,
            "secondary_commander_id": 596_i64,
            "total_battles": 111_512_i64,
            "unique_governors": 816_i64,
            "governor_battles_squared_sum": 437_627_902_i64,
        };
        for rows in [[&observed, &confidence], [&confidence, &observed]] {
            let mut result = DrastcAggregation::default();
            for row in rows {
                merge_result(&mut result, row);
            }
            assert_eq!(result.observed[&key].total_battles, 111_512);
            let confidence = &result.confidences[&key];
            assert_eq!(confidence.unique_governors, 816);
            assert!((confidence.effective_governors - 28.41).abs() < 0.005);
        }
    }

    #[test]
    fn merge_result_maps_observed_totals_and_reference_ranges() {
        let mut result = DrastcAggregation::default();
        merge_result(
            &mut result,
            &doc! {
                "primary_commander_id": 579_i64,
                "secondary_commander_id": 575_i64,
                "observed": { "total_battles": 2_i64, "kill_points_gained": 250_i64 },
                "reference_ranges": { "samples": 3_i64, "damage": [1.0, 2.0], "sustainability": [-1.0, 1.0], "consistency": [0.1, 0.9], "trade": [2.0] },
            },
        );
        let key = PairingKey { primary_commander_id: 579, secondary_commander_id: 575 };
        assert_eq!(result.observed[&key].total_battles, 2);
        assert_eq!(result.reference_ranges.damage.sample_count(), 3);
    }
}
