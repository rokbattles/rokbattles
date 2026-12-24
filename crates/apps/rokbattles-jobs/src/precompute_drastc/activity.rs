//! Weekly usage determines which pairings receive a score. Annual performance and
//! governor confidence continue to use their original, unweighted observations.

use std::collections::BTreeMap;

use mongodb::bson::DateTime;
use serde::{Deserialize, Serialize};

use super::{MILLIS_PER_DAY, model::PairingKey};

pub(super) const DAY_US: i64 = MILLIS_PER_DAY * 1_000;
pub(super) const WINDOW_DAYS: i64 = 90;
pub(super) const WEEK_DAYS: i64 = 7;
const COMMANDER_GRACE_DAYS: i64 = 90;
const HALF_WEIGHT_DAYS: f64 = 30.0;
const RETAINED_SHARE: f64 = 0.20;
const MIN_FIELD_SHARE: f64 = 0.001;

/// Sunday 00:00 UTC, exclusive. The Unix epoch was a Thursday.
pub(super) fn week_end(now: DateTime) -> DateTime {
    let day = now.timestamp_millis().div_euclid(MILLIS_PER_DAY);
    DateTime::from_millis((day - (day - 3).rem_euclid(WEEK_DAYS)) * MILLIS_PER_DAY)
}

pub(super) fn gaussian_weights() -> Vec<f64> {
    (0..WINDOW_DAYS).map(|day| (-(day as f64 / HALF_WEIGHT_DAYS).powi(2)).exp2()).collect()
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Usage {
    pub(super) weighted: f64,
    pub(super) prior: i64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PairingActivity {
    pub(super) first_mail_time: i64,
    pub(super) current: Usage,
    pub(super) last_week: Usage,
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct WeeklyActivity {
    pub(super) pairings: BTreeMap<PairingKey, PairingActivity>,
    pub(super) first_seen: BTreeMap<i64, i64>,
    current: Usage,
    last_week: Usage,
}

impl WeeklyActivity {
    /// Each group in the scores facet supplies one ordered pairing. Unsupported
    /// pairings still contribute to both the field and commander history.
    pub(super) fn insert(&mut self, key: PairingKey, pair: PairingActivity) {
        for id in [key.primary_commander_id, key.secondary_commander_id] {
            let first = self.first_seen.entry(id).or_insert(pair.first_mail_time);
            *first = (*first).min(pair.first_mail_time);
        }
        self.current.weighted += pair.current.weighted;
        self.current.prior += pair.current.prior;
        self.last_week.weighted += pair.last_week.weighted;
        self.last_week.prior += pair.last_week.prior;
        self.pairings.insert(key, pair);
    }

    fn protected(&self, key: PairingKey, at: i64) -> bool {
        [key.primary_commander_id, key.secondary_commander_id].iter().any(|id| {
            self.first_seen.get(id).is_none_or(|&first| first > at - COMMANDER_GRACE_DAYS * DAY_US)
        })
    }

    pub(super) fn mature_by_both_checks(end: DateTime) -> i64 {
        end.timestamp_millis() * 1_000 - (COMMANDER_GRACE_DAYS + WEEK_DAYS) * DAY_US
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Retirement {
    pairing: PairingKey,
    reference_share: f64,
}

/// One document per season, separate from the scores removed on retirement.
#[derive(Debug, Default, Serialize, Deserialize)]
pub(super) struct ActivityState {
    checked_at: Option<DateTime>,
    retired: Vec<Retirement>,
}

impl ActivityState {
    pub(super) fn due(&self, now: DateTime) -> Option<DateTime> {
        let end = week_end(now);
        self.checked_at.is_none_or(|checked| checked < end).then_some(end)
    }

    pub(super) fn is_retired(&self, key: &PairingKey) -> bool {
        self.retired.iter().any(|entry| entry.pairing == *key)
    }

    /// Reconstruct both weekly checks from dated observations. Retries, skipped
    /// runs and the first deployment all use the same two calendar boundaries.
    pub(super) fn evaluate(
        &mut self,
        end: DateTime,
        activity: &WeeklyActivity,
        supported: &[PairingKey],
    ) -> bool {
        let current = activity.current;
        // A missing field is not evidence that every pairing has gone inactive.
        if current.weighted == 0.0 || current.prior == 0 {
            return false;
        }

        let end_us = end.timestamp_millis() * 1_000;
        let mut retirements = Vec::new();
        for &key in supported {
            let Some(pair) = activity.pairings.get(&key) else { continue };
            if self.is_retired(&key)
                || pair.first_mail_time >= end_us
                || activity.protected(key, end_us)
            {
                continue;
            }
            let reference_share = pair.current.prior as f64 / current.prior as f64;
            let inactive = pair.current.weighted == 0.0;
            let declining = !activity.protected(key, end_us - WEEK_DAYS * DAY_US)
                && pair.current.declined(current)
                && pair.last_week.declined(activity.last_week);
            if inactive || declining {
                retirements.push(Retirement { pairing: key, reference_share });
            }
        }

        // Compare against the frozen share even after its original battles leave
        // both windows. An absent pairing cannot recover by aging out.
        self.retired.retain(|entry| {
            let Some(pair) = activity.pairings.get(&entry.pairing) else { return true };
            let share = pair.current.weighted / current.weighted;
            share == 0.0 || below_threshold(share, entry.reference_share)
        });
        self.retired.extend(retirements);
        self.checked_at = Some(end);
        true
    }
}

impl Usage {
    fn declined(self, field: Self) -> bool {
        field.weighted > 0.0
            && self.prior > 0
            && below_threshold(
                self.weighted / field.weighted,
                self.prior as f64 / field.prior as f64,
            )
    }
}

fn below_threshold(share: f64, reference_share: f64) -> bool {
    share < MIN_FIELD_SHARE && share < RETAINED_SHARE * reference_share
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAIR: PairingKey = PairingKey { primary_commander_id: 3, secondary_commander_id: 6 };
    const FIELD: PairingKey = PairingKey { primary_commander_id: 6, secondary_commander_id: 3 };

    fn end() -> DateTime {
        DateTime::parse_rfc3339_str("2026-12-13T00:00:00Z").expect("Sunday midnight")
    }

    fn week(offset: i64) -> DateTime {
        DateTime::from_millis(end().timestamp_millis() + offset * 7 * MILLIS_PER_DAY)
    }

    fn activity(weighted: f64, prior: i64) -> PairingActivity {
        let usage = Usage { weighted, prior };
        PairingActivity {
            first_mail_time: end().timestamp_millis() * 1_000 - 180 * DAY_US,
            current: usage,
            last_week: usage,
        }
    }

    fn observations(pair: PairingActivity) -> WeeklyActivity {
        let mut rows = WeeklyActivity::default();
        rows.insert(PAIR, pair);
        rows.insert(FIELD, activity(99_990.0, 99_800));
        rows
    }

    #[test]
    fn scheduled_refreshes_share_one_check_until_sunday_utc() {
        let mut state = ActivityState::default();
        assert_eq!(state.due(end()), Some(end()));
        assert!(state.evaluate(end(), &observations(activity(10.0, 200)), &[PAIR]));
        assert_eq!(state.due(end()), None);
        assert_eq!(state.due(DateTime::from_millis(week(1).timestamp_millis() - 1)), None);
        assert_eq!(state.due(week(1)), Some(week(1)));
    }

    #[test]
    fn gaussian_has_half_weight_at_thirty_days() {
        let weights = gaussian_weights();
        assert_eq!(weights.len(), 90);
        assert_eq!(weights.first(), Some(&1.0));
        assert_eq!(weights.get(30), Some(&0.5));
        assert_eq!(weights.get(60), Some(&0.0625));
        assert!(weights.windows(2).all(|w| w.first() > w.last()));
    }

    #[test]
    fn both_weeks_must_fail_both_thresholds_with_a_real_baseline() {
        let low = activity(10.0, 200);
        let mut only_this_week = low;
        only_this_week.last_week.weighted = 100.0;
        let mut only_last_week = low;
        only_last_week.current.prior = 0;
        for (pair, retired) in [
            (low, true),
            (only_this_week, false),
            (only_last_week, false),
            (activity(10.0, 0), false),
            (activity(110.0, 1_000), false),
            (activity(30.0, 100), false),
        ] {
            let mut state = ActivityState::default();
            state.evaluate(end(), &observations(pair), &[PAIR, FIELD]);
            assert_eq!(state.is_retired(&PAIR), retired, "{pair:?}");
            assert!(!state.is_retired(&FIELD));
        }
        assert!(!below_threshold(0.001, 0.10));
        assert!(!below_threshold(0.0005, 0.0025));
    }

    #[test]
    fn either_commanders_grace_blocks_both_checks_across_partners_and_slots() {
        for new_commander in [3, 6] {
            let mut pair = activity(10.0, 200);
            pair.first_mail_time = end().timestamp_millis() * 1_000 - 89 * DAY_US;
            let veteran = if new_commander == 3 { 6 } else { 3 };
            let partner = PairingKey { primary_commander_id: veteran, secondary_commander_id: 9 };
            let mut rows = WeeklyActivity::default();
            rows.insert(PAIR, pair);
            rows.insert(partner, activity(99_990.0, 99_800));
            let mut state = ActivityState::default();
            state.evaluate(end(), &rows, &[PAIR]);
            assert!(!state.is_retired(&PAIR));
            // At day 96, last week's check still fell within the grace period.
            state.evaluate(week(1), &rows, &[PAIR]);
            assert!(!state.is_retired(&PAIR));
            let earlier =
                PairingKey { primary_commander_id: 9, secondary_commander_id: new_commander };
            let mut sighting = activity(1.0, 1);
            sighting.first_mail_time = end().timestamp_millis() * 1_000 - 90 * DAY_US;
            rows.insert(earlier, sighting);
            let mut backfilled = ActivityState::default();
            backfilled.evaluate(week(1), &rows, &[PAIR]);
            assert!(backfilled.is_retired(&PAIR));
        }
    }

    #[test]
    fn inactive_pairs_stop_scoring_but_debuts_after_the_cutoff_are_untouched() {
        let mut state = ActivityState::default();
        let mut pair = activity(0.0, 0);
        pair.first_mail_time = end().timestamp_millis() * 1_000;
        state.evaluate(end(), &observations(pair), &[PAIR]);
        assert!(!state.is_retired(&PAIR));
        state.evaluate(week(1), &observations(activity(0.0, 0)), &[PAIR]);
        assert!(state.is_retired(&PAIR));
        state.evaluate(week(2), &observations(activity(1.0, 0)), &[PAIR]);
        assert!(!state.is_retired(&PAIR));
    }

    #[test]
    fn retirement_survives_missing_weeks_and_revival_uses_the_frozen_reference() {
        for prior in [200, 2_000] {
            let mut state = ActivityState::default();
            state.evaluate(end(), &observations(activity(10.0, prior)), &[PAIR]);
            assert!(state.is_retired(&PAIR));
            assert!(!state.evaluate(week(1), &WeeklyActivity::default(), &[PAIR]));
            assert_eq!(state.due(week(1)), Some(week(1)));
            let mut absent = WeeklyActivity::default();
            absent.insert(FIELD, activity(1.0, 1));
            state.evaluate(week(2), &absent, &[PAIR]);
            assert!(state.is_retired(&PAIR));
            state.evaluate(week(3), &observations(activity(30.0, 0)), &[PAIR]);
            assert!(state.is_retired(&PAIR));
            let recovery = if prior == 200 { 50.0 } else { 110.0 };
            state.evaluate(week(4), &observations(activity(recovery, 0)), &[PAIR]);
            assert!(!state.is_retired(&PAIR));
        }
    }
}
