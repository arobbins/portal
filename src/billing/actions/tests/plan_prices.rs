use serde_json::{Value, json};
use sqlx::PgPool;

use super::*;
use crate::billing::actions::BillingStatus;
use crate::billing::actions::sync::Applied;
use crate::billing::entitlements::account_features;
use crate::billing::testing::{FakeStripe, price};
use crate::entitlement::Feature;

const T: i64 = 1_800_000_000;

fn on_price(customer: &str, sub: &str, event: &str, created: i64, price_id: &str) -> Value {
    let kind = "customer.subscription.updated";
    let mut event = subscription_for(customer, sub, kind, event, created, "active", false);
    event["data"]["object"]["items"]["data"][0]["price"]["id"] = price_id.into();
    event
}

async fn pro_subscriber(app: &App, email: &str, customer_id: &str, sub: &str) -> Arc<User> {
    let user = customer(email, customer_id, &app.db).await;
    let created = on_price(customer_id, sub, &format!("evt_{sub}"), T, "price_pro");
    deliver(app, &created).await;
    assert!(has_connected_apps(app, &user).await);
    user
}

async fn has_connected_apps(app: &App, user: &User) -> bool {
    account_features(user, &app.db)
        .await
        .unwrap()
        .has(Feature::ConnectedApps)
}

async fn stored_price(sub: &str, db: &PgPool) -> String {
    sqlx::query_scalar!(
        "SELECT price_id FROM subscriptions WHERE stripe_subscription_id = $1",
        sub
    )
    .fetch_one(db)
    .await
    .unwrap()
}

fn offer_prices_outside_the_paid_plans(stripe: &FakeStripe) {
    let mut unlabelled = price("price_unlabelled", 0, "Starter", "starter");
    unlabelled["product"]["metadata"] = json!({});
    stripe.add_price(unlabelled);
    stripe.add_price(price("price_zero", 0, "Free", "free"));
}

async fn assert_on_free(app: &App, user: &Arc<User>, sub: &str, price_id: &str) {
    assert_eq!(
        plan_of(app, user).await,
        ("free".to_string(), BillingStatus::Active),
        "{price_id}"
    );
    assert!(!has_connected_apps(app, user).await, "{price_id}");
    assert_eq!(stored_price(sub, &app.db).await, price_id);
    let latest = activity_of(app, user).await;
    assert_eq!(latest[0], "Changed plan to Free", "{price_id}");
}

#[sqlx::test]
async fn a_pro_subscription_moved_to_a_price_outside_the_paid_plans_is_free(db: PgPool) {
    let stripe = FakeStripe::start().await;
    let app = stripe.app(&db);
    offer_prices_outside_the_paid_plans(&stripe);
    let cases = [
        (
            "unlabelled@example.test",
            "cus_unlabelled",
            "sub_unlabelled",
            "price_unlabelled",
        ),
        ("zero@example.test", "cus_zero", "sub_zero", "price_zero"),
        (
            "missing@example.test",
            "cus_missing",
            "sub_missing",
            "price_missing",
        ),
    ];
    for (email, customer_id, sub, price_id) in cases {
        let user = pro_subscriber(&app, email, customer_id, sub).await;

        let moved = on_price(
            customer_id,
            sub,
            &format!("evt_{price_id}"),
            T + 60,
            price_id,
        );
        let applied = deliver(&app, &moved).await;

        assert_eq!(
            applied,
            WebhookReply::Accepted(Applied::Changed),
            "{price_id}"
        );
        assert_on_free(&app, &user, sub, price_id).await;
    }
}

#[sqlx::test]
async fn a_price_lookup_stripe_cannot_answer_keeps_the_plan_until_it_retries(db: PgPool) {
    let stripe = FakeStripe::start().await;
    let app = stripe.app(&db);
    let user = pro_subscriber(&app, "unanswered@example.test", "cus_unanswered", "sub_1").await;
    stripe.fail_next_price_lookups(1);

    let moved = on_price(
        "cus_unanswered",
        "sub_1",
        "evt_moved",
        T + 60,
        "price_missing",
    );
    let first = deliver(&app, &moved).await;

    assert_eq!(first, WebhookReply::StripeUnavailable);
    assert!(has_connected_apps(&app, &user).await);
    assert_eq!(stored_price("sub_1", &db).await, "price_pro");
    assert_eq!(
        deliver(&app, &moved).await,
        WebhookReply::Accepted(Applied::Changed)
    );
    assert!(!has_connected_apps(&app, &user).await);
}

#[sqlx::test]
async fn an_unknown_subscription_on_a_price_outside_the_paid_plans_stores_nothing(db: PgPool) {
    let stripe = FakeStripe::start().await;
    let app = stripe.app(&db);
    let user = customer("stranger@example.test", CUSTOMER, &db).await;

    let unknown = on_price(CUSTOMER, "sub_1", "evt_unknown", T, "price_missing");

    assert_eq!(
        deliver(&app, &unknown).await,
        WebhookReply::Accepted(Applied::Nothing)
    );
    assert_eq!(
        plan_of(&app, &user).await,
        ("free".to_string(), BillingStatus::Free)
    );
    let rows = sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM subscriptions"#)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(rows, 0);
}
