//! Shared account routes. Only routes marked with a scope accept developer tokens.

use std::{sync::Arc, time::Duration};

use axum::{
    Extension, Json, Router,
    extract::{FromRequestParts, State},
    http::{header, request::Parts},
    middleware,
    response::{IntoResponse, Response},
    routing::get,
};
use mongodb::bson::{Document, oid::ObjectId};
use reqwest::Url;

use super::{
    governor::{bind, loot, resources},
    overlays::mine as overlay,
    reports::{battle, duelbattle2},
};
use crate::{
    auth::{AuthenticatedSession, Role},
    error::ApiError,
    oidc::{self, AppAccess, Scope},
    rate_limit::{self, RateLimitMode, RateLimiter},
    state::AppState,
};

pub(super) fn router(mode: RateLimitMode) -> Router<Arc<AppState>> {
    let reads = Router::new()
        .route("/profile", get(profile).post(profile))
        .route_layer(Extension(Scope::OpenId))
        .merge(
            Router::new()
                .route("/governor-binds", get(list_binds))
                .route_layer(Extension(Scope::GovernorBindsRead)),
        )
        .merge(
            Router::new()
                .route("/governors/{governor_id}/reports/battle", get(battle::get_mine))
                .route(
                    "/governors/{governor_id}/reports/battle/{report_id}",
                    get(battle::get_my_report),
                )
                .route("/governors/{governor_id}/reports/duelbattle2", get(duelbattle2::get_mine))
                .route(
                    "/governors/{governor_id}/reports/duelbattle2/{duel_id}",
                    get(duelbattle2::get_my_duel),
                )
                .route("/governors/{governor_id}/loot/barbarians", get(loot::get_barbarians))
                .route(
                    "/governors/{governor_id}/loot/barbarian-forts",
                    get(loot::get_barbarian_forts),
                )
                .route("/governors/{governor_id}/loot/baulurs", get(loot::get_baulurs))
                .route("/governors/{governor_id}/loot/lohars-trial", get(loot::get_lohars_trial))
                .route(
                    "/governors/{governor_id}/loot/karuak-ceremony",
                    get(loot::get_karuak_ceremony),
                )
                .route(
                    "/governors/{governor_id}/loot/kahars-treasure",
                    get(loot::get_kahars_treasure),
                )
                .route("/governors/{governor_id}/resources", get(resources::get))
                .route("/governors/{governor_id}/resources/carriage", get(resources::carriage::get))
                .route_layer(Extension(Scope::GovernorDataRead)),
        )
        .merge(
            Router::new()
                .route("/governors/{governor_id}/overlay", get(overlay::settings))
                .route("/governors/{governor_id}/overlay/battles", get(overlay::battles))
                .route("/governors/{governor_id}/overlay/pairings", get(overlay::pairings))
                .route_layer(Extension(Scope::GovernorOverlayRead)),
        );

    let writes = Router::new()
        .route(
            "/governor-binds/{governor_id}",
            axum::routing::post(bind::post).delete(bind::delete),
        )
        .route("/governor-binds/{governor_id}/default", axum::routing::patch(bind::patch_default))
        .route("/governor-binds/bulk-unbind", axum::routing::post(bind::bulk_unbind))
        .route("/governor-binds/share", axum::routing::post(bind::share_selection))
        .route(
            "/governor-binds/{governor_id}/shares/{discord_id}",
            axum::routing::delete(bind::revoke_share),
        )
        .route(
            "/governor-binds/{governor_id}/suggestions/bind",
            axum::routing::post(bind::bind_suggestions),
        )
        .route_layer(Extension(Scope::GovernorBindsWrite))
        .route_layer(middleware::from_fn_with_state(
            Arc::new(RateLimiter::new(mode, 10, Duration::from_secs(4))),
            rate_limit::enforce,
        ));

    reads
        .merge(writes)
        .route("/governor-binds/{governor_id}/suggestions", get(bind::suggestions))
        .layer(middleware::from_fn(oidc::private_response))
}

/// The account making a request. Legacy routes use the browser session branch.
pub(crate) enum AccountAccess {
    Session(AuthenticatedSession),
    App(AppAccess),
}

impl AccountAccess {
    pub(crate) fn account_id(&self) -> &str {
        match self {
            Self::Session(session) => &session.user.discord_id,
            Self::App(access) => &access.account_id,
        }
    }

    pub(crate) fn require_session(&self) -> Result<(), ApiError> {
        match self {
            Self::Session(_) => Ok(()),
            Self::App(_) => {
                Err(ApiError::Forbidden("This action requires a user session".to_owned()))
            }
        }
    }

    fn authorized_shares(&self) -> Option<&[ObjectId]> {
        match self {
            Self::Session(_) => None,
            Self::App(access) => Some(&access.shared_governor_memberships),
        }
    }

    pub(crate) async fn governor_claim(
        &self,
        state: &AppState,
        governor_id: i64,
    ) -> Result<Document, ApiError> {
        bind::find_accessible_claim(
            &state.reports_store,
            self.account_id(),
            governor_id,
            self.authorized_shares(),
        )
        .await
    }

    pub(crate) async fn ensure_governor(
        &self,
        state: &AppState,
        governor_id: i64,
    ) -> Result<(), ApiError> {
        self.governor_claim(state, governor_id).await.map(|_| ())
    }

    pub(crate) async fn has_role(&self, state: &AppState, role: Role) -> Result<bool, ApiError> {
        match self {
            Self::Session(session) => Ok(session.has_role(role)),
            Self::App(access) => {
                // Read the current role instead of adding roles to issued tokens.
                let user = state
                    .auth_store
                    .find_user_by_discord_id(&access.account_id)
                    .await
                    .map_err(|error| ApiError::internal(error.to_string()))?
                    .ok_or_else(ApiError::unauthorized)?;
                Ok(user.roles.contains(role))
            }
        }
    }

    pub(crate) async fn ensure_active(&self, state: &AppState) -> Result<(), ApiError> {
        match self {
            Self::Session(session) => session.ensure_active(state.auth_store.as_ref()).await,
            Self::App(access) => access.ensure_active(state).await,
        }
    }
}

impl FromRequestParts<Arc<AppState>> for AccountAccess {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let scope = parts.extensions.get::<Scope>().copied();
        if let Some(scope) = scope
            && parts.headers.contains_key(header::AUTHORIZATION)
        {
            let access = oidc::authorize_access(state, &parts.headers)
                .await
                .map_err(oidc::bearer_rejection)?;
            if !access.scopes.contains(&scope) {
                return Err(oidc::bearer_rejection(ApiError::Forbidden(
                    "insufficient_scope".to_owned(),
                )));
            }
            if let Some(oidc) = &state.oidc {
                let limiter = match scope {
                    Scope::OpenId => Some(&oidc.profile_limiter),
                    Scope::GovernorBindsRead => Some(&oidc.governor_binds_read_limiter),
                    Scope::GovernorDataRead => Some(&oidc.governor_data_read_limiter),
                    Scope::GovernorOverlayRead => Some(&oidc.governor_overlay_read_limiter),
                    Scope::ProfileRead | Scope::GovernorBindsWrite => None,
                };
                if let Some(limiter) = limiter {
                    limiter.check_ip(&parts.headers).map_err(IntoResponse::into_response)?;
                }
            }
            return Ok(Self::App(access));
        }

        let session =
            AuthenticatedSession::from_request_parts(parts, state).await.map_err(|error| {
                if scope.is_some() && matches!(error, ApiError::Unauthorized) {
                    return ([(header::WWW_AUTHENTICATE, "Bearer")], error).into_response();
                }
                error.into_response()
            })?;
        if scope == Some(Scope::GovernorBindsWrite) {
            let origin = match &state.oidc {
                Some(oidc) => oidc.origin().to_owned(),
                None => Url::parse(&state.discord_oauth.redirect_uri)
                    .ok()
                    .map(|url| url.origin().ascii_serialization())
                    .filter(|origin| origin != "null")
                    .ok_or_else(|| ApiError::internal("invalid site origin").into_response())?,
            };
            oidc::same_origin(&parts.headers, &origin).map_err(IntoResponse::into_response)?;
        }
        Ok(Self::Session(session))
    }
}

async fn profile(
    State(state): State<Arc<AppState>>,
    access: AccountAccess,
) -> Result<impl IntoResponse, ApiError> {
    #[derive(serde::Serialize)]
    struct Profile {
        sub: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        discord_id: Option<String>,
    }

    let profile = match access {
        AccountAccess::Session(session) => Profile {
            sub: oidc::account_subject(&state, &session.user.discord_id).await?,
            discord_id: Some(session.user.discord_id),
        },
        AccountAccess::App(access) => Profile {
            sub: access.subject,
            discord_id: access.scopes.contains(&Scope::ProfileRead).then_some(access.account_id),
        },
    };
    Ok(Json(profile))
}

async fn list_binds(
    State(state): State<Arc<AppState>>,
    access: AccountAccess,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(
        bind::load_claimed_governors(
            &state.reports_store,
            access.account_id(),
            access.authorized_shares(),
        )
        .await?,
    ))
}
