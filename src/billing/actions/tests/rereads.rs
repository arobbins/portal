use serde_json::Value;
use sqlx::PgPool;

use super::*;
use crate::billing::actions::BillingStatus;
use crate::billing::actions::sync::Applied;
use crate::billing::testing::FakeStripe;

const T: i64 = 1_800_000_000;

fn sub(kind: &str, n: i64, status: &str, cancelling: bool) -> Value {
    let kind = format!("customer.subscription.{kind}");
    subscription(&kind, &format!("evt_{n}"), T + n, status, cancelling)
}

#[sqlx::test]
async fn an_older_read_from_stripe_never_overwrites_a_newer_one(db: PgPool) {
    let stripe = FakeStripe::start().await;
    let app = stripe.app(&db);
    let user = customer("raced-reads@example.test", CUSTOMER, &db).await;
    let created = sub("created", 1, "active", false);
    stripe.set_subscription("sub_1", created["data"]["object"].clone());
    deliver(&app, &created).await;
    let synced = sqlx::query_scalar!("SELECT synced_at FROM subscriptions")
        .fetch_one(&db)
        .await
        .unwrap();
    assert!(synced.is_some());
    sqlx::query!("UPDATE subscriptions SET synced_at = now() + interval '1 hour'")
        .execute(&db)
        .await
        .unwrap();
    let cancelling = sub("updated", 2, "active", true);
    stripe.set_subscription("sub_1", cancelling["data"]["object"].clone());

    let older = deliver(&app, &cancelling).await;

    assert_eq!(older, WebhookReply::Accepted(Applied::OutOfOrder));
    assert_eq!(plan_of(&app, &user).await.1, BillingStatus::Active);
}

#[sqlx::test]
async fn an_unpaid_subscription_drops_to_free(db: PgPool) {
    let stripe = FakeStripe::start().await;
    let app = stripe.app(&db);
    let user = customer("unpaid@example.test", CUSTOMER, &db).await;
    deliver(&app, &sub("created", 1, "active", false)).await;
    let unpaid = sub("updated", 2, "unpaid", false);
    stripe.set_subscription("sub_1", unpaid["data"]["object"].clone());

    deliver(&app, &unpaid).await;

    let free = ("free".to_string(), BillingStatus::Free);
    assert_eq!(plan_of(&app, &user).await, free);
    assert_eq!(activity_of(&app, &user).await[0], "Pro ended, back on Free");
}

#[sqlx::test]
async fn paying_an_unpaid_subscription_brings_the_plan_back(db: PgPool) {
    let stripe = FakeStripe::start().await;
    let app = stripe.app(&db);
    let user = customer("paid-late@example.test", CUSTOMER, &db).await;
    deliver(&app, &sub("created", 1, "active", false)).await;
    let unpaid = sub("updated", 2, "unpaid", false);
    stripe.set_subscription("sub_1", unpaid["data"]["object"].clone());
    deliver(&app, &unpaid).await;
    let paid = sub("updated", 3, "active", false);
    stripe.set_subscription("sub_1", paid["data"]["object"].clone());

    let revived = deliver(&app, &paid).await;

    assert_eq!(revived, WebhookReply::Accepted(Applied::Changed));
    assert_eq!(plan_of(&app, &user).await.1, BillingStatus::Active);
    assert_eq!(activity_of(&app, &user).await[0], "Subscribed to Pro");
}

#[sqlx::test]
async fn a_late_payment_after_a_new_plan_is_refunded_as_a_duplicate(db: PgPool) {
    let stripe = FakeStripe::start().await;
    let app = stripe.app(&db);
    let user = customer("two-subs@example.test", CUSTOMER, &db).await;
    deliver(&app, &sub("created", 1, "active", false)).await;
    let unpaid = sub("updated", 2, "unpaid", false);
    stripe.set_subscription("sub_1", unpaid["data"]["object"].clone());
    deliver(&app, &unpaid).await;
    let second = subscription_for(
        CUSTOMER,
        "sub_2",
        "customer.subscription.created",
        "evt_3",
        T + 3,
        "active",
        false,
    );
    stripe.set_subscription("sub_2", second["data"]["object"].clone());
    deliver(&app, &second).await;
    let paid = sub("updated", 4, "active", false);
    stripe.set_subscription("sub_1", paid["data"]["object"].clone());

    let revived = deliver(&app, &paid).await;

    assert_eq!(revived, WebhookReply::Accepted(Applied::Duplicate));
    assert_eq!(plan_of(&app, &user).await.1, BillingStatus::Active);
    let live = sqlx::query_scalar!(
        "SELECT stripe_subscription_id FROM subscriptions WHERE status <> 'ended'"
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(live, vec!["sub_2".to_string()]);
}
