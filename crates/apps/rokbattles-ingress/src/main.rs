//! Accepts direct and relay mail uploads, storing each mail ID at most once.
//!
//! [`routes`] handles HTTP requests, [`mail`] stores or skips uploads, and
//! [`storage`] builds documents and accesses MongoDB.

#![forbid(unsafe_code)]

#[cfg(all(target_os = "linux", target_env = "musl"))]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod config;
mod error;
mod mail;
mod routes;
mod state;
mod storage;

use std::{io, net::SocketAddr, path::PathBuf, sync::Arc, time::Duration};

use mongodb::options::ClientOptions;
use rokbattles_mail_reconstructor::MailReconstructor;
use tokio::sync::oneshot;
use tracing::info;

use crate::{config::Config, error::DatabaseFailure, state::AppState, storage::Storage};

const DRAIN_TIMEOUT: Duration = Duration::from_secs(30);

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dotenv_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".env");
    // Environment variables can be supplied without a local .env file.
    let _dotenv_result = dotenvy::from_path(&dotenv_path);

    let config = Config::from_env()?;
    let mail_reconstructor = Arc::new(MailReconstructor::load("artifacts/artifacts.json")?);

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| format!("{}=info,axum=info", env!("CARGO_CRATE_NAME")).into()),
        )
        .init();

    let client_options = ClientOptions::parse(&config.mongo_uri)
        .await
        .map_err(|error| DatabaseFailure::new("URI parsing", error))?;
    let db_name = client_options.default_database.clone().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "MongoDB URI must include a default database",
        )
    })?;
    let client = mongodb::Client::with_options(client_options)
        .map_err(|error| DatabaseFailure::new("client initialization", error))?;
    let db = client.database(&db_name);

    let storage = Storage::new(db);
    storage
        .ensure_indexes()
        .await
        .map_err(|error| DatabaseFailure::new("mail index setup", error))?;

    let state = Arc::new(AppState { config, storage, mail_reconstructor });

    let app = routes::router(state);

    let listener = tokio::net::TcpListener::bind("0.0.0.0:8000").await?;
    let shutdown = shutdown_signal()?;
    info!("listening on {}", listener.local_addr()?);

    let (stop, stopped) = oneshot::channel();
    let server = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(async move {
            let _shutdown = stopped.await;
        })
        .into_future();
    tokio::pin!(server);
    let signal = tokio::select! {
        result = &mut server => return Ok(result?),
        signal = shutdown => signal?,
    };

    info!(signal, "stopping listener and draining uploads");
    let _sent = stop.send(());
    // A client can stop sending a multipart body without closing its connection.
    tokio::time::timeout(DRAIN_TIMEOUT, server)
        .await
        .map_err(|_elapsed| io::Error::new(io::ErrorKind::TimedOut, "ingress drain timed out"))??;
    info!("ingress shutdown complete");
    Ok(())
}

#[cfg(unix)]
fn shutdown_signal() -> io::Result<impl Future<Output = io::Result<&'static str>>> {
    use tokio::signal::unix::{SignalKind, signal};

    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    Ok(async move {
        tokio::select! {
            _ = terminate.recv() => Ok("SIGTERM"),
            _ = interrupt.recv() => Ok("SIGINT"),
        }
    })
}

#[cfg(not(unix))]
fn shutdown_signal() -> io::Result<impl Future<Output = io::Result<&'static str>>> {
    Ok(async {
        tokio::signal::ctrl_c().await?;
        Ok("Ctrl-C")
    })
}
