//! A single-writer rehearsal inside the network-isolated test container.

use mongodb::{Client, Database};

use super::*;

async fn database(port: u16) -> Database {
    assert_eq!(std::env::var("MAIL_DRILL").as_deref(), Ok("isolated"));
    Client::with_uri_str(format!("mongodb://127.0.0.1:{port}/?directConnection=true"))
        .await
        .unwrap()
        .database("mail_drill")
}

async fn create(db: &Database) {
    assert!(db.list_collection_names().await.unwrap().is_empty());
    db.run_command(doc! {"createIndexes": "source", "indexes": [
        {"key":{"mail.id":1}, "name":"mail_id", "unique":true}
    ]})
    .await
    .unwrap();
    for &(_, name) in ROUTES {
        db.run_command(doc! {
            "create":name, "storageEngine":{"wiredTiger":{"configString":"block_compressor=zstd"}}
        })
        .await
        .unwrap();
        db.run_command(doc! {"createIndexes":name, "indexes":[
            {"key":{"id":1}, "name":"public_id", "unique":true}
        ]})
        .await
        .unwrap();
    }
}

// Compare the whole BSON payload byte for byte, removing only the one
// generated ObjectId. Field order, numeric types and signed zero matter.
fn verify(document: RawDocumentBuf, expected: &RawDocumentBuf) -> Result<()> {
    let mut restored = RawDocumentBuf::new();
    let mut generated = false;
    for entry in document.iter() {
        let (key, value) = entry.map_err(|_error| "malformed document")?;
        if key == "_id" {
            if generated || value.as_object_id().is_none() {
                return Err("invalid generated id");
            }
            generated = true;
        } else {
            restored.append_ref(key, value);
        }
    }
    if !generated || restored.as_bytes() != expected.as_bytes() {
        return Err("parity");
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pass {
    Preflight,
    Interrupt,
    Resume,
    Replay,
    Verify,
}

async fn scan(db: &Database, pass: Pass) -> Result<u64> {
    let ledger = db.collection::<Document>("progress");
    let key = doc! {"_id":"direct_v1"};
    let mut filter = doc! {};
    if pass == Pass::Resume {
        let last = ledger.find_one(key.clone()).await.unwrap().ok_or("no checkpoint")?;
        filter.insert(
            "_id",
            doc! {"$gt":last.get_object_id("through").map_err(|_error| "checkpoint")?},
        );
    }
    let source = db.collection::<Document>("source");
    let mut cursor = source.find(filter).sort(doc! {"_id":1}).batch_size(8).await.unwrap();
    let mut counts = BTreeMap::new();
    let mut total = 0;
    let start = std::time::Instant::now();
    while let Some(row) = cursor.try_next().await.unwrap() {
        let source_id = row.get_object_id("_id").map_err(|_error| "source id")?;
        let candidate = match convert(row) {
            Ok(candidate) => candidate,
            Err(reason) => {
                // Stop before advancing the checkpoint. Never store the payload
                // or decoder errors in the external exception ledger.
                if pass != Pass::Verify && pass != Pass::Preflight {
                    db.collection::<Document>("quarantine")
                        .update_one(doc! {"_id":source_id}, doc! {"$set":{"reason":reason}})
                        .upsert(true)
                        .await
                        .unwrap();
                }
                return Err(reason);
            }
        };
        total += 1;
        *counts.entry(candidate.collection).or_insert(0_u64) += 1;
        if pass == Pass::Preflight {
            continue;
        }
        let destination = db.collection::<RawDocumentBuf>(candidate.collection);
        let filter = doc! {"id": &candidate.id};
        let existing = destination.find_one(filter.clone()).await.unwrap();
        let stored = match existing {
            Some(document) => document,
            None if pass == Pass::Verify => return Err("missing"),
            None => {
                // A duplicate-key race or ambiguous acknowledgement stops the
                // run. On restart, reread and verify before advancing.
                destination.insert_one(&candidate.document).await.map_err(|_error| "insert")?;
                destination.find_one(filter).await.unwrap().ok_or("missing")?
            }
        };
        verify(stored, &candidate.document)?;
        if pass == Pass::Interrupt && total == 3 {
            return Err("interrupted after insert");
        }
        if matches!(pass, Pass::Interrupt | Pass::Resume) {
            ledger
                .update_one(key.clone(), doc! {"$set":{"through":candidate.source}})
                .upsert(true)
                .await
                .unwrap();
        }
    }
    if pass == Pass::Verify {
        if source.count_documents(doc! {}).await.unwrap() != total {
            return Err("source count");
        }
        for &(_, name) in ROUTES {
            let count = db.collection::<Document>(name).count_documents(doc! {}).await.unwrap();
            if count != counts.get(name).copied().unwrap_or_default() {
                return Err("destination count");
            }
        }
        if db.collection::<Document>("quarantine").count_documents(doc! {}).await.unwrap() != 0 {
            return Err("quarantine");
        }
    }
    println!("scanned={total} elapsed={:?}", start.elapsed());
    Ok(total)
}

#[tokio::test]
#[ignore = "isolated MongoDB only via tools/rehearse-mail.sh"]
async fn rehearsal() {
    let db = database(27017).await;
    let source = db.collection::<Document>("source");
    match std::env::var("DRILL_PHASE").as_deref() {
        Ok("seed") => {
            create(&db).await;
            let mut rows = fixtures(std::path::Path::new("/tmp/samples"));
            let late = rows.pop().unwrap();
            db.collection::<Document>("incoming").insert_one(late).await.unwrap();
            source.insert_many(rows).await.unwrap();
            let expected = source.count_documents(doc! {}).await.unwrap();
            assert_eq!(scan(&db, Pass::Preflight).await.unwrap(), expected);
            assert_eq!(scan(&db, Pass::Interrupt).await, Err("interrupted after insert"));
        }
        Ok("resume") => {
            let resumed = scan(&db, Pass::Resume).await.unwrap();
            assert_eq!(resumed + 2, scan(&db, Pass::Verify).await.unwrap());
            // An arrival behind the high-water mark must not be missed.
            let mut late =
                db.collection::<Document>("incoming").find_one(doc! {}).await.unwrap().unwrap();
            late.insert("_id", ObjectId::from_bytes([0; 12]));
            source.insert_one(&late).await.unwrap();
            assert_eq!(scan(&db, Pass::Resume).await.unwrap(), 0);
            assert_eq!(scan(&db, Pass::Verify).await, Err("missing"));
            let copied = scan(&db, Pass::Replay).await.unwrap();
            assert_eq!(copied, scan(&db, Pass::Verify).await.unwrap());
            // Different source ObjectId, same natural key must be rejected.
            late.insert("_id", ObjectId::new());
            let error = source.insert_one(&late).await.expect_err("duplicate mail.id");
            assert!(matches!(error.kind.as_ref(),
                mongodb::error::ErrorKind::Write(mongodb::error::WriteFailure::WriteError(e))
                if e.code == 11000
            ));
        }
        Ok("restore") => {
            let backup = database(27018).await;
            let restored = backup.collection::<Document>("source");
            let count = scan(&db, Pass::Verify).await.unwrap();
            assert_eq!(restored.count_documents(doc! {}).await.unwrap(), count);
            let mut cursor = restored.find(doc! {}).await.unwrap();
            while let Some(row) = cursor.try_next().await.unwrap() {
                let id = row.get_object_id("_id").unwrap();
                let original = source.find_one(doc! {"_id":id}).await.unwrap().unwrap();
                assert!(row == original);
                convert(row).expect("restored source integrity");
            }
            println!("restore_verified={count}");
            let mut broken = document_from_raw(&raw_mail_from_bytes(b"malformed"));
            broken.get_document_mut("mail").unwrap().insert("id", "bad");
            source.insert_one(broken).await.unwrap();
            let ledger = db.collection::<Document>("progress");
            let before = ledger.find_one(doc! {}).await.unwrap();
            assert_eq!(scan(&db, Pass::Resume).await, Err("integrity or decode"));
            assert_eq!(before, ledger.find_one(doc! {}).await.unwrap());
            assert_eq!(
                db.collection::<Document>("quarantine").count_documents(doc! {}).await.unwrap(),
                1
            );
        }
        _ => panic!("use the isolated runner"),
    }
}

#[test]
fn reconciliation_detects_duplicate_keys_and_type_changes() {
    let mut expected = RawDocumentBuf::new();
    expected.append("x", 1_i64);
    let mut stored = RawDocumentBuf::new();
    stored.append("_id", ObjectId::new());
    stored.append("x", 1_i32);
    assert_eq!(verify(stored, &expected), Err("parity"));
    let mut duplicate = expected.clone();
    duplicate.append("_id", ObjectId::new());
    duplicate.append("x", 1_i64);
    assert_eq!(verify(duplicate, &expected), Err("parity"));
}
