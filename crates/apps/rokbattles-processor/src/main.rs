#![forbid(unsafe_code)]

//! Background processor for raw mail documents.

#[cfg(all(target_os = "linux", target_env = "musl"))]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

mod config;
mod cpu_pool;
mod error;
mod processing;
mod storage;

use std::{path::PathBuf, process::ExitCode};

use mongodb::{error::ErrorKind, options::ClientOptions};
use tracing::debug;

use crate::{
    config::{Config, ConfigError},
    error::ProcessorError,
    processing::process_loop,
    storage::Storage,
};

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // Returning the original error from main would print its Debug payload.
            eprintln!("processor failed: {}", failure_message(&error));
            ExitCode::FAILURE
        }
    }
}

fn failure_message(error: &ProcessorError) -> String {
    match error {
        ProcessorError::Config(ConfigError::Missing { key }) => {
            format!("missing required environment variable {key}")
        }
        ProcessorError::Config(ConfigError::Invalid { key, .. }) => {
            format!("invalid value for {key}")
        }
        ProcessorError::MissingDatabase => "MONGODB_URI must include a default database".into(),
        ProcessorError::Mongo(error) => match error.kind.as_ref() {
            ErrorKind::InvalidArgument { .. } => {
                "invalid MongoDB options, check MONGODB_URI".into()
            }
            ErrorKind::Authentication { .. } => "MongoDB authentication failed".into(),
            ErrorKind::ServerSelection { .. } | ErrorKind::DnsResolve { .. } | ErrorKind::Io(_) => {
                "could not reach MongoDB".into()
            }
            ErrorKind::Command(command) => {
                format!("MongoDB command failed while ensuring indexes (code {})", command.code)
            }
            _ => "MongoDB initialization failed".into(),
        },
        _ => "processing loop failed".into(),
    }
}

async fn run() -> Result<(), ProcessorError> {
    let dotenv_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".env");
    // Environment variables can be supplied without a local .env file.
    let _dotenv_result = dotenvy::from_path(&dotenv_path);

    let config = Config::from_env()?;
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| format!("{}=info", env!("CARGO_CRATE_NAME")).into()),
        )
        .init();

    let client_options = ClientOptions::parse(&config.mongo_uri).await?;
    let db_name = client_options.default_database.clone().ok_or(ProcessorError::MissingDatabase)?;
    let client = mongodb::Client::with_options(client_options)?;
    let db = client.database(&db_name);

    let storage = Storage::new(db);
    storage.ensure_indexes().await?;
    debug!("MongoDB indexes ready");

    process_loop(storage, config).await
}

#[cfg(test)]
mod tests {
    use mongodb::bson::{doc, from_document};

    use super::*;

    #[test]
    fn missing_uri_names_the_required_setting() {
        let error = ConfigError::Missing { key: "MONGODB_URI" };
        assert_eq!(
            failure_message(&error.into()),
            "missing required environment variable MONGODB_URI"
        );
    }

    #[test]
    fn index_failure_keeps_only_the_command_code() {
        let command = from_document(doc! {
            "code": 86,
            "codeName": "IndexKeySpecsConflict",
            "errmsg": "conflicting index in private_database.private_collection",
        })
        .unwrap();
        let error = ProcessorError::Mongo(ErrorKind::Command(command).into());
        assert_eq!(
            failure_message(&error),
            "MongoDB command failed while ensuring indexes (code 86)"
        );
    }

    #[test]
    fn connection_failure_omits_the_endpoint() {
        let cause =
            std::io::Error::new(std::io::ErrorKind::ConnectionRefused, "private-host:27017");
        let error = ProcessorError::Mongo(cause.into());
        assert_eq!(failure_message(&error), "could not reach MongoDB");
    }

    #[test]
    fn unrecognized_driver_failure_omits_its_payload() {
        let error = ProcessorError::Mongo(mongodb::error::Error::custom("private driver details"));
        assert_eq!(failure_message(&error), "MongoDB initialization failed");
    }
}
