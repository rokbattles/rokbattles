//! Precompute DRASTC scores for supported open-field commander pairings.

mod activity;
mod confidence;
mod mapper;
mod model;
mod output;
mod pipeline;
mod scoring;

use mongodb::{
    Collection,
    bson::{DateTime, Document, doc},
};
use rokbattles_api::db::ReportsStore;

use self::{
    activity::ActivityState,
    mapper::read_drastc_aggregation,
    model::PairingKey,
    output::build_drastc_document,
    scoring::{build_drastc_scores_from_aggregates, supported_drastc_pairings},
};
use crate::{
    combat_lab_season::CombatLabSeason, commander_catalog::combat_lab_commander_ids,
    error::JobsError,
};

const BULK_WRITE_BATCH_SIZE: usize = 1_000;
const RANKING_WINDOW_DAYS: i64 = 365;
const MILLIS_PER_DAY: i64 = 24 * 60 * 60 * 1_000;

/// Counts from one DRASTC precompute run.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DrastcPrecomputeStats {
    pub supported_commanders: usize,
    pub observed_pairings: usize,
    pub supported_pairings: usize,
    pub retired_pairings: usize,
    pub scored_pairings: usize,
    pub confidence_scored_pairings: usize,
    pub documents_written: usize,
    pub documents_stored: u64,
}

/// Refresh the materialized DRASTC scores used by Combat Lab v2.
pub async fn precompute_drastc_data(
    reports_store: &ReportsStore,
) -> Result<DrastcPrecomputeStats, JobsError> {
    precompute_for_season(reports_store, CombatLabSeason::Soc, DateTime::now()).await
}

/// Refresh Season 1/2 scores using the pre-SoC rage table and isolated storage.
pub async fn precompute_drastc_presoc_data(
    reports_store: &ReportsStore,
) -> Result<DrastcPrecomputeStats, JobsError> {
    precompute_for_season(reports_store, CombatLabSeason::PreSoc, DateTime::now()).await
}

async fn precompute_for_season(
    reports_store: &ReportsStore,
    season: CombatLabSeason,
    refreshed_at: DateTime,
) -> Result<DrastcPrecomputeStats, JobsError> {
    let output = season.drastc_collection(reports_store);
    season.ensure_drastc_index(&output).await?;
    let activity = output
        .client()
        .database(&output.namespace().db)
        .collection::<ActivityState>("g_rok_prec_drastc_activity");
    let selector = doc! { "_id": output.name() };
    let mut state = activity.find_one(selector.clone()).await?.unwrap_or_default();
    let activity_end = state.due(refreshed_at);
    let cutoff_mail_time = ranking_cutoff_mail_time(refreshed_at);
    let commander_ids = combat_lab_commander_ids(season)?;
    let supported_pairings = supported_drastc_pairings(&commander_ids, season.rage_table());
    let aggregation = read_drastc_aggregation(
        reports_store.battle_collection(),
        &commander_ids,
        &supported_pairings,
        cutoff_mail_time,
        season,
        activity_end,
    )
    .await?;
    let updated = activity_end
        .is_some_and(|end| state.evaluate(end, &aggregation.activity, &supported_pairings));
    let eligible: Vec<_> =
        supported_pairings.iter().copied().filter(|key| !state.is_retired(key)).collect();
    let scores = build_drastc_scores_from_aggregates(
        &aggregation.observed,
        &eligible,
        aggregation.reference_ranges,
        season.rage_table(),
    );
    let confidences = aggregation.confidences;
    let documents: Vec<_> = scores
        .iter()
        .filter_map(|(key, score)| {
            confidences.get(key).map(|confidence| {
                (*key, build_drastc_document(*key, score, confidence, refreshed_at))
            })
        })
        .collect();
    // A valid all-retired season must clear old scores. An empty or broken
    // observation stream must leave the last successful generation intact.
    if documents.is_empty()
        && (confidences.is_empty() || confidences.keys().any(|key| !state.is_retired(key)))
    {
        return Err(JobsError::InvalidDrastcData("no scores for active pairings".into()));
    }
    if updated {
        activity.replace_one(selector, &state).upsert(true).await?;
    }
    let documents_written = write_documents(&output, documents).await?;
    output.delete_many(doc! { "refreshed_at": { "$ne": refreshed_at } }).await?;
    let documents_stored = validate_materialized_data(&output, documents_written).await?;

    Ok(DrastcPrecomputeStats {
        supported_commanders: commander_ids.len(),
        observed_pairings: aggregation.observed.len(),
        supported_pairings: supported_pairings.len(),
        retired_pairings: supported_pairings.len() - eligible.len(),
        scored_pairings: scores.len(),
        confidence_scored_pairings: confidences.len(),
        documents_written,
        documents_stored,
    })
}

fn ranking_cutoff_mail_time(run_at: DateTime) -> i64 {
    run_at
        .timestamp_millis()
        .saturating_sub(RANKING_WINDOW_DAYS * MILLIS_PER_DAY)
        .saturating_mul(1_000)
}

async fn write_documents(
    output: &Collection<Document>,
    documents: Vec<(PairingKey, Document)>,
) -> Result<usize, JobsError> {
    let mut written = 0;
    let mut models = Vec::with_capacity(BULK_WRITE_BATCH_SIZE);
    for (key, document) in documents {
        let mut model = output.replace_one_model(pairing_selector(key), &document)?;
        model.upsert = Some(true);
        models.push(model);
        if models.len() == BULK_WRITE_BATCH_SIZE {
            let batch_size = models.len();
            output.client().bulk_write(models).ordered(false).await?;
            written += batch_size;
            models = Vec::with_capacity(BULK_WRITE_BATCH_SIZE);
        }
    }
    if !models.is_empty() {
        let batch_size = models.len();
        output.client().bulk_write(models).ordered(false).await?;
        written += batch_size;
    }
    Ok(written)
}

async fn validate_materialized_data(
    output: &Collection<Document>,
    expected_count: usize,
) -> Result<u64, JobsError> {
    let count = validate_stored_documents(output).await?;
    let expected_count = u64::try_from(expected_count)
        .map_err(|_error| JobsError::InvalidDrastcData("document count overflowed u64".into()))?;
    if count != expected_count {
        return Err(JobsError::InvalidDrastcData(format!(
            "wrote {expected_count} documents but collection contains {count}"
        )));
    }
    Ok(count)
}

async fn validate_stored_documents(output: &Collection<Document>) -> Result<u64, JobsError> {
    let count = output.count_documents(doc! {}).await?;
    let invalid = output
        .count_documents(doc! {
            "$or": [
                { "primary_commander_id": { "$exists": false } },
                { "secondary_commander_id": { "$exists": false } },
                { "drastc": { "$not": { "$type": "object" } } },
            ]
        })
        .await?;
    if invalid > 0 {
        return Err(JobsError::InvalidDrastcData(format!(
            "collection contains {invalid} malformed documents"
        )));
    }
    Ok(count)
}

fn pairing_selector(key: PairingKey) -> Document {
    doc! {
        "primary_commander_id": key.primary_commander_id,
        "secondary_commander_id": key.secondary_commander_id,
    }
}

#[cfg(test)]
mod tests {
    use mongodb::bson::oid::ObjectId;
    use rokbattles_api::db::TEST_CLIENT_APP_ID;

    use super::*;

    #[test]
    fn ranking_cutoff_preserves_the_utc_run_time() {
        let run_at = DateTime::parse_rfc3339_str("2026-08-12T08:00:00Z").expect("run timestamp");
        let expected = DateTime::parse_rfc3339_str("2025-08-12T08:00:00Z")
            .expect("cutoff timestamp")
            .timestamp_millis()
            * 1_000;
        assert_eq!(ranking_cutoff_mail_time(run_at), expected);
    }

    async fn test_store() -> (mongodb::Database, ReportsStore) {
        let client = mongodb::Client::with_uri_str(std::env::var("MONGODB_URI").expect("test URI"))
            .await
            .expect("client");
        let db = client.database(&format!("drastc_test_{}", ObjectId::new().to_hex()));
        let store = ReportsStore::new(db.clone());
        store.ensure_indexes().await.expect("indexes");
        (db, store)
    }

    fn battle(mail_time: i64, (p, s): (i64, i64), (op, os): (i64, i64), app: i64) -> Document {
        doc! {
            "metadata": { "kvk": true, "mail_time": mail_time },
            "sender": { "player_id": 1, "app_id": app, "server_season": "2.1",
                "commanders": { "primary": { "id": p }, "secondary": { "id": s } } },
            "opponents": [{ "player_id": 2,
                "commanders": { "primary": { "id": op }, "secondary": { "id": os } } }],
        }
    }

    #[tokio::test]
    #[ignore = "requires a local MongoDB in MONGODB_URI with permission to create a test database"]
    async fn commander_grace_uses_earlier_pvp_appearances_outside_the_scoring_window() {
        let (db, store) = test_store().await;
        let end = activity::week_end(DateTime::now());
        let time = |days: i64| (end.timestamp_millis() - days * MILLIS_PER_DAY) * 1_000;
        store
            .battle_collection()
            .insert_many([
                battle(time(10), (3, 6), (9, 64), 1),
                battle(time(500), (9, 62), (141, 3), 1),
                battle(time(600), (6, 64), (3, 9), TEST_CLIENT_APP_ID),
            ])
            .await
            .expect("reports");
        let result = read_drastc_aggregation(
            store.battle_collection(),
            &[3, 6, 9, 64],
            &[],
            ranking_cutoff_mail_time(end),
            CombatLabSeason::Soc,
            Some(end),
        )
        .await
        .expect("activity");
        assert_eq!(result.activity.first_seen.get(&3), Some(&time(500)));
        assert_eq!(result.activity.first_seen.get(&9), Some(&time(500)));
        assert_eq!(result.activity.first_seen.get(&6), Some(&time(10)));
        assert_eq!(result.activity.first_seen.get(&64), Some(&time(10)));
        db.drop().await.expect("drop test database");
    }

    #[tokio::test]
    #[ignore = "requires a local MongoDB in MONGODB_URI with permission to create a test database"]
    async fn retirement_and_revival_propagate_to_rankings_and_compact_pairings() {
        use crate::precompute_cmdr_pairings_v2::{
            precompute_commander_pairings_v2_data, precompute_commander_pairings_v2_presoc_data,
        };

        let (db, store) = test_store().await;
        let now = activity::week_end(DateTime::now()).timestamp_millis();
        let day = |offset: i64| now + (offset - 7) * MILLIS_PER_DAY;
        let report = |offset, p, s| battle(day(offset) * 1_000, (p, s), (6, 3), 1);
        // The unsupported reverse pair supplies field activity in both windows.
        let mut reports = vec![report(-15, 6, 3); 10];
        reports.push(report(-150, 6, 3));
        for (p, s) in [(579, 575), (3, 6)] {
            reports.extend([report(-103, p, s), report(-90, p, s)]);
        }
        store.battle_collection().insert_many(reports).await.expect("reports");

        for (offset, active) in [(-7, true), (0, false), (1, false), (7, true)] {
            if offset == 7 {
                store
                    .battle_collection()
                    .insert_many([report(6, 579, 575), report(6, 3, 6)])
                    .await
                    .expect("renewed use");
            }
            for (season, p, s) in
                [(CombatLabSeason::Soc, 579, 575), (CombatLabSeason::PreSoc, 3, 6)]
            {
                let stats =
                    precompute_for_season(&store, season, DateTime::from_millis(day(offset)))
                        .await
                        .expect("scores");
                assert_eq!(stats.scored_pairings, usize::from(active));
                assert_eq!(stats.documents_stored, u64::from(active));
                assert_eq!(stats.retired_pairings, usize::from(!active));
                match season {
                    CombatLabSeason::Soc => precompute_commander_pairings_v2_data(&store).await,
                    CombatLabSeason::PreSoc => {
                        precompute_commander_pairings_v2_presoc_data(&store).await
                    }
                }
                .expect("compact refresh");
                let root = season
                    .pairings_collection(&store)
                    .find_one(doc! { "k": 0, "p": p, "s": s })
                    .await
                    .expect("root query")
                    .expect("pair history");
                assert_eq!(root.contains_key("d"), active);
                assert!(!root.get_array("r").expect("performance").is_empty());
            }
        }
        let soc = CombatLabSeason::Soc;
        let missing = precompute_for_season(&store, soc, DateTime::from_millis(day(500))).await;
        assert!(matches!(missing, Err(JobsError::InvalidDrastcData(_))));
        assert_eq!(
            soc.drastc_collection(&store).count_documents(doc! {}).await.expect("scores"),
            1
        );
        db.drop().await.expect("drop test database");
    }
}
