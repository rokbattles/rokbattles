use std::collections::hash_map::Entry;

use futures::{TryStream, TryStreamExt};
use mongodb::bson::Bson;
use rokbattles_bson::{bson_to_f64_loose, bson_to_i64_loose};
use rustc_hash::FxHashMap;

use super::{
    store::RssMailDocument,
    types::{
        ResourceDailyResponse, ResourceDailyValueByTypeResponse, ResourceTotalsByTypeResponse,
        ResourceTotalsResponse,
    },
};
use crate::{
    error::ApiError,
    routes::governor::date_range::GovernorDateRange,
    time_utils::{date_key_utc, normalize_bson_timestamp_millis},
};

#[derive(Debug, Clone)]
pub(crate) struct AggregatedResources {
    pub total_reports: i64,
    pub crystals_gain: ResourceTotalsResponse,
    pub resources: Vec<ResourceTotalsByTypeResponse>,
    pub daily: Vec<ResourceDailyResponse>,
}

#[derive(Debug, Clone, Copy, Default)]
struct ResourceTotals {
    gain: i64,
    bonus: i64,
    total: i64,
}

impl ResourceTotals {
    fn add(&mut self, value: ResourceTotals) {
        self.gain += value.gain;
        self.bonus += value.bonus;
        self.total += value.total;
    }

    fn add_total_only(&mut self, total: i64) {
        self.gain += total;
        self.total += total;
    }

    fn into_response(self) -> ResourceTotalsResponse {
        ResourceTotalsResponse { gain: self.gain, bonus: self.bonus, total: self.total }
    }

    fn into_type_response(self, type_id: i64) -> ResourceTotalsByTypeResponse {
        ResourceTotalsByTypeResponse {
            type_id,
            gain: self.gain,
            bonus: self.bonus,
            total: self.total,
        }
    }
}

#[derive(Debug, Clone, Default)]
struct DailyBucket {
    date: String,
    reports: i64,
    crystals_gain: i64,
    resources: FxHashMap<i64, i64>,
}

impl DailyBucket {
    fn new(date: String) -> Self {
        Self { date, reports: 0, crystals_gain: 0, resources: FxHashMap::default() }
    }

    fn add_crystals_gain(&mut self, value: i64) {
        self.crystals_gain += value;
    }

    fn add_resource_total(&mut self, type_id: i64, total: i64) {
        *self.resources.entry(type_id).or_default() += total;
    }

    fn into_response(self) -> ResourceDailyResponse {
        let mut resources = self
            .resources
            .into_iter()
            .map(|(type_id, total)| ResourceDailyValueByTypeResponse { type_id, total })
            .collect::<Vec<_>>();
        resources.sort_by_key(|left| left.type_id);

        ResourceDailyResponse {
            date: self.date,
            reports: self.reports,
            crystals_gain: self.crystals_gain,
            resources,
        }
    }
}

/// Aggregate each projected document as its cursor batch arrives, without retaining
/// the complete report history in memory.
pub(super) async fn aggregate_resources<S>(
    mut mails: S,
    range: &GovernorDateRange,
) -> Result<AggregatedResources, ApiError>
where
    S: TryStream<Ok = RssMailDocument, Error = mongodb::error::Error> + Unpin,
{
    let mut total_reports = 0;
    let mut crystals_gain = ResourceTotals::default();
    let mut resources: FxHashMap<i64, ResourceTotals> = FxHashMap::default();
    let mut daily_buckets: FxHashMap<i64, DailyBucket> = FxHashMap::default();

    while let Some(mail) =
        mails.try_next().await.map_err(|error| ApiError::internal(error.to_string()))?
    {
        let Some(event_time_millis) = extract_event_time_millis(mail.time.as_ref()) else {
            continue;
        };

        if event_time_millis < range.start_millis || event_time_millis >= range.end_millis {
            continue;
        }

        let Some(rss) = mail.body.and_then(|body| body.content) else {
            continue;
        };

        // Format a UTC date only when opening a bucket, even for unordered reports.
        let day = match daily_buckets.entry(event_time_millis.div_euclid(86_400_000)) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let Some(date) = date_key_utc(event_time_millis) else {
                    continue;
                };
                entry.insert(DailyBucket::new(date))
            }
        };
        total_reports += 1;
        day.reports += 1;

        if let Some(crystals_total) = extract_floor_non_negative_i64(rss.crystals_gain.as_ref())
            && crystals_total > 0
        {
            crystals_gain.add_total_only(crystals_total);
            day.add_crystals_gain(crystals_total);
        }

        let Some(resource_type) = rss.resource_type.as_ref().and_then(parse_i64_loose) else {
            continue;
        };

        if !is_supported_rss_resource_type(resource_type) {
            continue;
        }

        let Some(split) = split_from_values(rss.value.as_ref(), rss.bonus.as_ref()) else {
            continue;
        };
        if split.total == 0 {
            continue;
        }

        resources.entry(resource_type).or_default().add(split);
        day.add_resource_total(resource_type, split.total);
    }

    let mut resources = resources
        .into_iter()
        .map(|(type_id, totals)| totals.into_type_response(type_id))
        .collect::<Vec<_>>();
    resources.sort_by_key(|left| left.type_id);

    let mut daily = daily_buckets.into_values().map(DailyBucket::into_response).collect::<Vec<_>>();
    daily.sort_by(|left, right| left.date.cmp(&right.date));

    Ok(AggregatedResources {
        total_reports,
        crystals_gain: crystals_gain.into_response(),
        resources,
        daily,
    })
}

fn is_supported_rss_resource_type(resource_type: i64) -> bool {
    matches!(resource_type, 1..=5)
}

fn split_from_values(total: Option<&Bson>, bonus: Option<&Bson>) -> Option<ResourceTotals> {
    let total = extract_floor_non_negative_i64(total)?;
    let raw_bonus = extract_floor_non_negative_i64(bonus).unwrap_or(0);
    let capped_bonus = raw_bonus.min(total);

    Some(ResourceTotals { gain: total.saturating_sub(capped_bonus), bonus: capped_bonus, total })
}

fn extract_floor_non_negative_i64(value: Option<&Bson>) -> Option<i64> {
    let numeric = bson_to_f64_loose(value?)?;
    if numeric.is_sign_negative() {
        return None;
    }

    let floored = numeric.floor();
    if floored < i64::MIN as f64 || floored > i64::MAX as f64 {
        return None;
    }

    Some(floored as i64)
}

fn extract_event_time_millis(mail_time: Option<&Bson>) -> Option<i64> {
    normalize_bson_timestamp_millis(mail_time)
}

fn parse_i64_loose(value: &Bson) -> Option<i64> {
    bson_to_i64_loose(value)
}

#[cfg(test)]
mod tests {
    use mongodb::bson::{doc, from_document};

    use super::*;

    #[test]
    fn split_from_values_floors_total_and_bonus_then_subtracts() {
        let split = split_from_values(Some(&Bson::Double(4104.32)), Some(&Bson::Double(232.0)))
            .expect("split");

        assert_eq!(split.total, 4104);
        assert_eq!(split.bonus, 232);
        assert_eq!(split.gain, 3872);
    }

    #[test]
    fn split_from_values_clamps_bonus_to_total() {
        let split =
            split_from_values(Some(&Bson::Double(2.12)), Some(&Bson::Int64(10))).expect("split");

        assert_eq!(split.total, 2);
        assert_eq!(split.bonus, 2);
        assert_eq!(split.gain, 0);
    }

    #[test]
    fn extract_event_time_supports_seconds_millis_and_micros() {
        assert_eq!(
            extract_event_time_millis(Some(&Bson::Int64(1_739_960_800))),
            Some(1_739_960_800_000)
        );
        assert_eq!(
            extract_event_time_millis(Some(&Bson::Int64(1_739_960_800_000))),
            Some(1_739_960_800_000)
        );
        assert_eq!(
            extract_event_time_millis(Some(&Bson::Int64(1_739_960_800_000_000))),
            Some(1_739_960_800_000)
        );
    }

    #[tokio::test]
    async fn older_gathering_mail_without_crystals_still_counts_the_resource() {
        let mail: RssMailDocument = serde_json::from_str(include_str!(
            "../../../../../../../samples/Rss/Persistent.Mail.118801516499340535.json"
        ))
        .unwrap();
        let range = GovernorDateRange {
            start_millis: 1_649_894_400_000,
            end_millis: 1_649_980_800_000,
            start: "2022-04-14".into(),
            end: "2022-04-14".into(),
        };
        let result = aggregate_resources(futures::stream::iter([Ok(mail)]), &range).await.unwrap();

        assert_eq!(result.total_reports, 1);
        assert_eq!(result.crystals_gain.total, 0);
        assert_eq!(find_daily_total(&result.daily[0], 3), Some(260));
    }

    #[tokio::test]
    async fn aggregate_resources_returns_crystals_field_and_id_resources() {
        let range = GovernorDateRange {
            start_millis: 1_735_689_600_000,
            end_millis: 1_735_862_400_000,
            start: "2025-01-01".to_string(),
            end: "2025-01-02".to_string(),
        };

        let first_day_time_micros = 1_735_689_600_000_000;
        let second_day_time_micros = 1_735_776_000_000_000;

        let mails = vec![
            build_mail(first_day_time_micros, 1, 4104.32, 232.0, 19.9),
            build_mail(first_day_time_micros, 5, 2.12, 0.0, 1.0),
            build_mail(second_day_time_micros, 4, 1850.2, 255.0, 3.0),
            build_mail(second_day_time_micros, 99, 999.0, 50.0, 0.0),
        ];

        let aggregated =
            aggregate_resources(futures::stream::iter(mails.into_iter().map(Ok)), &range)
                .await
                .expect("reports should aggregate");

        assert_eq!(aggregated.total_reports, 4);
        assert_eq!(aggregated.crystals_gain.total, 23);
        assert_eq!(aggregated.crystals_gain.bonus, 0);
        assert_eq!(aggregated.crystals_gain.gain, 23);

        let type_1 = find_resource(&aggregated.resources, 1).expect("resource type 1");
        assert_eq!(type_1.total, 4104);
        assert_eq!(type_1.bonus, 232);
        assert_eq!(type_1.gain, 3872);

        let type_5 = find_resource(&aggregated.resources, 5).expect("resource type 5");
        assert_eq!(type_5.total, 2);
        assert_eq!(type_5.bonus, 0);
        assert_eq!(type_5.gain, 2);

        let type_4 = find_resource(&aggregated.resources, 4).expect("resource type 4");
        assert_eq!(type_4.total, 1850);
        assert_eq!(type_4.bonus, 255);
        assert_eq!(type_4.gain, 1595);

        assert_eq!(aggregated.daily.len(), 2);
        assert_eq!(aggregated.daily[0].date, "2025-01-01");
        assert_eq!(aggregated.daily[0].reports, 2);
        assert_eq!(aggregated.daily[0].crystals_gain, 20);
        assert_eq!(find_daily_total(&aggregated.daily[0], 1), Some(4104));
        assert_eq!(find_daily_total(&aggregated.daily[0], 5), Some(2));

        assert_eq!(aggregated.daily[1].date, "2025-01-02");
        assert_eq!(aggregated.daily[1].reports, 2);
        assert_eq!(aggregated.daily[1].crystals_gain, 3);
        assert_eq!(find_daily_total(&aggregated.daily[1], 4), Some(1850));
    }

    #[tokio::test]
    async fn unordered_reports_share_a_bucket_up_to_the_utc_day_boundary() {
        let start = 1_735_689_600_000_i64;
        let midnight = start + 86_400_000;
        let range = GovernorDateRange {
            start_millis: start,
            end_millis: midnight + 86_400_000,
            start: "2025-01-01".to_string(),
            end: "2025-01-02".to_string(),
        };
        let mails = [midnight, start, midnight + 1, midnight - 1, range.end_millis]
            .map(|time| Ok(build_mail(time, 1, 1.0, 0.0, 0.0)));
        let response =
            aggregate_resources(futures::stream::iter(mails), &range).await.expect("days");
        assert_eq!(response.total_reports, 4);
        assert_eq!(response.daily.len(), 2);
        assert_eq!(response.daily[0].date, range.start);
        assert_eq!(response.daily[1].date, range.end);
        assert!(response.daily.iter().all(|day| day.reports == 2));
    }

    #[tokio::test]
    async fn aggregate_resources_propagates_cursor_errors_without_partial_totals() {
        let range = GovernorDateRange {
            start_millis: 1_735_689_600_000,
            end_millis: 1_735_862_400_000,
            start: "2025-01-01".to_string(),
            end: "2025-01-02".to_string(),
        };
        let mails = futures::stream::iter([
            Ok(build_mail(1_735_689_600_000, 1, 20.0, 0.0, 0.0)),
            Err(mongodb::error::Error::custom("cursor interrupted")),
        ]);

        assert!(matches!(aggregate_resources(mails, &range).await, Err(ApiError::Internal(_))));
    }

    fn find_resource(
        resources: &[ResourceTotalsByTypeResponse],
        type_id: i64,
    ) -> Option<&ResourceTotalsByTypeResponse> {
        resources.iter().find(|entry| entry.type_id == type_id)
    }

    fn find_daily_total(day: &ResourceDailyResponse, type_id: i64) -> Option<i64> {
        day.resources.iter().find(|entry| entry.type_id == type_id).map(|entry| entry.total)
    }

    fn build_mail(
        mail_time: i64,
        rss_type: i64,
        rss_value: f64,
        rss_bonus: f64,
        crystals_gain: f64,
    ) -> RssMailDocument {
        from_document(doc! {
            "time": mail_time,
            "body": { "content": {
                "ResType": rss_type,
                "ResValue": rss_value,
                "talentAdd": rss_bonus,
                "ResCollectCrystal": crystals_gain,
            } },
        })
        .expect("projected gathering mail")
    }
}
