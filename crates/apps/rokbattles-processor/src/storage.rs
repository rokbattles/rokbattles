//! MongoDB access helpers for processor operations.

use mongodb::{
    Collection, Cursor, IndexModel,
    bson::{Bson, DateTime, Document, doc, oid::ObjectId},
    options::{FindOptions, IndexOptions},
};
use rokbattles_mail_registry::{MailProcessing, MailType};

pub const STATUS_PENDING: &str = "pending";
pub const STATUS_REPROCESS: &str = "reprocess";
pub const STATUS_PROCESSED: &str = "processed";
pub const STATUS_MIGRATED: &str = "migrated";
pub const STATUS_ERROR: &str = "error";

/// Typed access to raw and processed mail collections.
#[derive(Debug, Clone)]
pub struct Storage {
    raw: Collection<Document>,
    db: mongodb::Database,
}

impl Storage {
    /// Create storage helpers for the configured database.
    pub fn new(db: mongodb::Database) -> Self {
        Self { raw: db.collection("g_rok_mails"), db }
    }

    /// Ensure indexes only on the queue and the remaining processed collections.
    pub async fn ensure_indexes(&self) -> mongodb::error::Result<()> {
        self.raw.create_index(source_queue_index()).await?;
        for mail_type in MailType::ALL {
            if let MailProcessing::Process(collection) = mail_type.processing() {
                self.db
                    .collection::<Document>(collection)
                    .create_index(processed_mail_id_index())
                    .await?;
            }
        }
        Ok(())
    }

    /// Fetch a batch of pending or reprocess mail records.
    pub async fn find_pending(&self, batch_size: i64) -> mongodb::error::Result<Cursor<Document>> {
        let filter = doc! {
            "status": { "$in": [STATUS_PENDING, STATUS_REPROCESS] },
        };
        let opts = pending_find_options(batch_size);

        self.raw.find(filter).with_options(opts).await
    }

    /// Replace (or insert) the processed document for a mail.
    pub async fn upsert_processed(
        &self,
        collection: &str,
        mail_id: &str,
        source_checksum: &str,
        source_size: i64,
        doc: Document,
    ) -> mongodb::error::Result<()> {
        let collection = self.db.collection::<Document>(collection);
        let update = processed_update_pipeline(source_checksum, source_size, doc);
        collection.update_one(doc! { "metadata.mail_id": mail_id }, update).upsert(true).await?;
        Ok(())
    }

    /// Finish a queued version only if its contents and status are still current.
    pub async fn mark_completed(
        &self,
        id: &ObjectId,
        checksum: &str,
        size: i64,
        status: &str,
        now: DateTime,
    ) -> mongodb::error::Result<bool> {
        let mut fields = doc! { "status": status, "updatedAt": now };
        if status == STATUS_PROCESSED {
            fields.insert("processedAt", now);
        }
        let result = self
            .raw
            .update_one(current_version_filter(id, checksum, size), doc! { "$set": fields })
            .await?;
        Ok(result.modified_count == 1)
    }

    /// Mark a raw mail as failed only if the observed source fields are unchanged.
    pub async fn mark_error(
        &self,
        id: &ObjectId,
        checksum: Option<&Bson>,
        size: Option<&Bson>,
        now: DateTime,
    ) -> mongodb::error::Result<bool> {
        let result = self
            .raw
            .update_one(
                observed_version_filter(id, checksum, size),
                doc! {
                    "$set": {
                        "status": STATUS_ERROR,
                        "updatedAt": now,
                    }
                },
            )
            .await?;
        Ok(result.modified_count == 1)
    }
}

fn source_queue_index() -> IndexModel {
    IndexModel::builder().keys(doc! { "status": 1, "updatedAt": 1 }).build()
}

fn processed_mail_id_index() -> IndexModel {
    IndexModel::builder()
        .keys(doc! { "metadata.mail_id": 1 })
        .options(IndexOptions::builder().unique(true).build())
        .build()
}

fn pending_find_options(batch_size: i64) -> FindOptions {
    FindOptions::builder()
        .limit(batch_size)
        .sort(doc! { "status": 1, "updatedAt": 1 })
        .projection(doc! {
            "_id": 1,
            "status": 1,
            "metadata.checksum": 1,
            "metadata.size": 1,
            "metadata.algo": 1,
            "mail.id": 1,
            "mail.binary": 1,
        })
        .build()
}

fn current_version_filter(id: &ObjectId, checksum: &str, size: i64) -> Document {
    doc! {
        "_id": id,
        "status": { "$in": [STATUS_PENDING, STATUS_REPROCESS] },
        "metadata.checksum": checksum,
        "metadata.size": size,
    }
}

fn observed_version_filter(
    id: &ObjectId,
    checksum: Option<&Bson>,
    size: Option<&Bson>,
) -> Document {
    let mut filter = doc! {
        "_id": id,
        "status": { "$in": [STATUS_PENDING, STATUS_REPROCESS] },
    };
    insert_observed_field(&mut filter, "metadata.checksum", checksum);
    insert_observed_field(&mut filter, "metadata.size", size);
    filter
}

fn insert_observed_field(filter: &mut Document, field: &str, value: Option<&Bson>) {
    filter.insert(field, value.cloned().unwrap_or_else(|| doc! { "$exists": false }.into()));
}

fn processed_update_pipeline(
    source_checksum: &str,
    source_size: i64,
    processed: Document,
) -> Vec<Document> {
    vec![doc! {
        "$replaceWith": {
            "$cond": {
                "if": {
                    "$or": [
                        {
                            "$lt": [
                                { "$ifNull": ["$metadata.source_size", -1_i64] },
                                source_size,
                            ]
                        },
                        {
                            "$and": [
                                { "$eq": ["$metadata.source_size", source_size] },
                                { "$eq": ["$metadata.source_checksum", source_checksum] },
                            ]
                        },
                    ]
                },
                "then": { "$literal": Bson::Document(processed) },
                "else": "$$ROOT",
            }
        }
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_queue_index_matches_pending_query_and_sort() {
        assert_eq!(source_queue_index().keys, doc! { "status": 1, "updatedAt": 1 });
    }

    #[test]
    fn processed_mail_id_index_is_unique() {
        let index = processed_mail_id_index();
        assert_eq!(index.keys, doc! { "metadata.mail_id": 1 });
        assert_eq!(index.options.and_then(|options| options.unique), Some(true));
    }

    #[test]
    fn pending_mail_is_sorted_before_reprocess_mail() {
        assert!(STATUS_PENDING < STATUS_REPROCESS);

        let options = pending_find_options(100);

        assert_eq!(options.limit, Some(100));
        assert_eq!(options.sort, Some(doc! { "status": 1, "updatedAt": 1 }));
    }

    #[test]
    fn current_version_filter_guards_checksum_and_size() {
        let id = ObjectId::new();
        let filter = current_version_filter(&id, "checksum", 42);
        assert_eq!(
            filter,
            doc! {
                "_id": id,
                "status": { "$in": [STATUS_PENDING, STATUS_REPROCESS] },
                "metadata.checksum": "checksum",
                "metadata.size": 42_i64,
            }
        );
    }

    #[test]
    fn observed_version_filter_matches_missing_fields_exactly() {
        let id = ObjectId::new();
        let filter = observed_version_filter(&id, None, None);
        assert_eq!(
            filter,
            doc! {
                "_id": id,
                "status": { "$in": [STATUS_PENDING, STATUS_REPROCESS] },
                "metadata.checksum": { "$exists": false },
                "metadata.size": { "$exists": false },
            }
        );
    }

    #[test]
    fn processed_update_pipeline_replaces_older_or_matching_output() {
        let processed = doc! {
            "metadata": {
                "mail_id": "mail-1",
                "source_size": 42_i64,
            }
        };
        let pipeline = processed_update_pipeline("checksum", 42, processed.clone());
        assert_eq!(
            pipeline,
            vec![doc! {
                "$replaceWith": {
                    "$cond": {
                        "if": {
                            "$or": [
                                {
                                    "$lt": [
                                        { "$ifNull": ["$metadata.source_size", -1_i64] },
                                        42_i64,
                                    ]
                                },
                                {
                                    "$and": [
                                        { "$eq": ["$metadata.source_size", 42_i64] },
                                        { "$eq": ["$metadata.source_checksum", "checksum"] },
                                    ]
                                },
                            ]
                        },
                        "then": { "$literal": Bson::Document(processed) },
                        "else": "$$ROOT",
                    }
                }
            }]
        );
    }
}
