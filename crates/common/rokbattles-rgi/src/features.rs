//! Build the predictor inputs for one validated timeline using the trained
//! model's window boundaries, lag conventions and intermediate precision.

mod intervals;
mod replacement;

use rustc_hash::FxHashMap;

use self::intervals::{Interval, Opening, intervals};
use crate::{Battle, Role};

type Values = FxHashMap<&'static str, f64>;

#[derive(Debug)]
pub(crate) struct Row {
    pub elapsed: i64,
    pub duration: i64,
    pub actual: f64,
    pub values: Values,
}

#[derive(Debug)]
pub(crate) struct Rows {
    pub changes: Vec<Row>,
    pub replacement: Vec<Row>,
    pub risk: Vec<Row>,
}

pub(crate) fn build(battle: &Battle) -> Rows {
    let intervals = intervals(battle);
    let mut changes = Vec::with_capacity(intervals.len());
    let mut risk = Vec::new();
    let mut previous: Option<&Interval> = None;
    let mut last_bin = None;
    let mut peak = 0.0_f64;
    let mut low = f64::INFINITY;
    let mut peak_active = 0.0_f64;
    for interval in &intervals {
        let open = &interval.open;
        peak = peak.max(open.start);
        low = low.min(open.start);
        peak_active = peak_active.max(open.active);
        changes.push(change(battle, interval, previous, peak));

        // Admit the first eligible start of each ten-second bin. Starts
        // below the threshold and duplicate bins still inform later history.
        let bin = open.elapsed / 10;
        if open.start > open.initial * 0.25 && last_bin != Some(bin) {
            let prior = previous.map_or(open, |p| &p.open);
            risk.push(Row {
                elapsed: open.elapsed,
                duration: interval.duration,
                actual: 0.0,
                values: risk_features(battle, open, prior, peak, low, peak_active),
            });
            last_bin = Some(bin);
        }
        previous = Some(interval);
    }
    Rows { changes, replacement: replacement::windows(battle, &intervals), risk }
}

fn commanders(battle: &Battle, open: &Opening) -> [(&'static str, f64); 5] {
    [
        ("primary", battle.primary as f64),
        ("secondary", battle.secondary as f64),
        ("formation", battle.formation as f64),
        ("active_primary", open.active_primary),
        ("active_secondary", open.active_secondary),
    ]
}

fn common_fields(battle: &Battle, open: &Opening, capacity: usize) -> Values {
    let mut values = Values::with_capacity_and_hasher(capacity, Default::default());
    values.extend(commanders(battle, open));
    values.extend([
        ("role", f64::from(battle.role == Role::Garrison)),
        ("schema", battle.schema as f64),
        ("objective", battle.objective as f64),
        // Keep the exact count for clipping. Tree comparison casts it to f32.
        ("start", open.start),
    ]);
    values
}

fn prefix(battle: &Battle, open: &Opening) -> [(&'static str, f64); 17] {
    [
        ("level1", battle.level1 as f64),
        ("level2", battle.level2 as f64),
        ("awake1", f64::from(battle.awake1)),
        ("awake2", f64::from(battle.awake2)),
        ("initial", open.initial),
        ("elapsed", open.elapsed as f64),
        ("fraction", open.start / open.initial),
        ("prev_dt", open.prev_dt),
        ("prev_rate", open.prev_rate),
        ("recent_rate", open.recent_rate),
        ("recent_join_rate", open.recent_join_rate),
        ("recent_pressure", open.recent_pressure),
        ("since_join", open.since_join),
        ("active", open.active),
        ("active_rallies", open.active_rallies),
        ("prior_joins", open.prior_joins),
        ("prior_join_units", open.prior_join_units),
    ]
}

fn change(battle: &Battle, row: &Interval, prior: Option<&Interval>, peak: f64) -> Row {
    let o = &row.open;
    let f = &row.flow;
    let dt = row.duration as f64;
    let flow = f64::from((f.join_units - f.exit_units) as f32);
    let mut values = common_fields(battle, o, 74);
    // The change model casts the base numeric columns before the products.
    // Later history features use the original interval precision again.
    let numeric = prefix(battle, o).into_iter().chain([
        ("dt", dt),
        ("pressure", row.pressure),
        ("peak", row.peak),
        ("rally_pressure", row.rally_pressure),
        ("attackers", row.attackers),
        ("attacks", row.attacks),
        ("joins", f.joins),
        ("join_units", f.join_units),
        ("exits", f.exits),
        ("exit_units", f.exit_units),
        ("unknown_exits", f.unknown_exits),
    ]);
    values.extend(numeric.map(|(key, value)| (key, f64::from(value as f32))));
    let last_join = prior.map_or(0.0, |p| p.flow.join_units);
    let last_exit = prior.map_or(0.0, |p| p.flow.exit_units);
    let last_joins = prior.map_or(0.0, |p| p.flow.joins);
    let pending = if o.since_join == 0.0 { last_join / last_joins.max(1.0) } else { 0.0 };
    let last_change = o.prev_rate * o.prev_dt;
    let last_loss = last_join - last_exit - last_change;
    let recent_loss_rate = o.recent_join_rate - o.recent_rate;
    let recent_loss = dt * recent_loss_rate;
    let relative_pressure = (row.pressure + 1.0) / (o.recent_pressure + 1.0);
    let join_size = f.join_units / f.joins.max(1.0);
    let cumulative_loss = o.initial + o.prior_join_units - o.start;
    let mean_loss_rate = cumulative_loss / (o.elapsed as f64).max(1.0);
    let early = f.early_inflow();
    let previous_early = prior.map_or(0.0, |p| p.flow.early_inflow());
    values.extend([
        ("attack_seconds", f64::from(dt as f32 * row.pressure as f32)),
        ("rally_seconds", f64::from(dt as f32 * row.rally_pressure as f32)),
        ("net_flow", flow),
        ("recent_trend", f64::from(dt as f32 * o.recent_rate as f32)),
        ("last_join_units", last_join),
        ("last_exit_units", last_exit),
        ("last_joins", last_joins),
        ("pending", pending),
        ("last_change", last_change),
        ("last_loss", last_loss),
        ("last_loss_rate", last_loss / o.prev_dt.max(1.0)),
        ("recent_loss_rate", recent_loss_rate),
        ("recent_loss", recent_loss),
        ("pressure_change", row.pressure - prior.map_or(0.0, |p| p.pressure)),
        ("relative_pressure", relative_pressure),
        ("adjusted_loss", recent_loss * relative_pressure),
        ("duration_ratio", dt / o.prev_dt.max(1.0)),
        ("join_size", join_size),
        ("join_rate", f.join_units / dt),
        ("flow_share", flow / o.start.max(1.0)),
        ("stock_after_flow", o.start + flow),
        ("initial_gap", o.initial - o.start),
        ("room", peak - o.start),
        ("cumulative_loss", cumulative_loss),
        ("mean_loss_rate", mean_loss_rate),
        ("projected_loss", dt * mean_loss_rate),
        ("adjusted_flow", pending - f.exit_units + f.join_units - join_size),
        ("join_left", f.join_left),
        ("join_right", f.join_right),
        ("exit_left", f.exit_left),
        ("exit_right", f.exit_right),
        ("inside_joins", f.join_units - f.join_right),
        ("inside_exits", f.exit_units - f.exit_right),
        ("early_inflow", early),
        ("half_boundary_inflow", (early + flow) / 2.0),
        ("previous_early_inflow", previous_early),
        ("previous_adjusted_loss_rate", (previous_early - last_change) / o.prev_dt.max(1.0)),
    ]);
    Row { elapsed: o.elapsed, duration: row.duration, actual: row.delta, values }
}

fn risk_features(
    battle: &Battle,
    o: &Opening,
    prior: &Opening,
    peak: f64,
    low: f64,
    peak_active: f64,
) -> Values {
    let initial = o.initial;
    let elapsed = (o.elapsed as f64).max(1.0);
    let margin = o.start - 0.25 * initial;
    let lost = initial + o.prior_join_units - o.start;
    let recent_out = o.recent_join_rate - o.recent_rate;
    let recent_slope = o.recent_rate / initial;
    let fraction = o.start / initial;
    let mut values = Values::with_capacity_and_hasher(46, Default::default());
    let numeric = [
        ("fraction", fraction),
        ("prev_slope", o.prev_rate / initial),
        ("recent_slope", recent_slope),
        ("recent_projection", fraction + 60.0 * recent_slope),
        ("initial", initial),
        ("start", o.start),
        ("elapsed", o.elapsed as f64),
        ("level1", battle.level1 as f64),
        ("level2", battle.level2 as f64),
        ("awake1", f64::from(battle.awake1)),
        ("awake2", f64::from(battle.awake2)),
        ("active", o.active),
        ("active_rallies", o.active_rallies),
        ("prev_dt", o.prev_dt),
        ("recent_pressure", o.recent_pressure),
        ("since_join", o.since_join),
        ("prior_joins", o.prior_joins),
        ("recent_join_slope", o.recent_join_rate / initial),
        ("prior_join_fraction", o.prior_join_units / initial),
        ("rally", f64::from(battle.role == Role::Rally)),
        ("objective_1", f64::from(battle.objective == 1)),
        ("objective_3", f64::from(battle.objective == 3)),
        ("objective_10", f64::from(battle.objective == 10)),
        ("objective_20", f64::from(battle.objective == 20)),
        ("peak_fraction", peak / initial),
        ("low_fraction", low / initial),
        ("fraction_lost_per_second", lost / (elapsed * initial)),
        ("fraction_joined_per_second", o.prior_join_units / (elapsed * initial)),
        ("joins_per_second", o.prior_joins / elapsed),
        ("last_join_fraction", (o.prior_join_units - prior.prior_join_units) / initial),
        ("recent_outflow", recent_out / initial),
        ("recent_outflow_per_enemy", recent_out / o.recent_pressure.max(1.0)),
        ("seconds_without_joins", margin / recent_out.max(1.0)),
        ("seconds_at_previous_rate", margin / (-o.prev_rate).max(1.0)),
        ("recent_slope_change", (o.recent_rate - prior.recent_rate) / initial),
        ("margin_per_enemy", margin / o.active.max(1.0)),
        ("peak_active", peak_active),
        ("other_active", o.active - o.active_rallies),
        ("pressure_change", o.active - o.recent_pressure),
        ("active_change", o.active - prior.active),
        ("rally_change", o.active_rallies - prior.active_rallies),
    ];
    values.extend(numeric.map(|(name, value)| (name, f64::from(value as f32))));
    values.extend(commanders(battle, o));
    values
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Enemy, Event, Sample};

    fn battle() -> Battle {
        let samples = [
            (100, 5000),
            (105, 4800),
            (110, 4900),
            (112, 1250),
            (120, 1200),
            (123, 2200),
            (138, 1900),
            (160, 1400),
            (200, 1200),
        ]
        .into_iter()
        .map(|(tick, count)| Sample { tick, count })
        .collect();
        let enemies = [
            (3, 100, 110, false, 7, 0),
            (3, 105, 112, true, 9, 13),
            (2, 110, 138, false, 5, 0),
            (4, 113, 122, true, 2, 3),
        ]
        .into_iter()
        .map(|(player_id, start, end, rally, primary, secondary)| Enemy {
            player_id,
            start,
            end,
            rally,
            building: false,
            primary,
            secondary,
        })
        .collect();
        let events = [
            (103, true, Some(500)),
            (105, true, Some(30)),
            (105, false, Some(40)),
            (106, false, None),
            (110, true, Some(1000)),
            (112, false, Some(300)),
            (120, true, Some(500)),
            (137, true, Some(700)),
        ]
        .into_iter()
        .map(|(tick, join, count)| Event { tick, join, count })
        .collect();
        Battle {
            role: Role::Garrison,
            primary: 12,
            secondary: 34,
            formation: 4,
            level1: 54,
            level2: 0,
            awake1: true,
            awake2: false,
            schema: 0,
            objective: 3,
            contact: 105,
            samples,
            enemies,
            events,
        }
    }

    fn check(row: &Row, expected: &[(&str, f64)]) {
        for &(name, want) in expected {
            let value = row.values[name];
            assert!((value - want).abs() < 1e-10, "{name}: got {value}, expected {want}");
        }
    }

    #[test]
    fn precontact_intervals_contribute_to_the_prefix_and_boundary_only() {
        let rows = build(&battle()).changes;
        assert_eq!(rows.len(), 7);
        assert_eq!(rows[0].elapsed, 5);
        assert_eq!(rows[0].values.len(), 74);
        check(
            &rows[0],
            &[
                ("prior_join_units", 530.0),
                ("last_join_units", 0.0),
                ("pending", 0.0),
                ("last_change", -200.0),
                ("recent_pressure", 1.0),
                ("join_left", 30.0),
                ("exit_left", 40.0),
                ("join_right", 1000.0),
                ("unknown_exits", 1.0),
                ("half_boundary_inflow", 515.0),
                ("attackers", 1.0),
                ("attacks", 2.0),
                ("active_primary", 9.0),
                ("active_secondary", 13.0),
            ],
        );
        check(
            &rows[1],
            &[
                ("pending", 1000.0),
                ("previous_adjusted_loss_rate", -14.0),
                ("join_left", 1000.0),
                ("exit_right", 300.0),
                ("inside_exits", 0.0),
            ],
        );
    }

    #[test]
    fn clipping_and_history_keep_exact_counts_above_f32_integer_precision() {
        let mut b = battle();
        b.samples[1].count = 16_777_217;
        b.events[4].count = Some(16_777_217);
        let rows = build(&b).changes;
        check(
            &rows[0],
            &[("start", 16_777_217.0), ("net_flow", 16_777_216.0), ("join_right", 16_777_217.0)],
        );
        check(&rows[1], &[("last_join_units", 16_777_217.0)]);
    }

    #[test]
    fn simultaneous_attack_handoff_does_not_inflate_the_peak() {
        let mut b = battle();
        b.samples.retain(|sample| sample.tick != 110);
        let rows = build(&b);
        check(&rows.changes[0], &[("attackers", 2.0), ("attacks", 3.0), ("peak", 2.0)]);
    }

    #[test]
    fn replacement_weights_full_intervals_and_preserves_missing_lags() {
        let rows = build(&battle()).replacement;
        assert_eq!(rows.len(), 3);
        let first = &rows[0];
        assert_eq!(first.values.len(), 53);
        assert_eq!(first.duration, 33);
        assert!((first.actual - 4000.0).abs() < 1e-10);
        assert!(first.values["last_required"].is_nan());
        assert!(first.values["trailing_required"].is_nan());
        check(
            first,
            &[
                ("pair", 1_200_034.0),
                ("pressure", 49.0 / 33.0),
                ("rally_pressure", 16.0 / 33.0),
                ("no_rally", 15.0 / 33.0),
                ("repeat_attacks", 5.0 / 33.0),
            ],
        );
        check(&rows[1], &[("last_window_seconds", 33.0), ("last_required", 5100.0 * 60.0 / 33.0)]);
        check(&rows[2], &[("trailing_required", 5600.0 * 60.0 / 55.0)]);
    }

    #[test]
    fn risk_uses_first_eligible_opening_and_history_from_skipped_starts() {
        let rows = build(&battle()).risk;
        assert_eq!(rows.iter().map(|r| r.elapsed).collect::<Vec<_>>(), [5, 10, 23, 38, 60]);
        assert_eq!(rows[0].values.len(), 46);
        check(
            &rows[2],
            &[
                ("low_fraction", f64::from(0.24_f32)),
                ("active_change", -1.0),
                ("last_join_fraction", 0.0),
                ("rally", 0.0),
                ("objective_3", 1.0),
            ],
        );
    }

    #[test]
    fn current_and_future_outcomes_cannot_change_risk_inputs() {
        let mut altered = battle();
        let original = build(&altered);
        altered.samples[3].count = 0;
        altered.events.retain(|event| event.tick <= 110);
        altered.enemies.retain(|enemy| enemy.start <= 110);
        let changed = build(&altered);
        assert_eq!(changed.risk[1].values, original.risk[1].values);
    }
}
