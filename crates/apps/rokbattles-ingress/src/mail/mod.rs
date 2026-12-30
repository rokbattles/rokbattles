//! Shared insert-or-skip workflow for immutable mail uploads.
//!
//! HTTP validation belongs to the routes. Existing IDs are skipped
//! before document construction; the storage layer's unique index handles races.

pub(crate) mod metadata;

use mongodb::bson::DateTime;
use rokbattles_mail_registry::{MailProcessing, MailType};
use serde_json::Value;

use self::metadata::{extract_mail_id, extract_mail_type, extract_metadata};
use crate::{
    error::ApiError,
    storage::{Storage, document::DocumentInput},
};

const STATUS_PENDING: &str = "pending";
pub(crate) const STATUS_MIGRATED: &str = "migrated";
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
        .should_skip(mail_id)
        .await
        .map_err(|error| ApiError::database("mail existence check", error))?
    {
        return Ok(StoreOutcome::Skipped);
    }

    let mail = extract_metadata(decoded)?;
    let inserted = storage
        .insert(
            decoded,
            DocumentInput {
                original_bytes: buffer,
                user_agent,
                mail: &mail,
                status: insert_status_for_mail_type(mail_type),
                now: DateTime::now(),
            },
        )
        .await?;

    Ok(if inserted { StoreOutcome::Stored } else { StoreOutcome::Skipped })
}

fn insert_status_for_mail_type(mail_type: &str) -> &'static str {
    match MailType::from_label(mail_type).map(MailType::processing) {
        Some(MailProcessing::Process(_)) => STATUS_PENDING,
        Some(MailProcessing::Migrated) => STATUS_MIGRATED,
        Some(MailProcessing::Unprocessable) | None => STATUS_UNPROCESSABLE,
    }
}

#[cfg(test)]
mod tests {
    use mongodb::{
        Client, Collection, Database,
        bson::{self, Document, doc, oid::ObjectId},
    };
    use serde_json::json;

    use super::*;
    use crate::storage::document;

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
    fn only_mail_with_active_processors_enters_the_queue() {
        for label in ["Battle", "DuelBattle2"] {
            assert_eq!(insert_status_for_mail_type(label), STATUS_PENDING, "{label}");
        }
        for label in [
            "Rss",
            "CarriageSentReport",
            "BarCanyonKillBoss",
            "KillEliteBarReport",
            "GhostCavKillBar",
            "EventMemberLootReport",
            "SystemBarbarianFort",
            "SystemKaharTreasure",
            "SystemKauKaruak",
            "AllianceAOOBattleResults",
            "AllianceAOOBattleInfo",
            "AllianceAOOIndividualResults",
        ] {
            assert_eq!(insert_status_for_mail_type(label), STATUS_MIGRATED, "{label}");
        }
        for label in ["ScoutReport", "SystemBundle", "Unknown"] {
            assert_eq!(insert_status_for_mail_type(label), STATUS_UNPROCESSABLE, "{label}");
        }
    }

    #[test]
    fn sample_mail_status_depends_on_processor_support() {
        let samples: &[(&[u8], &str, &str)] = &[
            (
                include_bytes!(
                    "../../../../../samples/CarriageSentReport/Persistent.Mail.514413917806539823"
                ),
                "CarriageSentReport",
                STATUS_MIGRATED,
            ),
            (
                include_bytes!(
                    "../../../../../samples/CarriageSentReport/Persistent.Mail.78351364177661381616"
                ),
                "CarriageSentReport",
                STATUS_MIGRATED,
            ),
            (
                include_bytes!(
                    "../../../../../samples/Alliance/Persistent.Mail.6906962177237730831"
                ),
                "AllianceAOOBattleResults",
                STATUS_MIGRATED,
            ),
            (
                include_bytes!(
                    "../../../../../samples/Alliance/Persistent.Mail.102185425177177256731"
                ),
                "AllianceAOOBattleInfo",
                STATUS_MIGRATED,
            ),
            (
                include_bytes!(
                    "../../../../../samples/Alliance/Persistent.Mail.6906964177237730831"
                ),
                "AllianceAOOIndividualResults",
                STATUS_MIGRATED,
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

    #[tokio::test]
    #[ignore = "requires a local MongoDB server in MONGODB_TEST_URI"]
    async fn failed_metadata_insert_does_not_leave_mail_marked_migrated() {
        let uri = std::env::var("MONGODB_TEST_URI").expect("set MONGODB_TEST_URI");
        let client = Client::with_uri_str(uri).await.expect("connect");
        let db = client.database(&format!("ingress_test_{}", ObjectId::new()));
        let storage = Storage::new(db.clone());
        storage.ensure_indexes().await.unwrap();
        db.collection("v2_mail_metadata").insert_one(doc! {"id": "42"}).await.unwrap();
        let mail = json!({"type": "Rss", "id": "42", "receiver": "player_1", "time": 1234});
        let bytes = rokbattles_mail_codec::encode(&mail).unwrap();
        let result = store_reconstructed(&storage, &bytes, "42", "ROKBattles/test").await;
        let legacy = only_document(&db.collection("g_rok_mails")).await;
        db.drop().await.unwrap();
        assert!(matches!(result, Err(ApiError::Database)));
        assert_eq!(legacy.get_str("status").unwrap(), "error");
    }

    #[tokio::test]
    #[ignore = "requires a local MongoDB server in MONGODB_TEST_URI"]
    async fn concurrent_uploads_and_retries_preserve_the_first_mail() {
        let uri = std::env::var("MONGODB_TEST_URI").expect("set MONGODB_TEST_URI");
        let client = Client::with_uri_str(uri).await.expect("connect");
        let db = client.database(&format!("ingress_test_{}", ObjectId::new()));
        // Clean up even if an assertion fails.
        let result = tokio::spawn(check_uploads(db.clone())).await;
        db.drop().await.expect("remove test database");
        result.expect("check uploads");
    }

    async fn only_document(collection: &Collection<Document>) -> Document {
        assert_eq!(
            collection.count_documents(doc! {}).await.expect("count"),
            1,
            "{}",
            collection.name()
        );
        collection.find_one(doc! {}).await.expect("query").expect("stored document")
    }

    async fn check_uploads(db: Database) {
        let storage = Storage::new(db.clone());
        storage.ensure_indexes().await.expect("initial setup");
        storage.ensure_indexes().await.expect("restart");
        let names = db.list_collection_names().await.expect("collections");
        let v2: Vec<_> = names.iter().filter(|name| name.starts_with("v2_mail_")).collect();
        assert_eq!(v2.len(), 12);
        for name in v2 {
            let stats = db.run_command(doc! { "collStats": name }).await.expect("collection stats");
            let engine = stats.get_document("wiredTiger").expect("WiredTiger");
            assert!(
                engine.get_str("creationString").unwrap().contains("block_compressor=zstd"),
                "{name}"
            );
        }

        let legacy = db.collection("g_rok_mails");
        let raw = db.collection("v2_mail_System");
        let metadata = db.collection("v2_mail_metadata");
        let agent = "ROKBattles/1.0 (Relay)";
        let mail = json!({
            "type": "System", "id": "41", "time": 1772127772844751_i64, "receiver": "player_1",
            "body": {"subType": 29, "subParam": 11, "rewards": [1, 2, 3]}
        });
        let bytes = rokbattles_mail_codec::encode(&mail).expect("encode");
        // A pre-rollout insert belongs to the migration, even on a duplicate-key
        // race where the original existence check missed it.
        let historical_mail = extract_metadata(&mail).expect("metadata");
        let input = DocumentInput {
            original_bytes: &bytes,
            user_agent: agent,
            mail: &historical_mail,
            status: STATUS_PENDING,
            now: DateTime::now(),
        };
        let mut historical = document::build(input).expect("legacy document");
        historical.insert("_id", ObjectId::new());
        legacy.insert_one(&historical).await.expect("pre-rollout insert");
        assert!(storage.should_skip("41").await.expect("historical lookup"));
        let outcome = store_reconstructed(&storage, &bytes, "41", agent).await.expect("re-upload");
        assert!(matches!(outcome, StoreOutcome::Skipped));
        assert!(!storage.insert(&mail, input).await.expect("duplicate-key race"));
        assert_eq!(only_document(&legacy).await, historical);
        assert_eq!(raw.count_documents(doc! {}).await.unwrap(), 0);
        assert_eq!(metadata.count_documents(doc! {}).await.unwrap(), 0);
        legacy.delete_one(doc! {}).await.expect("remove historical fixture");

        let upload = || store_reconstructed(&storage, &bytes, "41", agent);
        let (first, second) = tokio::join!(upload(), upload());
        let mut outcomes = [first.expect("first").label(), second.expect("second").label()];
        outcomes.sort_unstable();
        assert_eq!(outcomes, ["skipped", "stored"]);

        let original = only_document(&legacy).await;
        assert_eq!(original.get_str("status").expect("status"), STATUS_MIGRATED);
        let source = original.get_document("mail").expect("legacy mail");
        let compressed = source.get_binary_generic("binary").expect("binary");
        assert_eq!(zstd::decode_all(compressed.as_slice()).expect("decompress"), bytes);
        let expected = doc! {
            "id": "41", "time": 1772127772844751_i64, "receiver": "player_1",
            "uploadedAt": original.get_datetime("createdAt").expect("upload time"),
            "userAgent": agent,
        };

        let check_v2 = async || {
            let mut decoded = only_document(&raw).await;
            assert_eq!(decoded.get("_id"), original.get("_id"));
            decoded.remove("_id");
            assert_eq!(bson::from_document::<Value>(decoded).expect("raw JSON"), mail);
            let mut info = only_document(&metadata).await;
            assert_eq!(info.get("_id"), original.get("_id"));
            info.remove("_id");
            assert_eq!(info, expected);
        };
        check_v2().await;

        let mut changed = mail.clone();
        changed["type"] = json!("Battle");
        changed["receiver"] = json!("player_2");
        let replacement = rokbattles_mail_codec::encode(&changed).expect("encode replacement");

        let before = only_document(&raw).await;
        let outcome = store_reconstructed(&storage, &replacement, "41", "ROKBattles/3.0 (Relay)")
            .await
            .expect("duplicate");
        assert!(matches!(outcome, StoreOutcome::Skipped));
        assert_eq!(only_document(&raw).await, before);
        assert_eq!(only_document(&legacy).await, original);
        check_v2().await;

        // Once the legacy insert succeeds, only migration fills missing v2 rows.
        metadata.delete_one(doc! {}).await.expect("remove metadata");
        assert!(matches!(upload().await.unwrap(), StoreOutcome::Skipped));
        assert_eq!(metadata.count_documents(doc! {}).await.unwrap(), 0);
        assert_eq!(only_document(&raw).await, before);
        raw.delete_one(doc! {}).await.expect("remove raw mail");
        assert!(matches!(upload().await.unwrap(), StoreOutcome::Skipped));
        assert_eq!(raw.count_documents(doc! {}).await.unwrap(), 0);
        assert_eq!(metadata.count_documents(doc! {}).await.unwrap(), 0);
        assert_eq!(only_document(&legacy).await, original);
    }
}
