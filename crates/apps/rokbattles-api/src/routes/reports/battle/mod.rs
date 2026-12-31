use std::sync::Arc;

use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
};
use futures::StreamExt;
use mongodb::{
    bson::{Bson, Document, doc},
    options::{FindOneOptions, FindOptions, Hint},
};
use rustc_hash::{FxHashMap, FxHashSet};

use self::{
    detail_mapper::{
        build_battle_detail_filter, build_battle_detail_projection, map_battle_detail_document,
    },
    list_mapper::{build_report_dedupe_key, map_matching_battle_list_document},
    match_builder::build_reports_match,
    query::{ReportsRequest, parse_reports_request},
    types::{ReportByIdResponse, ReportRowWithCursor, ReportsResponse},
};
use super::{FETCH_LIMIT, PAGE_SIZE};
use crate::{
    error::ApiError,
    routes::{
        governor::common::parse_governor_id_param, me::AccountAccess,
        reports::common::pagination::paginate_cursor_rows,
    },
    state::AppState,
    time_utils::build_mail_time_match,
};

mod commander_skins;
mod detail_mapper;
pub(crate) mod list_mapper;
mod map_context;
mod match_builder;
mod query;
mod stratagems;
mod structure_override;
pub(crate) mod types;

// 1 month
const REPORT_DETAIL_CACHE_CONTROL: &str = "public, max-age=2592000";

/// List battle reports with filters and cursor pagination.
pub async fn get(
    State(state): State<Arc<AppState>>,
    Query(params): Query<FxHashMap<String, String>>,
) -> Result<impl IntoResponse, ApiError> {
    let request = parse_reports_request(&params)?;
    Ok(([("Cache-Control", "no-store")], Json(load_reports(&state, request).await?)))
}

pub(crate) async fn get_mine(
    State(state): State<Arc<AppState>>,
    Path(governor_id): Path<String>,
    Query(mut params): Query<FxHashMap<String, String>>,
    access: AccountAccess,
) -> Result<Json<ReportsResponse>, ApiError> {
    let governor_id = parse_governor_id_param(&governor_id)?;
    access.ensure_governor(&state, governor_id).await?;

    params.insert("receiver".to_owned(), governor_id.to_string());
    let request = parse_reports_request(&params)?;
    Ok(Json(load_reports(&state, request).await?))
}

/// Matches the personal battle list within `[start_millis, end_millis)`.
/// `kind` accepts the list's own values, so totals and lists agree on battle types.
pub(crate) fn build_receiver_window_match(
    receiver_id: i64,
    kind: Option<&str>,
    start_millis: i64,
    end_millis: i64,
) -> Result<Document, ApiError> {
    let mut params = FxHashMap::from_iter([("receiver".to_owned(), receiver_id.to_string())]);
    if let Some(kind) = kind {
        params.insert("kind".to_owned(), kind.to_owned());
    }
    let request = parse_reports_request(&params)?;

    Ok(doc! {
        "$and": [
            build_reports_match(&request),
            build_mail_time_match(start_millis, end_millis),
        ]
    })
}

async fn load_reports(
    state: &AppState,
    request: ReportsRequest,
) -> Result<ReportsResponse, ApiError> {
    let final_match = build_reports_match(&request);

    let options = build_battle_list_find_options(&request);

    let mut cursor = state
        .reports_store
        .battle_collection()
        .find(final_match)
        .with_options(options)
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?;

    let mut dedupe_keys = FxHashSet::default();
    let mut rows: Vec<ReportRowWithCursor> = Vec::new();
    while let Some(next) = cursor.next().await {
        let document = next.map_err(|error| ApiError::internal(error.to_string()))?;
        let Some(row) = map_matching_battle_list_document(&document, request.commanders) else {
            continue;
        };
        let dedupe_key = build_report_dedupe_key(&document)
            .unwrap_or_else(|| format!("mail:{}", row.item.mail_id));
        if dedupe_keys.insert(dedupe_key) {
            rows.push(row);
            if rows.len() >= FETCH_LIMIT as usize {
                break;
            }
        }
    }

    let mut paged_rows = paginate_cursor_rows(
        rows,
        dedupe_keys.len(),
        PAGE_SIZE,
        request.before_cursor,
        request.after_cursor,
        |row: &ReportRowWithCursor| row.mail_time,
    );

    map_context::enrich_map_context(&state.reports_store, &mut paged_rows.items).await?;

    Ok(ReportsResponse {
        items: paged_rows.items.into_iter().map(|row| row.item).collect(),
        next_after: paged_rows.next_after,
        previous_before: paged_rows.previous_before,
    })
}

fn build_battle_list_find_options(request: &ReportsRequest) -> FindOptions {
    // Allow some headroom for duplicates on small pages. Cap every batch so
    // getting one more distinct report never requires a full 16 MiB getMore.
    let batch_size = (PAGE_SIZE + PAGE_SIZE / 5).min(60) as u32;
    if let Some((receiver_id, index)) = request.receiver_combat_index() {
        let receiver = format!("player_{receiver_id}");
        let direction = request.sort_direction();

        // The hinted index can scan other receivers unless both key bounds are set.
        let min = doc! {
            "metadata.mail_receiver": &receiver,
            "metadata.mail_time": request.after_cursor.map_or(Bson::MaxKey, Bson::Int64),
        };
        let max = doc! {
            "metadata.mail_receiver": &receiver,
            "metadata.mail_time": request.before_cursor.map_or(Bson::MinKey, Bson::Int64),
        };

        // Sort by both index keys so MongoDB can scan the index in either direction.
        return FindOptions::builder()
            .sort(doc! { "metadata.mail_receiver": direction, "metadata.mail_time": direction })
            .projection(self::list_mapper::build_battle_list_projection())
            .batch_size(batch_size)
            .hint(Hint::Name(index.name().to_owned()))
            .min(min)
            .max(max)
            .build();
    }

    FindOptions::builder()
        .sort(doc! { "metadata.mail_time": request.sort_direction() })
        .projection(self::list_mapper::build_battle_list_projection())
        .batch_size(batch_size)
        .hint(request.feed_index().map(|index| Hint::Name(index.name().to_owned())))
        .build()
}

/// Look up a single battle report by mail ID.
pub async fn get_by_id(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let report_id = parse_report_id(&id)?;
    let response = load_report(&state, report_id, None).await?;
    Ok((StatusCode::OK, [("Cache-Control", REPORT_DETAIL_CACHE_CONTROL)], Json(response)))
}

pub(crate) async fn get_my_report(
    State(state): State<Arc<AppState>>,
    Path((governor_id, report_id)): Path<(String, String)>,
    access: AccountAccess,
) -> Result<Json<ReportByIdResponse>, ApiError> {
    let governor_id = parse_governor_id_param(&governor_id)?;
    access.ensure_governor(&state, governor_id).await?;

    let report_id = parse_report_id(&report_id)?;
    let response = load_report(&state, report_id, Some(governor_id)).await?;
    if response.mail.is_none() {
        return Err(ApiError::not_found("report not found"));
    }
    Ok(Json(response))
}

async fn load_report(
    state: &AppState,
    report_id: String,
    receiver: Option<i64>,
) -> Result<ReportByIdResponse, ApiError> {
    let options = FindOneOptions::builder().projection(build_battle_detail_projection()).build();

    let mut filter = build_battle_detail_filter(&report_id);
    if let Some(receiver) = receiver {
        filter.insert("metadata.mail_receiver", format!("player_{receiver}"));
    }
    let mail = state
        .reports_store
        .battle_collection()
        .find_one(filter)
        .with_options(options)
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?;

    Ok(ReportByIdResponse {
        id: report_id,
        mail: mail.as_ref().and_then(map_battle_detail_document),
    })
}

fn parse_report_id(raw_id: &str) -> Result<String, ApiError> {
    let normalized = raw_id.trim();
    if normalized.is_empty() {
        return Err(ApiError::bad_request("Invalid report id"));
    }

    Ok(normalized.to_string())
}

#[cfg(test)]
mod tests {
    use mongodb::{
        bson::{Bson, doc},
        options::Hint,
    };
    use rustc_hash::FxHashMap;

    use super::{build_battle_list_find_options, parse_report_id};
    use crate::routes::reports::battle::query::parse_reports_request;

    #[test]
    fn sparse_feeds_keep_their_index_when_a_commander_is_selected() {
        for (kind, index) in [
            ("home", "battle_time_home_pvp"),
            ("strife", "metadata.mail_time_-1_sender.supreme_strife.battle_id_1"),
            ("ark", "battle_ark_time_session"),
        ] {
            for slot in ["pc", "sc"] {
                let request = parse_reports_request(&FxHashMap::from_iter([
                    ("type".to_owned(), kind.to_owned()),
                    (slot.to_owned(), "545".to_owned()),
                ]))
                .expect("valid commander filter");
                assert!(
                    matches!(build_battle_list_find_options(&request).hint, Some(Hint::Name(name)) if name == index)
                );
            }
        }
    }

    #[test]
    fn commander_searches_allow_independent_indexes_for_each_march() {
        for slots in [&["pc"][..], &["sc"], &["pc", "sc"]] {
            let params = FxHashMap::from_iter(
                slots
                    .iter()
                    .zip(["103", "539"])
                    .map(|(slot, id)| (slot.to_string(), id.to_owned())),
            );
            let request = parse_reports_request(&params).expect("valid commander filter");
            assert!(build_battle_list_find_options(&request).hint.is_none());
        }
    }

    #[test]
    fn public_feed_uses_the_role_index_for_either_side_and_stacked_filters() {
        for side in ["sender", "opponent", "both"] {
            for (role, index) in
                [("rs", "battle_time_rally_pvp"), ("gs", "battle_time_garrison_pvp")]
            {
                for (cursor, direction) in [("after", -1), ("before", 1)] {
                    let mut params = FxHashMap::from_iter([
                        (role.to_owned(), side.to_owned()),
                        ("pc".to_owned(), "503".to_owned()),
                        ("type".to_owned(), "kvk".to_owned()),
                        ("subtype".to_owned(), "100".to_owned()),
                        (cursor.to_owned(), "123456".to_owned()),
                    ]);
                    let request = parse_reports_request(&params).expect("valid role filter");
                    let options = build_battle_list_find_options(&request);
                    assert!(matches!(options.hint, Some(Hint::Name(name)) if name == index));
                    assert_eq!(options.sort, Some(doc! { "metadata.mail_time": direction }));

                    params.insert("pid".to_owned(), "7".to_owned());
                    let request = parse_reports_request(&params).expect("governor role filter");
                    assert!(build_battle_list_find_options(&request).hint.is_none());
                }
            }
        }
    }

    #[test]
    fn building_index_is_only_used_for_a_specific_garrison_building() {
        for side in ["sender", "opponent", "both"] {
            for building in ["flag", "fortress", "other"] {
                let params = FxHashMap::from_iter([
                    ("gs".to_string(), side.to_string()),
                    ("gb".to_string(), building.to_string()),
                ]);
                let request = parse_reports_request(&params).expect("valid building filter");
                assert!(matches!(
                    build_battle_list_find_options(&request).hint,
                    Some(Hint::Name(name)) if name == "battle_time_building_pvp"
                ));
            }
        }
    }

    #[test]
    fn subtype_indexes_are_scoped_to_their_feed() {
        for (kind, subtype, index) in [
            ("ark", "1", "battle_ark_time_session"),
            ("kvk", "1", "battle_time_kvk_1_pvp"),
            ("kvk", "2", "battle_time_kvk_2_pvp"),
            ("kvk", "3", "battle_time_kvk_3_pvp"),
            ("kvk", "100", "battle_time_pvp"),
        ] {
            let params = FxHashMap::from_iter([
                ("type".to_owned(), kind.to_owned()),
                ("subtype".to_owned(), subtype.to_owned()),
            ]);
            let request = parse_reports_request(&params).expect("valid subtype");
            let options = build_battle_list_find_options(&request);
            assert!(matches!(options.hint, Some(Hint::Name(name)) if name == index));
        }
    }

    #[test]
    fn duplicate_reports_can_extend_the_cursor_in_bounded_batches() {
        for params in [
            FxHashMap::default(),
            FxHashMap::from_iter([
                ("receiver".to_owned(), "7".to_owned()),
                ("kind".to_owned(), "rally".to_owned()),
            ]),
        ] {
            let request = parse_reports_request(&params).expect("valid report filter");
            let options = build_battle_list_find_options(&request);
            assert!(matches!(options.batch_size, Some(1..=60)));
            assert_eq!(options.limit, None);
        }
    }

    #[test]
    fn specialized_list_options_allow_player_index() {
        let request = parse_reports_request(&FxHashMap::from_iter([
            ("type".to_string(), "kvk".to_string()),
            ("pid".to_string(), "123".to_string()),
        ]))
        .expect("valid KVK player filter");

        assert!(build_battle_list_find_options(&request).hint.is_none());
    }

    #[test]
    fn receiver_list_options_allow_receiver_index_with_filters_and_pagination() {
        for (parameter, value) in [
            ("type", "home"),
            ("type", "kvk"),
            ("rs", "sender"),
            ("gs", "sender"),
            ("gs", "opponent"),
        ] {
            for cursor in ["before", "after"] {
                let request = parse_reports_request(&FxHashMap::from_iter([
                    ("receiver".to_string(), "123".to_string()),
                    (parameter.to_string(), value.to_string()),
                    (cursor.to_string(), "456".to_string()),
                ]))
                .expect("valid receiver query");

                let options = build_battle_list_find_options(&request);

                assert!(options.hint.is_none());
                assert!(options.min.is_none());
                assert!(options.max.is_none());
                assert_eq!(
                    options.sort,
                    Some(doc! { "metadata.mail_time": if cursor == "before" { 1 } else { -1 } })
                );
            }
        }
    }

    #[test]
    fn personal_open_field_uses_the_receiver_timeline_in_both_directions() {
        for (cursor, direction) in [("before", 1), ("after", -1)] {
            let params = FxHashMap::from_iter([
                ("receiver".to_owned(), "123".to_owned()),
                ("kind".to_owned(), "open-field".to_owned()),
                ("pc".to_owned(), "103".to_owned()),
                ("sc".to_owned(), "539".to_owned()),
                (cursor.to_owned(), "456".to_owned()),
            ]);
            let request = parse_reports_request(&params).expect("personal open field");
            let options = build_battle_list_find_options(&request);
            assert_eq!(options.hint, Some(Hint::Name("receiver_time_pvp".to_owned())));
            assert_eq!(options.sort, Some(doc! { "metadata.mail_time": direction }));
        }
    }

    #[test]
    fn receiver_combat_tabs_bound_the_partial_index_by_receiver_and_cursor() {
        for (kind, index) in [
            ("rally", "receiver_time_rally_pvp"),
            ("garrison", "receiver_time_rally_or_garrison_pvp"),
            ("swarming", "receiver_time_rally_or_garrison_pvp"),
        ] {
            for (cursor, direction, lower_time, upper_time) in [
                (None, -1, Bson::MaxKey, Bson::MinKey),
                (Some("after"), -1, Bson::Int64(456), Bson::MinKey),
                (Some("before"), 1, Bson::MaxKey, Bson::Int64(456)),
            ] {
                let mut params = FxHashMap::from_iter([
                    ("receiver".to_string(), "123".to_string()),
                    ("kind".to_string(), kind.to_string()),
                ]);
                if let Some(cursor) = cursor {
                    params.insert(cursor.to_string(), "456".to_string());
                }

                let request = parse_reports_request(&params).expect("valid receiver query");
                let options = build_battle_list_find_options(&request);

                assert!(matches!(options.hint, Some(Hint::Name(name)) if name == index));
                assert_eq!(
                    options.sort,
                    Some(
                        doc! { "metadata.mail_receiver": direction, "metadata.mail_time": direction }
                    )
                );
                assert_eq!(
                    options.min,
                    Some(
                        doc! { "metadata.mail_receiver": "player_123", "metadata.mail_time": lower_time }
                    )
                );
                assert_eq!(
                    options.max,
                    Some(
                        doc! { "metadata.mail_receiver": "player_123", "metadata.mail_time": upper_time }
                    )
                );
            }
        }
    }

    #[test]
    fn parses_non_empty_report_id() {
        let parsed = parse_report_id("mail-123").expect("id should parse");
        assert_eq!(parsed, "mail-123");
    }

    #[test]
    fn trims_and_rejects_empty_report_id() {
        assert_eq!(parse_report_id("  mail-123  ").expect("id should parse"), "mail-123");
        parse_report_id("   ").expect_err("input should be rejected");
    }
}
