//! Shared HTTP contract and persistence for direct and relay mail uploads.
#![forbid(unsafe_code)]

mod config;
mod error;
mod mail;
mod routes;
mod state;
mod storage;

use std::{path::Path, sync::Arc, time::Duration};

use axum::Router;
use mongodb::options::ClientOptions;
use rokbattles_mail_reconstructor::MailReconstructor;

use crate::{error::DatabaseFailure, state::AppState, storage::Storage};

pub use config::Config;

/// Initialize a dedicated Mongo pool and require the unique index before serving.
/// The standalone server has no multipart deadline.
pub async fn upload_router(
    config: Config,
    artifact: &Path,
    read_timeout: Option<Duration>,
) -> Result<Router, Box<dyn std::error::Error>> {
    if config.relay_token.is_empty() {
        return Err("missing relay token".into());
    }
    let mail_reconstructor = Arc::new(MailReconstructor::load(artifact)?);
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

    Ok(routes::router(Arc::new(AppState {
        relay_token: config.relay_token,
        storage,
        mail_reconstructor,
        read_timeout,
    })))
}
