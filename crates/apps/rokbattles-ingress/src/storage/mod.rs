//! Immutable dual writes during the transition from compressed to decoded mail.
//!
//! Only the winner of the legacy insert writes v2. Migration handles historical
//! mail and incomplete dual writes. Upload retries never backfill either collection.

pub(crate) mod document;
mod raw;

use document::DocumentInput;
use mongodb::{
    Collection, Database, IndexModel,
    bson::{Document, doc, raw::RawDocumentBuf},
    error::{Error, ErrorKind, WriteFailure},
    options::IndexOptions,
};
use serde_json::Value;

use crate::{error::ApiError, mail::STATUS_MIGRATED};

const METADATA: &str = "v2_mail_metadata";

#[derive(Debug, Clone)]
pub struct Storage {
    db: Database,
    compressed_raw: Collection<Document>,
    metadata: Collection<RawDocumentBuf>,
}

impl Storage {
    pub fn new(db: Database) -> Self {
        Self { compressed_raw: db.collection("g_rok_mails"), metadata: db.collection(METADATA), db }
    }

    /// Create the collections explicitly before any index or insert can implicitly
    /// create them with the server's default block compressor.
    pub async fn ensure_indexes(&self) -> mongodb::error::Result<()> {
        self.compressed_raw.create_index(unique_index("mail.id")).await?;
        self.create_zstd_collection(METADATA).await?;
        self.metadata.create_index(unique_index("id")).await?;
        for label in raw::TYPES {
            let name = format!("v2_mail_{label}");
            self.create_zstd_collection(&name).await?;
            // Some uploads use a numeric ID or a fallback field. Only metadata
            // has the canonical string ID, so enforce global uniqueness there.
            self.db
                .collection::<Document>(&name)
                .create_index(IndexModel::builder().keys(doc! {"id": 1}).build())
                .await?;
        }
        Ok(())
    }

    async fn create_zstd_collection(&self, name: &str) -> mongodb::error::Result<()> {
        self.db
            .create_collection(name)
            .storage_engine(doc! { "wiredTiger": { "configString": "block_compressor=zstd" } })
            .await
    }

    pub async fn should_skip(&self, mail_id: &str) -> mongodb::error::Result<bool> {
        Ok(self
            .compressed_raw
            .find_one(doc! { "mail.id": mail_id })
            .projection(doc! { "_id": 1 })
            .await?
            .is_some())
    }

    /// Return false if another uploader inserted this mail ID first.
    pub async fn insert(
        &self,
        decoded: &Value,
        input: DocumentInput<'_>,
    ) -> Result<bool, ApiError> {
        // Validate MongoDB representability before committing either copy.
        let mut upload = raw::Upload::new(decoded, input.mail, input.now, input.user_agent)?;
        let legacy = document::build(input)?;
        let id = match self.compressed_raw.insert_one(legacy).await {
            Ok(result) => result
                .inserted_id
                .as_object_id()
                .ok_or_else(|| ApiError::internal("missing generated mail ObjectId"))?,
            Err(error)
                if duplicate_key(&error)
                    && self
                        .should_skip(&input.mail.id)
                        .await
                        .map_err(|error| ApiError::database("duplicate mail lookup", error))? =>
            {
                return Ok(false);
            }
            Err(error) => return Err(ApiError::database("legacy mail insert", error)),
        };

        upload.document.append("_id", id);
        upload.metadata.append("_id", id);
        if let Err(error) = self.insert_v2(upload).await {
            // Migrated rows bypass the queue. Flag incomplete writes without
            // changing active processors' fallback or an intervening requeue.
            if input.status == STATUS_MIGRATED {
                self.compressed_raw
                    .update_one(
                        doc! {"_id": id, "status": STATUS_MIGRATED, "updatedAt": input.now},
                        doc! {"$set": {"status": "error"}, "$currentDate": {"updatedAt": true}},
                    )
                    .await
                    .map_err(|error| ApiError::database("legacy mail error status", error))?;
            }
            return Err(error);
        }
        Ok(true)
    }

    async fn insert_v2(&self, upload: raw::Upload) -> Result<(), ApiError> {
        self.db
            .collection::<RawDocumentBuf>(&upload.collection)
            .insert_one(upload.document)
            .await
            .map_err(|error| ApiError::database("decoded mail insert", error))?;
        self.metadata
            .insert_one(upload.metadata)
            .await
            .map_err(|error| ApiError::database("mail metadata insert", error))?;
        Ok(())
    }
}

fn duplicate_key(error: &Error) -> bool {
    matches!(error.kind.as_ref(),
        ErrorKind::Write(WriteFailure::WriteError(write_error)) if write_error.code == 11000)
}

fn unique_index(key: &str) -> IndexModel {
    IndexModel::builder()
        .keys(doc! { key: 1 })
        .options(IndexOptions::builder().unique(true).build())
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mail_id_indexes_are_unique() {
        for key in ["mail.id", "id"] {
            let index = unique_index(key);
            assert_eq!(index.keys.get_i32(key), Ok(1));
            assert_eq!(index.options.and_then(|options| options.unique), Some(true));
        }
    }
}
