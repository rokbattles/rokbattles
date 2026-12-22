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

use std::{net::SocketAddr, path::PathBuf, sync::Arc};

use mongodb::options::ClientOptions;
use rokbattles_mail_reconstructor::MailReconstructor;
use tracing::info;

use crate::{config::Config, error::DatabaseFailure, state::AppState, storage::Storage};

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
    info!("listening on {}", listener.local_addr()?);

    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await?;

    Ok(())
}
