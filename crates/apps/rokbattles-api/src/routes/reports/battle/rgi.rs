//! Derive reporting-side inputs from the same projected mail used by the detail page.

use std::sync::Arc;

use mongodb::bson::{Bson, Document};
use rokbattles_bson::{nested_array, nested_bool, nested_document, nested_i64_exact, nested_str};
use rokbattles_rgi::{Battle, Enemy, Event, Model, Replay, Role, Sample};
use tokio::sync::Semaphore;

const DECEMBER_2026_UTC: i64 = 1_796_083_200;

// Keep CPU inference off the async workers and limit simultaneous forest traversals.
static SLOTS: Semaphore = Semaphore::const_new(4);

pub(super) async fn predict(model: Arc<Model>, battle: Battle) -> Option<Replay> {
    let permit = SLOTS.acquire().await.ok()?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        model.predict(&battle)
    })
    .await
    .map_err(|error| tracing::warn!(%error,"RGI-1 inference task failed"))
    .ok()
    .flatten()
}

fn number(doc: &Document, name: &str) -> i64 {
    nested_i64_exact(doc, &[name]).unwrap_or_default()
}

fn building(player: &Document) -> i64 {
    match number(player, "alliance_building_id") {
        kind @ (1 | 3) => kind,
        1.. => 10,
        _ if number(player, "structure_id") > 0 => 20,
        _ => 0,
    }
}

fn commander(player: &Document, slot: &str, field: &str) -> i64 {
    nested_i64_exact(player, &["commanders", slot, field]).unwrap_or_default()
}

fn events(doc: &Document, start: i64, stop: i64) -> Option<Vec<Event>> {
    let mut events = Vec::new();
    for value in nested_array(doc, &["timeline", "events"]).into_iter().flatten() {
        let entry = value.as_document()?;
        let join = match number(entry, "type") {
            18 => true,
            26 => false,
            _ => continue,
        };
        let tick = nested_i64_exact(entry, &["tick"])?;
        let count = match entry.get("count") {
            None | Some(Bson::Null) if !join => None,
            _ => Some(nested_i64_exact(entry, &["count"])?),
        };
        if start < tick && tick <= stop {
            events.push(Event { tick, join, count });
        }
    }
    events.sort_by_key(|event| event.tick);
    Some(events)
}

pub(super) fn battle(doc: &Document) -> Option<Battle> {
    // This is body.content.Bts in seconds. Mail time and upload date may be much later.
    let schema = nested_i64_exact(doc, &["metadata", "schema"]).unwrap_or_default();
    let mode = nested_str(doc, &["metadata", "mail_role"]);
    if nested_i64_exact(doc, &["timeline", "start_timestamp"])? < DECEMBER_2026_UTC
        || nested_bool(doc, &["metadata", "kvk"]) != Some(true)
        || mode == Some("dungeon")
        || (mode == Some("gsmp") && matches!(schema, 9 | 10 | 14))
        || nested_i64_exact(doc, &["metadata", "gs_id"])? <= 0
        || nested_i64_exact(doc, &["timeline", "start_tick"])? <= 0
    {
        return None;
    }
    let sender = nested_document(doc, &["sender"])?;
    let objective = building(sender);
    let role = if objective > 0 {
        Role::Garrison
    } else if nested_bool(sender, &["rally"])? {
        Role::Rally
    } else {
        return None;
    };
    let season = nested_str(sender, &["server_season"])?;
    if !(season == "100" || season.starts_with("100.")) || number(sender, "character_type") == 3 {
        return None;
    }
    let sender_id = nested_i64_exact(sender, &["player_id"])?;
    let camp = number(sender, "camp_id");
    let primary = commander(sender, "primary", "id");
    let secondary = commander(sender, "secondary", "id");
    if sender_id <= 0 || primary <= 0 || secondary <= 0 || primary == secondary {
        return None;
    }
    let sampling = nested_array(doc, &["timeline", "sampling"])?;
    let opponents = nested_array(doc, &["opponents"])?;
    // Work grows with samples × actors and with samples × trees. Skip pathological
    // inputs as a whole rather than constructing a misleading partial replay.
    if sampling.len() > 512 || sampling.len().saturating_mul(opponents.len()) > 2_000_000 {
        return None;
    }
    let samples = sampling
        .iter()
        .map(|value| {
            let sample = value.as_document()?;
            Some(Sample {
                tick: nested_i64_exact(sample, &["tick"])?,
                count: nested_i64_exact(sample, &["count"])?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let [first, .., last] = samples.as_slice() else { return None };
    let mut enemies = Vec::new();
    let mut contact = None;
    for value in opponents {
        let actor = value.as_document()?;
        if number(actor, "character_type") == 3 {
            return None;
        }
        let player_id = number(actor, "player_id");
        if player_id <= 0
            || player_id == sender_id
            || (camp > 0 && camp == number(actor, "camp_id"))
        {
            continue;
        }
        let start = nested_i64_exact(actor, &["start_tick"])?;
        let end = nested_i64_exact(actor, &["end_tick"])?;
        if end < start {
            return None;
        }
        if end == start || start >= last.tick || end <= first.tick {
            continue;
        }
        let kind = building(actor);
        let enemy = Enemy {
            player_id,
            start,
            end,
            rally: nested_bool(actor, &["rally"]).unwrap_or_default(),
            building: kind > 0,
            primary: commander(actor, "primary", "id"),
            secondary: commander(actor, "secondary", "id"),
        };
        let direct = match role {
            Role::Rally => enemy.building,
            Role::Garrison => enemy.rally && !enemy.building,
        };
        if direct {
            let key = (start, enemy.primary, enemy.secondary);
            if contact.is_none_or(|(previous, _)| key < previous) {
                contact = Some((key, kind))
            }
        }
        enemies.push(enemy);
    }
    let ((start, _, _), target) = contact?;
    let events = events(doc, first.tick, last.tick)?;
    Some(Battle {
        role,
        primary,
        secondary,
        objective: if objective > 0 { objective } else { target },
        formation: commander(sender, "primary", "formation"),
        level1: commander(sender, "primary", "level"),
        level2: commander(sender, "secondary", "level"),
        awake1: nested_bool(sender, &["commanders", "primary", "awakened"]).unwrap_or_default(),
        awake2: nested_bool(sender, &["commanders", "secondary", "awakened"]).unwrap_or_default(),
        schema,
        contact: start,
        samples,
        events,
        enemies,
    })
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use mongodb::bson::doc;

    use super::*;
    use crate::{routes::reports::battle::report_detail, state::load_rgi_model};

    fn rally() -> Document {
        doc! {
            "metadata": {
                "gs_id": 1001, "kvk": true, "schema": 304, "mail_role": "gsmp",
                "mail_id": "sample", "mail_time": DECEMBER_2026_UTC + 600,
            },
            "sender": {
                "rally": true, "player_id": 1, "camp_id": 12, "server_season": "100.3",
                "commanders": {"primary": {"id": 20}, "secondary": {"id": 21}},
            },
            "opponents": [
                {"player_id": 2, "camp_id": 34, "start_tick": 100, "end_tick": 160, "structure_id": 33}
            ],
            "timeline": {
                "start_timestamp": DECEMBER_2026_UTC, "start_tick": 100,
                "sampling": [{"tick": 100, "count": 5000}, {"tick": 160, "count": 4000}],
                "events": [{"tick": 150, "type": 26, "count": null}, {"tick": 130, "type": 18, "count": 100}],
            },
        }
    }

    #[tokio::test]
    async fn applies_cutoff_to_battle_start_and_preserves_older_reports() {
        let mut mail = rally();
        assert_eq!(battle(&mail).expect("on cutoff").role, Role::Rally);
        mail.get_document_mut("timeline")
            .expect("timeline")
            .insert("start_timestamp", DECEMBER_2026_UTC - 1);
        assert!(battle(&mail).is_none());
        let detail = report_detail(Some(mail), None).await.expect("older detail");
        let json = serde_json::to_value(detail).expect("serialize");
        assert!(json.get("rgi").is_none());
        assert_eq!(json["metadata"]["mailId"], "sample");
        assert!(report_detail(None, None).await.is_none());
    }

    #[tokio::test]
    async fn absent_missing_and_corrupt_models_preserve_eligible_reports() {
        let invalid = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let missing = invalid.join("missing");
        for path in [None, Some(missing.as_path()), Some(invalid.as_path())] {
            let model = load_rgi_model(path);
            assert!(model.is_none());
            let detail = report_detail(Some(rally()), model.as_ref()).await.expect("rally detail");
            let json = serde_json::to_value(detail).expect("serialize");
            assert!(json.get("rgi").is_none());
            assert_eq!(json["metadata"]["mailId"], "sample");
        }
    }

    #[test]
    fn excludes_cities_other_modes_and_nonenemy_contact() {
        for (section, key, value) in [
            ("metadata", "kvk", Bson::Boolean(false)),
            ("metadata", "mail_role", "dungeon".into()),
            ("metadata", "schema", 14.into()),
            ("sender", "character_type", 3.into()),
            ("sender", "server_season", "1000".into()),
            ("sender", "rally", false.into()),
            ("timeline", "sampling", Bson::Array(Vec::new())),
        ] {
            let mut mail = rally();
            mail.get_document_mut(section).expect("section").insert(key, value);
            assert!(battle(&mail).is_none(), "{key}");
        }
        for (key, value) in [
            ("player_id", -5),
            ("player_id", 1),
            ("camp_id", 12),
            ("character_type", 3),
            ("structure_id", 0),
            ("start_tick", 160),
        ] {
            let mut mail = rally();
            mail.get_array_mut("opponents").expect("actors")[0]
                .as_document_mut()
                .expect("enemy")
                .insert(key, value);
            assert!(battle(&mail).is_none(), "{key}");
        }
    }

    #[tokio::test]
    async fn missing_join_counts_and_malformed_samples_omit_the_replay_only() {
        let mut mail = rally();
        let input = battle(&mail).expect("unknown departure counts are valid");
        assert_eq!(input.events[0].count, Some(100));
        assert_eq!(input.events[1].count, None);
        let timeline = mail.get_document_mut("timeline").expect("timeline");
        timeline.insert("events", vec![doc! {"tick": 120, "type": 18}]);
        assert!(battle(&mail).is_none());
        let timeline = mail.get_document_mut("timeline").expect("timeline");
        timeline.remove("events");
        timeline.insert(
            "sampling",
            vec![
                doc! {"tick": 100, "count": 5000},
                doc! {"tick": 100, "count": 4500},
                doc! {"tick": 110, "count": 4200},
            ],
        );
        assert!(report_detail(Some(mail), None).await.expect("detail").rgi.is_none());
    }

    #[tokio::test]
    #[ignore = "set RGI_MODEL_PATH to a local RGI-1 bundle and run with --ignored"]
    async fn reproduces_python_predictions_for_both_processed_report_roles() {
        let path = PathBuf::from(std::env::var_os("RGI_MODEL_PATH").expect("set RGI_MODEL_PATH"));
        let model = load_rgi_model(Some(&path)).expect("valid RGI-1 model");
        // Change only the battle date for these pre-December fixtures.
        for (sample, role, lengths, change, replacement, risk) in [
            (
                include_str!(
                    "../../../../../../../samples/Battle/Persistent.Mail.10121648172261838131-processed.json"
                ),
                "rally",
                [39, 4, 12],
                67_212,
                1_325_721,
                0.060318417245499766,
            ),
            (
                include_str!(
                    "../../../../../../../samples/Battle/Persistent.Mail.8421200117137313126-processed.json"
                ),
                "garrison",
                [31, 31, 31],
                191_987,
                3_265_283,
                0.012969306923737562,
            ),
        ] {
            let mut mail: Document = serde_json::from_str(sample).expect("processed fixture");
            mail.get_document_mut("timeline")
                .expect("timeline")
                .insert("start_timestamp", DECEMBER_2026_UTC);
            let detail = report_detail(Some(mail), Some(&model)).await.expect("detail");
            let json = serde_json::to_value(&detail).expect("serialize");
            assert_eq!(json["rgi"]["model"], "RGI-1");
            assert_eq!(json["rgi"]["role"], role);
            let r = detail.rgi.expect("eligible replay");
            assert_eq!([r.changes.len(), r.replacement.len(), r.risk.len()], lengths);
            assert_eq!(r.changes[lengths[0] / 2].expected, change);
            assert_eq!(r.replacement[lengths[1] / 2].expected_per_minute, replacement);
            assert!((r.risk[lengths[2] / 2].probability - risk).abs() < 1e-9);
        }
    }
}
