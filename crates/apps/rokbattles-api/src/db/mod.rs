//! Database helpers used by API routes.

mod auth_store;
mod battle_list_index;
pub mod battle_loot;
mod developer_apps_store;
mod game_localization_store;
mod game_query_store;
mod program_applications_store;
pub mod raw_loot;
mod reports_store;
mod territory_planner_v2_store;

pub use auth_store::{
    AuthRepository, AuthStoreError, DesktopLogin, DesktopOAuthState, DiscordUserUpsert,
    ListedSessionRecord, MongoAuthStore, NewSessionRecord, OAuthStateRecord, SessionPlatform,
    SessionRecord, UserRecord,
};
pub(crate) use battle_list_index::{BattleListIndex, EarlyKvkSeason, home_roles, season_range};
pub use developer_apps_store::DeveloperAppsStore;
pub(crate) use developer_apps_store::{
    DEVELOPER_APPS_COLLECTION, DeveloperApp, DeveloperAppGeneralSettings, DeveloperAppSettings,
    DeveloperAppUpdate,
};
pub use game_localization_store::{
    GameLocalizationStore, GameLocalizationStoreError, GameTranslation,
};
pub use game_query_store::{
    GameQueryColumn, GameQueryRepository, GameQuerySheet, GameQueryStore, GameQueryStoreError,
};
pub use program_applications_store::{
    FormAnswer, PROGRAM_APPLICATIONS_COLLECTION, Program, ProgramApplication,
    ProgramApplicationsStore,
};
pub(crate) use reports_store::ReceiverCombatIndex;
pub use reports_store::{
    ReportsStore, TEST_CLIENT_APP_ID, exclude_test_client_filter, exclude_test_reports_filter,
};
pub use territory_planner_v2_store::{
    TerritoryAsset, TerritoryBuildingRule, TerritoryCollisionRule, TerritoryCostTier,
    TerritoryMapCatalog, TerritoryMapSummary, TerritoryPlanSnapshot, TerritoryPlannerV2Store,
    TerritoryResourceCost, TerritoryRuleset, TerritorySeason, TerritorySite,
    TerritoryStructureRule,
};

pub(crate) fn is_duplicate_key(error: &mongodb::error::Error) -> bool {
    use mongodb::error::{ErrorKind, WriteFailure};

    matches!(&*error.kind, ErrorKind::Write(WriteFailure::WriteError(error)) if error.code == 11000)
}

/// A bounded database error label suitable for logs. MongoDB error messages can
/// contain command data, including identifiers and token material.
pub(crate) fn mongo_error_kind(error: &mongodb::error::Error) -> &'static str {
    use mongodb::error::ErrorKind;

    match &*error.kind {
        ErrorKind::InvalidArgument { .. } => "invalid-argument",
        ErrorKind::Authentication { .. } => "authentication",
        ErrorKind::BsonDeserialization(_) => "bson-deserialization",
        ErrorKind::BsonSerialization(_) => "bson-serialization",
        ErrorKind::InsertMany(_) => "insert-many",
        ErrorKind::BulkWrite(_) => "bulk-write",
        ErrorKind::Command(_) => "command",
        ErrorKind::DnsResolve { .. } => "dns-resolve",
        ErrorKind::GridFs(_) => "grid-fs",
        ErrorKind::Internal { .. } => "internal",
        ErrorKind::Io(_) => "io",
        ErrorKind::ConnectionPoolCleared { .. } => "connection-pool-cleared",
        ErrorKind::InvalidResponse { .. } => "invalid-response",
        ErrorKind::ServerSelection { .. } => "server-selection",
        ErrorKind::SessionsNotSupported => "sessions-not-supported",
        ErrorKind::InvalidTlsConfig { .. } => "invalid-tls-config",
        ErrorKind::Write(_) => "write",
        ErrorKind::Transaction { .. } => "transaction",
        ErrorKind::IncompatibleServer { .. } => "incompatible-server",
        ErrorKind::MissingResumeToken => "missing-resume-token",
        ErrorKind::Custom(_) => "custom",
        ErrorKind::Shutdown => "shutdown",
        _ => "other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mongo_error_labels_never_include_error_payloads() {
        let custom = mongodb::error::Error::custom("private-token".to_owned());
        let io = mongodb::error::Error::from(std::io::Error::other("private-connection"));
        let command = serde_json::from_value::<mongodb::error::CommandError>(serde_json::json!({
            "code": 11000,
            "codeName": "DuplicateKey",
            "errmsg": "private-token",
        }))
        .expect("command error");
        let command = mongodb::error::Error::from(mongodb::error::ErrorKind::Command(command));

        assert_eq!(mongo_error_kind(&command), "command");
        assert_eq!(mongo_error_kind(&custom), "custom");
        assert_eq!(mongo_error_kind(&io), "io");
    }
}
