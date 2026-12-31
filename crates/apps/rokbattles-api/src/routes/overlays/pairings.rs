//! Totals per commander pairing for one kind of battle in a millisecond window.

use futures::TryStreamExt;
use mongodb::{
    bson::{Document, doc},
    options::Hint,
};
use rokbattles_bson::{nested_f64, nested_str};
use rustc_hash::{FxHashMap, FxHashSet};
use serde::Serialize;

use super::{QUERY_TIMEOUT, aggregate::retain_player_opponents};
use crate::{
    db::BattleListIndex,
    error::ApiError,
    routes::reports::{
        battle::{
            build_receiver_window_match,
            list_mapper::{
                build_battle_list_projection, build_report_dedupe_key, map_battle_list_document,
            },
            types::ReportSummaryEntry,
        },
        common::query::parse_optional_i64,
    },
    state::AppState,
    time_utils::normalize_timestamp_millis,
};

const MAX_WINDOW_MS: i64 = 90 * 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PairingsWindow {
    from: i64,
    to: i64,
    kind: Option<String>,
}

/// Reads `from` and `to` in epoch milliseconds. `to` is exclusive and defaults to `now`.
pub(super) fn parse_pairings_window(
    params: &FxHashMap<String, String>,
    now: i64,
) -> Result<PairingsWindow, ApiError> {
    let from = parse_optional_i64(params.get("from").map(String::as_str), "Invalid from")?
        .ok_or_else(|| ApiError::bad_request("Missing from"))?;
    let to = parse_optional_i64(params.get("to").map(String::as_str), "Invalid to")?.unwrap_or(now);

    if from < 0 || to <= from {
        return Err(ApiError::bad_request("Invalid time range"));
    }
    if to - from > MAX_WINDOW_MS {
        return Err(ApiError::bad_request("Choose a time range of 90 days or less"));
    }

    let window = PairingsWindow { from, to, kind: params.get("kind").cloned() };
    // Reject an unknown kind before checking the governor.
    window.filter(1)?;

    Ok(window)
}

impl PairingsWindow {
    fn filter(&self, governor_id: i64) -> Result<Document, ApiError> {
        build_receiver_window_match(governor_id, self.kind.as_deref(), self.from, self.to)
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct SideTotals {
    kill_points: i64,
    dead: i64,
    severely_wounded: i64,
}

impl SideTotals {
    fn add(&mut self, entry: ReportSummaryEntry) {
        self.kill_points = self.kill_points.saturating_add(entry.kill_points);
        self.dead = self.dead.saturating_add(entry.dead);
        self.severely_wounded = self.severely_wounded.saturating_add(entry.severely_wounded);
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct Totals {
    report_count: i64,
    sender: SideTotals,
    opponent: SideTotals,
    battle_duration_millis: i64,
    /// Sender kill points from reports with a known duration. Divide this, not
    /// `sender.kill_points`, by `battle_duration_millis` for kill points per minute.
    timed_kill_points: i64,
}

impl Totals {
    fn add(&mut self, sender: ReportSummaryEntry, opponent: ReportSummaryEntry, duration: i64) {
        self.report_count += 1;
        self.sender.add(sender);
        self.opponent.add(opponent);
        if duration > 0 {
            self.battle_duration_millis = self.battle_duration_millis.saturating_add(duration);
            self.timed_kill_points = self.timed_kill_points.saturating_add(sender.kill_points);
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PairingItem {
    primary_commander_id: i64,
    secondary_commander_id: i64,
    #[serde(flatten)]
    totals: Totals,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PairingsResponse {
    from: i64,
    to: i64,
    total: Totals,
    items: Vec<PairingItem>,
}

/// Adds up reports one at a time so a long window is never held in memory.
#[derive(Default)]
struct PairingTotals {
    seen: FxHashSet<String>,
    total: Totals,
    pairings: FxHashMap<(i64, i64), Totals>,
}

impl PairingTotals {
    fn push(&mut self, mut report: Document) {
        // Use the complete report for its identity, before dropping NPC opponents.
        let Some(key) = build_report_dedupe_key(&report)
            .or_else(|| nested_str(&report, &["metadata", "mail_id"]).map(str::to_owned))
        else {
            return;
        };
        if !retain_player_opponents(&mut report) {
            return;
        }
        let Some(row) = map_battle_list_document(&report) else { return };
        if !self.seen.insert(key) {
            return;
        }

        let commanders = &row.item.sender;
        let pairing = (commanders.primary_commander_id, commanders.secondary_commander_id);
        let (sender, opponent) = (row.item.summary.sender, row.item.summary.opponent);
        let duration = battle_duration_millis(&report);

        self.total.add(sender, opponent, duration);
        self.pairings.entry(pairing).or_default().add(sender, opponent, duration);
    }

    fn finish(self, window: &PairingsWindow) -> PairingsResponse {
        let mut items: Vec<_> = self
            .pairings
            .into_iter()
            .map(|((primary_commander_id, secondary_commander_id), totals)| PairingItem {
                primary_commander_id,
                secondary_commander_id,
                totals,
            })
            .collect();
        items.sort_by_key(|item| {
            (
                std::cmp::Reverse(item.totals.sender.kill_points),
                item.primary_commander_id,
                item.secondary_commander_id,
            )
        });

        PairingsResponse { from: window.from, to: window.to, total: self.total, items }
    }
}

fn battle_duration_millis(report: &Document) -> i64 {
    let time = |field| {
        nested_f64(report, &["timeline", field])
            .filter(|value| *value > 0.0)
            .and_then(normalize_timestamp_millis)
    };

    match (time("start_timestamp"), time("end_timestamp")) {
        (Some(start), Some(end)) => end.saturating_sub(start).max(0),
        _ => 0,
    }
}

fn pairings_projection() -> Document {
    let mut projection = build_battle_list_projection();
    // Per-tick samples are the largest listed field and are not part of the totals.
    projection.remove("timeline.sampling.tick");
    projection.remove("timeline.sampling.count");
    projection
}

pub(super) async fn load_pairings(
    state: &AppState,
    governor_id: i64,
    window: PairingsWindow,
) -> Result<PairingsResponse, ApiError> {
    let mut cursor = state
        .reports_store
        .battle_collection()
        .find(window.filter(governor_id)?)
        .projection(pairings_projection())
        // Every kind is bounded by receiver and time on this index.
        .hint(Hint::Name(BattleListIndex::ReceiverPvp.name().to_owned()))
        .max_time(QUERY_TIMEOUT)
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?;

    let mut totals = PairingTotals::default();
    while let Some(report) =
        cursor.try_next().await.map_err(|error| ApiError::internal(error.to_string()))?
    {
        totals.push(report);
    }

    Ok(totals.finish(&window))
}

#[cfg(test)]
mod tests {
    use mongodb::bson::Bson;
    use serde_json::json;

    use super::*;

    fn params(pairs: &[(&str, &str)]) -> FxHashMap<String, String> {
        pairs.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())).collect()
    }

    fn window() -> PairingsWindow {
        parse_pairings_window(&params(&[("from", "1000")]), 2000).expect("window")
    }

    fn report(mail: &str, pairing: (i64, i64), kill_points: i64) -> Document {
        doc! {
            "metadata": {"mail_id": mail, "mail_time": 1_500_000_i64, "gs_id": 1},
            "timeline": {"start_timestamp": 1_700_000_000_i64, "end_timestamp": 1_700_000_060_i64},
            "sender": {
                "player_id": 10,
                "commanders": {"primary": {"id": pairing.0}, "secondary": {"id": pairing.1}}
            },
            "opponents": [{
                "player_id": 20,
                "battle_results": {
                    "sender": {"kill_points": kill_points, "dead": 1, "severely_wounded": 2},
                    "opponent": {"kill_points": 100, "dead": 5, "severely_wounded": 10}
                }
            }]
        }
    }

    fn totals(reports: Vec<Document>) -> PairingsResponse {
        let mut totals = PairingTotals::default();
        for report in reports {
            totals.push(report);
        }
        totals.finish(&window())
    }

    #[test]
    fn adds_up_each_pairing_once_per_report_and_orders_by_kill_points() {
        let first = report("a", (101, 102), 200);
        let response = totals(vec![
            first.clone(),
            first,
            report("b", (101, 102), 300),
            report("c", (103, 0), 900),
        ]);

        let side = |kill_points, dead, severely_wounded| json!({"killPoints": kill_points, "dead": dead, "severelyWounded": severely_wounded});
        assert_eq!(
            serde_json::to_value(response).expect("JSON"),
            json!({
                "from": 1000,
                "to": 2000,
                "total": {
                    "reportCount": 3, "sender": side(1400, 3, 6), "opponent": side(300, 15, 30),
                    "battleDurationMillis": 180_000, "timedKillPoints": 1400
                },
                "items": [
                    {
                        "primaryCommanderId": 103, "secondaryCommanderId": 0, "reportCount": 1,
                        "sender": side(900, 1, 2), "opponent": side(100, 5, 10),
                        "battleDurationMillis": 60_000, "timedKillPoints": 900
                    },
                    {
                        "primaryCommanderId": 101, "secondaryCommanderId": 102, "reportCount": 2,
                        "sender": side(500, 2, 4), "opponent": side(200, 10, 20),
                        "battleDurationMillis": 120_000, "timedKillPoints": 500
                    }
                ]
            })
        );
    }

    #[test]
    fn reports_without_a_duration_count_towards_totals_but_not_timed_kill_points() {
        let mut untimed = report("b", (101, 102), 300);
        untimed.remove("timeline");
        let mut reversed = report("c", (101, 102), 50);
        reversed
            .get_document_mut("timeline")
            .expect("timeline")
            .insert("end_timestamp", 1_600_000_000_i64);

        let total = totals(vec![report("a", (101, 102), 200), untimed, reversed]).total;

        assert_eq!((total.report_count, total.sender.kill_points), (3, 550));
        assert_eq!((total.battle_duration_millis, total.timed_kill_points), (60_000, 200));
    }

    #[test]
    fn excludes_npc_opponents_and_recomputes_mixed_summaries() {
        let mut mixed = report("a", (101, 102), 200);
        mixed.get_array_mut("opponents").expect("opponents").push(Bson::Document(doc! {
            "player_id": -2,
            "battle_results": {"sender": {"kill_points": 7000}, "opponent": {"dead": 999}}
        }));
        mixed.insert("summary", doc! {"sender": {"kill_points": 7200}, "opponent": {"dead": 1004}});
        let mut npc_only = report("b", (101, 102), 300);
        npc_only.get_array_mut("opponents").expect("opponents")[0]
            .as_document_mut()
            .expect("opponent")
            .insert("player_id", -2);

        let total = totals(vec![mixed, npc_only]).total;

        assert_eq!((total.report_count, total.sender.kill_points), (1, 200));
        assert_eq!(total.opponent.dead, 5);
    }

    #[test]
    fn no_reports_returns_empty_totals() {
        let response = totals(Vec::new());

        assert!(response.items.is_empty());
        assert_eq!(response.total, Totals::default());
    }

    #[test]
    fn window_defaults_to_now_and_rejects_invalid_ranges() {
        assert_eq!(window(), PairingsWindow { from: 1000, to: 2000, kind: None });

        let too_long = (MAX_WINDOW_MS + 1).to_string();
        for invalid in [
            &[][..],
            &[("from", "today")],
            &[("from", "-1")],
            &[("from", "2000")],
            &[("from", "1500"), ("to", "1000")],
            &[("from", "0"), ("to", &too_long)],
            &[("from", "1000"), ("kind", "barbarians")],
        ] {
            parse_pairings_window(&params(invalid), 2000).expect_err("invalid window");
        }

        let longest = MAX_WINDOW_MS.to_string();
        parse_pairings_window(&params(&[("from", "0"), ("to", &longest)]), 2000)
            .expect("90 day window");
    }

    #[test]
    fn filter_bounds_the_receiver_and_time_for_every_kind() {
        for kind in [None, Some("open-field"), Some("swarming"), Some("rally"), Some("garrison")] {
            let mut input = params(&[("from", "1000"), ("to", "2000")]);
            if let Some(kind) = kind {
                input.insert("kind".to_owned(), kind.to_owned());
            }
            let filter = parse_pairings_window(&input, 0)
                .and_then(|window| window.filter(42))
                .expect("filter");
            let conditions = filter.get_array("$and").expect("conditions");
            assert_eq!(
                conditions.last(),
                Some(&Bson::Document(doc! {
                    "metadata.mail_time": {"$gte": 1_000_000_i64, "$lt": 2_000_000_i64}
                }))
            );
            let list = conditions[0].as_document().and_then(|list| list.get_array("$and").ok());
            assert!(
                list.expect("personal list filter")
                    .contains(&Bson::Document(doc! {"metadata.mail_receiver": "player_42"})),
                "{kind:?}"
            );
        }
    }
}
