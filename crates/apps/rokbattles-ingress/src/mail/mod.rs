//! Shared insert-or-skip workflow for immutable mail uploads.
//!
//! HTTP validation belongs to the routes. Existing IDs are skipped
//! before document construction; the storage layer's unique index handles races.

pub(crate) mod metadata;

use mongodb::bson::DateTime;
use rokbattles_mail_registry::is_processable_mail_type;
use serde_json::Value;

use self::metadata::{extract_mail_id, extract_mail_type, extract_metadata};
use crate::{
    error::ApiError,
    storage::{
        Storage,
        document::{self, DocumentInput},
    },
};

const STATUS_PENDING: &str = "pending";
const STATUS_UNPROCESSABLE: &str = "unprocessable";

/// Whether ingress inserted the mail or found its ID already stored.
#[derive(Debug, Clone, Copy)]
pub(crate) enum StoreOutcome {
    Stored,
    Skipped,
}

impl StoreOutcome {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Stored => "stored",
            Self::Skipped => "skipped",
        }
    }
}

/// Checks the reconstructed mail ID, then stores or skips the mail.
///
/// Expects output from [`rokbattles_mail_reconstructor::MailReconstructor::reconstruct`],
/// which has already checked the mail category. Decoding and the ID check run
/// before duplicate lookup.
pub(crate) async fn store_reconstructed(
    storage: &Storage,
    bytes: &[u8],
    mail_id: &str,
    user_agent: &str,
) -> Result<StoreOutcome, ApiError> {
    let decoded = rokbattles_mail_codec::decode(bytes)
        .map_err(|error| ApiError::decode_failed(error.to_string()))?;

    let decoded_id =
        extract_mail_id(&decoded).ok_or_else(|| ApiError::bad_request("missing mail id"))?;
    if decoded_id != mail_id {
        return Err(ApiError::bad_request("reconstructed mail id mismatch"));
    }

    let mail_type = extract_mail_type(&decoded)?;

    store(storage, bytes, &decoded, mail_id, &mail_type, user_agent).await
}

/// Stores a new mail, leaving any document with the same ID unchanged.
///
/// Callers must validate the upload and pass its matching bytes, decoded value,
/// ID, and type. This function does not recheck those relationships.
///
/// Existing IDs skip metadata extraction and compression. A concurrent insert
/// of the same ID also returns [`StoreOutcome::Skipped`].
pub(crate) async fn store(
    storage: &Storage,
    buffer: &[u8],
    decoded: &Value,
    mail_id: &str,
    mail_type: &str,
    user_agent: &str,
) -> Result<StoreOutcome, ApiError> {
    if storage
        .compressed_raw_exists(mail_id)
        .await
        .map_err(|error| ApiError::database("mail existence check", error))?
    {
        return Ok(StoreOutcome::Skipped);
    }

    let mail = extract_metadata(decoded)?;
    let doc = document::build(DocumentInput {
        original_bytes: buffer,
        user_agent,
        mail: &mail,
        status: insert_status_for_mail_type(mail_type),
        now: DateTime::now(),
    })?;

    let inserted = storage
        .insert_compressed_raw(mail_id, doc)
        .await
        .map_err(|error| ApiError::database("mail insert", error))?;

    Ok(if inserted { StoreOutcome::Stored } else { StoreOutcome::Skipped })
}

fn insert_status_for_mail_type(mail_type: &str) -> &'static str {
    if is_processable_mail_type(mail_type) { STATUS_PENDING } else { STATUS_UNPROCESSABLE }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    async fn unavailable_storage() -> Storage {
        let client = mongodb::Client::with_uri_str("mongodb://127.0.0.1:1")
            .await
            .expect("construct fixture client");
        let storage = Storage::new(client.database("unused"));
        // Derived handles fail immediately, independent of server selection or network timing.
        client.shutdown().await;
        storage
    }

    #[tokio::test]
    async fn empty_reconstructed_mail_reports_a_decode_failure() {
        let storage = unavailable_storage().await;
        let error = store_reconstructed(&storage, &[], "41", "ROKBattles/test (Relay)")
            .await
            .expect_err("empty mail");
        assert!(matches!(error, ApiError::DecodeFailed(_)));
        assert!(error.to_string().starts_with("decode failed: "));
    }

    #[tokio::test]
    async fn reconstructed_mail_validates_identity_and_type_before_duplicate_lookup() {
        let storage = unavailable_storage().await;
        for (mail, expected) in [
            (json!({"type": "Battle"}), "missing mail id"),
            (json!({"type": "Battle", "id": "42"}), "reconstructed mail id mismatch"),
            (json!({"id": "41"}), "missing mail type"),
        ] {
            let bytes = rokbattles_mail_codec::encode(&mail).expect("encode mail");
            let error = store_reconstructed(&storage, &bytes, "41", "ROKBattles/test (Relay)")
                .await
                .expect_err("invalid reconstructed mail");
            assert!(matches!(error, ApiError::BadRequest(_)), "{mail}: {error}");
            assert_eq!(error.to_string(), expected, "{mail}");
        }
    }

    #[tokio::test]
    async fn reconstructed_mail_reports_lookup_failure_instead_of_skipping() {
        let storage = unavailable_storage().await;
        let mail = json!({"type": "Battle", "id": "41", "time": 100, "receiver": "player_1"});
        let bytes = rokbattles_mail_codec::encode(&mail).expect("encode mail");
        let error = store_reconstructed(&storage, &bytes, "41", "ROKBattles/test (Relay)")
            .await
            .expect_err("duplicate lookup failed");
        assert!(matches!(error, ApiError::Database));
        // This display text is the relay's per-entry error.
        assert_eq!(error.to_string(), "database error");
    }

    #[test]
    fn status_mapping_marks_supported_processor_types_processable() {
        assert_eq!(insert_status_for_mail_type("Battle"), STATUS_PENDING);
        assert_eq!(insert_status_for_mail_type("Rss"), STATUS_PENDING);
        assert_eq!(insert_status_for_mail_type("GhostCavKillBar"), STATUS_PENDING);
        assert_eq!(insert_status_for_mail_type("SystemBarbarianFort"), STATUS_PENDING);
        assert_eq!(insert_status_for_mail_type("SystemKaharTreasure"), STATUS_PENDING);
        assert_eq!(insert_status_for_mail_type("SystemKauKaruak"), STATUS_PENDING);
        assert_eq!(insert_status_for_mail_type("AllianceAOOBattleResults"), STATUS_PENDING);
        assert_eq!(insert_status_for_mail_type("AllianceAOOBattleInfo"), STATUS_PENDING);
        assert_eq!(insert_status_for_mail_type("AllianceAOOIndividualResults"), STATUS_PENDING);
    }

    #[test]
    fn sample_mail_status_depends_on_processor_support() {
        let samples: &[(&[u8], &str, &str)] = &[
            (
                include_bytes!(
                    "../../../../../samples/CarriageSentReport/Persistent.Mail.514413917806539823"
                ),
                "CarriageSentReport",
                STATUS_PENDING,
            ),
            (
                include_bytes!(
                    "../../../../../samples/CarriageSentReport/Persistent.Mail.78351364177661381616"
                ),
                "CarriageSentReport",
                STATUS_PENDING,
            ),
            (
                include_bytes!(
                    "../../../../../samples/ScoutReport/Persistent.Mail.3021287117837380854"
                ),
                "ScoutReport",
                STATUS_UNPROCESSABLE,
            ),
            (
                include_bytes!(
                    "../../../../../samples/System/Persistent.Mail.100458224177735425125"
                ),
                "SystemBundle",
                STATUS_UNPROCESSABLE,
            ),
        ];

        for &(bytes, expected_type, expected_status) in samples {
            let decoded = rokbattles_mail_codec::decode(bytes).expect("decode sample");
            let mail_type = extract_mail_type(&decoded).expect("classify sample");
            assert_eq!(mail_type, expected_type);
            assert!(rokbattles_mail_registry::is_supported_mail_type(&mail_type));

            let doc = document::build(DocumentInput {
                original_bytes: bytes,
                user_agent: "ROKBattles/test",
                mail: &extract_metadata(&decoded).expect("extract sample metadata"),
                status: insert_status_for_mail_type(&mail_type),
                now: DateTime::now(),
            })
            .expect("build raw mail document");
            assert_eq!(doc.get_str("status").expect("status"), expected_status);
        }
    }
}
