//! Report list and detail endpoints grouped by type.

use std::{sync::Arc, time::Duration};

use axum::{
    Router, middleware,
    routing::{MethodRouter, get},
};

use crate::{
    rate_limit::{self, RateLimitMode, RateLimiter},
    state::AppState,
};

#[cfg(test)]
mod rate_limit_tests;

const LIST_BURST: u32 = 3;
// Round the refill interval up so the sustained rate does not exceed 3/s.
const LIST_REFILL: Duration = Duration::from_nanos(333_333_334);
const DETAIL_BURST: u32 = 5;
const DETAIL_REFILL: Duration = Duration::from_millis(200);

pub fn router(mode: RateLimitMode) -> Router<Arc<AppState>> {
    limited_routes(
        mode,
        get(battle::get),
        get(duelbattle2::get),
        get(battle::get_by_id),
        get(duelbattle2::get_by_id),
    )
}

fn limited_routes<S: Clone + Send + Sync + 'static>(
    mode: RateLimitMode,
    battle_list: MethodRouter<S>,
    duel_list: MethodRouter<S>,
    battle_detail: MethodRouter<S>,
    duel_detail: MethodRouter<S>,
) -> Router<S> {
    let lists = Arc::new(RateLimiter::new(mode, LIST_BURST, LIST_REFILL));
    let details = Arc::new(RateLimiter::new(mode, DETAIL_BURST, DETAIL_REFILL));

    Router::new()
        .route("/reports/battle", battle_list)
        .route("/reports/duelbattle2", duel_list)
        .route_layer(middleware::from_fn_with_state(lists, rate_limit::enforce))
        .merge(
            Router::new()
                .route("/report/battle/{id}", battle_detail)
                .route("/report/duelbattle2/{id}", duel_detail)
                .route_layer(middleware::from_fn_with_state(details, rate_limit::enforce)),
        )
}

pub mod battle;
pub(crate) mod common;
pub mod duelbattle2;

const PAGE_SIZE: usize = 25;
const FETCH_LIMIT: i64 = PAGE_SIZE as i64 + 1;
