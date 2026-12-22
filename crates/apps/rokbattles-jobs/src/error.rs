//! Errors used by the jobs process.

use crate::config::ConfigError;

/// Top-level error type for the jobs binary.
#[derive(Debug, thiserror::Error)]
pub enum JobsError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Mongo(#[from] mongodb::error::Error),
    #[error(transparent)]
    Scheduler(#[from] tokio_cron_scheduler::JobSchedulerError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    BsonSerialization(#[from] mongodb::bson::ser::Error),
    #[error(transparent)]
    Yaml(#[from] yaml_serde::Error),
    #[error("MONGODB_URI must include a default database")]
    MissingDatabase,
    #[error("Commander dataset contains no legendary or epic commanders")]
    MissingCombatLabCommanders,
    #[error("invalid Combat Lab data: {0}")]
    InvalidCombatLabData(String),
    #[error("invalid materialized DRASTC data: {0}")]
    InvalidDrastcData(String),
}

impl JobsError {
    /// Describe failures without logging connection details, documents or parser input.
    pub fn log_summary(&self) -> String {
        use mongodb::error::ErrorKind;

        match self {
            Self::Config(_) | Self::MissingDatabase | Self::MissingCombatLabCommanders => {
                self.to_string()
            }
            Self::Mongo(error) => match error.kind.as_ref() {
                ErrorKind::InvalidArgument { .. } => "invalid MongoDB argument".into(),
                ErrorKind::Authentication { .. } => "MongoDB authentication failed".into(),
                ErrorKind::DnsResolve { .. } => "MongoDB DNS resolution failed".into(),
                ErrorKind::InvalidTlsConfig { .. } => "invalid MongoDB TLS configuration".into(),
                ErrorKind::ServerSelection { .. } => "MongoDB server selection failed".into(),
                ErrorKind::Command(command) => {
                    format!("MongoDB command failed (code {})", command.code)
                }
                ErrorKind::Write(_) | ErrorKind::BulkWrite(_) | ErrorKind::InsertMany(_) => {
                    "MongoDB write failed".into()
                }
                ErrorKind::Io(error) => format!("MongoDB I/O failed ({})", error.kind()),
                _ => "MongoDB operation failed".into(),
            },
            Self::Scheduler(error) => format!("scheduler failed ({error})"),
            Self::Io(error) => format!("I/O failed ({})", error.kind()),
            Self::BsonSerialization(_) => "BSON serialization failed".into(),
            Self::Yaml(_) => "YAML processing failed".into(),
            Self::InvalidCombatLabData(_) => "invalid Combat Lab data".into(),
            Self::InvalidDrastcData(_) => "invalid materialized DRASTC data".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use mongodb::{
        bson::{doc, from_document},
        error::ErrorKind,
    };

    use super::*;

    #[test]
    fn command_summary_keeps_the_code_without_server_supplied_text() {
        let command = from_document(doc! {
            "code": 11000, "codeName": "synthetic_name", "errmsg": "duplicate key: synthetic_id"
        })
        .expect("command error");
        let error = JobsError::Mongo(ErrorKind::Command(command).into());
        assert_eq!(error.log_summary(), "MongoDB command failed (code 11000)");
    }

    #[test]
    fn validation_summaries_omit_input_details() {
        for error in [
            JobsError::InvalidCombatLabData("synthetic row".into()),
            JobsError::InvalidDrastcData("synthetic record".into()),
        ] {
            assert!(!error.log_summary().contains("synthetic"));
        }
    }
}
