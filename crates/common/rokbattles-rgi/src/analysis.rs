//! Descriptive highlights computed from the recorded samples and displayed predictions.

use serde::Serialize;

use crate::{Change, Replacement, Risk, Sample};

// December 90th-percentile absolute errors set the scale for highlights.
// These cutoffs do not give an individual prediction a confidence interval.
const CHANGE_P90: u64 = 195_510;
const REPLACEMENT_P90: i64 = 1_391_165;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Analysis {
    pub lowest_strength: LowestStrength,
    pub closing_troops: i64,
    pub notable_change: Option<Change>,
    pub lowest_coverage: Option<LowestCoverage>,
    pub peak_risk: Option<Risk>,
}

#[derive(Debug, Serialize)]
pub struct LowestStrength {
    pub elapsed: i64,
    pub troops: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LowestCoverage {
    pub elapsed: i64,
    pub duration: i64,
    pub ratio: f64,
    pub net_change: i64,
    pub notable_shortfall: bool,
}

pub(super) fn summarize(
    samples: &[Sample],
    changes: &[Change],
    replacement: &[Replacement],
    risk: &[Risk],
) -> Option<Analysis> {
    // Strength covers the full timeline, including samples before direct contact.
    let lowest = samples.iter().min_by_key(|s| s.count)?;
    let lowest_strength =
        LowestStrength { elapsed: lowest.tick - samples.first()?.tick, troops: lowest.count };
    // Rows are chronological. max_by returns the last tie, so visit newest first.
    let notable_change = changes
        .iter()
        .rev()
        .max_by_key(|c| c.actual.abs_diff(c.expected))
        .filter(|c| c.actual.abs_diff(c.expected) > CHANGE_P90)
        .copied();
    let peak_risk =
        risk.iter().rev().max_by(|a, b| a.probability.total_cmp(&b.probability)).copied();
    Some(Analysis {
        lowest_strength,
        closing_troops: samples.last()?.count,
        notable_change,
        lowest_coverage: lowest_coverage(changes, replacement),
        peak_risk,
    })
}

fn lowest_coverage(changes: &[Change], windows: &[Replacement]) -> Option<LowestCoverage> {
    let (window, ratio) = windows
        .iter()
        .filter(|w| w.expected_per_minute > 0)
        .map(|w| (w, w.arrivals_per_minute as f64 / w.expected_per_minute as f64))
        .min_by(|(_, a), (_, b)| a.total_cmp(b))?;

    // Each window owns whole intervals by start time, including any tail
    // that extends past its nominal 30-second bin.
    let span = window.elapsed..window.elapsed + window.duration;
    let net_change = changes.iter().filter(|c| span.contains(&c.elapsed)).map(|c| c.actual).sum();
    let notable_shortfall = ratio <= 0.75
        && window.expected_per_minute - window.arrivals_per_minute > REPLACEMENT_P90
        && net_change < 0;
    Some(LowestCoverage {
        elapsed: window.elapsed,
        duration: window.duration,
        ratio,
        net_change,
        notable_shortfall,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn window(elapsed: i64, arrivals_per_minute: i64, expected_per_minute: i64) -> Replacement {
        Replacement { elapsed, duration: 30, arrivals_per_minute, expected_per_minute }
    }

    #[test]
    fn lowest_strength_includes_precontact_and_empty_highlights_serialize_as_null() {
        let samples = [
            Sample { tick: 100, count: 900_000 },
            Sample { tick: 105, count: 200_000 },
            Sample { tick: 120, count: 200_000 },
            Sample { tick: 150, count: 410_000 },
        ];
        let changes = [Change { elapsed: 20, duration: 30, actual: 210_000, expected: 14_490 }];
        let analysis = summarize(&samples, &changes, &[window(20, 100, 0)], &[]).unwrap();
        assert_eq!(
            serde_json::to_value(analysis).unwrap(),
            json!({
                "lowestStrength": { "elapsed": 5, "troops": 200_000 },
                "closingTroops": 410_000,
                "notableChange": null,
                "lowestCoverage": null,
                "peakRisk": null
            })
        );
    }

    #[test]
    fn tied_extremes_use_the_earliest_retained_observation() {
        let samples = [Sample { tick: 100, count: 700_000 }, Sample { tick: 200, count: 490_000 }];
        let changes = [
            Change { elapsed: 10, duration: 30, actual: 10_000, expected: -190_000 },
            Change { elapsed: 40, duration: 15, actual: -200_000, expected: 100_000 },
            Change { elapsed: 55, duration: 20, actual: 20_000, expected: 10_000 },
            Change { elapsed: 75, duration: 25, actual: 300_000, expected: 0 },
        ];
        let windows = [
            window(10, 0, -1),
            Replacement { duration: 35, ..window(40, 4_500_000, 6_000_000) },
            Replacement { duration: 25, ..window(75, 6_000_000, 8_000_000) },
        ];
        let risk = [
            Risk { elapsed: 10, probability: 0.25 },
            Risk { elapsed: 40, probability: 0.8 },
            Risk { elapsed: 75, probability: 0.8 },
        ];
        let analysis = summarize(&samples, &changes, &windows, &risk).unwrap();
        assert_eq!(analysis.peak_risk.unwrap().elapsed, 40);
        assert_eq!(analysis.notable_change.unwrap().elapsed, 40);
        assert_eq!(
            serde_json::to_value(analysis.lowest_coverage).unwrap(),
            json!({
                "elapsed": 40, "duration": 35, "ratio": 0.75,
                "netChange": -180_000, "notableShortfall": true
            })
        );
    }

    #[test]
    fn shortfall_requires_a_decline_and_both_rate_thresholds() {
        let flagged = |actual, arrivals, expected| {
            let changes = [Change { elapsed: 0, duration: 30, actual, expected: 0 }];
            lowest_coverage(&changes, &[window(0, arrivals, expected)]).unwrap().notable_shortfall
        };
        assert!(!flagged(-1, 0, 1_391_165));
        assert!(flagged(-1, 0, 1_391_166));
        assert!(!flagged(-1, 4_500_001, 6_000_000));
        assert!(!flagged(0, 0, 2_000_000));
        assert!(!flagged(1, 0, 2_000_000));
    }

    #[test]
    fn coverage_above_one_is_preserved() {
        let coverage = lowest_coverage(&[], &[window(0, 15, 10), window(30, 14, 10)]).unwrap();
        assert!((coverage.ratio - 1.4).abs() < f64::EPSILON);
        assert_eq!(coverage.elapsed, 30);
    }
}
