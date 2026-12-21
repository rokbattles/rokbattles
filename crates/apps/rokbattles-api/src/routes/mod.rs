use std::sync::Arc;

use axum::{
    Router,
    routing::{get, post},
};

use crate::{rate_limit::RateLimitMode, state::AppState};

mod admin;
pub(crate) mod auth;
mod combat_lab;
pub(crate) mod developer_apps;
mod game;
mod governor;
mod health;
mod kdmt;
mod loot_explorer;
mod me;
mod overlays;
mod pk;
mod program_applications;
mod reports;
pub(crate) mod territory_planner_v2;

/// Builds the API routes with authentication rate limiting.
pub fn router(rate_limit_mode: RateLimitMode) -> Router<Arc<AppState>> {
    Router::new()
        .route("/health", get(health::get))
        .route("/.well-known/openid-configuration", get(crate::oidc::discovery))
        .nest("/v1", v1_router(rate_limit_mode))
        .nest("/v2", v2_router())
}

fn v2_router() -> Router<Arc<AppState>> {
    Router::new()
        .nest("/global/territory-planner", territory_planner_v2::router())
        .route("/global/combat-lab", get(combat_lab::get_pairing))
        .route("/global/combat-lab/rankings", get(combat_lab::get_rankings))
        .route("/global/combat-lab/presoc", get(combat_lab::get_pairing_presoc))
        .route("/global/combat-lab/rankings/presoc", get(combat_lab::get_rankings_presoc))
}

fn v1_router(rate_limit_mode: RateLimitMode) -> Router<Arc<AppState>> {
    Router::new()
        .nest("/game", game::router())
        .nest("/governor", governor::router(rate_limit_mode))
        .nest("/auth", auth::router(rate_limit_mode).merge(crate::oidc::router(rate_limit_mode)))
        .nest("/admin", admin::router())
        .nest("/me", me::router(rate_limit_mode))
        .merge(developer_apps::router(rate_limit_mode))
        .route("/program-applications", program_applications::routes(rate_limit_mode))
        .nest("/kdmt", kdmt::router())
        .route("/overlay/{overlay}", get(overlays::battles))
        .route("/overlay/{overlay}/settings", get(overlays::token_settings))
        .route(
            "/governor/{governor_id}/overlay",
            get(overlays::settings).put(overlays::save).delete(overlays::revoke),
        )
        .route("/governor/{governor_id}/overlay/rotate", post(overlays::rotate))
        .route("/pk/battle-reports", post(pk::battle_reports))
        .route("/global/loot-explorer/barbarians", get(loot_explorer::get_barbarians))
        .route("/global/loot-explorer/barbarian-forts", get(loot_explorer::get_barbarian_forts))
        .route("/global/loot-explorer/baulurs", get(loot_explorer::get_baulurs))
        .route("/global/loot-explorer/karuak-ceremony", get(loot_explorer::get_karuak_ceremony))
        .route("/global/loot-explorer/strange-incidents", get(loot_explorer::get_strange_incidents))
        .route("/global/loot-explorer/lohars-trial", get(loot_explorer::get_lohar_trial))
        .route("/global/loot-explorer/kahars-treasure", get(loot_explorer::get_kahar_treasure))
        .route("/report/battle/{id}", get(reports::battle::get_by_id))
        .route("/report/duelbattle2/{id}", get(reports::duelbattle2::get_by_id))
        .route("/reports/battle", get(reports::battle::get))
        .route("/reports/duelbattle2", get(reports::duelbattle2::get))
}
