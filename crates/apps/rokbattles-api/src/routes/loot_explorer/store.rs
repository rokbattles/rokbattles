//! Read precomputed loot documents and map them to response types.

use futures::StreamExt;
use mongodb::{
    Collection,
    bson::{Document, doc, from_document},
    options::FindOptions,
};
use serde::Deserialize;

use crate::error::ApiError;

pub(super) async fn fetch_documents<Raw, Output>(
    collection: &Collection<Document>,
    filter: Document,
    sort: Document,
) -> Result<Vec<Output>, ApiError>
where
    Raw: for<'de> Deserialize<'de> + Into<Output>,
{
    let options = FindOptions::builder().projection(doc! { "_id": 0 }).sort(sort).build();
    let mut cursor = collection
        .find(filter)
        .with_options(options)
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?;
    let mut items = Vec::new();

    while let Some(next) = cursor.next().await {
        let document = next.map_err(|error| ApiError::internal(error.to_string()))?;
        let item = from_document::<Raw>(document)
            .map_err(|error| {
                ApiError::internal(format!("invalid loot explorer document: {error}"))
            })?
            .into();
        items.push(item);
    }

    Ok(items)
}

pub(super) async fn fetch_document<Raw, Output>(
    collection: &Collection<Document>,
    filter: Document,
) -> Result<Option<Output>, ApiError>
where
    Raw: for<'de> Deserialize<'de> + Into<Output>,
{
    let document = collection
        .find_one(filter)
        .projection(doc! { "_id": 0 })
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?;

    document
        .map(from_document::<Raw>)
        .transpose()
        .map_err(|error| ApiError::internal(format!("invalid loot explorer document: {error}")))
        .map(|document| document.map(Into::into))
}
