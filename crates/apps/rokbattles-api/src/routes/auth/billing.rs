//! Hosted Pro flow. Only compiled for tests, only talks to an explicit loopback fixture.

use std::time::Duration;

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, FromRef, State},
    http::{HeaderMap, StatusCode, header::ORIGIN},
    middleware,
    routing::{get, post},
};
use mongodb::{
    Collection, Database, IndexModel,
    bson::{DateTime, Document, doc, oid::ObjectId},
    options::{IndexOptions, ReturnDocument},
};
use reqwest::{Method, Url};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::time::timeout;

use crate::auth::{AuthState, AuthenticatedSession, Role};

const SITE: &str = "http://localhost:3000";
const UNAVAILABLE: StatusCode = StatusCode::SERVICE_UNAVAILABLE;
const CONFLICT: StatusCode = StatusCode::CONFLICT;

#[derive(Clone)]
struct Billing {
    users: Collection<Document>,
    auth: AuthState,
    fixture_port: u16,
    client: reqwest::Client,
    monthly: String,
    annual: String,
}

impl FromRef<Billing> for AuthState {
    fn from_ref(state: &Billing) -> Self {
        state.auth.clone()
    }
}

async fn router(
    db: Database,
    auth: AuthState,
    fixture_port: u16,
    monthly: String,
    annual: String,
) -> Result<Router, StatusCode> {
    if monthly == annual
        || ![&monthly, &annual].iter().all(|v| v.starts_with("price_") && v.len() > 6)
    {
        return Err(UNAVAILABLE);
    }
    let users = db.collection("users");
    users
        .create_index(
            IndexModel::builder()
                .keys(doc! {"stripeCustomer":1})
                .options(IndexOptions::builder().unique(true).sparse(true).build())
                .build(),
        )
        .await
        .map_err(|_error| UNAVAILABLE)?;
    let state = Billing {
        users,
        auth,
        fixture_port,
        monthly,
        annual,
        client: reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(4))
            .build()
            .map_err(|_error| UNAVAILABLE)?,
    };
    Ok(Router::new()
        .route("/v1/billing", get(status))
        .route("/v1/billing/session", post(session))
        .layer(DefaultBodyLimit::max(1024))
        .layer(middleware::from_fn(crate::oidc::private_response))
        .with_state(state))
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
enum Action {
    Monthly {},
    Annual {},
    Portal {},
}

async fn status(
    State(state): State<Billing>,
    session: AuthenticatedSession,
) -> Result<Json<Value>, StatusCode> {
    let user = state.account(&session).await?;
    let mut status = user.get_str("stripeStatus").unwrap_or("inactive");
    if user.get_bool("stripeReview").unwrap_or(false) {
        status = "review";
    }
    let mut resume = None;
    if status == "inactive" && !session.has_role(Role::Premium) {
        match state.checkout_state(&user).await? {
            CheckoutState::Available => {}
            CheckoutState::Pending => status = "pending",
            CheckoutState::Open => {
                let price = user
                    .get_document("stripeCheckout")
                    .and_then(|a| a.get_str("price"))
                    .map_err(|_error| UNAVAILABLE)?;
                resume = Some(if price == state.monthly {
                    "monthly"
                } else if price == state.annual {
                    "annual"
                } else {
                    return Err(UNAVAILABLE);
                });
            }
        }
    }
    Ok(Json(json!({"state":status,"pro":session.has_role(Role::Premium),
        "portal":user.contains_key("stripeCustomer"),"resume":resume})))
}

fn now() -> i64 {
    DateTime::now().timestamp_millis() / 1000
}

async fn session(
    State(state): State<Billing>,
    session: AuthenticatedSession,
    headers: HeaderMap,
    Json(action): Json<Action>,
) -> Result<Json<Value>, StatusCode> {
    if !headers.get_all(ORIGIN).iter().map(|v| v.as_bytes()).eq([SITE.as_bytes()]) {
        return Err(StatusCode::FORBIDDEN);
    }
    timeout(Duration::from_secs(15), async {
        let _operation = state.auth.account_operations().lock(&session.user.discord_id).await;
        session
            .ensure_active(state.auth.repository())
            .await
            .map_err(|_error| StatusCode::UNAUTHORIZED)?;
        let user = state.account(&session).await?;
        let (response, origin) = match action {
            Action::Portal {} => {
                let customer = user.get_str("stripeCustomer").map_err(|_error| CONFLICT)?;
                let response = state
                    .call(
                        "billing_portal/sessions",
                        Some(ObjectId::new()),
                        &[
                            ("customer", customer),
                            ("return_url", &format!("{SITE}/account/settings")),
                        ],
                    )
                    .await?;
                (response, "https://billing.stripe.com")
            }
            Action::Monthly {} | Action::Annual {} => {
                if session.has_role(Role::Premium)
                    || user.get_bool("stripeReview").unwrap_or(false)
                    || user.get_str("stripeStatus").is_ok_and(|s| s != "inactive")
                {
                    return Err(CONFLICT);
                }
                let price = if matches!(action, Action::Monthly {}) {
                    &state.monthly
                } else {
                    &state.annual
                };
                (state.checkout(&user, price).await?, "https://checkout.stripe.com")
            }
        };
        let url = Url::parse(response["url"].as_str().ok_or(UNAVAILABLE)?)
            .map_err(|_error| UNAVAILABLE)?;
        if url.origin().ascii_serialization() != origin
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(UNAVAILABLE);
        }
        Ok(Json(json!({"url":url.as_str()})))
    })
    .await
    .map_err(|_error| UNAVAILABLE)?
}

#[derive(Debug, PartialEq)]
enum CheckoutState {
    Available,
    Open,
    Pending,
}

fn valid_session_id(id: &str) -> bool {
    id.starts_with("cs_test_")
        && (9..=255).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn classify(session: &Value, id: &str, customer: &str) -> Result<CheckoutState, StatusCode> {
    if session["id"] != id
        || session["customer"] != customer
        || session["livemode"] != false
        || session["mode"] != "subscription"
    {
        return Err(UNAVAILABLE);
    }
    let sub = &session["subscription"];
    Ok(match session["status"].as_str() {
        Some("open") => CheckoutState::Open,
        Some("expired") => CheckoutState::Available,
        Some("complete")
            if sub["customer"] == customer
                && sub["livemode"] == false
                && matches!(sub["status"].as_str(), Some("canceled" | "incomplete_expired")) =>
        {
            CheckoutState::Available
        }
        // A completed Checkout might precede its webhook. It cannot prove access or be resumed.
        _ => CheckoutState::Pending,
    })
}

impl Billing {
    async fn retrieve_checkout(
        &self,
        id: &str,
        customer: &str,
    ) -> Result<(CheckoutState, Value), StatusCode> {
        if !valid_session_id(id) {
            return Err(UNAVAILABLE);
        }
        let session = self
            .call(&format!("checkout/sessions/{id}"), None, &[("expand[]", "subscription")])
            .await?;
        Ok((classify(&session, id, customer)?, session))
    }

    async fn checkout_state(&self, user: &Document) -> Result<CheckoutState, StatusCode> {
        let Ok(attempt) = user.get_document("stripeCheckout") else {
            return Ok(CheckoutState::Available);
        };
        if let Ok(id) = attempt.get_str("session") {
            let customer = user.get_str("stripeCustomer").map_err(|_error| UNAVAILABLE)?;
            let (state, _) = self.retrieve_checkout(id, customer).await?;
            return Ok(state);
        }
        // A timeout may have left a reservation without a Session ID. Retry only its
        // original key until the requested expiry and a clock-skew buffer have passed.
        let expires = attempt.get_i64("expires").map_err(|_error| UNAVAILABLE)?;
        Ok(if expires <= now() - 60 {
            CheckoutState::Available
        } else if expires <= now() {
            CheckoutState::Pending
        } else {
            CheckoutState::Open
        })
    }

    async fn account(&self, session: &AuthenticatedSession) -> Result<Document, StatusCode> {
        self.users
            .find_one(doc! {"discordId":&session.user.discord_id})
            .projection(
                doc! {"stripeCustomer":1,"stripeReview":1,"stripeStatus":1,"stripeCheckout":1},
            )
            .await
            .map_err(|_error| UNAVAILABLE)?
            .ok_or(StatusCode::UNAUTHORIZED)
    }

    async fn call(
        &self,
        path: &str,
        key: Option<ObjectId>,
        fields: &[(&str, &str)],
    ) -> Result<Value, StatusCode> {
        let method = if key.is_some() { Method::POST } else { Method::GET };
        let request = self
            .client
            .request(method, format!("http://127.0.0.1:{}/v1/{path}", self.fixture_port))
            .header("Stripe-Version", "2026-12-16.endive");
        let request = match key {
            Some(key) => {
                request.header("Idempotency-Key", format!("pro-{path}-{key}")).form(fields)
            }
            None => request.query(fields),
        };
        let mut response = request.send().await.map_err(|_error| UNAVAILABLE)?;
        if !response.status().is_success() {
            return Err(UNAVAILABLE);
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_error| UNAVAILABLE)? {
            if bytes.len() + chunk.len() > 256 * 1024 {
                return Err(UNAVAILABLE);
            }
            bytes.extend_from_slice(&chunk);
        }
        let body: Value = serde_json::from_slice(&bytes).map_err(|_error| UNAVAILABLE)?;
        if key.is_some() && body["livemode"] != false {
            return Err(UNAVAILABLE);
        }
        Ok(body)
    }

    async fn checkout(&self, user: &Document, price: &str) -> Result<Value, StatusCode> {
        let id = user.get_object_id("_id").map_err(|_error| UNAVAILABLE)?;
        let current = match self.checkout_state(user).await? {
            CheckoutState::Pending => return Err(CONFLICT),
            CheckoutState::Open => user.clone(),
            CheckoutState::Available => {
                // Replace only the reservation whose terminal state we observed. A delayed
                // response about an older subscription must not overwrite a newer Checkout.
                let filter = if let Ok(prior) = user.get_document("stripeCheckout") {
                    let key = prior.get_object_id("key").map_err(|_error| UNAVAILABLE)?;
                    doc! {"_id":id,"stripeCheckout.key":key}
                } else {
                    doc! {"_id":id,"stripeCheckout":{"$exists":false}}
                };
                let attempt = doc! {"key":ObjectId::new(),"price":price,"expires":now()+3600};
                let reserved = self
                    .users
                    .find_one_and_update(filter, doc! {"$set":{"stripeCheckout":attempt}})
                    .return_document(ReturnDocument::After)
                    .await
                    .map_err(|_error| UNAVAILABLE)?;
                match reserved {
                    Some(account) => account,
                    None => self
                        .users
                        .find_one(doc! {"_id":id})
                        .await
                        .map_err(|_error| UNAVAILABLE)?
                        .ok_or(CONFLICT)?,
                }
            }
        };
        let attempt = current.get_document("stripeCheckout").map_err(|_error| CONFLICT)?;
        let expires = attempt.get_i64("expires").map_err(|_error| CONFLICT)?;
        if attempt.get_str("price") != Ok(price) || expires <= now() {
            return Err(CONFLICT);
        }
        let key = attempt.get_object_id("key").map_err(|_error| CONFLICT)?;
        let customer = if let Ok(customer) = current.get_str("stripeCustomer") {
            customer.to_owned()
        } else {
            // Account document identity survives retries and changes on account recreation.
            let result = self.call("customers", Some(id), &[]).await?;
            let customer =
                result["id"].as_str().filter(|c| c.starts_with("cus_")).ok_or(UNAVAILABLE)?;
            let linked = self
                .users
                .update_one(
                    doc! {"_id":id,"stripeCheckout.key":key,
                    "$or":[{"stripeCustomer":{"$exists":false}},{"stripeCustomer":customer}]},
                    doc! {"$set":{"stripeCustomer":customer}},
                )
                .await
                .map_err(|_error| UNAVAILABLE)?;
            if linked.matched_count != 1 {
                return Err(CONFLICT);
            }
            customer.to_owned()
        };
        let existing = self
            .call(
                "subscriptions",
                None,
                &[("customer", &customer), ("status", "all"), ("limit", "100")],
            )
            .await?;
        if existing["has_more"] != false
            || !existing["data"].as_array().is_some_and(|items| {
                items.iter().all(|item| {
                    matches!(item["status"].as_str(), Some("canceled" | "incomplete_expired"))
                })
            })
        {
            return Err(CONFLICT);
        }
        let session_id = if let Ok(session_id) = attempt.get_str("session") {
            session_id.to_owned()
        } else {
            let response = self
                .call(
                    "checkout/sessions",
                    Some(key),
                    &[
                        ("mode", "subscription"),
                        ("customer", &customer),
                        ("line_items[0][price]", price),
                        ("line_items[0][quantity]", "1"),
                        ("expires_at", &expires.to_string()),
                        ("success_url", &format!("{SITE}/account/settings?billing=return")),
                        ("cancel_url", &format!("{SITE}/account/settings")),
                    ],
                )
                .await?;
            let session_id =
                response["id"].as_str().filter(|s| valid_session_id(s)).ok_or(UNAVAILABLE)?;
            let filter = doc! {
                "_id": id,
                "stripeCheckout.key": key,
                "stripeCustomer": &customer,
                "$or": [
                    {"stripeCheckout.session": {"$exists": false}},
                    {"stripeCheckout.session": session_id},
                ],
            };
            let linked = self
                .users
                .update_one(filter, doc! {"$set":{"stripeCheckout.session":session_id}})
                .await
                .map_err(|_error| UNAVAILABLE)?;
            if linked.matched_count != 1 {
                return Err(CONFLICT);
            }
            session_id.to_owned()
        };
        // Replaying a create key can return the original response long after completion.
        // Return only a freshly retrieved open session, never the cached creation URL.
        let (state, session) = self.retrieve_checkout(&session_id, &customer).await?;
        if state != CheckoutState::Open {
            return Err(CONFLICT);
        }
        Ok(session)
    }
}

mod tests;
