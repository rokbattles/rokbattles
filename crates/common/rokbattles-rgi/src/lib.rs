#![forbid(unsafe_code)]

//! RGI-1 scores completed Season of Conquest rally and garrison timelines.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Rally,
    Garrison,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Sample {
    pub tick: i64,
    pub count: i64,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Enemy {
    pub player_id: i64,
    pub start: i64,
    pub end: i64,
    pub rally: bool,
    pub building: bool,
    pub primary: i64,
    pub secondary: i64,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Event {
    pub tick: i64,
    pub join: bool,
    pub count: Option<i64>,
}

/// The reporting side, opposing marches and events, all on the same tick clock.
#[derive(Debug, Clone, Deserialize)]
pub struct Battle {
    pub role: Role,
    pub primary: i64,
    pub secondary: i64,
    pub formation: i64,
    pub level1: i64,
    pub level2: i64,
    pub awake1: bool,
    pub awake2: bool,
    pub schema: i64,
    pub objective: i64,
    pub contact: i64,
    pub samples: Vec<Sample>,
    pub enemies: Vec<Enemy>,
    pub events: Vec<Event>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Replay {
    pub model: &'static str,
    pub role: Role,
    pub opening_troops: i64,
    pub analysis: Analysis,
    pub changes: Vec<Change>,
    pub replacement: Vec<Replacement>,
    pub risk: Vec<Risk>,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Change {
    pub elapsed: i64,
    pub duration: i64,
    pub actual: i64,
    pub expected: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Replacement {
    pub elapsed: i64,
    pub duration: i64,
    pub arrivals_per_minute: i64,
    pub expected_per_minute: i64,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Risk {
    pub elapsed: i64,
    pub probability: f64,
}

mod analysis;
mod features;
mod model;

pub use analysis::{Analysis, LowestCoverage, LowestStrength};
pub use model::Model;

pub const VERSION: &str = "RGI-1";

impl Model {
    /// Build the entire reporting-side replay in one pass. Missing inputs suppress
    /// the analysis rather than substituting an estimate for an invalid report.
    pub fn predict(&self, battle: &Battle) -> Option<Replay> {
        let opening_troops = battle.samples.first()?.count;
        if !battle.valid() {
            return None;
        }
        let rows = features::build(battle);
        if rows.changes.is_empty() || rows.replacement.is_empty() {
            return None;
        }
        let changes = rows
            .changes
            .iter()
            .map(|row| {
                Some(Change {
                    elapsed: row.elapsed,
                    duration: row.duration,
                    actual: row.actual as i64,
                    expected: self.depletion.estimate(row)?.round() as i64,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let replacement = rows
            .replacement
            .iter()
            .map(|row| {
                Some(Replacement {
                    elapsed: row.elapsed,
                    duration: row.duration,
                    arrivals_per_minute: row.actual.round() as i64,
                    expected_per_minute: self.reinforcement.estimate(row)?.round() as i64,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let risk = rows
            .risk
            .iter()
            .map(|row| {
                Some(Risk { elapsed: row.elapsed, probability: self.collapse.estimate(row)? })
            })
            .collect::<Option<Vec<_>>>()?;
        let analysis = analysis::summarize(&battle.samples, &changes, &replacement, &risk)?;
        Some(Replay {
            model: VERSION,
            role: battle.role,
            opening_troops,
            analysis,
            changes,
            replacement,
            risk,
        })
    }
}

impl Battle {
    fn valid(&self) -> bool {
        let [first, .., last] = self.samples.as_slice() else { return false };
        let valid_value = |v: i64| (0..=i64::from(i32::MAX)).contains(&v);
        first.count > 0
            && self.contact < last.tick
            && (1..100_000).contains(&self.primary)
            && (1..100_000).contains(&self.secondary)
            && self.primary != self.secondary
            && !self.enemies.is_empty()
            && self.samples.iter().all(|s| valid_value(s.tick) && valid_value(s.count))
            && self.samples.windows(2).all(|w| matches!(w,[l,r] if l.tick<r.tick))
            && self.events.iter().all(|e| {
                e.tick > first.tick && e.tick <= last.tick && e.count.map_or(!e.join, valid_value)
            })
            && self.events.is_sorted_by_key(|e| e.tick)
            && self
                .enemies
                .iter()
                .all(|e| e.start < e.end && valid_value(e.start) && valid_value(e.end))
    }
}
