//! Convert adjacent snapshots into interval observations and opening history.

use rustc_hash::FxHashSet;

use crate::{Battle, Enemy};

/// Everything available when an interval opens. Risk scoring only uses these fields.
pub(super) struct Opening {
    pub elapsed: i64,
    pub initial: f64,
    pub start: f64,
    pub prev_dt: f64,
    pub prev_rate: f64,
    pub recent_rate: f64,
    pub recent_join_rate: f64,
    pub recent_pressure: f64,
    pub since_join: f64,
    pub prior_joins: f64,
    pub prior_join_units: f64,
    pub active: f64,
    pub active_rallies: f64,
    pub active_primary: f64,
    pub active_secondary: f64,
}

#[derive(Default)]
pub(super) struct Flow {
    pub joins: f64,
    pub join_units: f64,
    pub exits: f64,
    pub exit_units: f64,
    pub unknown_exits: f64,
    pub join_left: f64,
    pub join_right: f64,
    pub exit_left: f64,
    pub exit_right: f64,
}

impl Flow {
    pub fn early_inflow(&self) -> f64 {
        self.join_left + (self.join_units - self.join_right) - self.exit_units
    }
}

pub(super) struct Interval {
    pub open: Opening,
    pub duration: i64,
    pub delta: f64,
    pub flow: Flow,
    pub pressure: f64,
    pub rally_pressure: f64,
    pub peak: f64,
    pub attackers: f64,
    pub attacks: f64,
    attack_seconds: f64,
}

#[derive(Default)]
struct Exposure {
    seconds: f64,
    rally_seconds: f64,
    peak: f64,
    attackers: f64,
    attacks: f64,
    active: f64,
    active_rallies: f64,
    primary: f64,
    secondary: f64,
}

// Reuse scratch space across intervals, including fights with many attackers.
#[derive(Default)]
struct Sweep {
    players: FxHashSet<i64>,
    boundaries: Vec<(i64, i64)>,
}

impl Sweep {
    fn exposure(&mut self, enemies: &[Enemy], left: i64, right: i64) -> Exposure {
        self.players.clear();
        self.boundaries.clear();
        let mut totals = Exposure::default();
        let mut main = None;
        for enemy in enemies {
            let start = left.max(enemy.start);
            let end = right.min(enemy.end);
            if start >= end {
                continue;
            }
            let seconds = (end - start) as f64;
            totals.seconds += seconds;
            if enemy.rally {
                totals.rally_seconds += seconds;
            }
            totals.attacks += 1.0;
            self.players.insert(enemy.player_id);
            self.boundaries.extend([(start, 1), (end, -1)]);
            if enemy.start <= left {
                totals.active += 1.0;
                totals.active_rallies += f64::from(enemy.rally);
                // Choose from enemies visible at opening, independent of their end times.
                let rank =
                    (!(enemy.building || enemy.rally), enemy.start, enemy.primary, enemy.secondary);
                if main.is_none_or(|best| rank < best) {
                    main = Some(rank);
                    totals.primary = enemy.primary as f64;
                    totals.secondary = enemy.secondary as f64;
                }
            }
        }

        // Half-open spans require processing departures before arrivals on a tie.
        self.boundaries.sort_unstable();
        let mut current = 0;
        for &(_, change) in &self.boundaries {
            current += change;
            totals.peak = totals.peak.max(current as f64);
        }
        totals.attackers = self.players.len() as f64;
        totals
    }
}

pub(super) fn intervals(battle: &Battle) -> Vec<Interval> {
    let Some(first) = battle.samples.first() else {
        return Vec::new();
    };
    let mut result = Vec::<Interval>::with_capacity(battle.samples.len() - 1);
    let mut sweep = Sweep::default();
    let mut events = battle.events.iter().peekable();
    let mut last_join = None;
    let mut prior_joins = 0.0;
    let mut prior_join_units = 0.0;

    for [left, right] in battle.samples.array_windows() {
        let duration = right.tick - left.tick;
        let dt = duration as f64;
        let exposure = sweep.exposure(&battle.enemies, left.tick, right.tick);
        let previous = result.last();
        let mut span: f64 = 0.0;
        let mut change = 0.0;
        let mut joined = 0.0;
        let mut seconds = 0.0;
        for prior in result.iter().rev().take(3) {
            span += prior.duration as f64;
            change += prior.delta;
            joined += prior.flow.join_units;
            seconds += prior.attack_seconds;
        }
        let span = span.max(1.0);
        let open = Opening {
            elapsed: left.tick - first.tick,
            initial: first.count as f64,
            start: left.count as f64,
            prev_dt: previous.map_or(0.0, |p| p.duration as f64),
            prev_rate: previous.map_or(0.0, |p| p.delta / p.duration as f64),
            recent_rate: change / span,
            recent_join_rate: joined / span,
            recent_pressure: seconds / span,
            since_join: last_join.map_or(-1.0, |tick: i64| (left.tick - tick) as f64),
            prior_joins,
            prior_join_units,
            active: exposure.active,
            active_rallies: exposure.active_rallies,
            active_primary: exposure.primary,
            active_secondary: exposure.secondary,
        };

        // Each event contributes to (left, right] once. Store both boundary
        // amounts separately so the model can correct for the sampling order.
        let mut flow = Flow {
            join_left: previous.map_or(0.0, |p| p.flow.join_right),
            exit_left: previous.map_or(0.0, |p| p.flow.exit_right),
            ..Flow::default()
        };
        while let Some(event) = events.next_if(|e| e.tick <= right.tick) {
            let count = event.count.unwrap_or_default() as f64;
            if event.join {
                flow.joins += 1.0;
                flow.join_units += count;
                last_join = Some(event.tick);
                if event.tick == right.tick {
                    flow.join_right += count;
                }
            } else {
                flow.exits += 1.0;
                flow.exit_units += count;
                flow.unknown_exits += f64::from(event.count.is_none());
                if event.tick == right.tick {
                    flow.exit_right += count;
                }
            }
        }
        prior_joins += flow.joins;
        prior_join_units += flow.join_units;
        result.push(Interval {
            open,
            duration,
            delta: (right.count - left.count) as f64,
            flow,
            pressure: exposure.seconds / dt,
            rally_pressure: exposure.rally_seconds / dt,
            peak: exposure.peak,
            attackers: exposure.attackers,
            attacks: exposure.attacks,
            attack_seconds: exposure.seconds,
        });
    }
    // The raw prefix includes pre-contact history. All model-specific lags
    // below operate on the retained sequence only.
    result.retain(|interval| first.tick + interval.open.elapsed >= battle.contact);
    result
}
