//! Error types for the processor service.

use crate::config::ConfigError;

/// Errors returned by the processor.
#[derive(Debug, thiserror::Error)]
pub enum ProcessorError {
    #[error("configuration error: {0}")]
    Config(#[from] ConfigError),
    #[error("mongodb error: {0}")]
    Mongo(#[from] mongodb::error::Error),
    #[error("mongo uri must include a default database")]
    MissingDatabase,
    #[error("CPU preparation pool closed: {0}")]
    PreparationPoolClosed(#[from] tokio::sync::AcquireError),
    #[error("CPU preparation task failed: {0}")]
    PreparationTask(#[from] tokio::task::JoinError),
    #[error("missing required field: {0}")]
    MissingField(&'static str),
    #[error("processed mail is missing its metadata section")]
    MissingProcessedMetadata,
    #[error("unsupported mail compression algorithm: {0}")]
    UnsupportedCompression(String),
    #[error("invalid uncompressed mail size: {0}")]
    InvalidSize(i64),
    #[error("uncompressed mail size mismatch (expected {expected}, found {actual})")]
    SizeMismatch { expected: usize, actual: usize },
    #[error("mail checksum mismatch (expected {expected}, found {actual})")]
    ChecksumMismatch { expected: String, actual: String },
    #[error("invalid mail payload: {0}")]
    InvalidMailPayload(String),
    #[error("binary mail decode failed: {0}")]
    BinaryDecode(#[from] rokbattles_mail_codec::DecodeError),
    #[error("zstd decode failed: {0}")]
    Decompress(#[from] std::io::Error),
    #[error("unsupported mail type: {0}")]
    UnsupportedMailType(String),
    #[error("processing failed: {0}")]
    Process(#[from] rokbattles_mail_sdk::ProcessError),
    #[error("bson serialization failed: {0}")]
    BsonEncode(#[from] mongodb::bson::ser::Error),
}

impl ProcessorError {
    /// Stable log labels without payloads, checksums or driver diagnostics.
    pub(crate) fn category(&self) -> &'static str {
        match self {
            Self::Config(_) => "configuration",
            Self::Mongo(_) => "mongodb",
            Self::MissingDatabase => "missing_database",
            Self::PreparationPoolClosed(_) => "preparation_pool_closed",
            Self::PreparationTask(_) => "preparation_task",
            Self::MissingField(field) => field,
            Self::MissingProcessedMetadata => "missing_processed_metadata",
            Self::UnsupportedCompression(_) => "unsupported_compression",
            Self::InvalidSize(_) => "invalid_size",
            Self::SizeMismatch { .. } => "size_mismatch",
            Self::ChecksumMismatch { .. } => "checksum_mismatch",
            Self::InvalidMailPayload(_) => "invalid_mail_payload",
            Self::BinaryDecode(_) => "binary_decode",
            Self::Decompress(_) => "decompression",
            Self::UnsupportedMailType(_) => "unsupported_mail_type",
            Self::Process(_) => "mail_processor",
            Self::BsonEncode(_) => "bson_encode",
        }
    }
}
