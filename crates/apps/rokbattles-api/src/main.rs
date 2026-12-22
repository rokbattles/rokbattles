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
    build_router,
    config::Config,
    db::{
        DeveloperAppsStore, GameLocalizationStore, GameQueryStore, MongoAuthStore,
        ProgramApplicationsStore, ReportsStore, TerritoryPlannerV2Store,
    },
    oidc::{Oidc, OidcConfig},
    state::{AppState, DiscordOAuthConfig},
    turnstile::Turnstile,
};
use tokio::{net::TcpListener, sync::oneshot};
use tracing::{debug, error, info, warn};

// Leave headroom within Docker's default 10 second Linux stop timeout.
const DRAIN_TIMEOUT: Duration = Duration::from_secs(8);

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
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

    run(started, initialize(config), shutdown_signal()?, DRAIN_TIMEOUT).await
}

type StartupResult = Result<(TcpListener, axum::Router), Box<dyn std::error::Error>>;

async fn run(
    started: Instant,
    startup: impl Future<Output = StartupResult>,
    shutdown: impl Future<Output = std::io::Result<()>>,
    drain_timeout: Duration,
) -> Result<(), Box<dyn std::error::Error>> {
    tokio::pin!(shutdown);
    let (listener, app) = tokio::select! {
        biased;
        result = &mut shutdown => {
            result?;
            info!("API shutdown during startup");
            return Ok(());
        }
        result = startup => result?,
    };
    info!(
        bind_addr = %listener.local_addr()?,
        duration_ms = elapsed_ms(started),
        "rokbattles-api ready"
    );

    let (stop, stopped) = oneshot::channel();
    let server = axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            let _received = stopped.await;
        })
        .into_future();
    tokio::pin!(server);
    tokio::select! {
        result = &mut server => return Ok(result?),
        result = shutdown => result?,
    }
    info!("API shutdown requested, draining requests");
    let _sent = stop.send(());
    match tokio::time::timeout(drain_timeout, server).await {
        Ok(result) => {
            result?;
            info!("API shutdown complete");
        }
        Err(_) => warn!("API shutdown deadline reached, dropping remaining requests"),
    }
    Ok(())
}

#[cfg(unix)]
fn shutdown_signal() -> std::io::Result<impl Future<Output = std::io::Result<()>>> {
    use tokio::signal::unix::{SignalKind, signal};

    let mut term = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    Ok(async move {
        tokio::select! {
            _ = term.recv() => {},
            _ = interrupt.recv() => {},
        }
        Ok(())
    })
}

#[cfg(not(unix))]
fn shutdown_signal() -> std::io::Result<impl Future<Output = std::io::Result<()>>> {
    Ok(tokio::signal::ctrl_c())
}

async fn initialize(config: Config) -> StartupResult {
    let client_options =
        startup_stage("mongo_client_options", ClientOptions::parse(&config.mongo_uri)).await?;
    let database_name = client_options.default_database.clone().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "MONGODB_URI must include a default database",
        )
    })?;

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
    let app = build_router(Arc::new(state), config.rate_limit_mode);

    let listener =
        startup_stage("listener_bind", tokio::net::TcpListener::bind(&config.bind_addr)).await?;
    Ok((listener, app))
}

/// Identify slow or failed startup steps without serializing their data or errors.
async fn startup_stage<T, E>(
    stage: &'static str,
    operation: impl IntoFuture<Output = Result<T, E>>,
) -> Result<T, E> {
    debug!(stage, "API startup stage started");
    let started = Instant::now();
    let result = operation.await;
    let duration_ms = elapsed_ms(started);

    if result.is_ok() {
        debug!(stage, duration_ms, "API startup stage completed");
    } else {
        error!(stage, duration_ms, "API startup stage failed");
    }

    result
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

    #[tokio::test]
    async fn shutdown_cancels_pending_startup() {
        run(Instant::now(), std::future::pending(), ready(Ok(())), DRAIN_TIMEOUT)
            .await
            .expect("shutdown during startup");
    }

    #[tokio::test]
    async fn shutdown_drains_an_active_request_and_closes_the_listener() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("local address");
        let active = Arc::new(tokio::sync::Notify::new());
        let release = Arc::new(tokio::sync::Notify::new());
        let handler = {
            let active = active.clone();
            let release = release.clone();
            move || async move {
                active.notify_one();
                release.notified().await;
                "complete"
            }
        };
        let app = axum::Router::new().route("/", axum::routing::get(handler));
        let shutdown = async {
            active.notified().await;
            Ok(())
        };
        let server = run(Instant::now(), ready(Ok((listener, app))), shutdown, DRAIN_TIMEOUT);
        let client = async {
            let response = reqwest::Client::builder()
                .no_proxy()
                .build()
                .expect("client")
                .get(format!("http://{addr}/"))
                .send()
                .await
                .expect("response");
            assert_eq!(response.text().await.expect("body"), "complete");
        };
        let unblock = async {
            while tokio::net::TcpStream::connect(addr).await.is_ok() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            release.notify_one();
        };
        tokio::time::timeout(Duration::from_secs(15), async {
            let (result, (), ()) = tokio::join!(server, client, unblock);
            result.expect("drain");
        })
        .await
        .expect("server stopped");
    }

    #[tokio::test]
    async fn deadline_ends_the_wait_for_a_stalled_handler() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("local address");
        let active = Arc::new(tokio::sync::Notify::new());
        let started = active.clone();
        let app = axum::Router::new().route(
            "/",
            axum::routing::get(move || async move {
                started.notify_one();
                std::future::pending::<()>().await
            }),
        );
        let shutdown = async {
            active.notified().await;
            Ok(())
        };
        let server = run(Instant::now(), ready(Ok((listener, app))), shutdown, Duration::ZERO);
        let client = reqwest::Client::builder()
            .no_proxy()
            .build()
            .expect("client")
            .get(format!("http://{addr}/"))
            .send();
        tokio::time::timeout(Duration::from_secs(5), async {
            let result = tokio::select! {
                result = server => Some(result),
                _ = client => None,
            };
            result.expect("handler should stay pending").expect("shutdown");
        })
        .await
        .expect("drain deadline");
    }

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

    #[tokio::test]
    async fn startup_stage_preserves_results_and_logs_only_safe_metadata() {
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
        assert_eq!(result, Err("private-error"));

        let output = buffer.0.lock().expect("log buffer");
        let logs = std::str::from_utf8(&output).expect("UTF-8 logs");
        assert!(logs.contains("DEBUG") && logs.contains("stage completed"), "{logs}");
        assert!(logs.contains("ERROR") && logs.contains("stage failed"), "{logs}");
        assert!(logs.contains("successful_fixture") && logs.contains("failed_fixture"), "{logs}");
        assert!(logs.contains("duration_ms="), "{logs}");
        assert!(!logs.contains("unreached_fixture") && !logs.contains("private-"), "{logs}");
    }
}
