//! Reads processed carriage reports and normalizes values for aggregation.

use futures::{TryStream, TryStreamExt};
use mongodb::{
    bson::{Bson, doc},
    options::FindOptions,
};
use rokbattles_bson::{bson_to_f64, bson_to_i64_exact, bson_to_i64_loose};
use serde::Deserialize;

use super::aggregate::{Direction, ResourceAmount, TransferReport};
use crate::{
    error::ApiError, routes::governor::date_range::GovernorDateRange, state::AppState,
    time_utils::normalize_bson_timestamp_millis,
};

#[derive(Deserialize)]
struct CarriageDocument {
    metadata: Metadata,
    carriage: Carriage,
}

#[derive(Deserialize)]
struct Metadata {
    mail_id: String,
    mail_time: Bson,
}

#[derive(Deserialize)]
struct Carriage {
    target_id: i64,
    target_name: String,
    active: bool,
    resources: Vec<Resource>,
    tax: Option<Bson>,
}

#[derive(Deserialize)]
struct Resource {
    #[serde(rename = "type")]
    kind: i64,
    value: Bson,
}

/// Returns the governor's reports within the requested UTC date range.
pub(super) async fn fetch_reports(
    state: &AppState,
    governor_id: i64,
    range: Option<&GovernorDateRange>,
) -> Result<Vec<TransferReport>, ApiError> {
    let filter = doc! { "metadata.mail_receiver": format!("player_{governor_id}") };
    let options = FindOptions::builder()
        .projection(doc! {
            "_id": 0,
            "metadata.mail_id": 1,
            "metadata.mail_time": 1,
            "carriage.target_id": 1,
            "carriage.target_name": 1,
            "carriage.active": 1,
            "carriage.resources": 1,
            "carriage.tax": 1,
        })
        .build();

    let cursor = state
        .reports_store
        .carriage_collection()
        .clone_with_type::<CarriageDocument>()
        .find(filter)
        .with_options(options)
        .await
        .map_err(internal_mongo)?;

    collect_transfer_reports(cursor, range).await
}

async fn collect_transfer_reports<S>(
    mut documents: S,
    range: Option<&GovernorDateRange>,
) -> Result<Vec<TransferReport>, ApiError>
where
    S: TryStream<Ok = CarriageDocument, Error = mongodb::error::Error> + Unpin,
{
    let mut reports = Vec::new();

    while let Some(document) = documents.try_next().await.map_err(internal_mongo)? {
        if let Some(report) = document.into_transfer_report(range) {
            reports.push(report);
        }
    }

    Ok(reports)
}

fn internal_mongo(error: mongodb::error::Error) -> ApiError {
    ApiError::internal(error.to_string())
}

impl CarriageDocument {
    fn into_transfer_report(self, range: Option<&GovernorDateRange>) -> Option<TransferReport> {
        let Self { metadata, carriage } = self;

        // Apply date bounds after normalization so the stored timestamp unit
        // does not change which reports are included.
        let timestamp_millis = normalize_bson_timestamp_millis(Some(&metadata.mail_time))?;
        if let Some(range) = range
            && !(range.start_millis..range.end_millis).contains(&timestamp_millis)
        {
            return None;
        }

        let raw_timestamp = bson_to_i64_loose(&metadata.mail_time).unwrap_or(timestamp_millis);
        let resources = carriage
            .resources
            .into_iter()
            .filter(|resource| matches!(resource.kind, 1..=4))
            .filter_map(|resource| {
                let amount = bson_to_i64_exact(&resource.value).filter(|amount| *amount > 0)?;
                Some(ResourceAmount { kind: resource.kind, amount })
            })
            .collect();

        // The processor uses zero when tax is absent.
        let tax =
            carriage.tax.as_ref().and_then(bson_to_f64).filter(|rate| *rate > 0.0 && *rate <= 1.0);

        Some(TransferReport {
            mail_id: metadata.mail_id,
            timestamp_millis,
            raw_timestamp,
            governor_id: carriage.target_id,
            name: carriage.target_name,
            direction: if carriage.active { Direction::Sent } else { Direction::Received },
            resources,
            tax,
        })
    }
}

#[cfg(test)]
mod tests {
    use futures::stream;
    use mongodb::bson::from_document;

    use super::*;

    const START_MILLIS: i64 = 1_735_689_600_000;
    const END_MILLIS: i64 = START_MILLIS + 86_400_000;

    fn projected_mail(id: &str, time: impl Into<Bson>) -> CarriageDocument {
        let time: Bson = time.into();
        from_document(doc! {
            "metadata": { "mail_id": id, "mail_time": time },
            "carriage": {
                "target_id": 12_i64,
                "target_name": "Fixture",
                "active": true,
                "resources": [{ "type": 1_i64, "value": 100_i64 }],
                "tax": 0.1,
            },
        })
        .expect("valid projected carriage mail")
    }

    #[tokio::test]
    async fn cursor_filters_after_normalizing_mixed_timestamp_units() {
        let range = GovernorDateRange {
            start_millis: START_MILLIS,
            end_millis: END_MILLIS,
            start: "2025-01-01".to_owned(),
            end: "2025-01-01".to_owned(),
        };
        let cursor = stream::iter([
            Ok(projected_mail("before", START_MILLIS - 1)),
            Ok(projected_mail("sec", START_MILLIS / 1_000)),
            Ok(projected_mail("millis", START_MILLIS.to_string())),
            Ok(projected_mail("micros", START_MILLIS * 1_000)),
            Ok(projected_mail("nanos", START_MILLIS * 1_000_000)),
            Ok(projected_mail("invalid", "not-a-timestamp")),
            Ok(projected_mail("end", END_MILLIS * 1_000)),
        ]);

        let reports = collect_transfer_reports(cursor, Some(&range)).await.expect("cursor");
        let ids: Vec<_> = reports.iter().map(|report| report.mail_id.as_str()).collect();
        assert_eq!(ids, ["sec", "millis", "micros", "nanos"]);
        assert!(reports.iter().all(|report| report.timestamp_millis == START_MILLIS));
        assert_eq!(reports[1].resources, vec![ResourceAmount { kind: 1, amount: 100 }]);
    }

    #[tokio::test]
    async fn interrupted_cursor_does_not_return_partial_reports() {
        let cursor = stream::iter([
            Ok(projected_mail("first", START_MILLIS)),
            Err(mongodb::error::Error::custom("cursor interrupted")),
        ]);

        assert!(matches!(collect_transfer_reports(cursor, None).await, Err(ApiError::Internal(_))));
    }
}
