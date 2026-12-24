use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{RawQuery, State},
    http::{HeaderMap, StatusCode},
    routing::get,
};
use serde_json::json;
use tokio::sync::{Mutex, Notify};

use super::*;
use crate::{
    auth::Role,
    db::{AuthRepository, MongoAuthStore},
};

fn subscription(status: &str) -> Value {
    json!({
        "id":"sub_a","livemode":false,"customer":"cus_a","status":status,
        "items":{"has_more":false,"data":[{"price":{"id":"price_year"},"quantity":1}]},
        "latest_invoice":{
            "status":"paid","customer":"cus_a","amount_paid":100,
            "parent":{"subscription_details":{"subscription":"sub_a"}},
            "lines":{"data":[{"pricing":{"price_details":{"price":"price_year"}},
                "period":{"start":1,"end":4102444800_i64}}]}
        }
    })
}

fn decide(data: Vec<Value>) -> Access {
    access(&Page { data, has_more: false }, "cus_a", &["price_month", "price_year"], 10)
        .expect("snapshot")
}

#[test]
fn only_active_with_matching_current_paid_invoice_qualifies() {
    let mut paid = subscription("active");
    paid["cancel_at_period_end"] = true.into();
    assert_eq!(decide(vec![paid.clone()]), Access::Grant);
    for (status, decision) in [
        ("incomplete", Access::Pending),
        ("incomplete_expired", Access::Remove),
        ("canceled", Access::Remove),
        ("unpaid", Access::Remove),
        ("past_due", Access::Review),
        ("trialing", Access::Review),
        ("paused", Access::Review),
        ("future", Access::Review),
    ] {
        assert_eq!(decide(vec![subscription(status)]), decision);
        assert_eq!(decide(vec![subscription(status), paid.clone()]), Access::Grant);
    }
    for (path, value) in [
        ("/status", json!("open")),
        ("/customer", json!("cus_other")),
        ("/amount_paid", json!(0)),
        ("/parent/subscription_details/subscription", json!("sub_b")),
        ("/lines/data/0/pricing/price_details/price", json!("price_other")),
        ("/lines/data/0/period/end", json!(10)),
    ] {
        let mut delayed = paid.clone();
        *delayed["latest_invoice"].pointer_mut(path).expect("fixture") = value;
        assert_eq!(decide(vec![delayed]), Access::Pending);
    }
    paid["items"]["data"][0]["price"]["id"] = "price_else".into();
    assert_eq!(decide(vec![paid]), Access::Remove);
}

#[derive(Default)]
struct Fixture {
    status: Mutex<&'static str>,
    started: Notify,
    release: Notify,
}

async fn snapshot(
    State(fixture): State<Arc<Fixture>>,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Result<Json<Value>, StatusCode> {
    if headers.get("stripe-version").and_then(|v| v.to_str().ok()) != Some("2026-12-16.endive")
        || !query.is_some_and(|q| {
            q.contains("customer=cus_a") && q.contains("expand%5B%5D=data.latest_invoice")
        })
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut status = *fixture.status.lock().await;
    if status == "fail" {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    if status == "slow" {
        fixture.started.notify_one();
        fixture.release.notified().await;
        status = "active";
    }
    Ok(Json(json!({"has_more":false, "data":[subscription(status)]})))
}

async fn enqueue(db: &Database, id: &str, kind: &str) {
    db.collection::<Document>("stripeEvents")
        .insert_one(doc! {
            "_id":id,"kind":kind,"customer":"cus_a","attempts":0,"nextAttempt":DateTime::now()
        })
        .await
        .expect("enqueue");
}

async fn premium(db: &Database) -> bool {
    MongoAuthStore::new(db.clone())
        .find_user_by_discord_id("alice")
        .await
        .expect("auth lookup")
        .expect("account")
        .roles
        .contains(Role::Premium)
}

#[tokio::test]
#[ignore = "requires disposable local MongoDB on 127.0.0.1:37018"]
async fn retry_fencing_out_of_order_and_manual_grants() {
    let db =
        mongodb::Client::with_uri_str("mongodb://127.0.0.1:37018/?serverSelectionTimeoutMS=1000")
            .await
            .expect("client")
            .database(&format!("fixture_{}", ObjectId::new()));
    let users = db.collection::<Document>("users");
    let events = db.collection::<Document>("stripeEvents");
    users
        .insert_one(doc! {"discordId":"alice","email":"fixture@example.invalid",
        "stripeCustomer":"cus_a","roles":["content_creator"]})
        .await
        .expect("user");
    let fixture = Arc::new(Fixture::default());
    let app = Router::new()
        .route("/v1/subscriptions", get(snapshot))
        .route(
            "/v1/charges/ch_a",
            get(|| async {
                Json(json!({
                    "id":"ch_a","customer":"cus_a","livemode":false
                }))
            }),
        )
        .with_state(fixture.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("address").port();
    let server =
        tokio::spawn(async move { axum::serve(listener, app).await.expect("fixture server") });
    let worker =
        Worker::new(db.clone(), port, ["price_month".into(), "price_year".into()]).expect("worker");
    *fixture.status.lock().await = "fail";
    enqueue(&db, "evt_1", "invoice.paid").await;
    worker.run_once().await.expect("retry");
    assert!(!premium(&db).await);
    assert!(!worker.run_once().await.expect("backoff"));
    events
        .update_one(doc! {"attempts":1}, doc! {"$set":{"nextAttempt":DateTime::now()}})
        .await
        .expect("advance");
    *fixture.status.lock().await = "active";
    let (a, b) = tokio::join!(worker.run_once(), worker.run_once());
    assert_ne!(a.expect("worker a"), b.expect("worker b"));
    assert!(premium(&db).await);

    *fixture.status.lock().await = "past_due";
    enqueue(&db, "evt_due", "invoice.payment_failed").await;
    worker.run_once().await.expect("needs policy review");
    assert!(premium(&db).await);
    assert_eq!(
        events
            .find_one(doc! {"_id":"evt_due"})
            .await
            .expect("lookup")
            .expect("due")
            .get_bool("review"),
        Ok(true)
    );

    *fixture.status.lock().await = "slow";
    enqueue(&db, "evt_2", "invoice.paid").await;
    let newer = async {
        timeout(Duration::from_secs(4), fixture.started.notified()).await.expect("older read");
        *fixture.status.lock().await = "canceled";
        enqueue(&db, "evt_3", "customer.subscription.deleted").await;
        worker.run_once().await.expect("cancel");
        fixture.release.notify_one();
    };
    let (old, ()) = tokio::join!(worker.run_once(), newer);
    old.expect("stale read rescheduled");
    assert!(!premium(&db).await);
    users.update_one(doc! {}, doc! {"$addToSet":{"roles":"premium"}}).await.expect("manual");
    enqueue(&db, "evt_4", "customer.subscription.created").await;
    worker.run_once().await.expect("late event");
    assert!(premium(&db).await);
    assert_eq!(
        users.find_one(doc! {}).await.expect("lookup").expect("account").get_bool("stripePro"),
        Ok(false)
    );

    *fixture.status.lock().await = "active";
    events
        .insert_one(doc! {"_id":"evt_5","kind":"charge.dispute.created","charge":"ch_a",
        "attempts":0,"nextAttempt":DateTime::now()})
        .await
        .expect("dispute");
    worker.run_once().await.expect("review");
    enqueue(&db, "evt_6", "invoice.paid").await;
    worker.run_once().await.expect("hold");
    let user = users.find_one(doc! {}).await.expect("lookup").expect("account");
    assert_eq!(user.get_bool("stripePro"), Ok(false));
    assert_eq!(user.get_bool("stripeReview"), Ok(true));
    *fixture.status.lock().await = "fail";
    events
        .insert_one(doc! {"_id":"evt_retry","kind":"invoice.paid","customer":"cus_a",
        "attempts":9,"nextAttempt":DateTime::from_millis(0)})
        .await
        .expect("expired lease");
    worker.run_once().await.expect("park job");
    let parked = events.find_one(doc! {"_id":"evt_retry"}).await.expect("lookup").expect("review");
    assert_eq!(parked.get_bool("review"), Ok(true));
    assert!(!parked.contains_key("nextAttempt"));
    server.abort();
    db.drop().await.expect("drop fixture");
}
