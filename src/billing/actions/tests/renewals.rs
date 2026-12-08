use sqlx::PgPool;

use super::webhooks::{T, sub};
use super::*;
use crate::billing::actions::BillingStatus;
use crate::billing::testing::FakeStripe;

#[sqlx::test]
async fn a_failed_renewal_is_recorded_once_whichever_event_arrives_first(db: PgPool) {
    let stripe = FakeStripe::start().await;
    let app = stripe.app(&db);
    let user = customer("reordered@example.test", CUSTOMER, &db).await;

    deliver(&app, &sub("created", 1, "active", false)).await;
    deliver(&app, &sub("updated", 2, "past_due", false)).await;
    deliver(&app, &invoice("invoice.payment_failed", "evt_3", T + 3)).await;

    assert_eq!(
        activity_of(&app, &user).await,
        ["Payment failed for Pro", "Subscribed to Pro"]
    );
}

#[sqlx::test]
async fn a_failed_renewal_then_the_end_are_recorded_as_activity(db: PgPool) {
    let stripe = FakeStripe::start().await;
    let app = stripe.app(&db);
    let user = customer("renewal@example.test", CUSTOMER, &db).await;

    deliver(&app, &sub("created", 1, "active", false)).await;
    deliver(&app, &invoice("invoice.payment_failed", "evt_2", T + 2)).await;
    deliver(&app, &sub("updated", 3, "past_due", false)).await;
    let past_due = ("pro".to_string(), BillingStatus::PastDue);
    assert_eq!(plan_of(&app, &user).await, past_due);
    deliver(&app, &invoice("invoice.paid", "evt_4", T + 4)).await;
    assert_eq!(plan_of(&app, &user).await.1, BillingStatus::Active);
    deliver(&app, &sub("updated", 5, "active", true)).await;
    deliver(&app, &sub("deleted", 6, "canceled", false)).await;

    let expected = [
        "Pro ended, back on Free",
        "Cancelled Pro (ends Mar 17, 2030)",
        "Payment failed for Pro",
        "Subscribed to Pro",
    ];
    assert_eq!(activity_of(&app, &user).await, expected);
}

#[sqlx::test]
async fn a_repeated_failure_is_logged_once_and_a_cancelled_plan_keeps_its_end(db: PgPool) {
    let stripe = FakeStripe::start().await;
    let app = stripe.app(&db);
    let user = customer("cancelled-late@example.test", CUSTOMER, &db).await;

    deliver(&app, &sub("created", 1, "active", false)).await;
    deliver(&app, &sub("updated", 2, "active", true)).await;
    deliver(&app, &invoice("invoice.payment_failed", "evt_3", T + 3)).await;
    deliver(&app, &invoice("invoice.payment_failed", "evt_4", T + 4)).await;
    assert_eq!(plan_of(&app, &user).await.1, BillingStatus::PastDue);
    deliver(&app, &invoice("invoice.paid", "evt_5", T + 5)).await;

    assert_eq!(plan_of(&app, &user).await.1, BillingStatus::Cancelling);
    let expected = [
        "Payment failed for Pro",
        "Cancelled Pro (ends Mar 17, 2030)",
        "Subscribed to Pro",
    ];
    assert_eq!(activity_of(&app, &user).await, expected);
}
