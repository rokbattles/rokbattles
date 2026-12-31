//! Stream only the gathering fields used by the governor dashboard.

use mongodb::{
    Cursor,
    bson::{Bson, doc},
};
use serde::Deserialize;

use crate::{db::ReportsStore, error::ApiError, routes::governor::date_range::GovernorDateRange};

#[derive(Deserialize)]
pub(super) struct RssMailDocument {
    pub time: Option<Bson>,
    pub body: Option<RssBody>,
}

#[derive(Deserialize)]
pub(super) struct RssBody {
    pub content: Option<RssContent>,
}

#[derive(Deserialize)]
pub(super) struct RssContent {
    #[serde(rename = "ResType")]
    pub resource_type: Option<Bson>,
    #[serde(rename = "ResValue")]
    pub value: Option<Bson>,
    #[serde(rename = "talentAdd")]
    pub bonus: Option<Bson>,
    #[serde(rename = "ResCollectCrystal")]
    pub crystals_gain: Option<Bson>,
}

pub(super) async fn stream_resources_mails(
    store: &ReportsStore,
    governor_id: i64,
    range: &GovernorDateRange,
) -> Result<Cursor<RssMailDocument>, ApiError> {
    let mut filter = range.build_raw_mail_time_match();
    filter.insert("receiver", format!("player_{governor_id}"));

    store
        .rss_collection()
        .clone_with_type::<RssMailDocument>()
        .find(filter)
        .projection(doc! {
            "_id": 0,
            "time": 1,
            "body.content.ResType": 1,
            "body.content.ResValue": 1,
            "body.content.talentAdd": 1,
            "body.content.ResCollectCrystal": 1,
        })
        .await
        .map_err(|error| ApiError::internal(error.to_string()))
}

#[cfg(test)]
mod tests {
    use futures::TryStreamExt;
    use mongodb::{
        Client,
        bson::{Document, oid::ObjectId},
    };

    use super::*;
    use crate::routes::governor::resources::aggregate::aggregate_resources;

    #[tokio::test]
    #[ignore = "requires a local MongoDB server in MONGODB_TEST_URI"]
    async fn raw_gathering_projection_scopes_reports_by_receiver_and_mail_time() {
        let uri = std::env::var("MONGODB_TEST_URI").expect("set MONGODB_TEST_URI");
        let client = Client::with_uri_str(uri).await.expect("connect");
        let db = client.database(&format!("gathering_test_{}", ObjectId::new()));
        let store = ReportsStore::new(db.clone());
        let range = GovernorDateRange {
            start_millis: 1_772_064_000_000,
            end_millis: 1_772_150_400_000,
            start: "2026-02-26".into(),
            end: "2026-02-26".into(),
        };
        let mut mail: Document = serde_json::from_str(include_str!(
            "../../../../../../../samples/Rss/Persistent.Mail.113164877177212776431.json"
        ))
        .unwrap();
        mail.get_document_mut("body")
            .unwrap()
            .get_document_mut("content")
            .unwrap()
            .insert("ResCollectCrystal", 19.9);
        let mut other = mail.clone();
        other.insert("receiver", "player_42");
        let mut end = mail.clone();
        end.insert("time", range.end_millis * 1000);
        db.collection::<Document>("v2_mail_Rss").insert_many([mail, other, end]).await.unwrap();

        let mails = stream_resources_mails(&store, 71738515, &range)
            .await
            .unwrap()
            .try_collect::<Vec<_>>()
            .await
            .unwrap();
        db.drop().await.unwrap();

        assert_eq!(mails.len(), 1);
        let result = aggregate_resources(futures::stream::iter(mails.into_iter().map(Ok)), &range)
            .await
            .unwrap();
        assert_eq!(result.total_reports, 1);
        assert_eq!(result.crystals_gain.total, 19);
        assert_eq!(result.daily[0].date, "2026-02-26");
        let resource = &result.resources[0];
        assert_eq!(
            (resource.type_id, resource.gain, resource.bonus, resource.total),
            (1, 3872, 232, 4104)
        );
    }
}
