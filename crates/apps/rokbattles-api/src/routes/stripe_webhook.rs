//! Test-only Stripe snapshot endpoint. No production route, credential or event payload storage.

use std::time::Duration;

use axum::{
    Router,
    body::to_bytes,
    extract::{Request, State},
    http::{HeaderMap, StatusCode},
    routing::post,
};
use mongodb::{
    Collection,
    bson::{DateTime, Document, doc},
};
use ring::hmac;
use serde::Deserialize;
use tokio::time::timeout;

const INVALID: StatusCode = StatusCode::BAD_REQUEST;
const RETRY: StatusCode = StatusCode::SERVICE_UNAVAILABLE;
const MAX_BYTES: usize = 256 * 1024;

#[derive(Clone)]
struct Inbox {
    signing_key: hmac::Key,
    events: Collection<Document>,
}

fn router(inbox: Inbox) -> Router {
    Router::new().route("/v1/billing/webhook", post(receive)).with_state(inbox)
}

async fn receive(State(inbox): State<Inbox>, request: Request) -> Result<StatusCode, StatusCode> {
    let (parts, body) = request.into_parts();
    let bytes = timeout(Duration::from_secs(5), to_bytes(body, MAX_BYTES))
        .await
        .map_err(|_error| INVALID)?
        .map_err(|_error| INVALID)?;
    let now = DateTime::now();
    verify(&inbox.signing_key, &parts.headers, &bytes, now.timestamp_millis() / 1000)?;
    let Some(signal) = signal(&bytes, now)? else {
        return Ok(StatusCode::NO_CONTENT);
    };

    // The unique _id is the event ID. Redelivery must never reset a lease or a completed job.
    let outcome = timeout(Duration::from_secs(5), async { inbox.events.insert_one(signal).await })
        .await
        .map_err(|_error| RETRY)?;
    match outcome {
        Ok(_) => Ok(StatusCode::NO_CONTENT),
        Err(error) if crate::db::is_duplicate_key(&error) => Ok(StatusCode::NO_CONTENT),
        Err(_) => Err(RETRY),
    }
}

fn verify(key: &hmac::Key, headers: &HeaderMap, body: &[u8], now: i64) -> Result<(), StatusCode> {
    let mut values = headers.get_all("stripe-signature").iter();
    let header = values.next().and_then(|v| v.to_str().ok()).ok_or(INVALID)?;
    if values.next().is_some() || header.len() > 1024 {
        return Err(INVALID);
    }
    let fields = header.split(',').filter_map(|field| field.trim().split_once('='));
    let mut times = fields.clone().filter_map(|(name, value)| (name == "t").then_some(value));
    let timestamp = times.next().ok_or(INVALID)?;
    if times.next().is_some()
        || !timestamp.bytes().all(|b| b.is_ascii_digit())
        || now.abs_diff(timestamp.parse().map_err(|_error| INVALID)?) > 300
    {
        return Err(INVALID);
    }

    // Stripe signs the exact timestamp, dot, and unmodified body. During rotation
    // multiple v1 signatures can be present. Delegate MAC comparison to ring.
    let signed = [timestamp.as_bytes(), b".", body].concat();
    for (_, value) in fields.filter(|(name, value)| *name == "v1" && value.len() == 64) {
        let mut tag = [0u8; 32];
        for (slot, hex) in tag.iter_mut().zip(value.as_bytes().as_chunks::<2>().0) {
            *slot = u8::from_str_radix(std::str::from_utf8(hex).map_err(|_error| INVALID)?, 16)
                .map_err(|_error| INVALID)?;
        }
        if hmac::verify(key, &signed, &tag).is_ok() {
            return Ok(());
        }
    }
    Err(INVALID)
}

#[derive(Deserialize)]
struct Event {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    livemode: bool,
    account: Option<String>,
    context: Option<String>,
    data: Data,
}

#[derive(Deserialize)]
struct Data {
    object: serde_json::Value,
}

fn identifier<'a>(id: &'a str, prefix: &str) -> Result<&'a str, StatusCode> {
    if id.len() <= 255
        && id.len() > prefix.len()
        && id.starts_with(prefix)
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        Ok(id)
    } else {
        Err(INVALID)
    }
}

fn signal(bytes: &[u8], now: DateTime) -> Result<Option<Document>, StatusCode> {
    let event: Event = serde_json::from_slice(bytes).map_err(|_error| INVALID)?;
    if event.livemode || event.account.is_some() || event.context.is_some() {
        return Err(INVALID);
    }
    let mut job = doc! {
        "_id": identifier(&event.id, "evt_")?,
        "kind": &event.kind, "nextAttempt": now, "attempts": 0,
    };
    let (field, prefix) = match event.kind.as_str() {
        "customer.subscription.created"
        | "customer.subscription.updated"
        | "customer.subscription.deleted"
        | "customer.subscription.paused"
        | "customer.subscription.resumed"
        | "invoice.paid"
        | "invoice.payment_failed"
        | "invoice.payment_action_required"
        | "invoice.voided"
        | "invoice.marked_uncollectible"
        | "checkout.session.completed"
        | "checkout.session.async_payment_succeeded"
        | "checkout.session.async_payment_failed"
        | "checkout.session.expired"
        | "charge.refunded" => ("customer", "cus_"),
        "charge.dispute.created"
        | "charge.dispute.updated"
        | "charge.dispute.closed"
        | "refund.created"
        | "refund.updated"
        | "refund.failed" => ("charge", "ch_"),
        _ => return Ok(None),
    };
    // Standalone payments can lack a customer. Never infer one from billing details.
    if let Some(value) = event.data.object.get(field).and_then(|value| value.as_str()) {
        job.insert(field, identifier(value, prefix)?);
    } else {
        job.remove("nextAttempt");
        job.insert("review", true);
    }
    Ok(Some(job))
}

#[cfg(test)]
mod tests;
