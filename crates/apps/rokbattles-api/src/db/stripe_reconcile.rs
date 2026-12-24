//! Test-only consumer for stripeEvents. Delivery order and event timestamps are immaterial.

use std::time::Duration;

use mongodb::{
    Database,
    bson::{DateTime, Document, doc, oid::ObjectId},
    options::ReturnDocument,
};
use serde::Deserialize;
use serde_json::Value;
use tokio::time::timeout;

#[derive(Debug)]
struct Retry;

impl From<mongodb::error::Error> for Retry {
    fn from(_: mongodb::error::Error) -> Self {
        Self
    }
}

#[derive(Deserialize)]
struct Page {
    data: Vec<Value>,
    has_more: bool,
}

#[derive(Debug, PartialEq)]
enum Access {
    Grant,
    Remove,
    Pending,
    Review,
}

fn access(page: &Page, customer: &str, prices: &[&str; 2], now: i64) -> Result<Access, Retry> {
    if page.has_more {
        // An incomplete snapshot cannot safely revoke a second subscription.
        return Ok(Access::Review);
    }
    let mut decision = Access::Remove;
    for sub in &page.data {
        if sub["customer"] != customer || sub["livemode"] != false {
            return Err(Retry);
        }
        let items = sub["items"]["data"].as_array().ok_or(Retry)?;
        if sub["items"]["has_more"] != false {
            return Ok(Access::Review);
        }
        let Some(item) = items.iter().find(|item| prices.iter().any(|p| item["price"]["id"] == *p))
        else {
            continue;
        };
        if items.len() != 1 || item["quantity"] != 1 {
            return Ok(Access::Review);
        }
        match sub["status"].as_str().ok_or(Retry)? {
            "canceled" | "incomplete_expired" | "unpaid" => continue,
            "incomplete" => {
                if decision == Access::Remove {
                    decision = Access::Pending;
                }
            }
            "active" => {
                let invoice = &sub["latest_invoice"];
                let id = sub["id"].as_str().ok_or(Retry)?;
                let paid = invoice["status"] == "paid"
                    && invoice["amount_paid"].as_i64().is_some_and(|amount| amount > 0)
                    && invoice["customer"] == customer
                    && invoice["parent"]["subscription_details"]["subscription"] == id
                    && invoice["lines"]["data"].as_array().is_some_and(|lines| {
                        lines.iter().any(|line| {
                            line["pricing"]["price_details"]["price"] == item["price"]["id"]
                                && line["period"]["end"].as_i64().is_some_and(|end| end > now)
                                && line["period"]["start"]
                                    .as_i64()
                                    .is_some_and(|start| start <= now)
                        })
                    });
                if paid {
                    decision = Access::Grant;
                } else if decision == Access::Remove {
                    decision = Access::Pending;
                }
            }
            // No grace period, trial, or pause policy has been approved.
            _ if decision != Access::Grant => decision = Access::Review,
            _ => {}
        }
    }
    Ok(decision)
}

// Deliberately has no remote host or credential option. Exercise the REST contract on loopback.
struct Worker {
    db: Database,
    client: reqwest::Client,
    fixture_port: u16,
    prices: [String; 2],
}

impl Worker {
    fn new(db: Database, fixture_port: u16, prices: [String; 2]) -> Result<Self, Retry> {
        if prices[0] == prices[1] || prices.iter().any(|price| !price.starts_with("price_")) {
            return Err(Retry);
        }
        Ok(Self {
            db,
            fixture_port,
            prices,
            client: reqwest::Client::builder()
                .no_proxy()
                .timeout(Duration::from_secs(4))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|_error| Retry)?,
        })
    }

    async fn retrieve(&self, path: &str, query: &[(&str, &str)]) -> Result<Value, Retry> {
        let mut response = self
            .client
            .get(format!("http://127.0.0.1:{}/v1/{path}", self.fixture_port))
            .header("Stripe-Version", "2026-12-16.endive")
            .query(query)
            .send()
            .await
            .map_err(|_error| Retry)?;
        if !response.status().is_success() {
            return Err(Retry);
        }
        let mut data = Vec::new();
        while let Some(bytes) = response.chunk().await.map_err(|_error| Retry)? {
            if data.len() + bytes.len() > 1024 * 1024 {
                return Err(Retry);
            }
            data.extend_from_slice(&bytes);
        }
        serde_json::from_slice(&data).map_err(|_error| Retry)
    }

    async fn process(&self, job: &Document) -> Result<bool, Retry> {
        let charge;
        let customer = if let Ok(id) = job.get_str("customer") {
            id
        } else {
            let id = job.get_str("charge").map_err(|_error| Retry)?;
            if !id.starts_with("ch_") || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            {
                return Err(Retry);
            }
            charge = self.retrieve(&format!("charges/{id}"), &[]).await?;
            if charge["id"] != id || charge["livemode"] != false {
                return Err(Retry);
            }
            charge["customer"].as_str().ok_or(Retry)?
        };
        let kind = job.get_str("kind").map_err(|_error| Retry)?;
        let hold = kind.starts_with("charge.") || kind.starts_with("refund.");
        let users = self.db.collection::<Document>("users");
        // Fence before I/O. A newer read invalidates an older in-flight write even across processes.
        let mut update = doc! {"$inc": {"stripeRevision": 1_i64}};
        if hold {
            update.insert("$set", doc! {"stripeReview": true});
        }
        let user = users
            .find_one_and_update(doc! {"stripeCustomer": customer}, update)
            .return_document(ReturnDocument::After)
            .await?
            .ok_or(Retry)?;
        let revision = user.get_i64("stripeRevision").map_err(|_error| Retry)?;
        let snapshot = self
            .retrieve(
                "subscriptions",
                &[
                    ("customer", customer),
                    ("status", "all"),
                    ("limit", "100"),
                    ("expand[]", "data.latest_invoice"),
                ],
            )
            .await?;
        let page = serde_json::from_value(snapshot).map_err(|_error| Retry)?;
        let mut decision = access(
            &page,
            customer,
            &self.prices.each_ref().map(String::as_str),
            DateTime::now().timestamp_millis() / 1000,
        )?;
        let review = user.get_bool("stripeReview").unwrap_or(false);
        if review && decision != Access::Remove {
            decision = Access::Review;
        }
        let change = match decision {
            Access::Grant => doc! {"stripePro":true,"stripeStatus":"active"},
            Access::Remove => doc! {"stripePro":false,"stripeStatus":"inactive"},
            Access::Pending => doc! {"stripePro":false,"stripeStatus":"pending"},
            Access::Review => doc! {"stripeStatus":"review"},
        };
        let filter = doc! {"_id": user.get("_id").ok_or(Retry)?, "stripeCustomer":customer,
        "stripeRevision": revision};
        if users.update_one(filter, doc! {"$set":change}).await?.matched_count != 1 {
            return Err(Retry);
        }
        Ok(review || decision == Access::Review)
    }

    /// Claim one job. Crashes leave it eligible after the lease. Keep the event ID after completion.
    async fn run_once(&self) -> Result<bool, Retry> {
        let events = self.db.collection::<Document>("stripeEvents");
        let now = DateTime::now();
        let lease = ObjectId::new();
        let Some(job) = events
            .find_one_and_update(
                doc! {"nextAttempt":{"$lte":now}},
                doc! {"$inc":{"attempts":1},"$set":{"lease":lease,
                "nextAttempt":DateTime::from_millis(now.timestamp_millis()+30_000)}},
            )
            .sort(doc! {"nextAttempt":1})
            .return_document(ReturnDocument::After)
            .await?
        else {
            return Ok(false);
        };
        let attempts = job.get_i32("attempts").map_err(|_error| Retry)?;
        let result = timeout(Duration::from_secs(12), self.process(&job)).await;
        let update = match result {
            Ok(Ok(review)) => doc! {"$unset":{"lease":1,"nextAttempt":1},"$set":{"review":review}},
            _ if attempts >= 10 => {
                doc! {"$unset":{"lease":1,"nextAttempt":1},"$set":{"review":true}}
            }
            _ => {
                let next =
                    DateTime::now().timestamp_millis() + 1000 * (1_i64 << attempts.clamp(1, 10));
                doc! {"$unset":{"lease":1},"$set":{"nextAttempt":DateTime::from_millis(next)}}
            }
        };
        events.update_one(doc! {"_id":job.get("_id").ok_or(Retry)?,"lease":lease}, update).await?;
        Ok(true)
    }
}

mod tests;
