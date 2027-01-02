//! Observed enemy pressure and history at each replacement window's opening.

use super::{Interval, Opening, Row, common_fields, prefix};
use crate::Battle;

struct Window<'a> {
    open: &'a Opening,
    duration: i64,
    arrivals: f64,
    pressure: f64,
    rally_pressure: f64,
    peak: f64,
    attackers: f64,
    attacks: f64,
    no_rally: f64,
    pressure_std: f64,
}

pub(super) fn windows(battle: &Battle, intervals: &[Interval]) -> Vec<Row> {
    // Intervals belong entirely to the window of their left endpoint, even
    // if they span multiple bins. History skips unoccupied windows.
    let mut history = Vec::new();
    let mut rows = Vec::new();
    for group in intervals.chunk_by(|a, b| a.open.elapsed / 30 == b.open.elapsed / 30) {
        if let Some(first) = group.first() {
            let window = summarize(&first.open, group);
            rows.push(features(battle, &window, &history));
            history.push(window);
        }
    }
    rows
}

fn summarize<'a>(open: &'a Opening, group: &[Interval]) -> Window<'a> {
    let duration: i64 = group.iter().map(|row| row.duration).sum();
    // Match pandas' compensated group sums. In particular, a tiny residual
    // variance can yield a nonzero pressure_std after the square root.
    let mean = |value: fn(&Interval) -> f64| {
        let mut sum = 0.0;
        let mut correction = 0.0;
        for row in group {
            let y = value(row) * row.duration as f64 - correction;
            let next = sum + y;
            correction = (next - sum) - y;
            sum = next;
        }
        sum / duration as f64
    };
    let pressure = mean(|row| row.pressure);
    let variance = mean(|row| row.pressure * row.pressure) - pressure * pressure;
    Window {
        open,
        duration,
        arrivals: group.iter().map(|row| row.flow.join_units).sum(),
        pressure,
        rally_pressure: mean(|row| row.rally_pressure),
        peak: group.iter().map(|row| row.peak).fold(0.0, f64::max),
        attackers: mean(|row| row.attackers),
        attacks: mean(|row| row.attacks),
        no_rally: mean(|row| f64::from(row.rally_pressure == 0.0)),
        pressure_std: variance.max(0.0).sqrt(),
    }
}

fn features(battle: &Battle, window: &Window<'_>, history: &[Window<'_>]) -> Row {
    let o = window.open;
    let loss = o.initial + o.prior_join_units - o.start;
    let previous = history.last();
    let elapsed_since = |prior: &Window<'_>| (o.elapsed - prior.open.elapsed) as f64;
    let required_since = |prior: &Window<'_>| {
        60.0 * (loss - o.initial - prior.open.prior_join_units + prior.open.start)
            / elapsed_since(prior)
    };
    let recent_required = 60.0 * (o.recent_join_rate - o.recent_rate);
    let prior_required = if o.elapsed > 0 { 60.0 * loss / o.elapsed as f64 } else { f64::NAN };
    let units_per_join =
        if o.prior_joins > 0.0 { o.prior_join_units / o.prior_joins } else { f64::NAN };
    let last_required = previous.map_or(f64::NAN, required_since);
    let earlier = history.get(history.len().saturating_sub(3));
    let last_pressure = previous.map_or(f64::NAN, |prev| prev.pressure);
    let mut values = common_fields(battle, o, 53);
    values.extend(prefix(battle, o));
    values.extend([
        ("pair", (battle.primary * 100_000 + battle.secondary) as f64),
        ("dt", window.duration as f64),
        ("pressure", window.pressure),
        ("rally_pressure", window.rally_pressure),
        ("peak", window.peak),
        ("recent_required", recent_required),
        ("prior_required", prior_required),
        ("prior_units_per_join", units_per_join),
        ("start_deficit", o.initial - o.start),
        ("last_start_change", previous.map_or(f64::NAN, |p| o.start - p.open.start)),
        ("last_window_seconds", previous.map_or(f64::NAN, elapsed_since)),
        ("last_required", last_required),
        ("trailing_required", earlier.map_or(f64::NAN, required_since)),
        ("last_pressure", last_pressure),
        ("pressure_change", window.pressure - last_pressure),
        ("rally_change", previous.map_or(f64::NAN, |p| window.rally_pressure - p.rally_pressure)),
        ("recent_pressure_change", window.pressure - o.recent_pressure),
        ("recent_acceleration", recent_required - last_required),
        ("attackers", window.attackers),
        ("attacks", window.attacks),
        ("no_rally", window.no_rally),
        ("pressure_std", window.pressure_std),
        ("repeat_attacks", window.attacks - window.attackers),
        ("attacks_over_pressure", window.attacks - window.pressure),
        ("peak_excess", window.peak - window.pressure),
        ("other_pressure", window.pressure - window.rally_pressure),
        ("rally_share", window.rally_pressure / window.pressure.max(0.01)),
    ]);
    Row {
        elapsed: o.elapsed,
        duration: window.duration,
        actual: window.arrivals * 60.0 / window.duration as f64,
        values,
    }
}
