//! Read transfer reports from the game's CarriageSentReport mail.

use futures::{TryStream, TryStreamExt};
use mongodb::bson::{Bson, Document, doc};
use rokbattles_bson::{bson_to_f64, bson_to_i64_exact, bson_to_i64_loose, nested_document};

use super::aggregate::{Direction, ResourceAmount, TransferReport};
use crate::{
    db::ReportsStore, error::ApiError, routes::governor::date_range::GovernorDateRange,
    time_utils::normalize_bson_timestamp_millis,
};

/// Returns the governor's reports within the requested UTC date range.
pub(super) async fn fetch_reports(
    store: &ReportsStore,
    governor_id: i64,
    range: Option<&GovernorDateRange>,
) -> Result<Vec<TransferReport>, ApiError> {
    let cursor = store
        .carriage_collection()
        .find(doc! { "receiver": format!("player_{governor_id}") })
        .projection(doc! {
            "_id": 0,
            "id": 1,
            "time": 1,
            "body.content.SendPlayerId": 1,
            "body.content.SenderName": 1,
            "body.content.Active": 1,
            "body.content.Ress": 1,
            "body.content.Tax": 1,
        })
        .await
        .map_err(internal_mongo)?;

    collect_transfer_reports(cursor, range).await
}

async fn collect_transfer_reports<S>(
    mut documents: S,
    range: Option<&GovernorDateRange>,
) -> Result<Vec<TransferReport>, ApiError>
where
    S: TryStream<Ok = Document, Error = mongodb::error::Error> + Unpin,
{
    let mut reports = Vec::new();

    while let Some(document) = documents.try_next().await.map_err(internal_mongo)? {
        if let Some(report) = transfer_report(&document, range) {
            reports.push(report);
        }
    }

    Ok(reports)
}

fn internal_mongo(error: mongodb::error::Error) -> ApiError {
    ApiError::internal(error.to_string())
}

fn transfer_report(mail: &Document, range: Option<&GovernorDateRange>) -> Option<TransferReport> {
    // Apply date bounds after normalization so the stored timestamp unit
    // does not change which reports are included.
    let time = mail.get("time")?;
    let timestamp_millis = normalize_bson_timestamp_millis(Some(time))?;
    if let Some(range) = range
        && !(range.start_millis..range.end_millis).contains(&timestamp_millis)
    {
        return None;
    }

    let content = nested_document(mail, &["body", "content"])?;
    let resources = content
        .get_array("Ress")
        .ok()?
        .iter()
        .filter_map(|resource| {
            let resource = resource.as_document()?;
            let kind = bson_to_i64_exact(resource.get("Type")?)?;
            let amount = bson_to_i64_exact(resource.get("Value")?)?;
            (matches!(kind, 1..=4) && amount > 0).then_some(ResourceAmount { kind, amount })
        })
        .collect();

    let direction = match content.get("Active") {
        Some(Bson::Boolean(true)) => Direction::Sent,
        Some(Bson::Boolean(false) | Bson::Null) | None => Direction::Received,
        _ => return None,
    };
    let tax = content.get("Tax").and_then(bson_to_f64).filter(|rate| *rate > 0.0 && *rate <= 1.0);

    Some(TransferReport {
        mail_id: mail.get_str("id").ok()?.to_owned(),
        timestamp_millis,
        raw_timestamp: bson_to_i64_loose(time).unwrap_or(timestamp_millis),
        governor_id: bson_to_i64_exact(content.get("SendPlayerId")?)?,
        name: content.get_str("SenderName").ok()?.to_owned(),
        direction,
        resources,
        tax,
    })
}

#[cfg(test)]
mod tests {
    use futures::stream;

    use super::*;

    const START_MILLIS: i64 = 1_735_689_600_000;
    const END_MILLIS: i64 = START_MILLIS + 86_400_000;

    fn projected_mail(id: &str, time: impl Into<Bson>) -> Document {
        let time: Bson = time.into();
        doc! {
            "id": id,
            "time": time,
            "body": { "content": {
                "SendPlayerId": 12,
                "SenderName": "Fixture",
                "Active": true,
                "Ress": [{ "Type": 1, "Value": 100 }],
                "Tax": 0.1,
            } },
        }
    }

    #[test]
    fn missing_or_null_direction_and_tax_mean_received_without_tax() {
        for nulls in [false, true] {
            let mut mail = projected_mail("received", START_MILLIS);
            let content =
                mail.get_document_mut("body").unwrap().get_document_mut("content").unwrap();
            for field in ["Active", "Tax"] {
                if nulls {
                    content.insert(field, Bson::Null);
                } else {
                    content.remove(field);
                }
            }
            let report = transfer_report(&mail, None).expect("received report");
            assert_eq!(report.direction, Direction::Received);
            assert_eq!(report.tax, None);
        }
    }

    #[tokio::test]
    #[ignore = "requires a local MongoDB server in MONGODB_TEST_URI"]
    async fn raw_carriage_projection_scopes_transfers_by_receiver() {
        let uri = std::env::var("MONGODB_TEST_URI").expect("set MONGODB_TEST_URI");
        let client = mongodb::Client::with_uri_str(uri).await.expect("connect");
        let db = client.database(&format!("carriage_test_{}", mongodb::bson::oid::ObjectId::new()));
        let store = ReportsStore::new(db.clone());
        let sent: Document = serde_json::from_str(include_str!(
            "../../../../../../../../samples/CarriageSentReport/Persistent.Mail.78351364177661381616.json"
        )).unwrap();
        let received: Document = serde_json::from_str(include_str!(
            "../../../../../../../../samples/CarriageSentReport/Persistent.Mail.514413917806539823.json"
        )).unwrap();
        db.collection::<Document>("v2_mail_CarriageSentReport")
            .insert_many([sent, received])
            .await
            .unwrap();

        let sent = fetch_reports(&store, 206178820, None).await.unwrap();
        let received = fetch_reports(&store, 199895292, None).await.unwrap();
        db.drop().await.unwrap();

        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].mail_id, "78351364177661381616");
        assert_eq!(sent[0].timestamp_millis, 1_776_613_816_945);
        assert_eq!(sent[0].governor_id, 200231246);
        assert_eq!(sent[0].name, "Halli 1");
        assert_eq!(sent[0].direction, Direction::Sent);
        assert_eq!(sent[0].tax, Some(0.10000000149011612));
        assert_eq!(sent[0].resources, [ResourceAmount { kind: 1, amount: 4_444_444 }]);
        assert_eq!(received.len(), 1);
        assert_eq!(received[0].direction, Direction::Received);
        assert_eq!(received[0].tax, None);
        assert_eq!(received[0].resources, [ResourceAmount { kind: 2, amount: 2_213_707 }]);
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
