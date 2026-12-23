#![forbid(unsafe_code)]

#[cfg(all(target_os = "linux", target_env = "musl"))]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::{
    future::IntoFuture,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use mongodb::options::ClientOptions;
use rokbattles_api::{
    build_router_with_uploads,
    config::Config,
    db::{
        DeveloperAppsStore, GameLocalizationStore, GameQueryStore, MongoAuthStore,
        ProgramApplicationsStore, ReportsStore, TerritoryPlannerV2Store,
    },
    oidc::{Oidc, OidcConfig},
    state::{AppState, DiscordOAuthConfig},
    turnstile::Turnstile,
    uploads,
};
use tracing::{debug, error, info};

mod mongo_diagnostics;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let result = runtime.block_on(run());
    // Detached uploads may still be finishing after a client disconnect.
    runtime.shutdown_timeout(Duration::from_secs(10));
    result
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let started = Instant::now();
    let dotenv_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".env");
    // Environment variables can be supplied without a local .env file.
    let _dotenv_result = dotenvy::from_path(&dotenv_path);

    let config = Config::from_env()?;
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| format!("{}=info,axum=info", env!("CARGO_CRATE_NAME")).into()),
        )
        .init();

    let mut client_options =
        startup_stage("mongo_client_options", ClientOptions::parse(&config.mongo_uri)).await?;
    let database_name = client_options.default_database.clone().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "MONGODB_URI must include a default database",
        )
    })?;

    mongo_diagnostics::configure(&mut client_options);
    let client = mongodb::Client::with_options(client_options)?;
    let database = client.database(&database_name);
    let reports_store = ReportsStore::new(database.clone());
    startup_stage("reports_indexes", reports_store.ensure_indexes()).await?;
    if config.kdmt_token.is_some() {
        startup_stage("kdmt_indexes", reports_store.ensure_kdmt_indexes()).await?;
    }

    let game_localizations = GameLocalizationStore::new(database.clone());
    startup_stage("game_localization_indexes", game_localizations.ensure_indexes()).await?;

    let game_query = GameQueryStore::new(database.clone());
    startup_stage("game_query_indexes", game_query.ensure_indexes()).await?;

    let territory_planner_v2 = TerritoryPlannerV2Store::new(database.clone());
    startup_stage("territory_planner_indexes", territory_planner_v2.ensure_indexes()).await?;

    let developer_apps = DeveloperAppsStore::new(database.clone());
    startup_stage("developer_apps_indexes", developer_apps.ensure_indexes()).await?;

    let program_applications = ProgramApplicationsStore::new(database.clone());
    startup_stage("program_application_indexes", program_applications.ensure_indexes()).await?;

    let turnstile = Turnstile::new(config.turnstile_secret_key, config.turnstile_hostnames);

    let rate_limit_mode = config.rate_limit_mode;
    let oidc = match OidcConfig::from_env()? {
        Some(config) => Some(
            startup_stage("oidc_init", Oidc::new(config, database.clone(), rate_limit_mode))
                .await?,
        ),
        None => None,
    };

    let auth_store = Arc::new(MongoAuthStore::new(database));
    startup_stage("auth_indexes", auth_store.ensure_indexes()).await?;

    let discord_oauth = DiscordOAuthConfig {
        client_id: config.discord_client_id.clone(),
        client_secret: config.discord_client_secret.clone(),
        redirect_uri: config.discord_redirect_uri.clone(),
    };
    let state = AppState::new(
        auth_store,
        game_query,
        game_localizations,
        reports_store,
        territory_planner_v2,
        discord_oauth,
        config.pk_token,
    )
    .with_kdmt_token(config.kdmt_token)
    .with_developer_apps(developer_apps)
    .with_program_applications(program_applications, turnstile);
    let state = match oidc {
        Some(oidc) => state.with_oidc(oidc),
        None => state,
    };
    let uploads = uploads::from_env(rate_limit_mode).await?;
    let app = build_router_with_uploads(Arc::new(state), rate_limit_mode, uploads);

    let listener =
        startup_stage("listener_bind", tokio::net::TcpListener::bind(&config.bind_addr)).await?;
    info!(
        bind_addr = %config.bind_addr,
        duration_ms = elapsed_ms(started),
        "rokbattles-api ready"
    );
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let server = axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _result = stopped.await;
        })
        .into_future();
    tokio::pin!(server);
    tokio::select! {
        result = &mut server => result?,
        result = shutdown_signal() => {
            result?;
            info!("draining API requests");
            let _result = stop.send(());
            tokio::time::timeout(Duration::from_secs(95), server).await??;
        }
    }

    Ok(())
}

async fn shutdown_signal() -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut terminate = signal(SignalKind::terminate())?;
        tokio::select! {
            result = tokio::signal::ctrl_c() => result,
            _signal = terminate.recv() => Ok(()),
        }
    }
    #[cfg(not(unix))]
    tokio::signal::ctrl_c().await
}

/// Identify slow or failed startup steps without serializing their data or errors.
async fn startup_stage<T, E>(
    stage: &'static str,
    operation: impl IntoFuture<Output = Result<T, E>>,
) -> Result<T, String> {
    debug!(stage, "API startup stage started");
    let started = Instant::now();
    let result = operation.await;
    let duration_ms = elapsed_ms(started);

    match result {
        Ok(value) => {
            debug!(stage, duration_ms, "API startup stage completed");
            Ok(value)
        }
        Err(_error) => {
            error!(stage, duration_ms, "API startup stage failed");
            // Rust prints main's error with Debug. Driver errors can contain
            // connection details or duplicate key values from an index build.
            Err(format!("API startup failed during {stage}"))
        }
    }
}

fn elapsed_ms(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1_000.0
}

#[cfg(test)]
mod tests {
    use std::{
        future::ready,
        io::{self, Write},
        sync::Mutex,
    };

    use tracing::instrument::WithSubscriber;

    use super::*;

    #[derive(Clone, Default)]
    struct LogBuffer(Arc<Mutex<Vec<u8>>>);

    impl Write for LogBuffer {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().map_err(|_error| io::Error::other("log lock poisoned"))?.write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn mongo_checkout_diagnostics_are_opt_in_and_log_only_safe_fields() {
        use mongodb::event::{
            EventHandler,
            cmap::{CmapEvent, ConnectionCheckedOutEvent},
        };
        use tracing_subscriber::EnvFilter;

        let mut options = ClientOptions::default();
        let default = tracing_subscriber::fmt()
            .with_env_filter(EnvFilter::new("rokbattles_api=info,axum=info"))
            .finish();
        tracing::subscriber::with_default(default, || mongo_diagnostics::configure(&mut options));
        assert!(options.cmap_event_handler.is_none());

        let buffer = LogBuffer::default();
        let writer = buffer.clone();
        let diagnostic = tracing_subscriber::fmt()
            .with_env_filter(EnvFilter::new("rokbattles_api::mongo_checkout=debug"))
            .without_time()
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        tracing::subscriber::with_default(diagnostic, || {
            mongo_diagnostics::configure(&mut options);

            let Some(EventHandler::Callback(callback)) = &options.cmap_event_handler else {
                panic!("Mongo checkout callback should be enabled");
            };
            let fixture: ConnectionCheckedOutEvent =
                serde_json::from_value(serde_json::json!({ "connectionId": 314159 }))
                    .expect("checkout event fixture");
            assert_eq!(fixture.connection_id, 314159);
            callback(CmapEvent::ConnectionCheckedOut(fixture));
            let failure =
                serde_json::from_value(serde_json::json!({ "reason": "connectionError" }))
                    .expect("checkout failure fixture");
            callback(CmapEvent::ConnectionCheckoutFailed(failure));
        });

        let output = buffer.0.lock().expect("log buffer");
        let logs = std::str::from_utf8(&output).expect("UTF-8 logs");
        assert!(logs.contains("duration_ms=") && logs.contains("success"), "{logs}");
        assert!(logs.contains("failure") && !logs.contains("connectionError"), "{logs}");
        assert!(!logs.contains("314159") && !logs.contains("address"), "{logs}");
    }

    #[tokio::test]
    async fn startup_stage_redacts_both_logs_and_the_returned_error() {
        let buffer = LogBuffer::default();
        let writer = buffer.clone();
        let subscriber = tracing_subscriber::fmt()
            .without_time()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(move || writer.clone())
            .finish();

        let result = async {
            let value =
                startup_stage("successful_fixture", ready(Ok::<_, &str>("private-value"))).await?;
            assert_eq!(value, "private-value");
            startup_stage("failed_fixture", ready(Err::<(), _>("private-error"))).await?;
            startup_stage("unreached_fixture", ready(Ok::<_, &str>(()))).await
        }
        .with_subscriber(subscriber)
        .await;
        assert_eq!(result, Err("API startup failed during failed_fixture".to_string()));

        let output = buffer.0.lock().expect("log buffer");
        let logs = std::str::from_utf8(&output).expect("UTF-8 logs");
        assert!(logs.contains("DEBUG") && logs.contains("stage completed"), "{logs}");
        assert!(logs.contains("ERROR") && logs.contains("stage failed"), "{logs}");
        assert!(logs.contains("successful_fixture") && logs.contains("failed_fixture"), "{logs}");
        assert!(logs.contains("duration_ms="), "{logs}");
        assert!(!logs.contains("unreached_fixture") && !logs.contains("private-"), "{logs}");
    }
}
